#![forbid(unsafe_code)]
//! Backend-neutral, retained text resources.

use core::num::NonZeroU32;
use std::collections::HashSet;
use std::sync::Arc;
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_segmentation::UnicodeSegmentation;

mod unicode_combining_class_data;
mod unicode_full_size_kana_data;
mod unicode_full_width_data;
mod unicode_lowercase_data;
mod unicode_titlecase_data;
mod unicode_uppercase_data;

pub use unicode_combining_class_data::{
    is_unicode_17_combining_class_230, unicode_17_canonical_combining_class,
};

const TEXT_TRANSFORM_CHECKPOINT_GRAPHEMES: usize = 64;
pub const MAX_RENDERED_TEXT_BYTES_PER_RESOURCE: usize = 4 * 1024 * 1024;
pub const MAX_RENDERED_TEXT_BYTES_PER_COLLECTION: usize = 16 * 1024 * 1024;
pub const MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION: usize = 1024 * 1024;
pub const MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION: usize = 1024 * 1024;
pub const MAX_TEXT_TRANSFORM_CONTEXT_BYTES_PER_COLLECTION: usize =
    MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION;

/// A source string slot scoped to one immutable `TextResources` collection.
/// Renderers that cache derived resources across scene replacements must also
/// key those caches by the owning scene generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextResourceId(NonZeroU32);

impl TextResourceId {
    fn from_index(index: usize) -> Option<Self> {
        let encoded = index
            .checked_add(1)
            .and_then(|value| u32::try_from(value).ok())?;
        NonZeroU32::new(encoded).map(Self)
    }

    #[must_use]
    pub const fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }
}

/// A source byte range shared by layout, shaping, paint, and render resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TextTransformCheckpoint {
    source_offset: u32,
    rendered_offset: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextCaseOperation {
    #[default]
    None,
    Lowercase,
    Uppercase,
}

/// Reusable CSS text-transform operations for one text resource.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextTransformOptions {
    case: TextCaseOperation,
    capitalize: bool,
    turkic_case_mapping: bool,
    full_width: bool,
    full_size_kana: bool,
    preserve_spaces: bool,
}

impl TextTransformOptions {
    #[must_use]
    pub const fn new(
        case: TextCaseOperation,
        full_width: bool,
        full_size_kana: bool,
        preserve_spaces: bool,
    ) -> Self {
        Self {
            case,
            capitalize: false,
            turkic_case_mapping: false,
            full_width,
            full_size_kana,
            preserve_spaces,
        }
    }

    #[must_use]
    pub const fn with_capitalize(mut self, capitalize: bool) -> Self {
        self.capitalize = capitalize;
        self
    }

    /// Enables Turkish/Azerbaijani dotted-I mappings for case conversion and capitalization.
    #[must_use]
    pub const fn with_turkic_case_mapping(mut self, enabled: bool) -> Self {
        self.turkic_case_mapping = enabled;
        self
    }

    const IDENTITY: Self = Self::new(TextCaseOperation::None, false, false, false);

    const fn case(self) -> TextCaseOperation {
        self.case
    }

    const fn capitalize(self) -> bool {
        self.capitalize
    }

    const fn turkic_case_mapping(self) -> bool {
        self.turkic_case_mapping
    }

    const fn turkic_lowercase(self) -> bool {
        self.turkic_case_mapping
            && matches!(self.case, TextCaseOperation::Lowercase)
            && !self.capitalize
    }

    const fn full_width(self) -> bool {
        self.full_width
    }

    const fn full_size_kana(self) -> bool {
        self.full_size_kana
    }

    const fn preserve_spaces(self) -> bool {
        self.preserve_spaces
    }
}

/// Cased-character context immediately outside one text resource.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(transparent)]
pub struct FinalSigmaContext(u8);

impl FinalSigmaContext {
    const PRECEDING_CASED: u8 = 1;
    const FOLLOWING_CASED: u8 = 2;

    #[must_use]
    pub const fn new(preceding_cased: bool, following_cased: bool) -> Self {
        Self((preceding_cased as u8) | ((following_cased as u8) << 1))
    }

    #[must_use]
    pub const fn preceding_cased(self) -> bool {
        self.0 & Self::PRECEDING_CASED != 0
    }

    #[must_use]
    pub const fn following_cased(self) -> bool {
        self.0 & Self::FOLLOWING_CASED != 0
    }
}

/// Streaming Unicode Final_Sigma boundary classifier.
///
/// Scan forward for preceding context and in reverse for following context. Case_Ignorable is
/// consumed before testing Cased because the Unicode properties overlap and the context is greedy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FinalSigmaContextScanner {
    cased_at_boundary: bool,
}

impl FinalSigmaContextScanner {
    #[must_use]
    pub const fn state(self) -> bool {
        self.cased_at_boundary
    }

    pub fn advance_character(&mut self, character: char) {
        if !is_unicode_case_ignorable(character) {
            self.cased_at_boundary = is_unicode_cased(character);
        }
    }

    pub fn advance_text(&mut self, text: &str) {
        for character in text.chars() {
            self.advance_character(character);
        }
    }
}

type TextTransformKind = TextTransformOptions;

#[derive(Clone, Copy, Debug)]
struct TextMappingSpan {
    source_start: usize,
    source_end: usize,
    rendered_start: usize,
    rendered_end: usize,
}

/// Maps monotonically visited rendered grapheme ranges to original source graphemes.
pub struct TextRangeMapper<'a> {
    source: &'a str,
    rendered: &'a str,
    crosswalk: &'a [TextTransformCheckpoint],
    transform: TextTransformKind,
    context_offsets: &'a [u32],
    source_graphemes: unicode_segmentation::Graphemes<'a>,
    source_cursor: usize,
    rendered_cursor: usize,
    pending: Option<TextMappingSpan>,
}

impl TextRangeMapper<'_> {
    #[must_use]
    pub fn source_range_for_rendered(&mut self, range: TextRange) -> Option<TextRange> {
        let start = usize::try_from(range.start).ok()?;
        let end = start.checked_add(usize::try_from(range.len).ok()?)?;
        self.rendered.get(start..end)?;
        if self.crosswalk.is_empty() {
            return Some(range);
        }
        if start < self.rendered_cursor
            && !self
                .pending
                .is_some_and(|span| span.rendered_start <= start && end <= span.rendered_end)
        {
            return map_rendered_range_to_source(
                self.source,
                self.rendered,
                self.crosswalk,
                self.transform,
                self.context_offsets,
                range,
            );
        }
        if start == end {
            return map_rendered_range_to_source(
                self.source,
                self.rendered,
                self.crosswalk,
                self.transform,
                self.context_offsets,
                range,
            );
        }

        let mut mapped_start = None;
        let mut mapped_end = None;
        loop {
            let span = match self.pending {
                Some(span) => span,
                None => {
                    let grapheme = self.source_graphemes.next()?;
                    let source_start = self.source_cursor;
                    let source_end = source_start.checked_add(grapheme.len())?;
                    let rendered_start = self.rendered_cursor;
                    let rendered_end = rendered_start.checked_add(
                        transformed_grapheme_metrics(
                            grapheme,
                            self.transform,
                            source_start,
                            self.context_offsets,
                        )
                        .0,
                    )?;
                    let span = TextMappingSpan {
                        source_start,
                        source_end,
                        rendered_start,
                        rendered_end,
                    };
                    self.source_cursor = source_end;
                    self.rendered_cursor = rendered_end;
                    self.pending = Some(span);
                    span
                }
            };
            if span.rendered_end > start && span.rendered_start < end {
                mapped_start.get_or_insert(span.source_start);
                mapped_end = Some(span.source_end);
            }
            if span.rendered_end >= end {
                break;
            }
            self.pending = None;
        }
        let mapped_start = mapped_start?;
        let mapped_end = mapped_end?;
        Some(TextRange {
            start: u32::try_from(mapped_start).ok()?,
            len: u32::try_from(mapped_end.checked_sub(mapped_start)?).ok()?,
        })
    }
}

/// Whether a Unicode line-break position is permitted or required.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBreakKind {
    Allowed,
    Mandatory,
}

/// Whether the line planner may use Unicode soft-wrap opportunities.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextWrapMode {
    #[default]
    Wrap,
    NoWrap,
    /// Add grapheme-safe emergency breaks when no ordinary opportunity fits the line.
    Anywhere,
    /// Keep preserved space and tab sequences together while allowing Unicode soft wraps.
    WrapPreservedWhitespace,
    /// Keep preserved space and tab sequences together while allowing emergency breaks.
    AnywherePreservedWhitespace,
    /// Preserve space separators and allow a soft wrap after each one.
    WrapBreakSpaces,
    /// Preserve space separators and allow grapheme-safe emergency breaks.
    AnywhereBreakSpaces,
}

impl TextWrapMode {
    fn allows_anywhere(self) -> bool {
        matches!(
            self,
            Self::Anywhere | Self::AnywherePreservedWhitespace | Self::AnywhereBreakSpaces
        )
    }

    fn allows_keep_all_relaxation(self) -> bool {
        self != Self::NoWrap && !self.allows_anywhere()
    }

    fn groups_preserved_whitespace(self) -> bool {
        matches!(
            self,
            Self::WrapPreservedWhitespace | Self::AnywherePreservedWhitespace
        )
    }

    fn preserves_break_spaces(self) -> bool {
        matches!(self, Self::WrapBreakSpaces | Self::AnywhereBreakSpaces)
    }
}

/// Whether line breaking adds or suppresses soft-wrap opportunities between letter units.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WordBreakMode {
    #[default]
    Normal,
    KeepAll,
    BreakAll,
}

/// CSS line-break tailoring applied to ordinary Unicode line-break opportunities.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LineBreakMode {
    #[default]
    Auto,
    /// Add the bounded CSS Text Level 3 loose opportunities supported by the planner.
    Loose,
    /// Add a soft-wrap opportunity at every grapheme boundary.
    Anywhere,
}

/// CSS line-break property mode accepted by the source-aware layout planner.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CssLineBreakMode {
    #[default]
    Auto,
    Loose,
    Normal,
    Strict,
    Anywhere,
}

/// Writing-system context needed by the CSS Text Level 3 language-conditioned rules.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LineBreakWritingSystem {
    #[default]
    Unknown,
    ChineseOrJapanese,
}

/// Line-breaking context shared by CSS style and the text planner.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LineBreakContext {
    pub mode: CssLineBreakMode,
    pub writing_system: LineBreakWritingSystem,
}

impl From<LineBreakMode> for LineBreakContext {
    fn from(mode: LineBreakMode) -> Self {
        Self {
            mode: match mode {
                LineBreakMode::Auto => CssLineBreakMode::Auto,
                LineBreakMode::Loose => CssLineBreakMode::Loose,
                LineBreakMode::Anywhere => CssLineBreakMode::Anywhere,
            },
            writing_system: LineBreakWritingSystem::Unknown,
        }
    }
}

/// A line-break opportunity at a UTF-8 byte boundary in the source string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineBreakOpportunity {
    pub byte_offset: usize,
    pub kind: LineBreakKind,
}

/// How the line planner handles U+00AD SOFT HYPHEN opportunities.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SoftHyphenBreakMode {
    /// Preserve the Unicode line-break opportunities without inserting a visible glyph.
    #[default]
    PreserveUnicode,
    /// Suppress opportunities introduced by U+00AD.
    Suppress,
    /// Account for the complete visible hyphen width, including applicable tracking.
    Manual { hyphen_advance: f32 },
}

/// The source range and advance of one complete shaped cluster.
///
/// A source position is a usable cluster boundary only when no cluster supplied to the
/// line planner crosses it. When shaping produced overlapping runs, provide each run's
/// clusters so a break is rejected if any run would be split.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedClusterMetric {
    pub range: TextRange,
    pub advance: f32,
}

/// The extra advance between adjacent typographic units, covering both units and any ignored
/// zero-width formatting characters between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterSpacingMetric {
    pub range: TextRange,
    pub advance: f32,
}

/// A source-ordered line range selected from Unicode opportunities.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedTextLine {
    pub range: TextRange,
    /// True when this line exceeds the requested width because no fitting legal break exists.
    pub overflows: bool,
    /// True when this line ends at a mandatory Unicode line-break opportunity.
    pub ends_with_mandatory_break: bool,
}

/// Width constraints applied according to where a formatted line starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextLineWidths {
    /// Default width for lines without another applicable constraint.
    pub maximum: f32,
    /// Optional width for the first line.
    pub first_line: Option<f32>,
    /// Optional width for lines after soft wraps.
    pub after_soft_wrap: Option<f32>,
    /// Optional width for lines after mandatory breaks.
    pub after_mandatory_break: Option<f32>,
    /// Optional width for the final line.
    pub last_line: Option<f32>,
    /// Optional width when the first line is also the final line.
    pub first_and_last_line: Option<f32>,
}

impl TextLineWidths {
    #[must_use]
    pub const fn uniform(maximum: f32) -> Self {
        Self {
            maximum,
            first_line: None,
            after_soft_wrap: None,
            after_mandatory_break: None,
            last_line: None,
            first_and_last_line: None,
        }
    }
}

/// Reusable working storage for line planning.
///
/// Keep this scoped to one layout pass to reuse allocations across text runs. Its retained
/// capacity follows the largest input planned until `trim_to_fit` is called or the scratch is
/// dropped.
#[derive(Debug, Default)]
pub struct TextLinePlanScratch {
    ordered_clusters: Vec<ShapedClusterMetric>,
    prefix: Vec<(u32, f32)>,
    letter_spacing_prefix: Vec<f32>,
    max_ends: Vec<u32>,
    lines: Vec<PlannedTextLine>,
}

impl TextLinePlanScratch {
    /// Return reserved vector-buffer bytes, excluding vector headers and allocator overhead.
    #[must_use]
    pub fn retained_capacity_bytes(&self) -> usize {
        self.ordered_clusters
            .capacity()
            .saturating_mul(core::mem::size_of::<ShapedClusterMetric>())
            .saturating_add(
                self.prefix
                    .capacity()
                    .saturating_mul(core::mem::size_of::<(u32, f32)>()),
            )
            .saturating_add(
                self.letter_spacing_prefix
                    .capacity()
                    .saturating_mul(core::mem::size_of::<f32>()),
            )
            .saturating_add(
                self.max_ends
                    .capacity()
                    .saturating_mul(core::mem::size_of::<u32>()),
            )
            .saturating_add(
                self.lines
                    .capacity()
                    .saturating_mul(core::mem::size_of::<PlannedTextLine>()),
            )
    }

    /// Release unused capacity after a large layout pass or when the scratch becomes idle.
    pub fn trim_to_fit(&mut self) {
        self.ordered_clusters.clear();
        self.prefix.clear();
        self.letter_spacing_prefix.clear();
        self.max_ends.clear();
        self.lines.clear();
        self.ordered_clusters.shrink_to_fit();
        self.prefix.shrink_to_fit();
        self.letter_spacing_prefix.shrink_to_fit();
        self.max_ends.shrink_to_fit();
        self.lines.shrink_to_fit();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBreakPlanError {
    TextTooLarge,
    InvalidWidth,
    InvalidCluster,
}

/// Select line ranges at Unicode break opportunities without splitting shaped clusters.
///
/// Cluster metrics must collectively cover the source bytes, though ranges from distinct shaped
/// runs may overlap. Their advances are summed for line width. An allowed candidate crossed by
/// any cluster is rejected; a mandatory break crossed by a cluster makes the input invalid.
/// Lines are returned in logical source order; callers apply bidi visual ordering to each line
/// after choosing these ranges.
///
/// When a fitting allowed break exists, the last such opportunity is chosen. A mandatory
/// opportunity ends the line even when it overflows. If no allowed break fits an empty line,
/// the first allowed opportunity is used even when over width; an unbreakable token with no
/// internal allowed opportunities remains intact and overflows to its next opportunity. Leading
/// and trailing collapsible ASCII whitespace at a selected line edge is retained in the source
/// range but excluded from fit width. This is the current layout subset, not a complete CSS Text
/// white-space model.
pub fn plan_text_lines(
    text: &str,
    clusters: &[ShapedClusterMetric],
    max_width: f32,
) -> Result<Vec<PlannedTextLine>, LineBreakPlanError> {
    let mut scratch = TextLinePlanScratch::default();
    plan_text_lines_in_scratch(
        text,
        clusters,
        TextLineWidths::uniform(max_width),
        TextWrapMode::Wrap,
        WordBreakMode::Normal,
        LineBreakContext::default(),
        &[],
        SoftHyphenBreakMode::PreserveUnicode,
        &mut scratch,
    )?;
    Ok(std::mem::take(&mut scratch.lines))
}

/// Plan lines into caller-owned buffers that can be reused for later text runs.
///
/// The returned slice borrows `scratch` and is replaced by its next use. Source ranges and
/// validation are identical to [`plan_text_lines`].
pub fn plan_text_lines_with_scratch<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    max_width: f32,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_in_scratch(
        text,
        clusters,
        TextLineWidths::uniform(max_width),
        TextWrapMode::Wrap,
        WordBreakMode::Normal,
        LineBreakContext::default(),
        &[],
        SoftHyphenBreakMode::PreserveUnicode,
        scratch,
    )?;
    Ok(&scratch.lines)
}

/// Plan lines with a narrower first line followed by the full line width.
///
/// This is useful when inline content begins after other content on the current line. The first
/// selected range uses `first_line_width`; subsequent ranges use `max_width`.
pub fn plan_text_lines_with_first_line_width<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    first_line_width: f32,
    max_width: f32,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_in_scratch(
        text,
        clusters,
        TextLineWidths {
            first_line: Some(first_line_width),
            ..TextLineWidths::uniform(max_width)
        },
        TextWrapMode::Wrap,
        WordBreakMode::Normal,
        LineBreakContext::default(),
        &[],
        SoftHyphenBreakMode::PreserveUnicode,
        scratch,
    )?;
    Ok(&scratch.lines)
}

/// Plan line ranges with optional first-line and final-line width constraints.
///
/// The final line is selected so its trailing range fits `last_line_width` when a legal
/// opportunity allows it. If the final token cannot fit on an empty line, it remains intact and
/// is marked as overflowing to preserve progress. When the whole input occupies one line, both
/// edge widths apply and the narrower width wins. `first_and_last_line_width` can specify the
/// effective content width when earlier inline content already occupies part of that one line.
#[allow(clippy::too_many_arguments)]
pub fn plan_text_lines_with_edge_widths<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_with_edge_widths_and_wrap_mode(
        text,
        clusters,
        first_line_width,
        last_line_width,
        first_and_last_line_width,
        max_width,
        TextWrapMode::Wrap,
        scratch,
    )
}

/// Plan line ranges with optional width constraints and soft wrapping control.
///
/// `NoWrap` ignores allowed soft-wrap opportunities but still ends lines at mandatory breaks.
/// `Anywhere` keeps ordinary opportunities preferred and adds grapheme-safe emergency breaks
/// only when no ordinary opportunity fits the current line.
#[allow(clippy::too_many_arguments)]
pub fn plan_text_lines_with_edge_widths_and_wrap_mode<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    wrap_mode: TextWrapMode,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_with_edge_widths_and_modes(
        text,
        clusters,
        first_line_width,
        last_line_width,
        first_and_last_line_width,
        max_width,
        wrap_mode,
        WordBreakMode::Normal,
        scratch,
    )
}

/// Plan line ranges with independent soft-wrapping and word-breaking modes.
///
/// `BreakAll` adds opportunities between adjacent grapheme-based letter units. `KeepAll`
/// suppresses eligible ordinary opportunities and can restore them under normal overflow when
/// no other acceptable break fits. Both retain Unicode punctuation and mandatory opportunities.
/// Selected boundaries still must not cross a supplied shaped cluster.
#[allow(clippy::too_many_arguments)]
pub fn plan_text_lines_with_edge_widths_and_modes<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_with_widths_and_modes(
        text,
        clusters,
        TextLineWidths {
            maximum: max_width,
            first_line: first_line_width,
            after_soft_wrap: None,
            after_mandatory_break: None,
            last_line: last_line_width,
            first_and_last_line: first_and_last_line_width,
        },
        wrap_mode,
        word_break_mode,
        &[],
        scratch,
    )
}

/// Plan lines with per-boundary widths, preserving the same source and cluster guarantees.
///
/// `after_soft_wrap` applies to lines following a soft wrap; `after_mandatory_break` applies to
/// lines following a mandatory break. Missing widths use `maximum`. Edge widths constrain the
/// first and final line in addition to the applicable boundary width.
pub fn plan_text_lines_with_widths_and_modes<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    widths: TextLineWidths,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    letter_spacing: &[LetterSpacingMetric],
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_with_widths_and_line_break_mode(
        text,
        clusters,
        widths,
        wrap_mode,
        word_break_mode,
        LineBreakMode::Auto,
        letter_spacing,
        scratch,
    )
}

/// Plan lines with explicit CSS `line-break` behavior while preserving the existing wrapping,
/// word-breaking, source-range, and shaped-cluster contracts.
#[allow(clippy::too_many_arguments)]
pub fn plan_text_lines_with_widths_and_line_break_mode<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    widths: TextLineWidths,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_mode: LineBreakMode,
    letter_spacing: &[LetterSpacingMetric],
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_with_widths_and_css_line_break(
        text,
        clusters,
        widths,
        line_break_mode.into(),
        wrap_mode,
        word_break_mode,
        letter_spacing,
        scratch,
    )
}

/// Plan lines with the complete CSS line-break mode and its bounded writing-system context.
#[allow(clippy::too_many_arguments)]
pub fn plan_text_lines_with_widths_and_css_line_break<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    widths: TextLineWidths,
    line_break_context: LineBreakContext,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    letter_spacing: &[LetterSpacingMetric],
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
        text,
        clusters,
        widths,
        line_break_context,
        wrap_mode,
        word_break_mode,
        letter_spacing,
        SoftHyphenBreakMode::PreserveUnicode,
        scratch,
    )
}

/// Plan lines with explicit soft-hyphen handling while preserving source ranges and clusters.
///
/// `Manual` includes the caller-supplied visible hyphen width only when the selected boundary is
/// after U+00AD. The caller remains responsible for rendering that glyph and keeping the source
/// text unchanged. Existing planner entry points keep their Unicode opportunity behavior without
/// a synthetic glyph advance.
#[allow(clippy::too_many_arguments)]
pub fn plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    widths: TextLineWidths,
    line_break_context: LineBreakContext,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    letter_spacing: &[LetterSpacingMetric],
    soft_hyphen_mode: SoftHyphenBreakMode,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_in_scratch(
        text,
        clusters,
        widths,
        wrap_mode,
        word_break_mode,
        line_break_context,
        letter_spacing,
        soft_hyphen_mode,
        scratch,
    )?;
    Ok(&scratch.lines)
}

/// Plan line ranges with inter-unit letter spacing that is omitted at each selected line edge.
#[allow(clippy::too_many_arguments)]
pub fn plan_text_lines_with_letter_spacing<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    letter_spacing: &[LetterSpacingMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LineBreakPlanError> {
    plan_text_lines_with_widths_and_modes(
        text,
        clusters,
        TextLineWidths {
            maximum: max_width,
            first_line: first_line_width,
            after_soft_wrap: None,
            after_mandatory_break: None,
            last_line: last_line_width,
            first_and_last_line: first_and_last_line_width,
        },
        wrap_mode,
        word_break_mode,
        letter_spacing,
        scratch,
    )
}

#[allow(clippy::too_many_arguments)]
fn plan_text_lines_in_scratch(
    text: &str,
    clusters: &[ShapedClusterMetric],
    widths: TextLineWidths,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    letter_spacing: &[LetterSpacingMetric],
    soft_hyphen_mode: SoftHyphenBreakMode,
    scratch: &mut TextLinePlanScratch,
) -> Result<(), LineBreakPlanError> {
    let TextLineWidths {
        maximum: max_width,
        first_line: first_line_width,
        after_soft_wrap: soft_wrap_line_width,
        after_mandatory_break: mandatory_line_width,
        last_line: last_line_width,
        first_and_last_line: first_and_last_line_width,
    } = widths;
    scratch.ordered_clusters.clear();
    scratch.prefix.clear();
    scratch.letter_spacing_prefix.clear();
    scratch.max_ends.clear();
    scratch.lines.clear();
    if !max_width.is_finite()
        || max_width < 0.0
        || first_line_width.is_some_and(|width| !width.is_finite() || width < 0.0)
        || soft_wrap_line_width.is_some_and(|width| !width.is_finite() || width < 0.0)
        || mandatory_line_width.is_some_and(|width| !width.is_finite() || width < 0.0)
        || last_line_width.is_some_and(|width| !width.is_finite() || width < 0.0)
        || first_and_last_line_width.is_some_and(|width| !width.is_finite() || width < 0.0)
        || matches!(soft_hyphen_mode, SoftHyphenBreakMode::Manual { hyphen_advance } if !hyphen_advance.is_finite() || hyphen_advance < 0.0)
    {
        return Err(LineBreakPlanError::InvalidWidth);
    }
    let source_len = u32::try_from(text.len()).map_err(|_| LineBreakPlanError::TextTooLarge)?;
    if text.is_empty() {
        return if clusters.is_empty() {
            Ok(())
        } else {
            Err(LineBreakPlanError::InvalidCluster)
        };
    }

    let ordered_clusters = &mut scratch.ordered_clusters;
    ordered_clusters.extend_from_slice(clusters);
    if ordered_clusters.windows(2).any(|pair| {
        (pair[0].range.start, pair[0].range.len) > (pair[1].range.start, pair[1].range.len)
    }) {
        ordered_clusters.sort_unstable_by_key(|cluster| (cluster.range.start, cluster.range.len));
    }
    let mut covered_until = 0usize;
    for cluster in ordered_clusters.iter() {
        let start = cluster.range.start as usize;
        let end = start
            .checked_add(cluster.range.len as usize)
            .ok_or(LineBreakPlanError::InvalidCluster)?;
        if start >= end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
            || !cluster.advance.is_finite()
            || cluster.advance < 0.0
        {
            return Err(LineBreakPlanError::InvalidCluster);
        }
        if start > covered_until {
            return Err(LineBreakPlanError::InvalidCluster);
        }
        covered_until = covered_until.max(end);
    }
    if covered_until != text.len() {
        return Err(LineBreakPlanError::InvalidCluster);
    }

    let letter_spacing_prefix = &mut scratch.letter_spacing_prefix;
    let mut letter_spacing_total = 0.0_f32;
    let mut previous_start = None;
    let mut previous_end = None;
    for metric in letter_spacing {
        let start = metric.range.start as usize;
        let end = start
            .checked_add(metric.range.len as usize)
            .ok_or(LineBreakPlanError::InvalidCluster)?;
        if start >= end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
            || !metric.advance.is_finite()
            || previous_start.is_some_and(|value| value > start)
            || previous_end.is_some_and(|value| value > end)
        {
            return Err(LineBreakPlanError::InvalidCluster);
        }
        letter_spacing_total += metric.advance;
        if !letter_spacing_total.is_finite() {
            return Err(LineBreakPlanError::InvalidCluster);
        }
        letter_spacing_prefix.push(letter_spacing_total);
        previous_start = Some(start);
        previous_end = Some(end);
    }

    let prefix = &mut scratch.prefix;
    prefix.extend(
        ordered_clusters
            .iter()
            .map(|cluster| (cluster.range.start + cluster.range.len, cluster.advance)),
    );
    if prefix.windows(2).any(|pair| pair[0].0 > pair[1].0) {
        prefix.sort_unstable_by_key(|(end, _)| *end);
    }
    let mut total_advance = 0.0_f32;
    for (_, advance) in prefix.iter_mut() {
        total_advance += *advance;
        if !total_advance.is_finite() {
            return Err(LineBreakPlanError::InvalidCluster);
        }
        *advance = total_advance;
    }
    let max_ends = &mut scratch.max_ends;
    let mut max_end = 0u32;
    for cluster in ordered_clusters.iter() {
        max_end = max_end.max(cluster.range.start + cluster.range.len);
        max_ends.push(max_end);
    }

    let ordered_clusters = &scratch.ordered_clusters;
    let prefix = &scratch.prefix;
    let max_ends = &scratch.max_ends;
    let width_through = |offset: usize| {
        let index = prefix.partition_point(|(end, _)| *end <= offset as u32);
        if index == 0 { 0.0 } else { prefix[index - 1].1 }
    };
    let letter_spacing_between = |start: usize, end: usize| {
        if letter_spacing.is_empty() {
            return 0.0;
        }
        let first = letter_spacing.partition_point(|metric| metric.range.start < start as u32);
        let past = letter_spacing
            .partition_point(|metric| metric.range.start + metric.range.len <= end as u32);
        if past <= first {
            0.0
        } else {
            let before = if first == 0 {
                0.0
            } else {
                letter_spacing_prefix[first - 1]
            };
            letter_spacing_prefix[past - 1] - before
        }
    };
    let is_cluster_boundary = |offset: usize| {
        let offset = offset as u32;
        let preceding_clusters =
            ordered_clusters.partition_point(|cluster| cluster.range.start < offset);
        preceding_clusters == 0 || max_ends[preceding_clusters - 1] <= offset
    };
    let manual_soft_hyphen_advance = match soft_hyphen_mode {
        SoftHyphenBreakMode::Manual { hyphen_advance }
            if wrap_mode != TextWrapMode::NoWrap
                && !wrap_mode.allows_anywhere()
                && word_break_mode != WordBreakMode::BreakAll
                && line_break_context.mode != CssLineBreakMode::Anywhere =>
        {
            hyphen_advance
        }
        _ => 0.0,
    };
    let width_between = |line_start, line_end| {
        let width = width_through(line_end) - width_through(line_start)
            + letter_spacing_between(line_start, line_end);
        let hyphen_advance = if line_end < text.len() && text[..line_end].ends_with('\u{00ad}') {
            manual_soft_hyphen_advance
        } else {
            0.0
        };
        let width = width + hyphen_advance;
        if width.is_finite() { width } else { f32::MAX }
    };
    let line_fit_width = |start: usize, end: usize| {
        let line_text = &text[start..end];
        if wrap_mode.preserves_break_spaces() {
            let visible_end = if line_text.ends_with('\n') {
                end - '\n'.len_utf8()
            } else {
                end
            };
            if start >= visible_end {
                return (0.0, false);
            }
            return if is_cluster_boundary(start) && is_cluster_boundary(visible_end) {
                (width_between(start, visible_end), true)
            } else {
                (width_between(start, end), true)
            };
        }
        let visible_start = start
            + (line_text.len()
                - line_text
                    .trim_start_matches(is_collapsible_line_edge_whitespace)
                    .len());
        let visible_end = start
            + line_text
                .trim_end_matches(is_collapsible_line_edge_whitespace)
                .len();
        if visible_start >= visible_end {
            return (0.0, false);
        }
        if is_cluster_boundary(visible_start) && is_cluster_boundary(visible_end) {
            (width_between(visible_start, visible_end), true)
        } else {
            (width_between(start, end), true)
        }
    };
    let find_anywhere_break = |start: usize, before: usize, width_limit: f32| {
        let mut first_content_boundary = None;
        let mut last_fitting_boundary = None;
        let mut cluster_index =
            ordered_clusters.partition_point(|cluster| cluster.range.start < start as u32);
        for (relative_start, grapheme) in text[start..before].grapheme_indices(true) {
            let candidate = start + relative_start + grapheme.len();
            if candidate > before {
                continue;
            }
            while cluster_index < ordered_clusters.len()
                && ordered_clusters[cluster_index].range.start < candidate as u32
            {
                cluster_index += 1;
            }
            if cluster_index != 0 && max_ends[cluster_index - 1] > candidate as u32 {
                continue;
            }
            let (width, has_content) = line_fit_width(start, candidate);
            if !has_content {
                continue;
            }
            first_content_boundary.get_or_insert(candidate);
            if width <= width_limit {
                last_fitting_boundary = Some(candidate);
            } else {
                return Some(
                    last_fitting_boundary.map_or((candidate, true), |boundary| (boundary, false)),
                );
            }
        }
        last_fitting_boundary
            .map(|boundary| (boundary, false))
            .or_else(|| first_content_boundary.map(|boundary| (boundary, true)))
    };
    let final_line_floor = if last_line_width.is_some() && wrap_mode != TextWrapMode::NoWrap {
        line_break_opportunities_for_context_with_soft_hyphen_suppression(
            text,
            wrap_mode,
            word_break_mode,
            line_break_context,
            matches!(soft_hyphen_mode, SoftHyphenBreakMode::Suppress),
        )
        .filter(|opportunity| {
            opportunity.kind == LineBreakKind::Mandatory && opportunity.byte_offset < text.len()
        })
        .map(|opportunity| opportunity.byte_offset)
        .last()
        .unwrap_or(0)
    } else {
        0
    };
    let final_line_width = |line_start: usize, last_width: f32| {
        if line_start == 0 {
            first_and_last_line_width
                .unwrap_or_else(|| last_width.min(first_line_width.unwrap_or(max_width)))
        } else if final_line_floor > 0 && line_start == final_line_floor {
            last_width.min(mandatory_line_width.unwrap_or(max_width))
        } else {
            last_width.min(soft_wrap_line_width.unwrap_or(max_width))
        }
    };
    let terminal_start = if wrap_mode == TextWrapMode::NoWrap {
        None
    } else {
        last_line_width.map(|last_width| {
            // Candidate starts in each search move forward. Preserve the exact edge-
            // whitespace semantics without trimming the same suffix for every start.
            let terminal_visible_end = if wrap_mode.preserves_break_spaces() {
                text.len()
            } else {
                text.trim_end_matches(is_collapsible_line_edge_whitespace).len()
            };
            let mut trim_cursor = SuffixWhitespaceCursor::default();
            let mut terminal_fit_width = |start: usize| {
                if wrap_mode.preserves_break_spaces() {
                    return line_fit_width(start, text.len());
                }
                let visible_start = trim_cursor.visible_start(text, start);
                if visible_start >= terminal_visible_end {
                    return (0.0, false);
                }
                if is_cluster_boundary(visible_start)
                    && is_cluster_boundary(terminal_visible_end)
                {
                    (width_between(visible_start, terminal_visible_end), true)
                } else {
                    (width_between(start, text.len()), true)
                }
            };
            // Do not force an optional break when the entire final segment already fits.
            // Mandatory breaks before the segment remain owned by the normal planner.
            let (tail_width, has_tail_content) = terminal_fit_width(final_line_floor);
            let unsplit_width = final_line_width(final_line_floor, last_width);
            if !has_tail_content || tail_width <= unsplit_width {
                final_line_floor
            } else {
                let mut latest_candidate = final_line_floor;
                let mut fitting_candidate = None;
                for opportunity in line_break_opportunities_for_context_with_soft_hyphen_suppression(
                    text,
                    wrap_mode,
                    word_break_mode,
                    line_break_context,
                    matches!(soft_hyphen_mode, SoftHyphenBreakMode::Suppress),
                ) {
                    let candidate = opportunity.byte_offset;
                    if candidate < final_line_floor
                        || candidate >= text.len()
                        || opportunity.kind != LineBreakKind::Allowed
                        || !is_cluster_boundary(candidate)
                    {
                        continue;
                    }
                    latest_candidate = candidate;
                    let (width, has_content) = terminal_fit_width(candidate);
                    let candidate_width = final_line_width(candidate, last_width);
                    if has_content && width <= candidate_width {
                        fitting_candidate = Some(candidate);
                        break;
                    }
                }
                let fitting_keep_all_candidate = if fitting_candidate.is_none() {
                    keep_all_fallback_opportunities_with_soft_hyphen_suppression(
                        text,
                        wrap_mode,
                        word_break_mode,
                        matches!(soft_hyphen_mode, SoftHyphenBreakMode::Suppress),
                    )
                    .find_map(
                        |opportunity| {
                            let candidate = opportunity.byte_offset;
                            if candidate < final_line_floor
                                || candidate >= text.len()
                                || !is_cluster_boundary(candidate)
                            {
                                return None;
                            }
                            let (width, has_content) = terminal_fit_width(candidate);
                            (has_content && width <= final_line_width(candidate, last_width))
                                .then_some(candidate)
                        },
                    )
                } else {
                    None
                };
                if let Some(candidate) = fitting_candidate {
                    candidate
                } else if wrap_mode.allows_anywhere() {
                    let mut latest_anywhere_candidate = None;
                    let mut fitting_anywhere_candidate = None;
                    for (relative_start, _) in text[final_line_floor..].grapheme_indices(true) {
                        let candidate = final_line_floor + relative_start;
                        if candidate <= final_line_floor
                            || candidate >= text.len()
                            || !is_cluster_boundary(candidate)
                        {
                            continue;
                        }
                        latest_anywhere_candidate = Some(candidate);
                        let (width, has_content) = terminal_fit_width(candidate);
                        if !has_content || width <= final_line_width(candidate, last_width) {
                            fitting_anywhere_candidate = Some(candidate);
                            break;
                        }
                    }
                    fitting_anywhere_candidate
                        .or(latest_anywhere_candidate)
                        .unwrap_or(latest_candidate)
                } else {
                    fitting_keep_all_candidate.unwrap_or(latest_candidate)
                }
            }
        })
    };
    let suppress_soft_hyphens = matches!(soft_hyphen_mode, SoftHyphenBreakMode::Suppress);
    let mut opportunities = line_break_opportunities_for_context_with_soft_hyphen_suppression(
        text,
        wrap_mode,
        word_break_mode,
        line_break_context,
        suppress_soft_hyphens,
    );
    let mut next_opportunity = opportunities.next();
    let mut keep_all_opportunities = keep_all_fallback_opportunities_with_soft_hyphen_suppression(
        text,
        wrap_mode,
        word_break_mode,
        suppress_soft_hyphens,
    );
    let mut next_keep_all_opportunity = keep_all_opportunities.next();
    let lines = &mut scratch.lines;
    let mut line_start = 0usize;
    let mut previous_ends_with_mandatory_break = false;
    let mut break_all_cluster_index = 0usize;

    let prefix_end = terminal_start.unwrap_or(text.len());
    while line_start < prefix_end {
        let line_max_width = if lines.is_empty() {
            first_line_width.unwrap_or(max_width)
        } else if previous_ends_with_mandatory_break {
            mandatory_line_width.unwrap_or(max_width)
        } else {
            soft_wrap_line_width.unwrap_or(max_width)
        };
        let mut break_all_prefix_index = if word_break_mode == WordBreakMode::BreakAll {
            prefix.partition_point(|(end, _)| *end <= line_start as u32)
        } else {
            0
        };
        let break_all_width_before_start = if break_all_prefix_index == 0 {
            0.0
        } else {
            prefix[break_all_prefix_index - 1].1
        };
        while next_opportunity.is_some_and(|opportunity| opportunity.byte_offset <= line_start) {
            next_opportunity = opportunities.next();
        }
        while next_keep_all_opportunity
            .is_some_and(|opportunity| opportunity.byte_offset <= line_start)
        {
            next_keep_all_opportunity = keep_all_opportunities.next();
        }

        let mut last_fitting_allowed = None;
        let mut chosen = None;
        while let Some(opportunity) = next_opportunity {
            let offset = opportunity.byte_offset;
            if offset > prefix_end {
                let fallback = if last_fitting_allowed.is_none() {
                    choose_keep_all_fallback(
                        line_start,
                        prefix_end,
                        line_max_width,
                        &mut next_keep_all_opportunity,
                        &mut keep_all_opportunities,
                        &line_fit_width,
                        &is_cluster_boundary,
                    )
                } else {
                    None
                };
                chosen = last_fitting_allowed.or(fallback).or_else(|| {
                    if wrap_mode.allows_anywhere() {
                        find_anywhere_break(line_start, prefix_end, line_max_width)
                            .map(|(end, overflows)| (end, overflows, false))
                    } else {
                        None
                    }
                });
                if chosen.is_none() {
                    let (width, has_content) = line_fit_width(line_start, prefix_end);
                    chosen = Some((prefix_end, has_content && width > line_max_width, false));
                }
                break;
            }
            if offset <= line_start || offset > text.len() || !text.is_char_boundary(offset) {
                next_opportunity = opportunities.next();
                continue;
            }
            if opportunity.kind == LineBreakKind::Allowed && wrap_mode == TextWrapMode::NoWrap {
                next_opportunity = opportunities.next();
                continue;
            }
            let candidate_is_cluster_boundary = if word_break_mode == WordBreakMode::BreakAll {
                while break_all_cluster_index < ordered_clusters.len()
                    && ordered_clusters[break_all_cluster_index].range.start < offset as u32
                {
                    break_all_cluster_index += 1;
                }
                break_all_cluster_index == 0
                    || max_ends[break_all_cluster_index - 1] <= offset as u32
            } else {
                is_cluster_boundary(offset)
            };
            if !candidate_is_cluster_boundary {
                if opportunity.kind == LineBreakKind::Mandatory {
                    return Err(LineBreakPlanError::InvalidCluster);
                }
                next_opportunity = opportunities.next();
                continue;
            }

            let (width, has_content) = if word_break_mode == WordBreakMode::BreakAll
                && !is_collapsible_line_edge_whitespace_byte(text.as_bytes()[line_start])
                && !is_collapsible_line_edge_whitespace_byte(text.as_bytes()[offset - 1])
            {
                while break_all_prefix_index < prefix.len()
                    && prefix[break_all_prefix_index].0 <= offset as u32
                {
                    break_all_prefix_index += 1;
                }
                let width_through_candidate = if break_all_prefix_index == 0 {
                    0.0
                } else {
                    prefix[break_all_prefix_index - 1].1
                };
                (width_through_candidate - break_all_width_before_start, true)
            } else {
                line_fit_width(line_start, offset)
            };
            if !has_content && opportunity.kind == LineBreakKind::Allowed {
                next_opportunity = opportunities.next();
                continue;
            }
            match opportunity.kind {
                LineBreakKind::Allowed if width <= line_max_width => {
                    last_fitting_allowed = Some((offset, false, false));
                    next_opportunity = opportunities.next();
                }
                LineBreakKind::Allowed => {
                    if let Some(last_fitting_allowed) = last_fitting_allowed {
                        chosen = Some(last_fitting_allowed);
                    } else if let Some(fallback) = choose_keep_all_fallback(
                        line_start,
                        offset,
                        line_max_width,
                        &mut next_keep_all_opportunity,
                        &mut keep_all_opportunities,
                        &line_fit_width,
                        &is_cluster_boundary,
                    ) {
                        chosen = Some(fallback);
                    } else {
                        let anywhere_break = if wrap_mode.allows_anywhere() {
                            find_anywhere_break(line_start, offset, line_max_width)
                        } else {
                            None
                        };
                        if let Some(anywhere_break) = anywhere_break {
                            chosen = Some((anywhere_break.0, anywhere_break.1, false));
                        } else {
                            chosen = Some((offset, true, false));
                            next_opportunity = opportunities.next();
                        }
                    }
                    break;
                }
                LineBreakKind::Mandatory if width <= line_max_width => {
                    chosen = Some((offset, false, true));
                    next_opportunity = opportunities.next();
                    break;
                }
                LineBreakKind::Mandatory => {
                    if let Some(last_fitting_allowed) = last_fitting_allowed {
                        chosen = Some(last_fitting_allowed);
                    } else if let Some(fallback) = choose_keep_all_fallback(
                        line_start,
                        offset,
                        line_max_width,
                        &mut next_keep_all_opportunity,
                        &mut keep_all_opportunities,
                        &line_fit_width,
                        &is_cluster_boundary,
                    ) {
                        chosen = Some(fallback);
                    } else {
                        let anywhere_break = if wrap_mode.allows_anywhere() {
                            find_anywhere_break(line_start, offset, line_max_width)
                        } else {
                            None
                        };
                        if let Some(anywhere_break) = anywhere_break {
                            chosen = Some((anywhere_break.0, anywhere_break.1, false));
                        } else {
                            chosen = Some((offset, true, false));
                            next_opportunity = opportunities.next();
                        }
                    }
                    break;
                }
            }
        }

        let (line_end, overflows, ends_with_mandatory_break) = chosen.unwrap_or_else(|| {
            if prefix_end < text.len() {
                let (width, has_content) = line_fit_width(line_start, prefix_end);
                (prefix_end, has_content && width > line_max_width, false)
            } else {
                (text.len(), true, false)
            }
        });
        if line_end <= line_start {
            return Err(LineBreakPlanError::InvalidCluster);
        }
        let start = u32::try_from(line_start).map_err(|_| LineBreakPlanError::TextTooLarge)?;
        let end = if line_end == text.len() {
            source_len
        } else {
            u32::try_from(line_end).map_err(|_| LineBreakPlanError::TextTooLarge)?
        };
        lines.push(PlannedTextLine {
            range: TextRange {
                start,
                len: end - start,
            },
            overflows,
            ends_with_mandatory_break,
        });
        line_start = line_end;
        previous_ends_with_mandatory_break = ends_with_mandatory_break;
    }

    if let (Some(final_start), Some(last_width)) = (terminal_start, last_line_width) {
        if final_start < text.len() {
            let (width, has_content) = line_fit_width(final_start, text.len());
            let final_width = final_line_width(final_start, last_width);
            let start = u32::try_from(final_start).map_err(|_| LineBreakPlanError::TextTooLarge)?;
            lines.push(PlannedTextLine {
                range: TextRange {
                    start,
                    len: source_len - start,
                },
                overflows: has_content && width > final_width,
                ends_with_mandatory_break: false,
            });
        }
    }

    Ok(())
}

fn choose_keep_all_fallback<I, F, B>(
    line_start: usize,
    before_offset: usize,
    width_limit: f32,
    next_opportunity: &mut Option<LineBreakOpportunity>,
    opportunities: &mut I,
    mut line_fit_width: F,
    mut is_cluster_boundary: B,
) -> Option<(usize, bool, bool)>
where
    I: Iterator<Item = LineBreakOpportunity>,
    F: FnMut(usize, usize) -> (f32, bool),
    B: FnMut(usize) -> bool,
{
    let mut last_fitting = None;
    while let Some(opportunity) = *next_opportunity {
        let offset = opportunity.byte_offset;
        if offset <= line_start {
            *next_opportunity = opportunities.next();
            continue;
        }
        if offset > before_offset {
            break;
        }
        if !is_cluster_boundary(offset) {
            *next_opportunity = opportunities.next();
            continue;
        }
        let (width, has_content) = line_fit_width(line_start, offset);
        if !has_content {
            *next_opportunity = opportunities.next();
            continue;
        }
        if width <= width_limit {
            last_fitting = Some((offset, false, false));
            *next_opportunity = opportunities.next();
        } else {
            return last_fitting.or(Some((offset, true, false)));
        }
    }
    last_fitting
}

/// Return Unicode line-break opportunities without splitting or reshaping text.
///
/// Offsets refer to the original UTF-8 source and remain independent from shaped-run
/// boundaries. The caller is responsible for choosing a fitting opportunity and ensuring
/// it does not split a shaped cluster.
pub fn line_break_opportunities(text: &str) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    unicode_linebreak::linebreaks(text).map(|(byte_offset, kind)| LineBreakOpportunity {
        byte_offset,
        kind: match kind {
            unicode_linebreak::BreakOpportunity::Allowed => LineBreakKind::Allowed,
            unicode_linebreak::BreakOpportunity::Mandatory => LineBreakKind::Mandatory,
        },
    })
}

/// Return soft-wrap opportunities after applying the supplied CSS text wrapping context.
pub fn line_break_opportunities_for_css_context(
    text: &str,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    suppress_soft_hyphens: bool,
) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    line_break_opportunities_for_context_with_soft_hyphen_suppression(
        text,
        wrap_mode,
        word_break_mode,
        line_break_context,
        suppress_soft_hyphens,
    )
}

/// Returns whether a soft-wrap opportunity exists at `byte_offset` under the supplied CSS text
/// wrapping context.
pub fn has_soft_wrap_opportunity_at(
    text: &str,
    byte_offset: usize,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    suppress_soft_hyphens: bool,
) -> bool {
    if byte_offset == 0 || byte_offset >= text.len() {
        return false;
    }
    line_break_opportunities_for_css_context(
        text,
        wrap_mode,
        word_break_mode,
        line_break_context,
        suppress_soft_hyphens,
    )
    .any(|opportunity| {
        opportunity.byte_offset == byte_offset && opportunity.kind == LineBreakKind::Allowed
    })
}

#[cfg(test)]
fn line_break_opportunities_for_mode(
    text: &str,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    line_break_opportunities_for_modes(text, wrap_mode, word_break_mode, LineBreakMode::Auto)
}

#[cfg(test)]
fn line_break_opportunities_for_modes(
    text: &str,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_mode: LineBreakMode,
) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    line_break_opportunities_for_context(text, wrap_mode, word_break_mode, line_break_mode.into())
}

#[cfg(test)]
fn line_break_opportunities_for_context(
    text: &str,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    line_break_opportunities_for_context_with_soft_hyphen_suppression(
        text,
        wrap_mode,
        word_break_mode,
        line_break_context,
        false,
    )
}

fn line_break_opportunities_for_context_with_soft_hyphen_suppression(
    text: &str,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    suppress_soft_hyphens: bool,
) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    let line_break_mode = line_break_context.mode;
    let override_cjk_hyphen_rules = matches!(
        line_break_mode,
        CssLineBreakMode::Normal | CssLineBreakMode::Loose | CssLineBreakMode::Strict
    );
    let mut boundary_graphemes = text.grapheme_indices(true).peekable();
    let mut previous_keep_all_unit = false;
    let ordinary = line_break_opportunities(text).filter(move |opportunity| {
        if suppress_soft_hyphens && is_soft_hyphen_break(text, opportunity.byte_offset) {
            return false;
        }
        if override_cjk_hyphen_rules
            && opportunity.kind == LineBreakKind::Allowed
            && is_cjk_hyphen_like_before(text, opportunity.byte_offset)
        {
            return false;
        }
        let suppressed_by_keep_all = line_break_mode != CssLineBreakMode::Anywhere
            && word_break_mode == WordBreakMode::KeepAll
            && wrap_mode != TextWrapMode::NoWrap
            && opportunity.kind == LineBreakKind::Allowed
            && is_keep_all_boundary(
                text,
                opportunity.byte_offset,
                &mut boundary_graphemes,
                &mut previous_keep_all_unit,
            );
        if suppressed_by_keep_all {
            return false;
        }
        if !wrap_mode.groups_preserved_whitespace() || opportunity.kind != LineBreakKind::Allowed {
            return true;
        }
        let offset = opportunity.byte_offset;
        let previous = text[..offset].chars().next_back();
        let next = text[offset..].chars().next();
        !(previous.is_some_and(is_preserved_space_or_tab)
            && next.is_some_and(is_preserved_space_or_tab))
    });
    let mut ordinary = ordinary.peekable();
    let mut graphemes = text.grapheme_indices(true);
    let mut previous_is_letter_unit = false;
    let mut previous_is_break_space = false;
    let mut previous_context_grapheme = None;
    let adds_loose =
        line_break_mode == CssLineBreakMode::Loose && wrap_mode != TextWrapMode::NoWrap;
    let adds_cjk_hyphen = matches!(
        line_break_mode,
        CssLineBreakMode::Normal | CssLineBreakMode::Loose
    ) && line_break_context.writing_system
        == LineBreakWritingSystem::ChineseOrJapanese
        && wrap_mode != TextWrapMode::NoWrap;
    let mut added_boundary_graphemes = text.grapheme_indices(true).peekable();
    let mut previous_added_keep_all_unit = false;
    let mut added = std::iter::from_fn(move || {
        let adds_anywhere =
            line_break_mode == CssLineBreakMode::Anywhere && wrap_mode != TextWrapMode::NoWrap;
        if !adds_anywhere
            && !adds_loose
            && !adds_cjk_hyphen
            && (wrap_mode == TextWrapMode::NoWrap || word_break_mode != WordBreakMode::BreakAll)
            && !wrap_mode.preserves_break_spaces()
        {
            return None;
        }
        for (byte_offset, grapheme) in graphemes.by_ref() {
            let is_letter_unit = grapheme
                .chars()
                .next()
                .is_some_and(is_break_all_letter_unit);
            let is_loose_opportunity = adds_loose
                && is_loose_line_break_boundary(
                    previous_context_grapheme,
                    grapheme,
                    word_break_mode == WordBreakMode::BreakAll && previous_is_letter_unit,
                    line_break_context.writing_system,
                );
            let is_cjk_hyphen_opportunity =
                adds_cjk_hyphen && is_cjk_hyphen_like_boundary(previous_context_grapheme, grapheme);
            let suppressed_by_keep_all = (is_loose_opportunity || is_cjk_hyphen_opportunity)
                && word_break_mode == WordBreakMode::KeepAll
                && is_keep_all_boundary(
                    text,
                    byte_offset,
                    &mut added_boundary_graphemes,
                    &mut previous_added_keep_all_unit,
                );
            let is_opportunity = byte_offset != 0
                && !suppressed_by_keep_all
                && (adds_anywhere
                    || is_loose_opportunity
                    || is_cjk_hyphen_opportunity
                    || (previous_is_letter_unit
                        && is_letter_unit
                        && word_break_mode == WordBreakMode::BreakAll)
                    || (previous_is_break_space && wrap_mode.preserves_break_spaces()));
            previous_is_letter_unit = is_letter_unit;
            previous_is_break_space = grapheme.chars().any(is_break_spaces_separator);
            if adds_loose || adds_cjk_hyphen {
                previous_context_grapheme = Some(grapheme);
            }
            if is_opportunity {
                return Some(LineBreakOpportunity {
                    byte_offset,
                    kind: LineBreakKind::Allowed,
                });
            }
        }
        None
    })
    .peekable();

    std::iter::from_fn(move || {
        let normal = ordinary.peek().copied();
        let additional = added.peek().copied();
        match (normal, additional) {
            (Some(normal), Some(additional)) if normal.byte_offset < additional.byte_offset => {
                ordinary.next()
            }
            (Some(normal), Some(additional)) if normal.byte_offset == additional.byte_offset => {
                let _ = added.next();
                ordinary.next()
            }
            (Some(_), Some(_)) => added.next(),
            (Some(_), None) => ordinary.next(),
            (None, Some(_)) => added.next(),
            (None, None) => None,
        }
    })
}

fn grapheme_line_break_class(grapheme: &str) -> Option<unicode_linebreak::BreakClass> {
    grapheme.chars().rev().find_map(|character| {
        let class = unicode_linebreak::break_property(character as u32);
        (class != unicode_linebreak::BreakClass::CombiningMark).then_some(class)
    })
}

fn is_cjk_hyphen_like_before(text: &str, byte_offset: usize) -> bool {
    text.get(byte_offset..)
        .and_then(|remainder| remainder.chars().next())
        .is_some_and(|character| matches!(character, '\u{301c}' | '\u{30a0}'))
}

fn is_cjk_hyphen_like_boundary(previous: Option<&str>, next: &str) -> bool {
    if !next
        .chars()
        .next()
        .is_some_and(|character| matches!(character, '\u{301c}' | '\u{30a0}'))
    {
        return false;
    }
    let is_non_breaking_class = |class| {
        matches!(
            class,
            unicode_linebreak::BreakClass::NonBreakingGlue
                | unicode_linebreak::BreakClass::WordJoiner
                | unicode_linebreak::BreakClass::ZeroWidthJoiner
        )
    };
    !previous
        .and_then(grapheme_line_break_class)
        .is_some_and(is_non_breaking_class)
        && !grapheme_line_break_class(next).is_some_and(is_non_breaking_class)
}

fn is_cjk_loose_east_asian_width_prefix(grapheme: &str) -> bool {
    if !grapheme
        .as_bytes()
        .first()
        .is_some_and(|byte| matches!(byte, 0xc2 | 0xe2 | 0xef))
    {
        return false;
    }
    let Some(character) = grapheme.chars().next() else {
        return false;
    };
    // Complete PR and EAW A/F/W intersection in the pinned Unicode 15 data.
    matches!(
        character,
        '\u{00a4}'
            | '\u{00b1}'
            | '\u{20ac}'
            | '\u{2116}'
            | '\u{fe69}'
            | '\u{ff04}'
            | '\u{ffe1}'
            | '\u{ffe5}'
            | '\u{ffe6}'
    )
}

fn is_cjk_loose_east_asian_width_suffix(grapheme: &str) -> bool {
    if !grapheme
        .as_bytes()
        .first()
        .is_some_and(|byte| matches!(byte, 0xc2 | 0xe2 | 0xef))
    {
        return false;
    }
    let Some(character) = grapheme.chars().next() else {
        return false;
    };
    // Complete PO and EAW A/F/W intersection in the pinned Unicode 15 data.
    matches!(
        character,
        '\u{00b0}'
            | '\u{2030}'
            | '\u{2032}'
            | '\u{2033}'
            | '\u{2035}'
            | '\u{2103}'
            | '\u{2109}'
            | '\u{fe6a}'
            | '\u{ff05}'
            | '\u{ffe0}'
    )
}

fn is_loose_line_break_boundary(
    previous_grapheme: Option<&str>,
    next_grapheme: &str,
    previous_is_break_all_letter: bool,
    writing_system: LineBreakWritingSystem,
) -> bool {
    let Some(next) = next_grapheme.chars().next() else {
        return false;
    };
    let next_class = unicode_linebreak::break_property(next as u32);
    let cjk_centered_punctuation = writing_system == LineBreakWritingSystem::ChineseOrJapanese
        && matches!(
            next,
            '・' | '：' | '；' | '･' | '‼' | '⁇' | '⁈' | '⁉' | '！' | '？'
        );
    let cjk_wide_prefix = writing_system == LineBreakWritingSystem::ChineseOrJapanese
        && previous_grapheme.is_some_and(is_cjk_loose_east_asian_width_prefix);
    let cjk_wide_suffix = writing_system == LineBreakWritingSystem::ChineseOrJapanese
        && is_cjk_loose_east_asian_width_suffix(next_grapheme);
    let has_loose_opportunity = cjk_centered_punctuation
        || cjk_wide_prefix
        || cjk_wide_suffix
        || matches!(
            next_class,
            unicode_linebreak::BreakClass::ConditionalJapaneseStarter
                | unicode_linebreak::BreakClass::Inseparable
        )
        || matches!(
            next,
            '\u{2010}' | '\u{2013}' | '々' | '〻' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ'
        );
    if !has_loose_opportunity {
        return false;
    }
    let Some(previous_class) = previous_grapheme.and_then(grapheme_line_break_class) else {
        return false;
    };
    let is_non_breaking_class = |class| {
        matches!(
            class,
            unicode_linebreak::BreakClass::NonBreakingGlue
                | unicode_linebreak::BreakClass::WordJoiner
                | unicode_linebreak::BreakClass::ZeroWidthJoiner
        )
    };

    if is_non_breaking_class(previous_class) || is_non_breaking_class(next_class) {
        return false;
    }

    matches!(
        next_class,
        unicode_linebreak::BreakClass::ConditionalJapaneseStarter
            | unicode_linebreak::BreakClass::Inseparable
    ) || matches!(next, '々' | '〻' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ')
        || cjk_centered_punctuation
        || (cjk_wide_prefix && previous_class == unicode_linebreak::BreakClass::Prefix)
        || (cjk_wide_suffix && next_class == unicode_linebreak::BreakClass::Postfix)
        || ((previous_class == unicode_linebreak::BreakClass::Ideographic
            || previous_is_break_all_letter)
            && matches!(next, '\u{2010}' | '\u{2013}'))
}

#[cfg(test)]
fn keep_all_fallback_opportunities(
    text: &str,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    keep_all_fallback_opportunities_with_soft_hyphen_suppression(
        text,
        wrap_mode,
        word_break_mode,
        false,
    )
}

fn keep_all_fallback_opportunities_with_soft_hyphen_suppression(
    text: &str,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    suppress_soft_hyphens: bool,
) -> impl Iterator<Item = LineBreakOpportunity> + '_ {
    let mut boundary_graphemes = text.grapheme_indices(true).peekable();
    let mut previous_keep_all_unit = false;
    line_break_opportunities(text).filter(move |opportunity| {
        (!suppress_soft_hyphens || !is_soft_hyphen_break(text, opportunity.byte_offset))
            && word_break_mode == WordBreakMode::KeepAll
            && wrap_mode.allows_keep_all_relaxation()
            && opportunity.kind == LineBreakKind::Allowed
            && is_keep_all_boundary(
                text,
                opportunity.byte_offset,
                &mut boundary_graphemes,
                &mut previous_keep_all_unit,
            )
    })
}

fn is_soft_hyphen_break(text: &str, byte_offset: usize) -> bool {
    text.get(..byte_offset)
        .is_some_and(|prefix| prefix.ends_with('\u{00ad}'))
}

fn is_keep_all_boundary(
    text: &str,
    byte_offset: usize,
    graphemes: &mut std::iter::Peekable<unicode_segmentation::GraphemeIndices<'_>>,
    previous_is_keep_all_unit: &mut bool,
) -> bool {
    if byte_offset == 0 || byte_offset >= text.len() {
        return false;
    }
    let previous = text[..byte_offset].chars().next_back();
    let next = text[byte_offset..].chars().next();
    if !previous.is_some_and(is_keep_all_candidate_character)
        || !next.is_some_and(is_keep_all_candidate_character)
    {
        return false;
    }
    while graphemes
        .peek()
        .is_some_and(|(start, _)| *start < byte_offset)
    {
        let (_, grapheme) = graphemes.next().expect("peeked grapheme");
        *previous_is_keep_all_unit = is_keep_all_unit(grapheme);
    }
    *previous_is_keep_all_unit
        && graphemes
            .peek()
            .is_some_and(|(start, grapheme)| *start == byte_offset && is_keep_all_unit(grapheme))
}

fn is_keep_all_candidate_character(character: char) -> bool {
    matches!(
        get_general_category(character),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::LetterNumber
            | GeneralCategory::DecimalNumber
            | GeneralCategory::OtherNumber
            | GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
            | GeneralCategory::Format
    ) || matches!(
        unicode_linebreak::break_property(character as u32),
        unicode_linebreak::BreakClass::Numeric
            | unicode_linebreak::BreakClass::Alphabetic
            | unicode_linebreak::BreakClass::Ambiguous
            | unicode_linebreak::BreakClass::Ideographic
    )
}

/// Reports whether one extended grapheme cluster participates in a `keep-all` word.
///
/// Layout uses the same classifier when a word crosses adjacent inline text resources.
pub fn is_keep_all_unit(grapheme: &str) -> bool {
    let Some(base) = grapheme.chars().find(|character| {
        !matches!(
            get_general_category(*character),
            GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
                | GeneralCategory::EnclosingMark
                | GeneralCategory::Format
        )
    }) else {
        return false;
    };
    let category = get_general_category(base);
    matches!(
        category,
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::LetterNumber
            | GeneralCategory::DecimalNumber
            | GeneralCategory::OtherNumber
    ) || matches!(
        unicode_linebreak::break_property(base as u32),
        unicode_linebreak::BreakClass::Numeric
            | unicode_linebreak::BreakClass::Alphabetic
            | unicode_linebreak::BreakClass::Ambiguous
            | unicode_linebreak::BreakClass::Ideographic
    )
}

fn is_break_all_letter_unit(character: char) -> bool {
    character.is_alphanumeric()
        || matches!(
            unicode_linebreak::break_property(character as u32),
            unicode_linebreak::BreakClass::Alphabetic
                | unicode_linebreak::BreakClass::ComplexContext
        )
}

fn is_preserved_space_or_tab(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

/// Whether a character is a preserved space separator for `white-space: break-spaces`.
///
/// This covers horizontal tabs, U+0020, and Unicode `Zs` separators other than U+00A0.
pub fn is_break_spaces_separator(character: char) -> bool {
    matches!(
        character,
        '\t' | ' ' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

fn is_collapsible_line_edge_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
}

fn is_collapsible_line_edge_whitespace_byte(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

/// Reuse the first non-whitespace offset across ascending terminal-line candidates.
/// A new pass beginning at an earlier offset resets the cursor. Only ASCII CSS
/// collapsible whitespace is skipped, so UTF-8 source offsets stay intact.
#[derive(Default)]
struct SuffixWhitespaceCursor {
    previous_start: usize,
    visible_start: usize,
}

impl SuffixWhitespaceCursor {
    fn visible_start(&mut self, text: &str, start: usize) -> usize {
        if start < self.previous_start || start > self.visible_start {
            self.visible_start = start;
        }
        self.previous_start = start;
        let bytes = text.as_bytes();
        while self.visible_start < bytes.len()
            && is_collapsible_line_edge_whitespace_byte(bytes[self.visible_start])
        {
            self.visible_start += 1;
        }
        self.visible_start
    }
}

/// A font-face slot selected by the text shaper for one shaped run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontFaceId(NonZeroU32);

impl FontFaceId {
    #[must_use]
    pub const fn new(value: u32) -> Option<Self> {
        match NonZeroU32::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

/// The visual direction used when positioning a shaped text run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextDirection {
    LeftToRight,
    RightToLeft,
}

/// One positioned glyph in a horizontal font-shaped run. Advances and offsets use CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    pub glyph_id: u32,
    pub cluster: TextRange,
    pub x_advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
}

/// A contiguous source range shaped with one font face and direction.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedRun {
    pub font_face: FontFaceId,
    pub direction: TextDirection,
    pub source_range: TextRange,
    pub glyphs: Vec<ShapedGlyph>,
}

/// Backend-neutral shaped output retained with its source text.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedText {
    pub runs: Vec<ShapedRun>,
    pub advance: f32,
    pub line_height: f32,
    /// Greatest CSS-pixel ascent among the shaped font faces.
    pub ascent: f32,
    /// Greatest CSS-pixel descent among the shaped font faces.
    pub descent: f32,
    /// CSS-pixel ascent of the first available face selected for this styled text.
    pub primary_ascent: f32,
    /// CSS-pixel descent of the first available face selected for this styled text.
    pub primary_descent: f32,
}

/// Whether a non-empty string contains only Unicode format characters.
#[must_use]
pub fn is_zero_width_formatting_text(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| get_general_category(character) == GeneralCategory::Format)
}

/// Clamp negative tracking so the glyph advance that carries a gap stays nonnegative.
#[must_use]
pub fn effective_letter_spacing(carrier_advance: f32, letter_spacing: f32) -> f32 {
    if !carrier_advance.is_finite() || carrier_advance < 0.0 || !letter_spacing.is_finite() {
        return 0.0;
    }
    if letter_spacing < 0.0 {
        letter_spacing.max(-carrier_advance)
    } else {
        letter_spacing
    }
}

/// Apply tracking to shaped advances without splitting source ranges or glyph clusters.
pub fn apply_shaped_letter_spacing(
    shaped: &mut ShapedText,
    text: &str,
    letter_spacing: f32,
) -> bool {
    if !letter_spacing.is_finite() {
        return false;
    }
    if letter_spacing == 0.0 {
        return true;
    }

    #[derive(Clone, Copy)]
    struct PendingGroup {
        range: TextRange,
        carrier_run: usize,
        carrier_glyph: usize,
        carrier_advance: f32,
        direction: TextDirection,
    }

    let mut previous: Option<PendingGroup> = None;
    for run_index in 0..shaped.runs.len() {
        let run_direction = shaped.runs[run_index].direction;
        let glyph_count = shaped.runs[run_index].glyphs.len();
        let mut glyph_index = 0;
        while glyph_index < glyph_count {
            let (cluster, advance, carrier, carrier_advance, group_end) = {
                let glyphs = &shaped.runs[run_index].glyphs;
                let group_start = glyph_index;
                let cluster = glyphs[glyph_index].cluster;
                let mut advance = 0.0;
                let mut carrier = glyph_index;
                let mut carrier_advance = 0.0;
                while glyph_index < glyph_count && glyphs[glyph_index].cluster == cluster {
                    let glyph_advance = glyphs[glyph_index].x_advance.abs();
                    advance += glyph_advance;
                    if glyph_advance > 0.0 {
                        carrier = glyph_index;
                        carrier_advance = glyph_advance;
                    }
                    glyph_index += 1;
                }
                if carrier_advance == 0.0 {
                    carrier = glyph_index.saturating_sub(1).max(group_start);
                }
                (cluster, advance, carrier, carrier_advance, glyph_index)
            };
            if cluster.len == 0 || !advance.is_finite() {
                continue;
            }
            let start = cluster.start as usize;
            let end = start.saturating_add(cluster.len as usize);
            let cluster_text = text.get(start..end);
            if advance == 0.0 && cluster_text.is_some_and(is_zero_width_formatting_text) {
                continue;
            }
            let current = PendingGroup {
                range: cluster,
                carrier_run: run_index,
                carrier_glyph: carrier,
                carrier_advance,
                direction: run_direction,
            };
            if let Some(mut preceding) = previous {
                let current_start = current.range.start;
                let current_end = current_start.saturating_add(current.range.len);
                let preceding_end = preceding.range.start.saturating_add(preceding.range.len);
                let overlaps = current_start < preceding_end && preceding.range.start < current_end;
                if overlaps {
                    preceding.range.start = preceding.range.start.min(current_start);
                    let combined_end = preceding_end.max(current_end);
                    preceding.range.len = combined_end.saturating_sub(preceding.range.start);
                    if current.carrier_advance > 0.0 {
                        preceding.carrier_run = current.carrier_run;
                        preceding.carrier_glyph = current.carrier_glyph;
                        preceding.carrier_advance = current.carrier_advance;
                    }
                    previous = Some(preceding);
                    continue;
                }
                if preceding.direction != current.direction {
                    previous = Some(current);
                    glyph_index = group_end;
                    continue;
                }
                let gap = effective_letter_spacing(preceding.carrier_advance, letter_spacing);
                let Some(glyph) = shaped
                    .runs
                    .get_mut(preceding.carrier_run)
                    .and_then(|run| run.glyphs.get_mut(preceding.carrier_glyph))
                else {
                    return false;
                };
                let adjusted = (glyph.x_advance.abs() + gap).max(0.0);
                glyph.x_advance = if glyph.x_advance.is_sign_negative()
                    || preceding.direction == TextDirection::RightToLeft
                {
                    -adjusted
                } else {
                    adjusted
                };
                previous = Some(current);
            } else {
                previous = Some(current);
            }
            glyph_index = group_end;
        }
    }

    let mut total_advance = 0.0_f32;
    for run in &shaped.runs {
        for glyph in &run.glyphs {
            total_advance += glyph.x_advance.abs();
        }
    }
    if !total_advance.is_finite() {
        return false;
    }
    shaped.advance = total_advance;
    true
}

/// A shaped-run slot scoped to one immutable `TextResources` collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShapedTextId(NonZeroU32);

impl ShapedTextId {
    fn from_index(index: usize) -> Option<Self> {
        let encoded = index
            .checked_add(1)
            .and_then(|value| u32::try_from(value).ok())?;
        NonZeroU32::new(encoded).map(Self)
    }

    #[must_use]
    pub const fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextResources {
    sources: Arc<[TextSource]>,
    shaped_text: Arc<[Arc<ShapedText>]>,
    transform_budget_fallback_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum TextSource {
    Owned(String),
    Shared(Arc<str>),
    TransformedShared {
        source: Arc<str>,
        rendered: Arc<str>,
        crosswalk: Arc<[TextTransformCheckpoint]>,
        transform: TextTransformKind,
        context_offsets: Arc<[u32]>,
    },
}

impl TextSource {
    fn as_str(&self) -> &str {
        match self {
            Self::Owned(source) => source,
            Self::Shared(source) => source,
            Self::TransformedShared { source, .. } => source,
        }
    }

    fn rendered_str(&self) -> &str {
        match self {
            Self::TransformedShared { rendered, .. } => rendered,
            _ => self.as_str(),
        }
    }

    fn capacity_bytes(&self) -> usize {
        match self {
            Self::Owned(source) => source.capacity(),
            Self::Shared(source) => source.len(),
            Self::TransformedShared {
                source,
                context_offsets,
                ..
            } => source.len().saturating_add(
                context_offsets
                    .len()
                    .saturating_mul(std::mem::size_of::<u32>()),
            ),
        }
    }

    fn rendered_capacity_bytes(&self) -> usize {
        match self {
            Self::TransformedShared { rendered, .. } => rendered.len(),
            _ => 0,
        }
    }

    fn shared_bytes(&self) -> usize {
        match self {
            Self::Owned(_) => 0,
            Self::Shared(source) => source.len(),
            Self::TransformedShared { source, .. } => source.len(),
        }
    }

    fn crosswalk_bytes(&self) -> usize {
        match self {
            Self::TransformedShared { crosswalk, .. } => crosswalk
                .len()
                .saturating_mul(std::mem::size_of::<TextTransformCheckpoint>()),
            Self::Owned(_) | Self::Shared(_) => 0,
        }
    }

    fn source_range_for_rendered(&self, range: TextRange) -> Option<TextRange> {
        let start = usize::try_from(range.start).ok()?;
        let end = start.checked_add(usize::try_from(range.len).ok()?)?;
        let source = self.as_str();
        let rendered = self.rendered_str();
        rendered.get(start..end)?;
        let (crosswalk, transform, context_offsets) = match self {
            Self::TransformedShared {
                crosswalk,
                transform,
                context_offsets,
                ..
            } => (crosswalk.as_ref(), *transform, context_offsets.as_ref()),
            Self::Owned(_) | Self::Shared(_) => (&[][..], TextTransformOptions::IDENTITY, &[][..]),
        };
        map_rendered_range_to_source(
            source,
            rendered,
            crosswalk,
            transform,
            context_offsets,
            range,
        )
    }

    fn rendered_range_for_source(&self, range: TextRange) -> Option<TextRange> {
        let start = usize::try_from(range.start).ok()?;
        let end = start.checked_add(usize::try_from(range.len).ok()?)?;
        self.as_str().get(start..end)?;
        let (crosswalk, transform, context_offsets) = match self {
            Self::TransformedShared {
                crosswalk,
                transform,
                context_offsets,
                ..
            } => (crosswalk.as_ref(), *transform, context_offsets.as_ref()),
            Self::Owned(_) | Self::Shared(_) => (&[][..], TextTransformOptions::IDENTITY, &[][..]),
        };
        map_source_range_to_rendered(
            self.as_str(),
            self.rendered_str(),
            crosswalk,
            transform,
            context_offsets,
            range,
        )
    }

    fn range_mapper(&self, rendered_offset: u32) -> Option<TextRangeMapper<'_>> {
        let (crosswalk, transform, context_offsets) = match self {
            Self::TransformedShared {
                crosswalk,
                transform,
                context_offsets,
                ..
            } => (crosswalk.as_ref(), *transform, context_offsets.as_ref()),
            Self::Owned(_) | Self::Shared(_) => (&[][..], TextTransformOptions::IDENTITY, &[][..]),
        };
        TextRangeMapper::new(
            self.as_str(),
            self.rendered_str(),
            crosswalk,
            transform,
            context_offsets,
            rendered_offset as usize,
        )
    }
}

impl<'a> TextRangeMapper<'a> {
    fn new(
        source: &'a str,
        rendered: &'a str,
        crosswalk: &'a [TextTransformCheckpoint],
        transform: TextTransformKind,
        context_offsets: &'a [u32],
        rendered_offset: usize,
    ) -> Option<Self> {
        rendered.get(rendered_offset..)?;
        let checkpoint = crosswalk
            .partition_point(|checkpoint| checkpoint.rendered_offset as usize <= rendered_offset)
            .checked_sub(1)
            .and_then(|index| crosswalk.get(index))
            .copied();
        let source_cursor = checkpoint.map_or(0, |value| value.source_offset as usize);
        let rendered_cursor = checkpoint.map_or(0, |value| value.rendered_offset as usize);
        Some(Self {
            source,
            rendered,
            crosswalk,
            transform,
            context_offsets,
            source_graphemes: source.get(source_cursor..)?.graphemes(true),
            source_cursor,
            rendered_cursor,
            pending: None,
        })
    }
}

impl TextResources {
    #[must_use]
    pub fn source(&self, id: TextResourceId) -> Option<&str> {
        self.sources.get(id.index()).map(TextSource::as_str)
    }

    #[must_use]
    pub fn rendered_source(&self, id: TextResourceId) -> Option<&str> {
        self.sources.get(id.index()).map(TextSource::rendered_str)
    }

    /// Returns the bounded number of resources or context passes that fell back to identity
    /// because a text-transform retention budget was exhausted.
    #[must_use]
    pub const fn transform_budget_fallback_count(&self) -> usize {
        self.transform_budget_fallback_count
    }

    #[must_use]
    pub fn source_range_for_rendered(
        &self,
        id: TextResourceId,
        range: TextRange,
    ) -> Option<TextRange> {
        self.sources
            .get(id.index())?
            .source_range_for_rendered(range)
    }

    #[must_use]
    pub fn has_crosswalk(&self, id: TextResourceId) -> bool {
        self.sources.get(id.index()).is_some_and(|source| {
            matches!(source, TextSource::TransformedShared { crosswalk, .. } if !crosswalk.is_empty())
        })
    }

    #[must_use]
    pub fn rendered_range_for_source(
        &self,
        id: TextResourceId,
        range: TextRange,
    ) -> Option<TextRange> {
        self.sources
            .get(id.index())?
            .rendered_range_for_source(range)
    }

    #[must_use]
    pub fn range_mapper_for_rendered(
        &self,
        id: TextResourceId,
        rendered_offset: u32,
    ) -> Option<TextRangeMapper<'_>> {
        self.sources.get(id.index())?.range_mapper(rendered_offset)
    }

    #[must_use]
    pub fn shaped_text(&self, id: ShapedTextId) -> Option<&ShapedText> {
        self.shaped_text.get(id.index()).map(AsRef::as_ref)
    }

    #[must_use]
    pub fn stats(&self) -> TextResourceStats {
        TextResourceStats {
            resource_count: self.sources.len(),
            source_bytes: self
                .sources
                .iter()
                .map(|source| source.as_str().len())
                .fold(0usize, usize::saturating_add),
            source_capacity_bytes: self
                .sources
                .iter()
                .map(|source| {
                    source
                        .capacity_bytes()
                        .saturating_add(source.rendered_capacity_bytes())
                })
                .fold(0usize, usize::saturating_add),
            rendered_source_bytes: self
                .sources
                .iter()
                .map(TextSource::rendered_capacity_bytes)
                .fold(0usize, usize::saturating_add),
            crosswalk_checkpoint_count: self
                .sources
                .iter()
                .map(|source| {
                    source.crosswalk_bytes() / std::mem::size_of::<TextTransformCheckpoint>()
                })
                .fold(0usize, usize::saturating_add),
            crosswalk_bytes: self
                .sources
                .iter()
                .map(TextSource::crosswalk_bytes)
                .fold(0usize, usize::saturating_add),
            shaped_text_count: self.shaped_text.len(),
            shaped_glyph_count: self
                .shaped_text
                .iter()
                .flat_map(|text| &text.runs)
                .map(|run| run.glyphs.len())
                .sum(),
        }
    }

    /// Reports retained source and shaping allocation capacities.
    ///
    /// This diagnostic may allocate a temporary pointer set to avoid counting a shared shaped
    /// allocation more than once. Shared source bytes are reported here and counted at their
    /// owning resource in aggregate accounting. It is intended for explicit accounting, not a
    /// render hot path.
    #[must_use]
    pub fn memory_stats(&self) -> TextResourceMemoryStats {
        let mut stats = TextResourceMemoryStats {
            source_table_capacity_bytes: self
                .sources
                .len()
                .saturating_mul(std::mem::size_of::<TextSource>()),
            source_string_capacity_bytes: self
                .sources
                .iter()
                .map(TextSource::capacity_bytes)
                .fold(0usize, usize::saturating_add),
            rendered_source_capacity_bytes: self
                .sources
                .iter()
                .map(TextSource::rendered_capacity_bytes)
                .fold(0usize, usize::saturating_add),
            crosswalk_capacity_bytes: self
                .sources
                .iter()
                .map(TextSource::crosswalk_bytes)
                .fold(0usize, usize::saturating_add),
            shared_source_bytes: self
                .sources
                .iter()
                .map(TextSource::shared_bytes)
                .fold(0usize, usize::saturating_add),
            shaped_text_table_capacity_bytes: self
                .shaped_text
                .len()
                .saturating_mul(std::mem::size_of::<Arc<ShapedText>>()),
            ..TextResourceMemoryStats::default()
        };
        let mut counted = HashSet::with_capacity(self.shaped_text.len());
        for text in self.shaped_text.iter() {
            let pointer = Arc::as_ptr(text);
            if !counted.insert(pointer) {
                continue;
            }
            stats.shaped_text_allocation_bytes = stats
                .shaped_text_allocation_bytes
                .saturating_add(std::mem::size_of::<ShapedText>());
            stats.shaped_run_capacity_bytes = stats.shaped_run_capacity_bytes.saturating_add(
                text.runs
                    .capacity()
                    .saturating_mul(std::mem::size_of::<ShapedRun>()),
            );
            for run in &text.runs {
                stats.shaped_glyph_capacity_bytes =
                    stats.shaped_glyph_capacity_bytes.saturating_add(
                        run.glyphs
                            .capacity()
                            .saturating_mul(std::mem::size_of::<ShapedGlyph>()),
                    );
            }
        }
        stats
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextResourceStats {
    pub resource_count: usize,
    pub source_bytes: usize,
    pub source_capacity_bytes: usize,
    pub rendered_source_bytes: usize,
    pub crosswalk_checkpoint_count: usize,
    pub crosswalk_bytes: usize,
    pub shaped_text_count: usize,
    pub shaped_glyph_count: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextResourceMemoryStats {
    pub source_table_capacity_bytes: usize,
    pub source_string_capacity_bytes: usize,
    pub rendered_source_capacity_bytes: usize,
    pub crosswalk_capacity_bytes: usize,
    /// Source payload bytes shared with another owner such as the DOM document.
    pub shared_source_bytes: usize,
    pub shaped_text_table_capacity_bytes: usize,
    pub shaped_text_allocation_bytes: usize,
    pub shaped_run_capacity_bytes: usize,
    pub shaped_glyph_capacity_bytes: usize,
}

impl TextResourceMemoryStats {
    #[must_use]
    pub fn accounted_bytes(self) -> usize {
        self.source_table_capacity_bytes
            .saturating_add(self.source_string_capacity_bytes)
            .saturating_add(self.rendered_source_capacity_bytes)
            .saturating_add(self.crosswalk_capacity_bytes)
            .saturating_add(self.shaped_text_table_capacity_bytes)
            .saturating_add(self.shaped_text_allocation_bytes)
            .saturating_add(self.shaped_run_capacity_bytes)
            .saturating_add(self.shaped_glyph_capacity_bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextResourceError;

#[derive(Debug, Default)]
pub struct TextResourcesBuilder {
    sources: Vec<TextSource>,
    shaped_text: Vec<Arc<ShapedText>>,
    rendered_source_bytes: usize,
    crosswalk_bytes: usize,
    transform_budget_fallback_count: usize,
    transform_context_offset_bytes: usize,
}

impl TextResourcesBuilder {
    pub fn push(&mut self, source: &str) -> Result<TextResourceId, TextResourceError> {
        self.push_owned(source.to_owned())
    }

    pub fn push_owned(&mut self, source: String) -> Result<TextResourceId, TextResourceError> {
        let id = TextResourceId::from_index(self.sources.len()).ok_or(TextResourceError)?;
        self.sources.push(TextSource::Owned(source));
        Ok(id)
    }

    pub fn push_shared(&mut self, source: Arc<str>) -> Result<TextResourceId, TextResourceError> {
        let id = TextResourceId::from_index(self.sources.len()).ok_or(TextResourceError)?;
        self.sources.push(TextSource::Shared(source));
        Ok(id)
    }

    /// Adds a bounded Unicode 17 per-scalar uppercase rendering when its budgets permit.
    ///
    /// The returned rendering is absent when no character changes or the whole transformation
    /// would exceed the retained rendered-text or range-crosswalk budget.
    pub fn push_uppercase_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::Uppercase, false, false, false),
        )
    }

    /// Adds bounded Unicode 17 uppercase-then-full-width rendering when existing budgets permit.
    pub fn push_uppercase_full_width_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::Uppercase, true, false, false),
        )
    }

    /// Adds uppercase-then-full-width rendering and maps preserved U+0020 spaces to U+3000.
    pub fn push_uppercase_full_width_preserved_spaces_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::Uppercase, true, false, true),
        )
    }

    /// Adds a bounded Unicode 17 default lowercase rendering when its budgets permit.
    ///
    /// Final sigma is resolved from the source text within this resource. The returned rendering
    /// is absent when no character changes or the transformation exceeds a retained-text budget.
    pub fn push_lowercase_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false),
        )
    }

    /// Adds Unicode 17 lowercase-then-full-size-kana rendering within existing resource budgets.
    ///
    /// Final sigma is resolved from the original source text before the Appendix G kana mapping.
    pub fn push_lowercase_full_size_kana_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::Lowercase, false, true, false),
        )
    }

    /// Adds bounded Unicode 17 lowercase-then-full-width rendering when existing budgets permit.
    ///
    /// Final sigma is resolved from the original source text before full-width mapping.
    pub fn push_lowercase_full_width_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::Lowercase, true, false, false),
        )
    }

    /// Adds lowercase-then-full-width rendering and maps preserved U+0020 spaces to U+3000.
    pub fn push_lowercase_full_width_preserved_spaces_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::Lowercase, true, false, true),
        )
    }

    /// Adds bounded Unicode full-width mappings when the existing budgets permit.
    ///
    /// The returned rendering is absent when no character changes or the whole transformation
    /// would exceed the retained rendered-text or range-crosswalk budget.
    pub fn push_full_width_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::None, true, false, false),
        )
    }

    /// Adds bounded Unicode full-width mappings and transforms preserved U+0020 spaces.
    ///
    /// The returned rendering is absent when no character changes or the whole transformation
    /// would exceed the retained rendered-text or range-crosswalk budget.
    pub fn push_full_width_preserved_spaces_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::None, true, false, true),
        )
    }

    /// Adds the CSS Text Level 3 full-size kana rendering when existing budgets permit it.
    ///
    /// The returned rendering is absent when no character changes or the whole transformation
    /// would exceed the retained rendered-text or range-crosswalk budget.
    pub fn push_full_size_kana_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::None, false, true, false),
        )
    }

    /// Adds the CSS Text Level 3 full-width then full-size-kana rendering when budgets permit.
    pub fn push_full_width_full_size_kana_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::None, true, true, false),
        )
    }

    /// Adds the combined transform and maps preserved U+0020 spaces to U+3000.
    pub fn push_full_width_full_size_kana_preserved_spaces_shared(
        &mut self,
        source: Arc<str>,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared(
            source,
            TextTransformOptions::new(TextCaseOperation::None, true, true, true),
        )
    }

    /// Adds a composable CSS text transformation within the existing resource budgets.
    ///
    /// Case mapping is applied before full-width and full-size-kana mapping. Final sigma context
    /// is resolved from the source text in this resource.
    pub fn push_text_transform_shared(
        &mut self,
        source: Arc<str>,
        transform: TextTransformOptions,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        self.push_text_transform_shared_with_final_sigma_context(
            source,
            transform,
            FinalSigmaContext::default(),
        )
    }

    /// Adds a composable transformation using the supplied adjacent-text Final_Sigma context.
    /// Source ranges and crosswalks remain local to this resource.
    pub fn push_text_transform_shared_with_final_sigma_context(
        &mut self,
        source: Arc<str>,
        transform: TextTransformOptions,
        final_sigma_context: FinalSigmaContext,
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        let local_context_offsets = transform
            .turkic_lowercase()
            .then(|| turkic_lowercase_context_offsets(&source));
        let context_budget_fallback = local_context_offsets.as_ref().is_some_and(Option::is_none);
        let context_offsets = local_context_offsets
            .as_ref()
            .and_then(Option::as_deref)
            .unwrap_or(&[]);
        let result = self.push_text_transform_shared_with_context_offsets(
            source,
            transform,
            final_sigma_context,
            context_offsets,
        );
        if context_budget_fallback {
            self.record_transform_context_fallback();
        }
        result
    }

    /// Adds a composed transformation using context offsets computed across the visible inline
    /// text run. Offsets must be sorted, unique UTF-8 boundaries accepted by the transform.
    pub fn push_text_transform_shared_with_context_offsets(
        &mut self,
        source: Arc<str>,
        transform: TextTransformOptions,
        final_sigma_context: FinalSigmaContext,
        context_offsets: &[u32],
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        if !transform.capitalize() && !transform.turkic_lowercase() && !context_offsets.is_empty() {
            return Err(TextResourceError);
        }
        if !valid_context_offsets(&source, context_offsets, transform) {
            return Err(TextResourceError);
        }
        let id = TextResourceId::from_index(self.sources.len()).ok_or(TextResourceError)?;
        let offset_bytes = context_offsets
            .len()
            .saturating_mul(std::mem::size_of::<u32>());
        if offset_bytes
            > MAX_TEXT_TRANSFORM_CONTEXT_BYTES_PER_COLLECTION
                .saturating_sub(self.transform_context_offset_bytes)
        {
            self.transform_budget_fallback_count =
                self.transform_budget_fallback_count.saturating_add(1);
            self.sources.push(TextSource::Shared(source));
            return Ok((id, None));
        }
        let transformed = prepare_text_transform(
            &source,
            transform,
            final_sigma_context,
            context_offsets,
            MAX_RENDERED_TEXT_BYTES_PER_RESOURCE,
            MAX_RENDERED_TEXT_BYTES_PER_COLLECTION.saturating_sub(self.rendered_source_bytes),
            MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION.saturating_sub(self.crosswalk_bytes),
        );
        match transformed {
            TextTransformPreparation::Ready(rendered, crosswalk) => {
                self.rendered_source_bytes =
                    self.rendered_source_bytes.saturating_add(rendered.len());
                self.crosswalk_bytes = self.crosswalk_bytes.saturating_add(
                    crosswalk
                        .len()
                        .saturating_mul(std::mem::size_of::<TextTransformCheckpoint>()),
                );
                let context_offsets: Arc<[u32]> = context_offsets.into();
                self.transform_context_offset_bytes = self
                    .transform_context_offset_bytes
                    .saturating_add(offset_bytes);
                self.sources.push(TextSource::TransformedShared {
                    source,
                    rendered: Arc::clone(&rendered),
                    crosswalk,
                    transform,
                    context_offsets,
                });
                Ok((id, Some(rendered)))
            }
            TextTransformPreparation::Unchanged => {
                self.sources.push(TextSource::Shared(source));
                Ok((id, None))
            }
            TextTransformPreparation::BudgetExceeded => {
                self.transform_budget_fallback_count =
                    self.transform_budget_fallback_count.saturating_add(1);
                self.sources.push(TextSource::Shared(source));
                Ok((id, None))
            }
        }
    }

    /// Adds a composed transform using source offsets selected by the inline word-boundary pass.
    /// This compatibility entry point retains the original capitalization-only validation.
    pub fn push_text_transform_shared_with_capitalization_offsets(
        &mut self,
        source: Arc<str>,
        transform: TextTransformOptions,
        final_sigma_context: FinalSigmaContext,
        capitalization_offsets: &[u32],
    ) -> Result<(TextResourceId, Option<Arc<str>>), TextResourceError> {
        if !transform.capitalize() && !capitalization_offsets.is_empty() {
            return Err(TextResourceError);
        }
        if !valid_capitalization_offsets(&source, capitalization_offsets) {
            return Err(TextResourceError);
        }
        self.push_text_transform_shared_with_context_offsets(
            source,
            transform,
            final_sigma_context,
            capitalization_offsets,
        )
    }

    /// Records a bounded text-transform context fallback that is not owned by one resource.
    pub fn record_transform_context_fallback(&mut self) {
        self.transform_budget_fallback_count =
            self.transform_budget_fallback_count.saturating_add(1);
    }

    /// Retains a source and its exact Unicode 17 per-scalar uppercase rendering.
    pub fn push_validated_uppercase_shared(
        &mut self,
        source: Arc<str>,
        rendered: Arc<str>,
    ) -> Result<TextResourceId, TextResourceError> {
        let id = TextResourceId::from_index(self.sources.len()).ok_or(TextResourceError)?;
        let transform =
            TextTransformOptions::new(TextCaseOperation::Uppercase, false, false, false);
        let TextTransformPreparation::Ready(expected, crosswalk) = prepare_text_transform(
            &source,
            transform,
            FinalSigmaContext::default(),
            &[],
            MAX_RENDERED_TEXT_BYTES_PER_RESOURCE,
            MAX_RENDERED_TEXT_BYTES_PER_COLLECTION.saturating_sub(self.rendered_source_bytes),
            MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION.saturating_sub(self.crosswalk_bytes),
        ) else {
            return Err(TextResourceError);
        };
        if expected.as_ref() != rendered.as_ref() {
            return Err(TextResourceError);
        }
        self.rendered_source_bytes = self.rendered_source_bytes.saturating_add(rendered.len());
        self.crosswalk_bytes = self.crosswalk_bytes.saturating_add(
            crosswalk
                .len()
                .saturating_mul(std::mem::size_of::<TextTransformCheckpoint>()),
        );
        self.sources.push(TextSource::TransformedShared {
            source,
            rendered,
            crosswalk,
            transform,
            context_offsets: Arc::from([]),
        });
        Ok(id)
    }

    /// Retains an uppercase rendering; prefer the explicitly named validation method.
    #[deprecated(note = "this validates uppercase only; use push_validated_uppercase_shared")]
    pub fn push_transformed_shared(
        &mut self,
        source: Arc<str>,
        rendered: Arc<str>,
    ) -> Result<TextResourceId, TextResourceError> {
        self.push_validated_uppercase_shared(source, rendered)
    }

    /// Replaces a transformed resource's rendered source with its original source text.
    ///
    /// Layout uses this when a shaper returns a range that cannot be mapped safely. The returned
    /// shared source remains valid while the builder is updated to use identity rendering.
    pub fn fallback_to_source(&mut self, id: TextResourceId) -> Option<Arc<str>> {
        let index = id.index();
        let (source, rendered_bytes, crosswalk_bytes, transform_context_offset_bytes) =
            match self.sources.get(index)? {
                TextSource::TransformedShared {
                    source,
                    rendered,
                    crosswalk,
                    context_offsets,
                    ..
                } => (
                    Arc::clone(source),
                    rendered.len(),
                    crosswalk
                        .len()
                        .saturating_mul(std::mem::size_of::<TextTransformCheckpoint>()),
                    context_offsets
                        .len()
                        .saturating_mul(std::mem::size_of::<u32>()),
                ),
                TextSource::Shared(source) => return Some(Arc::clone(source)),
                TextSource::Owned(source) => return Some(Arc::from(source.as_str())),
            };
        self.sources[index] = TextSource::Shared(Arc::clone(&source));
        self.rendered_source_bytes = self.rendered_source_bytes.saturating_sub(rendered_bytes);
        self.crosswalk_bytes = self.crosswalk_bytes.saturating_sub(crosswalk_bytes);
        self.transform_context_offset_bytes = self
            .transform_context_offset_bytes
            .saturating_sub(transform_context_offset_bytes);
        Some(source)
    }

    #[must_use]
    pub fn rendered_source(&self, id: TextResourceId) -> Option<&str> {
        self.sources.get(id.index()).map(TextSource::rendered_str)
    }

    #[must_use]
    pub fn source_range_for_rendered(
        &self,
        id: TextResourceId,
        range: TextRange,
    ) -> Option<TextRange> {
        self.sources
            .get(id.index())?
            .source_range_for_rendered(range)
    }

    #[must_use]
    pub fn rendered_range_for_source(
        &self,
        id: TextResourceId,
        range: TextRange,
    ) -> Option<TextRange> {
        self.sources
            .get(id.index())?
            .rendered_range_for_source(range)
    }

    #[must_use]
    pub fn range_mapper_for_rendered(
        &self,
        id: TextResourceId,
        rendered_offset: u32,
    ) -> Option<TextRangeMapper<'_>> {
        self.sources.get(id.index())?.range_mapper(rendered_offset)
    }

    #[must_use]
    pub fn has_crosswalk(&self, id: TextResourceId) -> bool {
        self.sources.get(id.index()).is_some_and(|source| {
            matches!(source, TextSource::TransformedShared { crosswalk, .. } if !crosswalk.is_empty())
        })
    }

    pub fn push_shaped(
        &mut self,
        shaped_text: Arc<ShapedText>,
    ) -> Result<ShapedTextId, TextResourceError> {
        let id = ShapedTextId::from_index(self.shaped_text.len()).ok_or(TextResourceError)?;
        self.shaped_text.push(shaped_text);
        Ok(id)
    }

    #[must_use]
    pub fn finish(self) -> TextResources {
        TextResources {
            sources: self.sources.into(),
            shaped_text: self.shaped_text.into(),
            transform_budget_fallback_count: self.transform_budget_fallback_count,
        }
    }
}

fn uppercase_mapping(character: char) -> Option<&'static str> {
    unicode_uppercase_data::UNICODE_17_UPPERCASE
        .binary_search_by_key(&(character as u32), |(code_point, _)| *code_point)
        .ok()
        .map(|index| unicode_uppercase_data::UNICODE_17_UPPERCASE[index].1)
}

fn titlecase_mapping(character: char) -> Option<&'static str> {
    unicode_titlecase_data::UNICODE_17_TITLECASE_OVERRIDES
        .binary_search_by_key(&(character as u32), |(code_point, _)| *code_point)
        .ok()
        .map(|index| unicode_titlecase_data::UNICODE_17_TITLECASE_OVERRIDES[index].1)
        .or_else(|| uppercase_mapping(character))
}

fn valid_capitalization_offsets(source: &str, offsets: &[u32]) -> bool {
    valid_context_offsets(
        source,
        offsets,
        TextTransformOptions::default().with_capitalize(true),
    )
}

fn valid_context_offsets(source: &str, offsets: &[u32], transform: TextTransformOptions) -> bool {
    let mut previous = None;
    for offset in offsets.iter().copied() {
        let Ok(offset) = usize::try_from(offset) else {
            return false;
        };
        if previous.is_some_and(|previous| previous >= offset) {
            return false;
        }
        let Some(character) = source.get(offset..).and_then(|tail| tail.chars().next()) else {
            return false;
        };
        let is_capitalization_target = transform.capitalize() && is_unicode_17_lowercase(character);
        let is_turkic_lowercase_target =
            transform.turkic_lowercase() && matches!(character, 'I' | '\u{0307}');
        if !is_capitalization_target && !is_turkic_lowercase_target {
            return false;
        }
        previous = Some(offset);
    }
    true
}

fn is_context_offset(source_offset: usize, offsets: &[u32]) -> bool {
    u32::try_from(source_offset)
        .ok()
        .is_some_and(|offset| offsets.binary_search(&offset).is_ok())
}

fn turkic_lowercase_context_offsets(source: &str) -> Option<Vec<u32>> {
    let mut offsets = Vec::new();
    let mut preceding_i = None;
    for (source_offset, character) in source.char_indices() {
        if character == '\u{0307}' && preceding_i.is_some() {
            push_turkic_lowercase_offset(&mut offsets, source_offset)?;
        }
        let combining_class = unicode_17_canonical_combining_class(character);
        if combining_class == 0 || combining_class == 230 {
            if character != '\u{0307}' {
                if let Some(preceding_i) = preceding_i {
                    push_turkic_lowercase_offset(&mut offsets, preceding_i)?;
                }
            }
            preceding_i = None;
        }
        if character == 'I' {
            preceding_i = Some(source_offset);
        }
    }
    if let Some(preceding_i) = preceding_i {
        push_turkic_lowercase_offset(&mut offsets, preceding_i)?;
    }
    Some(offsets)
}

fn push_turkic_lowercase_offset(offsets: &mut Vec<u32>, source_offset: usize) -> Option<()> {
    let next_len = offsets.len().checked_add(1)?;
    if next_len.saturating_mul(std::mem::size_of::<u32>())
        > MAX_TEXT_TRANSFORM_CONTEXT_BYTES_PER_COLLECTION
    {
        return None;
    }
    offsets.push(u32::try_from(source_offset).ok()?);
    Some(())
}

fn lowercase_mapping(character: char) -> Option<&'static str> {
    unicode_lowercase_data::UNICODE_17_LOWERCASE
        .binary_search_by_key(&(character as u32), |(code_point, _)| *code_point)
        .ok()
        .map(|index| unicode_lowercase_data::UNICODE_17_LOWERCASE[index].1)
}

fn unicode_property_contains(character: char, ranges: &[(u32, u32)]) -> bool {
    let code_point = character as u32;
    let index = ranges.partition_point(|(start, _)| *start <= code_point);
    index
        .checked_sub(1)
        .and_then(|index| ranges.get(index))
        .is_some_and(|(start, end)| *start <= code_point && code_point <= *end)
}

/// Returns whether a scalar has the Unicode 17 `Alphabetic` property.
#[must_use]
pub fn is_unicode_17_alphabetic(character: char) -> bool {
    unicode_property_contains(
        character,
        unicode_lowercase_data::UNICODE_17_ALPHABETIC_RANGES,
    )
}

/// Returns whether a scalar has the Unicode 17 `Lowercase` property.
#[must_use]
pub fn is_unicode_17_lowercase(character: char) -> bool {
    unicode_property_contains(
        character,
        unicode_lowercase_data::UNICODE_17_LOWERCASE_RANGES,
    )
}

/// Returns whether a scalar belongs to Unicode 17's Letter or Number categories.
#[must_use]
pub fn is_unicode_17_typographic_letter(character: char) -> bool {
    unicode_property_contains(
        character,
        unicode_titlecase_data::UNICODE_17_LETTER_OR_NUMBER_RANGES,
    )
}

fn is_unicode_cased(character: char) -> bool {
    unicode_property_contains(character, unicode_lowercase_data::UNICODE_17_CASED_RANGES)
}

fn is_unicode_case_ignorable(character: char) -> bool {
    unicode_property_contains(
        character,
        unicode_lowercase_data::UNICODE_17_CASE_IGNORABLE_RANGES,
    )
}

fn has_preceding_cased_character(source: &str) -> Option<bool> {
    for character in source.chars().rev() {
        if !is_unicode_case_ignorable(character) {
            return Some(is_unicode_cased(character));
        }
    }
    None
}

fn has_following_cased_character(source: &str) -> Option<bool> {
    for character in source.chars() {
        if !is_unicode_case_ignorable(character) {
            return Some(is_unicode_cased(character));
        }
    }
    None
}

fn is_final_sigma(
    source: &str,
    source_start: usize,
    source_end: usize,
    context: FinalSigmaContext,
) -> bool {
    has_preceding_cased_character(&source[..source_start])
        .unwrap_or_else(|| context.preceding_cased())
        && !has_following_cased_character(&source[source_end..])
            .unwrap_or_else(|| context.following_cased())
}

fn for_each_text_transform_scalar(
    character: char,
    transform: TextTransformKind,
    final_sigma: bool,
    capitalize: bool,
    context_offset: bool,
    mut visit: impl FnMut(char),
) {
    if transform.preserve_spaces() && transform.full_width() && character == ' ' {
        visit('\u{3000}');
        return;
    }

    let mut emit_mapped = |case_character| {
        let full_width = if transform.full_width() {
            full_width_mapping(case_character).unwrap_or(case_character)
        } else {
            case_character
        };
        let full_size_kana = if transform.full_size_kana() {
            full_size_kana_mapping(full_width).unwrap_or(full_width)
        } else {
            full_width
        };
        visit(full_size_kana);
    };

    if capitalize {
        if transform.turkic_case_mapping() && character == 'i' {
            emit_mapped('\u{0130}');
        } else if let Some(titlecase) = titlecase_mapping(character) {
            for mapped in titlecase.chars() {
                emit_mapped(mapped);
            }
        } else {
            emit_mapped(character);
        }
        return;
    }

    if transform.turkic_lowercase() {
        if character == '\u{0130}' {
            emit_mapped('i');
            return;
        }
        if context_offset {
            match character {
                'I' => {
                    emit_mapped('\u{0131}');
                    return;
                }
                '\u{0307}' => return,
                _ => {}
            }
        }
    }

    match transform.case() {
        TextCaseOperation::None => emit_mapped(character),
        TextCaseOperation::Lowercase if character == 'Σ' && final_sigma => {
            emit_mapped('ς');
        }
        TextCaseOperation::Lowercase => {
            if let Some(lowercase) = lowercase_mapping(character) {
                for mapped in lowercase.chars() {
                    emit_mapped(mapped);
                }
            } else {
                emit_mapped(character);
            }
        }
        TextCaseOperation::Uppercase if transform.turkic_case_mapping() && character == 'i' => {
            emit_mapped('\u{0130}');
        }
        TextCaseOperation::Uppercase => {
            if let Some(uppercase) = uppercase_mapping(character) {
                for mapped in uppercase.chars() {
                    emit_mapped(mapped);
                }
            } else {
                emit_mapped(character);
            }
        }
    }
}

fn full_width_mapping(character: char) -> Option<char> {
    if ('!'..='~').contains(&character) {
        return char::from_u32(u32::from(character) + 0xfee0);
    }
    unicode_full_width_data::UNICODE_17_FULL_WIDTH
        .binary_search_by_key(&(character as u32), |(code_point, _)| *code_point)
        .ok()
        .map(|index| unicode_full_width_data::UNICODE_17_FULL_WIDTH[index].1)
}

fn full_size_kana_mapping(character: char) -> Option<char> {
    unicode_full_size_kana_data::CSS_TEXT_LEVEL_3_FULL_SIZE_KANA
        .binary_search_by_key(&(character as u32), |(code_point, _)| *code_point)
        .ok()
        .and_then(|index| {
            char::from_u32(unicode_full_size_kana_data::CSS_TEXT_LEVEL_3_FULL_SIZE_KANA[index].1)
        })
}

fn transformed_grapheme_metrics(
    grapheme: &str,
    transform: TextTransformKind,
    source_offset: usize,
    context_offsets: &[u32],
) -> (usize, usize, bool, bool) {
    let mut rendered_bytes = 0usize;
    let mut rendered_scalars = 0usize;
    let mut changed = false;
    let mut has_non_ascii_mapping = false;
    for (relative_offset, character) in grapheme.char_indices() {
        let mut mapping_scalars = 0usize;
        let mut first_mapping = None;
        let context_offset = is_context_offset(
            source_offset.saturating_add(relative_offset),
            context_offsets,
        );
        for_each_text_transform_scalar(
            character,
            transform,
            false,
            transform.capitalize() && context_offset,
            context_offset,
            |mapped| {
                rendered_bytes = rendered_bytes.saturating_add(mapped.len_utf8());
                rendered_scalars = rendered_scalars.saturating_add(1);
                mapping_scalars = mapping_scalars.saturating_add(1);
                first_mapping.get_or_insert(mapped);
            },
        );
        let mapping_changed = mapping_scalars != 1 || first_mapping != Some(character);
        changed |= mapping_changed;
        has_non_ascii_mapping |= mapping_changed && !character.is_ascii();
    }
    (
        rendered_bytes,
        rendered_scalars,
        changed,
        has_non_ascii_mapping,
    )
}

fn append_transformed_grapheme(
    grapheme: &str,
    transform: TextTransformKind,
    source: &str,
    source_offset: usize,
    final_sigma_context: FinalSigmaContext,
    context_offsets: &[u32],
    rendered: &mut String,
) {
    for (relative_offset, character) in grapheme.char_indices() {
        let final_sigma = if transform.case() == TextCaseOperation::Lowercase && character == 'Σ' {
            let source_start = source_offset + relative_offset;
            let source_end = source_start + character.len_utf8();
            is_final_sigma(source, source_start, source_end, final_sigma_context)
        } else {
            false
        };
        let context_offset = is_context_offset(
            source_offset.saturating_add(relative_offset),
            context_offsets,
        );
        for_each_text_transform_scalar(
            character,
            transform,
            final_sigma,
            transform.capitalize() && context_offset,
            context_offset,
            |mapped| rendered.push(mapped),
        );
    }
}

enum TextTransformPreparation {
    Unchanged,
    BudgetExceeded,
    Ready(Arc<str>, Arc<[TextTransformCheckpoint]>),
}

fn prepare_text_transform(
    source: &str,
    transform: TextTransformKind,
    final_sigma_context: FinalSigmaContext,
    context_offsets: &[u32],
    maximum_resource_bytes: usize,
    remaining_collection_bytes: usize,
    remaining_crosswalk_bytes: usize,
) -> TextTransformPreparation {
    let source_len = u32::try_from(source.len()).ok();
    let mut grapheme_count = 0usize;
    let mut rendered_bytes = 0usize;
    let mut changed = false;
    let mut requires_crosswalk = false;
    let mut rendered_budget_exceeded = false;
    let mut source_offset = 0usize;
    for grapheme in source.graphemes(true) {
        grapheme_count = grapheme_count.saturating_add(1);
        let (grapheme_bytes, grapheme_scalars, grapheme_changed, has_non_ascii_mapping) =
            transformed_grapheme_metrics(grapheme, transform, source_offset, context_offsets);
        rendered_bytes = rendered_bytes.saturating_add(grapheme_bytes);
        changed |= grapheme_changed;
        requires_crosswalk |= grapheme_bytes != grapheme.len()
            || grapheme_scalars != grapheme.chars().count()
            || has_non_ascii_mapping;
        rendered_budget_exceeded |=
            rendered_bytes > maximum_resource_bytes || rendered_bytes > remaining_collection_bytes;
        if changed && (source_len.is_none() || rendered_budget_exceeded) {
            return TextTransformPreparation::BudgetExceeded;
        }
        source_offset = source_offset.saturating_add(grapheme.len());
    }
    if !changed {
        return TextTransformPreparation::Unchanged;
    }
    if source_len.is_none() || rendered_budget_exceeded {
        return TextTransformPreparation::BudgetExceeded;
    }
    let checkpoint_count = if requires_crosswalk {
        1 + grapheme_count / TEXT_TRANSFORM_CHECKPOINT_GRAPHEMES
    } else {
        0
    };
    let Some(checkpoint_bytes) =
        checkpoint_count.checked_mul(std::mem::size_of::<TextTransformCheckpoint>())
    else {
        return TextTransformPreparation::BudgetExceeded;
    };
    if checkpoint_bytes > remaining_crosswalk_bytes {
        return TextTransformPreparation::BudgetExceeded;
    }

    let mut rendered = String::with_capacity(rendered_bytes);
    let mut crosswalk = Vec::with_capacity(checkpoint_count);
    if requires_crosswalk {
        crosswalk.push(TextTransformCheckpoint {
            source_offset: 0,
            rendered_offset: 0,
        });
    }
    let mut source_offset = 0usize;
    for (index, grapheme) in source.graphemes(true).enumerate() {
        append_transformed_grapheme(
            grapheme,
            transform,
            source,
            source_offset,
            final_sigma_context,
            context_offsets,
            &mut rendered,
        );
        let Some(next_source_offset) = source_offset.checked_add(grapheme.len()) else {
            return TextTransformPreparation::BudgetExceeded;
        };
        source_offset = next_source_offset;
        if requires_crosswalk && (index + 1) % TEXT_TRANSFORM_CHECKPOINT_GRAPHEMES == 0 {
            let (Some(source_offset), Ok(rendered_offset)) = (
                u32::try_from(source_offset).ok(),
                u32::try_from(rendered.len()),
            ) else {
                return TextTransformPreparation::BudgetExceeded;
            };
            crosswalk.push(TextTransformCheckpoint {
                source_offset,
                rendered_offset,
            });
        }
    }
    if rendered.len() != rendered_bytes || Some(source_offset) != source_len.map(|len| len as usize)
    {
        return TextTransformPreparation::BudgetExceeded;
    }
    TextTransformPreparation::Ready(Arc::from(rendered), crosswalk.into())
}

fn map_rendered_range_to_source(
    source: &str,
    rendered: &str,
    crosswalk: &[TextTransformCheckpoint],
    transform: TextTransformKind,
    context_offsets: &[u32],
    range: TextRange,
) -> Option<TextRange> {
    let start = usize::try_from(range.start).ok()?;
    let end = start.checked_add(usize::try_from(range.len).ok()?)?;
    rendered.get(start..end)?;
    if crosswalk.is_empty() {
        return Some(range);
    }
    if start == end {
        let source_offset =
            source_offset_for_rendered(source, crosswalk, transform, context_offsets, start)?;
        return Some(TextRange {
            start: u32::try_from(source_offset).ok()?,
            len: 0,
        });
    }

    let checkpoint_index =
        crosswalk.partition_point(|checkpoint| checkpoint.rendered_offset as usize <= start);
    let checkpoint = checkpoint_index
        .checked_sub(1)
        .and_then(|index| crosswalk.get(index))
        .copied();
    let source_cursor = checkpoint.map_or(0, |value| value.source_offset as usize);
    let mut rendered_cursor = checkpoint.map_or(0, |value| value.rendered_offset as usize);
    let mut mapped_start = None;
    let mut mapped_end = None;
    let source_base = source_cursor;
    for (relative_start, grapheme) in source[source_base..].grapheme_indices(true) {
        let grapheme_start = source_base + relative_start;
        let grapheme_end = grapheme_start.checked_add(grapheme.len())?;
        let rendered_end = rendered_cursor.checked_add(
            transformed_grapheme_metrics(grapheme, transform, grapheme_start, context_offsets).0,
        )?;
        if rendered_end > start && rendered_cursor < end {
            mapped_start.get_or_insert(grapheme_start);
            mapped_end = Some(grapheme_end);
        }
        rendered_cursor = rendered_end;
        if rendered_cursor >= end {
            break;
        }
    }
    let mapped_start = mapped_start?;
    let mapped_end = mapped_end?;
    Some(TextRange {
        start: u32::try_from(mapped_start).ok()?,
        len: u32::try_from(mapped_end.checked_sub(mapped_start)?).ok()?,
    })
}

fn map_source_range_to_rendered(
    source: &str,
    rendered: &str,
    crosswalk: &[TextTransformCheckpoint],
    transform: TextTransformKind,
    context_offsets: &[u32],
    range: TextRange,
) -> Option<TextRange> {
    let start = usize::try_from(range.start).ok()?;
    let end = start.checked_add(usize::try_from(range.len).ok()?)?;
    source.get(start..end)?;
    if crosswalk.is_empty() {
        return Some(range);
    }
    let rendered_start =
        rendered_offset_for_source(source, crosswalk, transform, context_offsets, start)?;
    let rendered_end =
        rendered_offset_for_source(source, crosswalk, transform, context_offsets, end)?;
    let rendered_range = TextRange {
        start: u32::try_from(rendered_start).ok()?,
        len: u32::try_from(rendered_end.checked_sub(rendered_start)?).ok()?,
    };
    let rendered_start = usize::try_from(rendered_range.start).ok()?;
    let rendered_end = rendered_start.checked_add(rendered_range.len as usize)?;
    rendered.get(rendered_start..rendered_end)?;
    Some(rendered_range)
}

fn source_offset_for_rendered(
    source: &str,
    crosswalk: &[TextTransformCheckpoint],
    transform: TextTransformKind,
    context_offsets: &[u32],
    offset: usize,
) -> Option<usize> {
    let checkpoint_index =
        crosswalk.partition_point(|checkpoint| checkpoint.rendered_offset as usize <= offset);
    let checkpoint = checkpoint_index
        .checked_sub(1)
        .and_then(|index| crosswalk.get(index))
        .copied();
    let mut source_cursor = checkpoint.map_or(0, |value| value.source_offset as usize);
    let mut rendered_cursor = checkpoint.map_or(0, |value| value.rendered_offset as usize);
    if offset == rendered_cursor {
        return Some(source_cursor);
    }
    for grapheme in source[source_cursor..].graphemes(true) {
        let source_end = source_cursor.checked_add(grapheme.len())?;
        let rendered_end = rendered_cursor.checked_add(
            transformed_grapheme_metrics(grapheme, transform, source_cursor, context_offsets).0,
        )?;
        if offset == rendered_end {
            return Some(source_end);
        }
        if offset < rendered_end {
            return None;
        }
        source_cursor = source_end;
        rendered_cursor = rendered_end;
    }
    None
}

fn rendered_offset_for_source(
    source: &str,
    crosswalk: &[TextTransformCheckpoint],
    transform: TextTransformKind,
    context_offsets: &[u32],
    offset: usize,
) -> Option<usize> {
    let checkpoint_index =
        crosswalk.partition_point(|checkpoint| checkpoint.source_offset as usize <= offset);
    let checkpoint = checkpoint_index
        .checked_sub(1)
        .and_then(|index| crosswalk.get(index))
        .copied();
    let mut source_cursor = checkpoint.map_or(0, |value| value.source_offset as usize);
    let mut rendered_cursor = checkpoint.map_or(0, |value| value.rendered_offset as usize);
    if offset == source_cursor {
        return Some(rendered_cursor);
    }
    for grapheme in source[source_cursor..].graphemes(true) {
        let source_end = source_cursor.checked_add(grapheme.len())?;
        rendered_cursor = rendered_cursor.checked_add(
            transformed_grapheme_metrics(grapheme, transform, source_cursor, context_offsets).0,
        )?;
        if offset == source_end {
            return Some(rendered_cursor);
        }
        if offset < source_end {
            return None;
        }
        source_cursor = source_end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::unicode_full_width_data;
    use super::unicode_lowercase_data;
    use super::unicode_titlecase_data;
    use super::{
        CssLineBreakMode, FontFaceId, LetterSpacingMetric, LineBreakContext, LineBreakKind,
        LineBreakMode, LineBreakPlanError, LineBreakWritingSystem, PlannedTextLine,
        ShapedClusterMetric, ShapedGlyph, ShapedRun, ShapedText, SoftHyphenBreakMode,
        SuffixWhitespaceCursor, TextCaseOperation, TextDirection, TextLinePlanScratch,
        TextLineWidths, TextRange,
        TextResourceMemoryStats, TextResourcesBuilder, TextSource, TextTransformOptions,
        TextWrapMode, WordBreakMode, apply_shaped_letter_spacing, full_width_mapping,
        has_soft_wrap_opportunity_at, is_break_spaces_separator, is_keep_all_unit,
        keep_all_fallback_opportunities, line_break_opportunities,
        line_break_opportunities_for_context, line_break_opportunities_for_css_context,
        line_break_opportunities_for_mode, line_break_opportunities_for_modes, lowercase_mapping,
        plan_text_lines, plan_text_lines_with_edge_widths,
        plan_text_lines_with_edge_widths_and_modes, plan_text_lines_with_edge_widths_and_wrap_mode,
        plan_text_lines_with_first_line_width, plan_text_lines_with_letter_spacing,
        plan_text_lines_with_scratch, plan_text_lines_with_widths_and_css_line_break,
        plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens,
        plan_text_lines_with_widths_and_line_break_mode, plan_text_lines_with_widths_and_modes,
    };
    use std::sync::Arc;
    use unicode_segmentation::UnicodeSegmentation;

    #[test]
    fn terminal_anywhere_width_with_long_spaces_preserves_source_and_overflow() {
        let text = format!("x{}y", " ".repeat(2_048));
        let clusters = one_cluster_per_character(&text);
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            &text,
            &clusters,
            TextLineWidths {
                last_line: Some(0.0),
                ..TextLineWidths::uniform(4.0)
            },
            LineBreakContext {
                mode: CssLineBreakMode::Anywhere,
                writing_system: LineBreakWritingSystem::Unknown,
            },
            TextWrapMode::Anywhere,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .expect("cluster-safe terminal wrapping");
        assert_lines_cover_source(&text, lines);
        assert!(lines.last().is_some_and(|line| line.overflows));
    }

    #[test]
    fn suffix_whitespace_cursor_matches_direct_trimming_across_pass_restarts() {
        let long = format!("x{}y   ", " ".repeat(2_048));
        for text in ["", "x y", " x   y  ", "\t\nα  β\r\n", long.as_str()] {
            let starts = text
                .char_indices()
                .map(|(start, _)| start)
                .chain(std::iter::once(text.len()))
                .collect::<Vec<_>>();
            let mut cursor = SuffixWhitespaceCursor::default();
            for start in starts
                .iter()
                .copied()
                .chain(starts.iter().rev().copied())
                .chain(starts.iter().copied())
            {
                let remaining = &text[start..];
                let expected = start
                    + remaining.len()
                    - remaining
                        .trim_start_matches(super::is_collapsible_line_edge_whitespace)
                        .len();
                assert_eq!(cursor.visible_start(text, start), expected);
            }
        }
    }

    fn one_cluster_per_character(text: &str) -> Vec<ShapedClusterMetric> {
        text.char_indices()
            .map(|(start, character)| ShapedClusterMetric {
                range: TextRange {
                    start: start as u32,
                    len: character.len_utf8() as u32,
                },
                advance: 1.0,
            })
            .collect()
    }

    fn assert_lines_cover_source(text: &str, lines: &[PlannedTextLine]) {
        let mut next = 0usize;
        let mut covered = vec![false; text.len()];
        for line in lines {
            let start = line.range.start as usize;
            let end = start + line.range.len as usize;
            assert_eq!(start, next);
            assert!(text.is_char_boundary(start));
            assert!(text.is_char_boundary(end));
            for byte in &mut covered[start..end] {
                assert!(!*byte);
                *byte = true;
            }
            next = end;
        }
        assert_eq!(next, text.len());
        assert!(covered.into_iter().all(|byte| byte));
    }

    #[test]
    fn shaped_glyph_storage_is_24_bytes() {
        assert_eq!(std::mem::size_of::<ShapedGlyph>(), 24);
    }

    #[test]
    fn source_ids_resolve_and_resource_storage_is_observable() {
        let mut builder = TextResourcesBuilder::default();
        let first = builder.push("hello").unwrap();
        let second = builder.push("世界").unwrap();
        let resources = builder.finish();

        assert_eq!(resources.source(first), Some("hello"));
        assert_eq!(resources.source(second), Some("世界"));
        let stats = resources.stats();
        assert_eq!(stats.resource_count, 2);
        assert_eq!(stats.source_bytes, "hello".len() + "世界".len());
        assert!(stats.source_capacity_bytes >= stats.source_bytes);
        assert_eq!(stats.shaped_text_count, 0);
        assert_eq!(stats.shaped_glyph_count, 0);
        let memory = resources.memory_stats();
        assert_eq!(
            memory.source_table_capacity_bytes,
            2 * std::mem::size_of::<TextSource>()
        );
        assert!(memory.source_string_capacity_bytes >= stats.source_bytes);
        assert_eq!(memory.shaped_text_table_capacity_bytes, 0);
    }

    #[test]
    fn shared_text_sources_retain_their_external_owner() {
        let owner: Arc<str> = Arc::from("complete display source");
        let mut builder = TextResourcesBuilder::default();
        let source = builder.push_shared(Arc::clone(&owner)).unwrap();
        let resources = builder.finish();

        assert_eq!(Arc::strong_count(&owner), 2);
        assert_eq!(resources.source(source), Some("complete display source"));
        assert_eq!(
            resources.memory_stats(),
            TextResourceMemoryStats {
                source_table_capacity_bytes: std::mem::size_of::<TextSource>(),
                source_string_capacity_bytes: "complete display source".len(),
                shared_source_bytes: "complete display source".len(),
                ..TextResourceMemoryStats::default()
            }
        );
    }

    #[test]
    fn transformed_sources_map_expansions_and_account_crosswalk_bytes() {
        let original: Arc<str> = Arc::from("aßﬀé");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_uppercase_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("ASSFFÉ"));
        let resources = builder.finish();

        assert_eq!(resources.source(source), Some("aßﬀé"));
        assert_eq!(resources.rendered_source(source), Some("ASSFFÉ"));
        assert_eq!(resources.stats().source_bytes, "aßﬀé".len());
        assert_eq!(resources.stats().rendered_source_bytes, "ASSFFÉ".len());
        assert!(resources.stats().crosswalk_checkpoint_count >= 1);
        let memory = resources.memory_stats();
        assert_eq!(memory.source_string_capacity_bytes, "aßﬀé".len());
        assert_eq!(memory.rendered_source_capacity_bytes, "ASSFFÉ".len());
        assert_eq!(memory.shared_source_bytes, "aßﬀé".len());
        assert_eq!(
            memory.crosswalk_capacity_bytes,
            resources.stats().crosswalk_bytes
        );
        assert!(memory.accounted_bytes() >= "aßﬀéASSFFÉ".len());
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 1, len: 1 }),
            Some(TextRange { start: 1, len: 2 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 2, len: 1 }),
            Some(TextRange { start: 1, len: 2 })
        );
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 3, len: 3 }),
            Some(TextRange { start: 3, len: 2 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 3, len: 2 }),
            Some(TextRange { start: 3, len: 3 })
        );
    }

    #[test]
    fn ascii_full_width_mapping_preserves_source_ranges_and_non_ascii() {
        let original: Arc<str> = Arc::from(" !~Ａé");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_full_width_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some(" ！～Ａé"));
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some(" !~Ａé"));
        assert_eq!(resources.rendered_source(source), Some(" ！～Ａé"));
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 1, len: 3 }),
            Some(TextRange { start: 1, len: 1 })
        );
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 1, len: 1 }),
            Some(TextRange { start: 1, len: 3 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 4, len: 3 }),
            Some(TextRange { start: 2, len: 1 })
        );
        assert_eq!(resources.stats().rendered_source_bytes, " ！～Ａé".len());
    }

    #[test]
    fn ascii_full_width_maps_every_printable_ascii_character() {
        let source: String = (0x21..=0x7e)
            .map(|code_point| char::from_u32(code_point).unwrap())
            .collect();
        let expected: String = (0xff01..=0xff5e)
            .map(|code_point| char::from_u32(code_point).unwrap())
            .collect();
        let mut builder = TextResourcesBuilder::default();
        let (_, rendered) = builder.push_full_width_shared(Arc::from(source)).unwrap();

        assert_eq!(rendered.as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn unicode_full_width_table_is_sorted_and_pinned_to_generated_mappings() {
        let mappings = unicode_full_width_data::UNICODE_17_FULL_WIDTH;
        assert_eq!(mappings.len(), 131);
        assert!(mappings.iter().all(|(source, _)| *source >= 0x80));
        assert!(mappings.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(mappings.iter().all(|(source, expected)| {
            char::from_u32(*source)
                .is_some_and(|source| full_width_mapping(source) == Some(*expected))
        }));
        assert_eq!(full_width_mapping('ﾡ'), Some('ㄱ'));
        assert_eq!(full_width_mapping('￨'), Some('│'));
        assert_eq!(full_width_mapping('Ａ'), None);
        assert_eq!(full_width_mapping(' '), None);
    }

    #[test]
    fn preserved_full_width_spaces_map_and_keep_source_ranges() {
        let original: Arc<str> = Arc::from("A B");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_full_width_preserved_spaces_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("Ａ\u{3000}Ｂ"));
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some("A B"));
        assert_eq!(resources.rendered_source(source), Some("Ａ\u{3000}Ｂ"));
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 1, len: 1 }),
            Some(TextRange { start: 3, len: 3 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 3, len: 3 }),
            Some(TextRange { start: 1, len: 1 })
        );
    }

    #[test]
    fn preserved_full_width_space_budget_exhaustion_keeps_the_original_source() {
        let original: Arc<str> = Arc::from(" ");
        let mut rendered_limited = TextResourcesBuilder {
            rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = rendered_limited
            .push_full_width_preserved_spaces_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(rendered_limited.rendered_source(source), Some(" "));

        let mut crosswalk_limited = TextResourcesBuilder {
            crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = crosswalk_limited
            .push_full_width_preserved_spaces_shared(original)
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(crosswalk_limited.rendered_source(source), Some(" "));
    }

    #[test]
    fn unicode_full_width_mappings_preserve_source_ranges() {
        let original: Arc<str> = Arc::from("¢ｶﾞ￨é Ａ");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_full_width_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("￠カ\u{3099}│é Ａ"));
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some("¢ｶﾞ￨é Ａ"));
        assert_eq!(resources.rendered_source(source), Some("￠カ\u{3099}│é Ａ"));
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 0, len: 2 }),
            Some(TextRange { start: 0, len: 3 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 6, len: 3 }),
            Some(TextRange { start: 2, len: 6 })
        );
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 2, len: 6 }),
            Some(TextRange { start: 3, len: 6 })
        );
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 14, len: 3 }),
            Some(TextRange { start: 15, len: 3 })
        );
    }

    #[test]
    fn full_size_kana_matches_the_css_text_mapping_and_preserves_byte_ranges() {
        const EXPECTED: &[(u32, u32)] = &[
            (0x3041, 0x3042),
            (0x3043, 0x3044),
            (0x3045, 0x3046),
            (0x3047, 0x3048),
            (0x3049, 0x304a),
            (0x3063, 0x3064),
            (0x3083, 0x3084),
            (0x3085, 0x3086),
            (0x3087, 0x3088),
            (0x308e, 0x308f),
            (0x3095, 0x304b),
            (0x3096, 0x3051),
            (0x30a1, 0x30a2),
            (0x30a3, 0x30a4),
            (0x30a5, 0x30a6),
            (0x30a7, 0x30a8),
            (0x30a9, 0x30aa),
            (0x30c3, 0x30c4),
            (0x30e3, 0x30e4),
            (0x30e5, 0x30e6),
            (0x30e7, 0x30e8),
            (0x30ee, 0x30ef),
            (0x30f5, 0x30ab),
            (0x30f6, 0x30b1),
            (0x31f0, 0x30af),
            (0x31f1, 0x30b7),
            (0x31f2, 0x30b9),
            (0x31f3, 0x30c8),
            (0x31f4, 0x30cc),
            (0x31f5, 0x30cf),
            (0x31f6, 0x30d2),
            (0x31f7, 0x30d5),
            (0x31f8, 0x30d8),
            (0x31f9, 0x30db),
            (0x31fa, 0x30e0),
            (0x31fb, 0x30e9),
            (0x31fc, 0x30ea),
            (0x31fd, 0x30eb),
            (0x31fe, 0x30ec),
            (0x31ff, 0x30ed),
            (0xff67, 0xff71),
            (0xff68, 0xff72),
            (0xff69, 0xff73),
            (0xff6a, 0xff74),
            (0xff6b, 0xff75),
            (0xff6c, 0xff94),
            (0xff6d, 0xff95),
            (0xff6e, 0xff96),
            (0xff6f, 0xff82),
            (0x1b132, 0x3053),
            (0x1b150, 0x3090),
            (0x1b151, 0x3091),
            (0x1b152, 0x3092),
            (0x1b155, 0x30b3),
            (0x1b164, 0x30f0),
            (0x1b165, 0x30f1),
            (0x1b166, 0x30f2),
            (0x1b167, 0x30f3),
        ];
        let original: Arc<str> = Arc::from("ぁ𛄲ア𛅕!ｧ");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_full_size_kana_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(
            super::unicode_full_size_kana_data::CSS_TEXT_LEVEL_3_FULL_SIZE_KANA,
            EXPECTED
        );
        assert_eq!(EXPECTED.len(), 58);
        assert!(EXPECTED.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(rendered.as_deref(), Some("あこアコ!ｱ"));
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some("ぁ𛄲ア𛅕!ｧ"));
        assert_eq!(resources.rendered_source(source), Some("あこアコ!ｱ"));
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 3, len: 4 }),
            Some(TextRange { start: 3, len: 3 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 3, len: 3 }),
            Some(TextRange { start: 3, len: 4 })
        );
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 10, len: 4 }),
            Some(TextRange { start: 9, len: 3 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 9, len: 3 }),
            Some(TextRange { start: 10, len: 4 })
        );
        assert_eq!(super::full_size_kana_mapping('ア'), None);
        assert_eq!(super::full_size_kana_mapping('ゕ'), Some('か'));
        assert_eq!(super::full_size_kana_mapping('ㇿ'), Some('ロ'));
        assert_eq!(super::full_size_kana_mapping('ｬ'), Some('ﾔ'));
        assert_eq!(super::full_size_kana_mapping('A'), None);
    }

    #[test]
    fn combined_full_width_and_full_size_kana_applies_spec_order_and_maps_ranges() {
        let original: Arc<str> = Arc::from("ｧァ𛄲 A");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_full_width_full_size_kana_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("アアこ Ａ"));
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some("ｧァ𛄲 A"));
        assert_eq!(resources.rendered_source(source), Some("アアこ Ａ"));
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 0, len: 3 }),
            Some(TextRange { start: 0, len: 3 })
        );
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 6, len: 4 }),
            Some(TextRange { start: 6, len: 3 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 6, len: 3 }),
            Some(TextRange { start: 6, len: 4 })
        );
    }

    #[test]
    fn combined_preserved_full_width_space_maps_after_the_first_transform_phase() {
        let mut builder = TextResourcesBuilder::default();
        let (_, rendered) = builder
            .push_full_width_full_size_kana_preserved_spaces_shared(Arc::from("ｧ A"))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("ア　Ａ"));
    }

    #[test]
    fn combined_transform_budget_exhaustion_keeps_original_source() {
        let original: Arc<str> = Arc::from("𛄲");
        let mut builder = TextResourcesBuilder {
            crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = builder
            .push_full_width_full_size_kana_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(builder.rendered_source(source), Some("𛄲"));

        let mut rendered_limited = TextResourcesBuilder {
            rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = rendered_limited
            .push_full_width_full_size_kana_shared(Arc::from("ｧ"))
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(rendered_limited.rendered_source(source), Some("ｧ"));
    }

    #[test]
    fn supplementary_full_size_kana_mappings_keep_each_source_range() {
        const EXPECTED: &[(u32, u32)] = &[
            (0x1b132, 0x3053),
            (0x1b150, 0x3090),
            (0x1b151, 0x3091),
            (0x1b152, 0x3092),
            (0x1b155, 0x30b3),
            (0x1b164, 0x30f0),
            (0x1b165, 0x30f1),
            (0x1b166, 0x30f2),
            (0x1b167, 0x30f3),
        ];
        let original: Arc<str> = Arc::from(
            EXPECTED
                .iter()
                .map(|(source, _)| char::from_u32(*source).unwrap())
                .collect::<String>(),
        );
        let expected: String = EXPECTED
            .iter()
            .map(|(_, rendered)| char::from_u32(*rendered).unwrap())
            .collect();
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_full_size_kana_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some(expected.as_str()));
        let resources = builder.finish();
        for (index, _) in EXPECTED.iter().enumerate() {
            let source_range = TextRange {
                start: u32::try_from(index * 4).unwrap(),
                len: 4,
            };
            let rendered_range = TextRange {
                start: u32::try_from(index * 3).unwrap(),
                len: 3,
            };
            assert_eq!(
                resources.rendered_range_for_source(source, source_range),
                Some(rendered_range)
            );
            assert_eq!(
                resources.source_range_for_rendered(source, rendered_range),
                Some(source_range)
            );
        }
    }

    #[test]
    fn full_size_kana_crosswalk_budget_exhaustion_keeps_the_original_source() {
        let original: Arc<str> = Arc::from("𛄲");
        let mut crosswalk_limited = TextResourcesBuilder {
            crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = crosswalk_limited
            .push_full_size_kana_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(crosswalk_limited.rendered_source(source), Some("𛄲"));
    }

    #[test]
    fn unicode_full_width_budget_exhaustion_keeps_the_original_source() {
        let original: Arc<str> = Arc::from("¢");
        let mut rendered_limited = TextResourcesBuilder {
            rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = rendered_limited
            .push_full_width_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(rendered_limited.rendered_source(source), Some("¢"));

        let mut crosswalk_limited = TextResourcesBuilder {
            crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = crosswalk_limited.push_full_width_shared(original).unwrap();

        assert_eq!(rendered, None);
        assert_eq!(crosswalk_limited.rendered_source(source), Some("¢"));
    }

    #[test]
    fn ascii_full_width_budget_exhaustion_keeps_the_original_source() {
        let original: Arc<str> = Arc::from("Acrolium 2026!");
        let mut crosswalk_limited = TextResourcesBuilder {
            crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = crosswalk_limited
            .push_full_width_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(
            crosswalk_limited.rendered_source(source),
            Some("Acrolium 2026!")
        );

        let mut rendered_limited = TextResourcesBuilder {
            rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (source, rendered) = rendered_limited
            .push_full_width_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered, None);
        assert_eq!(
            rendered_limited.rendered_source(source),
            Some("Acrolium 2026!")
        );
    }

    #[test]
    fn uppercase_non_ascii_mapping_keeps_changed_grapheme_boundaries_mapped() {
        let original: Arc<str> = Arc::from("α\u{0345}");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_uppercase_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("ΑΙ"));
        assert_eq!(original.len(), "ΑΙ".len());
        assert_eq!(original.chars().count(), "ΑΙ".chars().count());
        assert_eq!(original.graphemes(true).count(), 1);
        assert_eq!("ΑΙ".graphemes(true).count(), 2);
        assert!(builder.has_crosswalk(source));
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 0, len: 2 }),
            Some(TextRange { start: 0, len: 4 })
        );
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 2, len: 2 }),
            Some(TextRange { start: 0, len: 4 })
        );
        assert_eq!(
            builder.rendered_range_for_source(source, TextRange { start: 0, len: 4 }),
            Some(TextRange { start: 0, len: 4 })
        );
        let resources = builder.finish();
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 0, len: 4 }),
            Some(TextRange { start: 0, len: 4 })
        );
    }

    #[test]
    fn context_offsets_apply_titlecase_before_full_width_and_keep_source_ranges() {
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_text_transform_shared_with_capitalization_offsets(
                Arc::from("ßeta ﬃle"),
                TextTransformOptions::new(TextCaseOperation::None, true, false, true)
                    .with_capitalize(true),
                super::FinalSigmaContext::default(),
                &[0, 6],
            )
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("Ｓｓｅｔａ　Ｆｆｉｌｅ"));
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some("ßeta ﬃle"));
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 0, len: 2 }),
            Some(TextRange { start: 0, len: 6 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 0, len: 6 }),
            Some(TextRange { start: 0, len: 2 })
        );
    }

    #[test]
    fn turkic_uppercase_and_capitalize_use_dotted_i_without_changing_default_lowercase() {
        let mut builder = TextResourcesBuilder::default();
        let turkic = TextTransformOptions::new(TextCaseOperation::Uppercase, false, false, false)
            .with_turkic_case_mapping(true);
        let (turkic_uppercase_source, turkic_uppercase) = builder
            .push_text_transform_shared(Arc::from("iIı"), turkic)
            .unwrap();
        assert_eq!(turkic_uppercase.as_deref(), Some("İII"));
        assert_eq!(
            builder.source_range_for_rendered(
                turkic_uppercase_source,
                super::TextRange { start: 0, len: 2 }
            ),
            Some(super::TextRange { start: 0, len: 1 })
        );

        let (_, default_uppercase) = builder
            .push_text_transform_shared(
                Arc::from("iIı"),
                TextTransformOptions::new(TextCaseOperation::Uppercase, false, false, false),
            )
            .unwrap();
        assert_eq!(default_uppercase.as_deref(), Some("III"));

        let (_, turkic_capitalize) = builder
            .push_text_transform_shared_with_context_offsets(
                Arc::from("istanbul izmir"),
                TextTransformOptions::default()
                    .with_capitalize(true)
                    .with_turkic_case_mapping(true),
                super::FinalSigmaContext::default(),
                &[0, 9],
            )
            .unwrap();
        assert_eq!(turkic_capitalize.as_deref(), Some("İstanbul İzmir"));

        let (_, turkic_lowercase) = builder
            .push_text_transform_shared(
                Arc::from("Iİ"),
                TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false)
                    .with_turkic_case_mapping(true),
            )
            .unwrap();
        assert_eq!(turkic_lowercase.as_deref(), Some("ıi"));

        let (_, turkic_lowercase_nonblocking_mark) = builder
            .push_text_transform_shared(
                Arc::from("I\u{0323}\u{0307}"),
                TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false)
                    .with_turkic_case_mapping(true),
            )
            .unwrap();
        assert_eq!(
            turkic_lowercase_nonblocking_mark.as_deref(),
            Some("i\u{0323}")
        );

        let (_, turkic_lowercase_blocking_mark) = builder
            .push_text_transform_shared(
                Arc::from("I\u{0301}\u{0307}"),
                TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false)
                    .with_turkic_case_mapping(true),
            )
            .unwrap();
        assert_eq!(
            turkic_lowercase_blocking_mark.as_deref(),
            Some("ı\u{0301}\u{0307}")
        );

        let (_, turkic_lowercase_full_width) = builder
            .push_text_transform_shared(
                Arc::from("Iİ"),
                TextTransformOptions::new(TextCaseOperation::Lowercase, true, false, false)
                    .with_turkic_case_mapping(true),
            )
            .unwrap();
        assert_eq!(turkic_lowercase_full_width.as_deref(), Some("ıｉ"));

        let (_, default_lowercase) = builder
            .push_text_transform_shared(
                Arc::from("Iİ"),
                TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false),
            )
            .unwrap();
        assert_eq!(default_lowercase.as_deref(), Some("ii\u{307}"));

        let resources = builder.finish();
        assert_eq!(
            resources.rendered_range_for_source(
                turkic_uppercase_source,
                super::TextRange { start: 0, len: 1 }
            ),
            Some(super::TextRange { start: 0, len: 2 })
        );
    }

    #[test]
    fn context_offsets_reject_unordered_nonletter_and_out_of_range_offsets() {
        let mut builder = TextResourcesBuilder::default();
        let options = TextTransformOptions::default().with_capitalize(true);
        for offsets in [&[2, 0][..], &[1][..], &[4][..]] {
            assert!(
                builder
                    .push_text_transform_shared_with_context_offsets(
                        Arc::from("a b"),
                        options,
                        super::FinalSigmaContext::default(),
                        offsets,
                    )
                    .is_err()
            );
        }
    }

    #[test]
    fn turkic_lowercase_context_offsets_validate_targets_and_map_ranges() {
        let mut builder = TextResourcesBuilder::default();
        let transform =
            TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false)
                .with_turkic_case_mapping(true);
        let (source, rendered) = builder
            .push_text_transform_shared_with_context_offsets(
                Arc::from("I\u{0323}\u{0307}"),
                transform,
                super::FinalSigmaContext::default(),
                &[3],
            )
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("i\u{0323}"));
        assert_eq!(
            builder.source_range_for_rendered(source, super::TextRange { start: 0, len: 3 }),
            Some(super::TextRange { start: 0, len: 5 })
        );
        assert!(
            builder
                .push_text_transform_shared_with_context_offsets(
                    Arc::from("I\u{0323}\u{0307}"),
                    transform,
                    super::FinalSigmaContext::default(),
                    &[0, 1],
                )
                .is_err()
        );
    }

    #[test]
    fn turkic_after_i_context_stops_at_the_first_dot_above() {
        let mut builder = TextResourcesBuilder::default();
        let (_, rendered) = builder
            .push_text_transform_shared(
                Arc::from("I\u{0307}\u{0307}"),
                TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false)
                    .with_turkic_case_mapping(true),
            )
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("i\u{0307}"));
    }

    #[test]
    fn unicode_titlecase_override_table_is_sorted_and_covers_special_mappings() {
        let overrides = unicode_titlecase_data::UNICODE_17_TITLECASE_OVERRIDES;

        assert!(overrides.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(super::titlecase_mapping('ß'), Some("Ss"));
        assert_eq!(super::titlecase_mapping('ǆ'), Some("ǅ"));
        assert_eq!(super::titlecase_mapping('ﬃ'), Some("Ffi"));
        assert_eq!(super::titlecase_mapping('a'), Some("A"));
    }

    #[test]
    fn capitalization_uses_pinned_unicode_17_letter_and_lowercase_properties() {
        assert!(super::is_unicode_17_typographic_letter('ǅ'));
        assert!(!super::is_unicode_17_lowercase('ǅ'));
        assert!(super::is_unicode_17_typographic_letter('ª'));
        assert!(super::is_unicode_17_lowercase('ª'));
        assert!(super::is_unicode_17_typographic_letter('1'));
        assert!(super::is_unicode_17_alphabetic('\u{345}'));
        assert!(!super::is_unicode_17_typographic_letter('\u{345}'));
        assert!(super::is_unicode_17_lowercase('a'));
        assert!(!super::is_unicode_17_lowercase('A'));
    }

    #[test]
    fn lowercase_uses_unicode_17_mappings_and_final_sigma_context() {
        let source: Arc<str> = Arc::from("ABC İ ΟΣ ΟΣ\u{301} ΟΣ\u{301}Α ΟΣ\u{0345}");
        let mut builder = TextResourcesBuilder::default();
        let (id, rendered) = builder.push_lowercase_shared(Arc::clone(&source)).unwrap();

        assert_eq!(
            rendered.as_deref(),
            Some("abc i\u{307} ος ος\u{301} οσ\u{301}α ος\u{0345}")
        );
        let resources = builder.finish();
        assert_eq!(resources.source(id), Some(source.as_ref()));
        assert_eq!(
            resources.rendered_source(id),
            Some("abc i\u{307} ος ος\u{301} οσ\u{301}α ος\u{0345}")
        );
    }

    #[test]
    fn lowercase_expansion_maps_source_ranges_and_accounts_crosswalk_bytes() {
        let original: Arc<str> = Arc::from("İ");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_lowercase_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("i\u{307}"));
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some("İ"));
        assert_eq!(resources.rendered_source(source), Some("i\u{307}"));
        assert_eq!(resources.stats().crosswalk_checkpoint_count, 1);
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 0, len: 2 }),
            Some(TextRange { start: 0, len: 3 })
        );
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 0, len: 3 }),
            Some(TextRange { start: 0, len: 2 })
        );
        assert_eq!(
            resources.memory_stats().crosswalk_capacity_bytes,
            resources.stats().crosswalk_bytes
        );
    }

    #[test]
    fn fallback_to_source_releases_transformed_rendering_and_crosswalk() {
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder.push_lowercase_shared(Arc::from("İ")).unwrap();

        assert_eq!(rendered.as_deref(), Some("i\u{307}"));
        assert!(builder.rendered_source_bytes > 0);
        assert!(builder.crosswalk_bytes > 0);

        assert_eq!(builder.fallback_to_source(source).as_deref(), Some("İ"));
        assert_eq!(builder.sources[source.index()].as_str(), "İ");
        assert_eq!(builder.rendered_source(source), Some("İ"));
        assert_eq!(builder.rendered_source_bytes, 0);
        assert_eq!(builder.crosswalk_bytes, 0);
    }

    #[test]
    fn lowercase_budget_exhaustion_keeps_the_original_source() {
        for limited in [
            TextResourcesBuilder {
                rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
                ..TextResourcesBuilder::default()
            },
            TextResourcesBuilder {
                crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
                ..TextResourcesBuilder::default()
            },
        ] {
            let mut builder = limited;
            let (source, rendered) = builder.push_lowercase_shared(Arc::from("İ")).unwrap();

            assert_eq!(rendered, None);
            assert_eq!(builder.rendered_source(source), Some("İ"));
        }
    }

    #[test]
    fn transform_budget_fallback_is_deterministic_and_counted_only_when_needed() {
        let original: Arc<str> = Arc::from("İ");
        let mut builder = TextResourcesBuilder {
            rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };

        let (source, rendered) = builder
            .push_lowercase_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered, None);
        assert_eq!(builder.rendered_source(source), Some("İ"));
        assert_eq!(builder.transform_budget_fallback_count, 1);

        let (unchanged_source, unchanged_rendering) =
            builder.push_lowercase_shared(Arc::from("abc")).unwrap();
        assert_eq!(unchanged_rendering, None);
        assert_eq!(builder.rendered_source(unchanged_source), Some("abc"));
        assert_eq!(builder.transform_budget_fallback_count, 1);

        let resources = builder.finish();
        let stats = resources.stats();
        assert_eq!(resources.transform_budget_fallback_count(), 1);
        assert!(resources.transform_budget_fallback_count() <= stats.resource_count);
    }

    #[test]
    fn lowercase_full_width_composes_source_sigma_expansions_and_preserved_spaces() {
        let original: Arc<str> = Arc::from("ΟΣ\u{301} ΟΣΑ İ A");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_lowercase_full_width_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("ος\u{301} οσα ｉ\u{307} ａ"));
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 2, len: 2 }),
            Some(TextRange { start: 2, len: 4 })
        );
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 14, len: 5 }),
            Some(TextRange { start: 14, len: 2 })
        );
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some(original.as_ref()));
        assert_eq!(
            resources.rendered_source(source),
            Some("ος\u{301} οσα ｉ\u{307} ａ")
        );

        let mut preserved_builder = TextResourcesBuilder::default();
        let (preserved_source, preserved_rendered) = preserved_builder
            .push_lowercase_full_width_preserved_spaces_shared(original)
            .unwrap();

        assert_eq!(
            preserved_rendered.as_deref(),
            Some("ος\u{301}\u{3000}οσα\u{3000}ｉ\u{307}\u{3000}ａ")
        );
        assert_eq!(
            preserved_builder
                .source_range_for_rendered(preserved_source, TextRange { start: 18, len: 5 }),
            Some(TextRange { start: 14, len: 2 })
        );
        let preserved_resources = preserved_builder.finish();
        assert_eq!(
            preserved_resources.rendered_source(preserved_source),
            Some("ος\u{301}\u{3000}οσα\u{3000}ｉ\u{307}\u{3000}ａ")
        );
    }

    #[test]
    fn final_sigma_context_scanner_handles_cased_and_case_ignorable_overlap() {
        let mut preceding = super::FinalSigmaContextScanner::default();
        preceding.advance_text("Ο\u{345}");
        assert!(preceding.state());
        preceding.advance_text("!");
        assert!(!preceding.state());

        let mut only_case_ignorable = super::FinalSigmaContextScanner::default();
        only_case_ignorable.advance_text("\u{345}");
        assert!(!only_case_ignorable.state());

        let mut following = super::FinalSigmaContextScanner::default();
        for character in "\u{345}Α".chars().rev() {
            following.advance_character(character);
        }
        assert!(following.state());
        following.advance_character('!');
        assert!(!following.state());

        let mut only_following_case_ignorable = super::FinalSigmaContextScanner::default();
        only_following_case_ignorable.advance_character('\u{345}');
        assert!(!only_following_case_ignorable.state());
    }

    #[test]
    fn final_sigma_transform_uses_external_context_only_at_resource_edges() {
        let transform =
            TextTransformOptions::new(TextCaseOperation::Lowercase, false, false, false);
        for (source, context, expected) in [
            ("Σ", super::FinalSigmaContext::new(true, false), "ς"),
            ("Σ", super::FinalSigmaContext::new(false, true), "σ"),
            ("Σ", super::FinalSigmaContext::new(true, true), "σ"),
            (
                "\u{301}Σ",
                super::FinalSigmaContext::new(true, false),
                "\u{301}ς",
            ),
            (
                "Σ\u{301}",
                super::FinalSigmaContext::new(false, true),
                "σ\u{301}",
            ),
            (" Σ", super::FinalSigmaContext::new(true, false), " σ"),
            ("Σ ", super::FinalSigmaContext::new(true, true), "ς "),
        ] {
            let mut builder = TextResourcesBuilder::default();
            let (resource, rendered) = builder
                .push_text_transform_shared_with_final_sigma_context(
                    Arc::from(source),
                    transform,
                    context,
                )
                .unwrap();

            assert_eq!(rendered.as_deref(), Some(expected));
            assert_eq!(builder.rendered_source(resource), Some(expected));
        }

        let mut local_context_wins = TextResourcesBuilder::default();
        let (resource, rendered) = local_context_wins
            .push_text_transform_shared_with_final_sigma_context(
                Arc::from("ΟΣΑ"),
                transform,
                super::FinalSigmaContext::new(false, false),
            )
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("οσα"));
        assert_eq!(local_context_wins.rendered_source(resource), Some("οσα"));
    }

    #[test]
    fn lowercase_full_width_budget_exhaustion_keeps_the_original_source() {
        for limited in [
            TextResourcesBuilder {
                rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
                ..TextResourcesBuilder::default()
            },
            TextResourcesBuilder {
                crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
                ..TextResourcesBuilder::default()
            },
        ] {
            let mut builder = limited;
            let (source, rendered) = builder
                .push_lowercase_full_width_shared(Arc::from("İ"))
                .unwrap();

            assert_eq!(rendered, None);
            assert_eq!(builder.rendered_source(source), Some("İ"));
        }
    }

    #[test]
    fn lowercase_full_size_kana_maps_after_source_casing_and_preserves_ranges() {
        let original: Arc<str> = Arc::from("ΟΣ\u{301} İ ぁｧ");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_lowercase_full_size_kana_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("ος\u{301} i\u{307} あｱ"));
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 7, len: 3 }),
            Some(TextRange { start: 7, len: 2 })
        );
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 11, len: 3 }),
            Some(TextRange { start: 10, len: 3 })
        );
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some(original.as_ref()));
        assert_eq!(
            resources.rendered_source(source),
            Some("ος\u{301} i\u{307} あｱ")
        );
    }

    #[test]
    fn generic_transform_pipeline_composes_case_width_and_kana_with_source_ranges() {
        let original: Arc<str> = Arc::from("A ぁ");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_text_transform_shared(
                Arc::clone(&original),
                TextTransformOptions::new(TextCaseOperation::Lowercase, true, true, true),
            )
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("ａ　あ"));
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 6, len: 3 }),
            Some(TextRange { start: 2, len: 3 })
        );
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some(original.as_ref()));
        assert_eq!(resources.rendered_source(source), Some("ａ　あ"));
        assert_eq!(
            resources.rendered_range_for_source(source, TextRange { start: 0, len: 1 }),
            Some(TextRange { start: 0, len: 3 })
        );
    }

    #[test]
    fn lowercase_full_size_kana_budget_exhaustion_keeps_the_original_source() {
        for limited in [
            TextResourcesBuilder {
                rendered_source_bytes: super::MAX_RENDERED_TEXT_BYTES_PER_COLLECTION,
                ..TextResourcesBuilder::default()
            },
            TextResourcesBuilder {
                crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
                ..TextResourcesBuilder::default()
            },
        ] {
            let mut builder = limited;
            let (source, rendered) = builder
                .push_lowercase_full_size_kana_shared(Arc::from("ぁ"))
                .unwrap();

            assert_eq!(rendered, None);
            assert_eq!(builder.rendered_source(source), Some("ぁ"));
        }
    }

    #[test]
    fn unicode_lowercase_table_is_sorted_and_matches_unicode_17_scalar_lowercase() {
        let mappings = unicode_lowercase_data::UNICODE_17_LOWERCASE;
        assert!(mappings.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(mappings.iter().all(|(code_point, expected)| {
            char::from_u32(*code_point)
                .is_some_and(|character| character.to_lowercase().collect::<String>() == *expected)
        }));
        assert_eq!(lowercase_mapping('İ'), Some("i\u{307}"));
        assert_eq!(lowercase_mapping('Σ'), Some("σ"));
        assert_eq!(lowercase_mapping('a'), None);
    }

    #[test]
    fn transformed_sources_validate_unicode_17_uppercase_mappings() {
        let mut builder = TextResourcesBuilder::default();
        assert!(
            builder
                .push_validated_uppercase_shared(Arc::from("aß"), Arc::from("AS"))
                .is_err()
        );
        assert!(
            builder
                .push_validated_uppercase_shared(Arc::from("ﬀ"), Arc::from("FF"))
                .is_ok()
        );
    }

    #[test]
    fn uppercase_crosswalk_uses_bounded_sparse_checkpoints() {
        let original: Arc<str> = Arc::from(format!("{}ß{}", "a".repeat(64), "b".repeat(64)));
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_uppercase_shared(Arc::clone(&original))
            .unwrap();
        let expected = format!("{}SS{}", "A".repeat(64), "B".repeat(64));
        assert_eq!(rendered.as_deref(), Some(expected.as_str()));
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 64, len: 1 }),
            Some(TextRange { start: 64, len: 2 })
        );
        let resources = builder.finish();
        assert_eq!(resources.stats().crosswalk_checkpoint_count, 3);
        assert_eq!(
            resources.source_range_for_rendered(source, TextRange { start: 129, len: 1 }),
            Some(TextRange { start: 129, len: 1 })
        );
    }

    #[test]
    fn uppercase_crosswalk_budget_exhaustion_keeps_the_original_source() {
        let source: Arc<str> = Arc::from("aß");
        let mut builder = TextResourcesBuilder {
            crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };
        let (id, rendered) = builder.push_uppercase_shared(Arc::clone(&source)).unwrap();
        assert_eq!(rendered, None);
        assert_eq!(builder.rendered_source(id), Some("aß"));
    }

    #[test]
    fn uppercase_full_width_composes_expansions_and_preserved_spaces() {
        let original: Arc<str> = Arc::from("ß A");
        let mut builder = TextResourcesBuilder::default();
        let (source, rendered) = builder
            .push_uppercase_full_width_shared(Arc::clone(&original))
            .unwrap();

        assert_eq!(rendered.as_deref(), Some("ＳＳ Ａ"));
        assert_eq!(
            builder.source_range_for_rendered(source, TextRange { start: 0, len: 3 }),
            Some(TextRange { start: 0, len: 2 })
        );
        let resources = builder.finish();
        assert_eq!(resources.source(source), Some("ß A"));
        assert_eq!(resources.rendered_source(source), Some("ＳＳ Ａ"));

        let mut preserved_builder = TextResourcesBuilder::default();
        let (preserved_source, preserved_rendered) = preserved_builder
            .push_uppercase_full_width_preserved_spaces_shared(original)
            .unwrap();
        assert_eq!(preserved_rendered.as_deref(), Some("ＳＳ　Ａ"));
        assert_eq!(
            preserved_builder
                .source_range_for_rendered(preserved_source, TextRange { start: 6, len: 3 }),
            Some(TextRange { start: 2, len: 1 })
        );
        let preserved_resources = preserved_builder.finish();
        assert_eq!(
            preserved_resources.rendered_source(preserved_source),
            Some("ＳＳ　Ａ")
        );
    }

    #[test]
    fn uppercase_full_width_crosswalk_budget_exhaustion_keeps_original_source() {
        let original: Arc<str> = Arc::from("a");
        let mut builder = TextResourcesBuilder {
            crosswalk_bytes: super::MAX_TEXT_CROSSWALK_BYTES_PER_COLLECTION,
            ..TextResourcesBuilder::default()
        };

        let (source, rendered) = builder
            .push_uppercase_full_width_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered, None);
        assert_eq!(builder.rendered_source(source), Some("a"));
    }

    #[test]
    fn shaped_runs_remain_resolvable_after_the_builder_is_dropped() {
        let mut builder = TextResourcesBuilder::default();
        let source = builder.push("office").unwrap();
        let shaped = std::sync::Arc::new(ShapedText {
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1).unwrap(),
                direction: TextDirection::LeftToRight,
                source_range: TextRange { start: 0, len: 6 },
                glyphs: vec![ShapedGlyph {
                    glyph_id: 42,
                    cluster: TextRange { start: 1, len: 3 },
                    x_advance: 12.0,
                    x_offset: 0.0,
                    y_offset: 0.0,
                }],
            }],
            advance: 30.0,
            line_height: 16.0,
            ascent: 11.0,
            descent: 3.0,
            primary_ascent: 11.0,
            primary_descent: 3.0,
        });
        let shaped_id = builder.push_shaped(shaped.clone()).unwrap();
        builder.push_shaped(shaped).unwrap();
        let resources = builder.finish();

        assert_eq!(resources.source(source), Some("office"));
        let shaped = resources.shaped_text(shaped_id).unwrap();
        assert_eq!(shaped.advance, 30.0);
        assert_eq!(shaped.ascent, 11.0);
        assert_eq!(shaped.descent, 3.0);
        assert_eq!(shaped.primary_ascent, 11.0);
        assert_eq!(shaped.primary_descent, 3.0);
        assert_eq!(
            shaped.runs[0].glyphs[0].cluster,
            TextRange { start: 1, len: 3 }
        );
        assert_eq!(resources.stats().shaped_text_count, 2);
        assert_eq!(resources.stats().shaped_glyph_count, 2);
        let memory = resources.memory_stats();
        assert_eq!(
            memory.shaped_text_table_capacity_bytes,
            2 * std::mem::size_of::<std::sync::Arc<ShapedText>>()
        );
        assert_eq!(
            memory.shaped_text_allocation_bytes,
            std::mem::size_of::<ShapedText>()
        );
        assert_eq!(
            memory.shaped_run_capacity_bytes,
            std::mem::size_of::<ShapedRun>()
        );
        assert_eq!(
            memory.shaped_glyph_capacity_bytes,
            std::mem::size_of::<ShapedGlyph>()
        );
    }

    #[test]
    fn unicode_line_breaks_include_cjk_opportunities() {
        let breaks = line_break_opportunities("日本語")
            .map(|opportunity| (opportunity.byte_offset, opportunity.kind))
            .collect::<Vec<_>>();

        assert_eq!(
            breaks,
            [
                (3, LineBreakKind::Allowed),
                (6, LineBreakKind::Allowed),
                (9, LineBreakKind::Mandatory),
            ]
        );
    }

    #[test]
    fn soft_wrap_boundary_query_uses_text_and_css_context() {
        let context = LineBreakContext::default();
        assert!(!has_soft_wrap_opportunity_at(
            "abcd",
            2,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            context,
            false,
        ));
        assert!(has_soft_wrap_opportunity_at(
            "ab cd",
            3,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            context,
            false,
        ));
        assert!(has_soft_wrap_opportunity_at(
            "日本",
            "日".len(),
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            context,
            false,
        ));
        assert!(!has_soft_wrap_opportunity_at(
            "日本",
            "日".len(),
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            context,
            false,
        ));
        assert!(!has_soft_wrap_opportunity_at(
            "a\u{00ad}b",
            "a\u{00ad}".len(),
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            context,
            true,
        ));
    }

    #[test]
    fn css_line_break_opportunity_iterator_applies_wrap_context() {
        let context = LineBreakContext::default();
        assert!(
            line_break_opportunities_for_css_context(
                "日本",
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                context,
                false,
            )
            .any(|opportunity| {
                opportunity.byte_offset == "日".len() && opportunity.kind == LineBreakKind::Allowed
            })
        );
        assert!(
            !line_break_opportunities_for_css_context(
                "日本",
                TextWrapMode::Wrap,
                WordBreakMode::KeepAll,
                context,
                false,
            )
            .any(|opportunity| {
                opportunity.byte_offset == "日".len() && opportunity.kind == LineBreakKind::Allowed
            })
        );
    }

    #[test]
    fn unicode_line_breaks_preserve_punctuation_combining_and_emoji_sequences() {
        let punctuation = "「日本、語。」";
        let punctuation_breaks = line_break_opportunities(punctuation)
            .map(|opportunity| opportunity.byte_offset)
            .collect::<Vec<_>>();
        assert!(!punctuation_breaks.contains(&3)); // After opening punctuation.
        assert!(!punctuation_breaks.contains(&9)); // Before closing punctuation.

        let combining = "中\u{301}文";
        let combining_breaks = line_break_opportunities(combining)
            .map(|opportunity| opportunity.byte_offset)
            .collect::<Vec<_>>();
        assert!(!combining_breaks.contains(&3));

        let emoji = "👩\u{200d}💻";
        let emoji_breaks = line_break_opportunities(emoji)
            .map(|opportunity| opportunity.byte_offset)
            .collect::<Vec<_>>();
        assert!(!emoji_breaks.contains(&4));
        assert!(!emoji_breaks.contains(&7));
    }

    #[test]
    fn unicode_line_break_offsets_are_source_byte_boundaries_in_mixed_direction_text() {
        let text = "abc אבג، def";

        for opportunity in line_break_opportunities(text) {
            assert!(text.is_char_boundary(opportunity.byte_offset));
            assert!(opportunity.byte_offset <= text.len());
        }
    }

    #[test]
    fn line_planner_wraps_cjk_at_fitting_unicode_opportunities() {
        let text = "日本語日本語";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 1.0).unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 3 },
                TextRange { start: 6, len: 3 },
                TextRange { start: 9, len: 3 },
                TextRange { start: 12, len: 3 },
                TextRange { start: 15, len: 3 },
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn manual_soft_hyphen_break_counts_the_visible_glyph_and_keeps_source_ranges() {
        let text = "ab\u{00ad}cd";
        let break_offset = "ab\u{00ad}".len();
        let clusters = text
            .char_indices()
            .map(|(start, character)| ShapedClusterMetric {
                range: TextRange {
                    start: start as u32,
                    len: character.len_utf8() as u32,
                },
                advance: if character == '\u{00ad}' { 0.0 } else { 1.0 },
            })
            .collect::<Vec<_>>();
        assert!(line_break_opportunities(text).any(|opportunity| {
            opportunity.byte_offset == break_offset && opportunity.kind == LineBreakKind::Allowed
        }));

        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
            text,
            &clusters,
            TextLineWidths::uniform(3.0),
            LineBreakContext::default(),
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            SoftHyphenBreakMode::Manual {
                hyphen_advance: 1.0,
            },
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 4 },
                TextRange { start: 4, len: 2 }
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn manual_soft_hyphen_fit_boundary_and_suppression_are_deterministic() {
        let text = "ab\u{00ad}cd";
        let clusters = text
            .char_indices()
            .map(|(start, character)| ShapedClusterMetric {
                range: TextRange {
                    start: start as u32,
                    len: character.len_utf8() as u32,
                },
                advance: if character == '\u{00ad}' { 0.0 } else { 1.0 },
            })
            .collect::<Vec<_>>();
        let plan = |mode, width| {
            plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
                text,
                &clusters,
                TextLineWidths::uniform(width),
                LineBreakContext::default(),
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                &[],
                mode,
                &mut TextLinePlanScratch::default(),
            )
            .unwrap()
            .to_vec()
        };

        let baseline = plan(SoftHyphenBreakMode::PreserveUnicode, 2.5);
        let manual = plan(
            SoftHyphenBreakMode::Manual {
                hyphen_advance: 1.0,
            },
            2.5,
        );
        assert_eq!(baseline[0].range.len, 4);
        assert!(!baseline[0].overflows);
        assert_eq!(manual[0].range.len, 4);
        assert!(manual[0].overflows);

        let suppressed = plan(SoftHyphenBreakMode::Suppress, 2.5);
        assert_eq!(suppressed.len(), 1);
        assert_eq!(suppressed[0].range, TextRange { start: 0, len: 6 });
        assert!(suppressed[0].overflows);
    }

    #[test]
    fn manual_soft_hyphen_width_is_ignored_for_emergency_break_modes_and_validated() {
        let text = "ab\u{00ad}cd";
        let clusters = text
            .char_indices()
            .map(|(start, character)| ShapedClusterMetric {
                range: TextRange {
                    start: start as u32,
                    len: character.len_utf8() as u32,
                },
                advance: if character == '\u{00ad}' { 0.0 } else { 1.0 },
            })
            .collect::<Vec<_>>();
        for (wrap_mode, word_break_mode, line_break_mode) in [
            (
                TextWrapMode::Anywhere,
                WordBreakMode::Normal,
                CssLineBreakMode::Auto,
            ),
            (
                TextWrapMode::Wrap,
                WordBreakMode::BreakAll,
                CssLineBreakMode::Auto,
            ),
            (
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                CssLineBreakMode::Anywhere,
            ),
        ] {
            let mut scratch = TextLinePlanScratch::default();
            let lines = plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
                text,
                &clusters,
                TextLineWidths::uniform(2.5),
                LineBreakContext {
                    mode: line_break_mode,
                    ..LineBreakContext::default()
                },
                wrap_mode,
                word_break_mode,
                &[],
                SoftHyphenBreakMode::Manual {
                    hyphen_advance: 1.0,
                },
                &mut scratch,
            )
            .unwrap();
            assert!(!lines[0].overflows);
        }

        for hyphen_advance in [f32::INFINITY, -0.1] {
            let mut scratch = TextLinePlanScratch::default();
            assert_eq!(
                plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
                    text,
                    &clusters,
                    TextLineWidths::uniform(3.0),
                    LineBreakContext::default(),
                    TextWrapMode::Wrap,
                    WordBreakMode::Normal,
                    &[],
                    SoftHyphenBreakMode::Manual { hyphen_advance },
                    &mut scratch,
                ),
                Err(LineBreakPlanError::InvalidWidth),
            );
        }
    }

    #[test]
    fn line_planner_preserves_mandatory_break_classification_without_growing_line_records() {
        let text = "first\nsecond third";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 8.0).unwrap();

        assert_eq!(lines.len(), 3);
        assert!(lines[0].ends_with_mandatory_break);
        assert!(!lines[1].ends_with_mandatory_break);
        assert!(lines[2].ends_with_mandatory_break);
        assert_eq!(
            core::mem::size_of::<PlannedTextLine>(),
            12,
            "break metadata should fit in existing line-record padding"
        );
    }

    #[test]
    fn line_planner_uses_first_width_once_then_full_width() {
        let text = "日本語";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();

        let lines =
            plan_text_lines_with_first_line_width(text, &clusters, 1.0, 2.0, &mut scratch).unwrap();

        assert_eq!(
            lines
                .iter()
                .map(|line| {
                    let start = line.range.start as usize;
                    let end = start + line.range.len as usize;
                    &text[start..end]
                })
                .collect::<Vec<_>>(),
            ["日", "本語"]
        );
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_planner_excludes_line_edge_whitespace_from_fit_without_losing_source_bytes() {
        let text = "  one two";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 3.0).unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 6 },
                TextRange { start: 6, len: 3 },
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn letter_spacing_affects_only_internal_line_gaps() {
        let text = "AB";
        let clusters = one_cluster_per_character(text);
        let spacing = [LetterSpacingMetric {
            range: TextRange { start: 0, len: 2 },
            advance: 1.0,
        }];
        let mut scratch = TextLinePlanScratch::default();

        let lines = plan_text_lines_with_letter_spacing(
            text,
            &clusters,
            &spacing,
            None,
            None,
            None,
            2.0,
            TextWrapMode::Anywhere,
            WordBreakMode::Normal,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 1 },
                TextRange { start: 1, len: 1 }
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert!(scratch.retained_capacity_bytes() >= std::mem::size_of::<f32>());

        let lines = plan_text_lines_with_letter_spacing(
            text,
            &clusters,
            &spacing,
            None,
            None,
            None,
            3.0,
            TextWrapMode::Anywhere,
            WordBreakMode::Normal,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [TextRange { start: 0, len: 2 }]
        );

        scratch.trim_to_fit();
        assert_eq!(scratch.retained_capacity_bytes(), 0);
    }

    #[test]
    fn shaped_letter_spacing_skips_format_controls_and_floors_carriers() {
        let text = "A\u{200b}B";
        let mut shaped = ShapedText {
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1).unwrap(),
                direction: TextDirection::LeftToRight,
                source_range: TextRange {
                    start: 0,
                    len: text.len() as u32,
                },
                glyphs: vec![
                    ShapedGlyph {
                        glyph_id: 1,
                        cluster: TextRange { start: 0, len: 1 },
                        x_advance: 5.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 2,
                        cluster: TextRange { start: 1, len: 3 },
                        x_advance: 0.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 3,
                        cluster: TextRange { start: 4, len: 1 },
                        x_advance: 4.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                ],
            }],
            advance: 9.0,
            line_height: 16.0,
            ascent: 12.0,
            descent: 4.0,
            primary_ascent: 12.0,
            primary_descent: 4.0,
        };

        let untracked = shaped.clone();
        assert!(apply_shaped_letter_spacing(&mut shaped, text, 0.0));
        assert_eq!(shaped, untracked);
        assert!(apply_shaped_letter_spacing(&mut shaped, text, 2.0));
        assert_eq!(
            shaped.runs[0]
                .glyphs
                .iter()
                .map(|glyph| glyph.x_advance)
                .collect::<Vec<_>>(),
            [7.0, 0.0, 4.0]
        );
        assert_eq!(shaped.advance, 11.0);

        let mut plain = shaped.clone();
        plain.runs[0].glyphs.remove(1);
        plain.runs[0].source_range.len = 2;
        plain.runs[0].glyphs[0].x_advance = 5.0;
        plain.runs[0].glyphs[1].cluster.start = 1;
        plain.advance = 9.0;
        assert!(apply_shaped_letter_spacing(&mut plain, "AB", 2.0));
        assert_eq!(
            shaped.runs[0]
                .glyphs
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != 1)
                .map(|(_, glyph)| glyph.x_advance)
                .collect::<Vec<_>>(),
            plain.runs[0]
                .glyphs
                .iter()
                .map(|glyph| glyph.x_advance)
                .collect::<Vec<_>>()
        );
        assert_eq!(shaped.advance, plain.advance);

        let mut all_zero = ShapedText {
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1).unwrap(),
                direction: TextDirection::LeftToRight,
                source_range: TextRange { start: 0, len: 2 },
                glyphs: vec![
                    ShapedGlyph {
                        glyph_id: 1,
                        cluster: TextRange { start: 0, len: 1 },
                        x_advance: 0.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 2,
                        cluster: TextRange { start: 0, len: 1 },
                        x_advance: 0.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 3,
                        cluster: TextRange { start: 1, len: 1 },
                        x_advance: 4.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                ],
            }],
            advance: 4.0,
            line_height: 16.0,
            ascent: 12.0,
            descent: 4.0,
            primary_ascent: 12.0,
            primary_descent: 4.0,
        };
        assert!(apply_shaped_letter_spacing(&mut all_zero, "AB", 1.0));
        assert_eq!(all_zero.runs[0].glyphs[0].x_advance, 0.0);
        assert_eq!(all_zero.runs[0].glyphs[1].x_advance, 1.0);
        assert_eq!(all_zero.advance, 5.0);

        all_zero.runs[0].glyphs[1].x_advance = 0.0;
        assert!(apply_shaped_letter_spacing(&mut all_zero, "AB", -2.0));
        assert_eq!(all_zero.runs[0].glyphs[1].x_advance, 0.0);
        assert_eq!(all_zero.advance, 4.0);

        let mut multi_glyph = ShapedText {
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1).unwrap(),
                direction: TextDirection::LeftToRight,
                source_range: TextRange { start: 0, len: 2 },
                glyphs: vec![
                    ShapedGlyph {
                        glyph_id: 1,
                        cluster: TextRange { start: 0, len: 1 },
                        x_advance: 1.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 2,
                        cluster: TextRange { start: 0, len: 1 },
                        x_advance: 3.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 3,
                        cluster: TextRange { start: 1, len: 1 },
                        x_advance: 4.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                ],
            }],
            advance: 8.0,
            line_height: 16.0,
            ascent: 12.0,
            descent: 4.0,
            primary_ascent: 12.0,
            primary_descent: 4.0,
        };
        assert!(apply_shaped_letter_spacing(&mut multi_glyph, "AB", -8.0));
        assert_eq!(multi_glyph.runs[0].glyphs[0].x_advance, 1.0);
        assert_eq!(multi_glyph.runs[0].glyphs[1].x_advance, 0.0);
        assert_eq!(multi_glyph.advance, 5.0);

        let mut required_cluster = ShapedText {
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1).unwrap(),
                direction: TextDirection::LeftToRight,
                source_range: TextRange { start: 0, len: 2 },
                glyphs: vec![ShapedGlyph {
                    glyph_id: 1,
                    cluster: TextRange { start: 0, len: 2 },
                    x_advance: 8.0,
                    x_offset: 0.0,
                    y_offset: 0.0,
                }],
            }],
            advance: 8.0,
            line_height: 16.0,
            ascent: 12.0,
            descent: 4.0,
            primary_ascent: 12.0,
            primary_descent: 4.0,
        };
        assert!(apply_shaped_letter_spacing(
            &mut required_cluster,
            "fi",
            2.0
        ));
        assert_eq!(required_cluster.runs[0].glyphs[0].x_advance, 8.0);
        assert_eq!(required_cluster.advance, 8.0);
    }

    #[test]
    fn line_planner_keeps_preserved_whitespace_sequences_together() {
        let text = "a   b";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();

        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &clusters,
            None,
            None,
            None,
            2.0,
            TextWrapMode::WrapPreservedWhitespace,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 4 },
                TextRange { start: 4, len: 1 }
            ]
        );
        assert_lines_cover_source(text, lines);

        let text = "a \t  b";
        let clusters = one_cluster_per_character(text);
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &clusters,
            None,
            None,
            None,
            1.0,
            TextWrapMode::WrapPreservedWhitespace,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 5 },
                TextRange { start: 5, len: 1 }
            ]
        );
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn break_spaces_wraps_after_each_preserved_separator_and_counts_trailing_space() {
        let mut scratch = TextLinePlanScratch::default();
        let text = "a   b";
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::WrapBreakSpaces,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines
                .iter()
                .map(|line| {
                    let start = line.range.start as usize;
                    let end = start + line.range.len as usize;
                    &text[start..end]
                })
                .collect::<Vec<_>>(),
            ["a ", "  ", "b"]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, lines);

        let text = "   ";
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::WrapBreakSpaces,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines
                .iter()
                .map(|line| {
                    let start = line.range.start as usize;
                    let end = start + line.range.len as usize;
                    &text[start..end]
                })
                .collect::<Vec<_>>(),
            ["  ", " "]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, lines);

        let text = "abcdef";
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::AnywhereBreakSpaces,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines
                .iter()
                .map(|line| {
                    let start = line.range.start as usize;
                    let end = start + line.range.len as usize;
                    &text[start..end]
                })
                .collect::<Vec<_>>(),
            ["ab", "cd", "ef"]
        );
        assert_lines_cover_source(text, lines);

        let text = "A👨‍👩‍👧‍👦Z";
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            1.0,
            TextWrapMode::AnywhereBreakSpaces,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines
                .iter()
                .map(|line| {
                    let start = line.range.start as usize;
                    let end = start + line.range.len as usize;
                    &text[start..end]
                })
                .collect::<Vec<_>>(),
            ["A", "👨‍👩‍👧‍👦", "Z"]
        );
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn break_spaces_separator_includes_wrap_permitted_unicode_space_separators() {
        assert!(is_break_spaces_separator(' '));
        assert!(is_break_spaces_separator('\t'));
        assert!(is_break_spaces_separator('\u{2003}'));
        assert!(!is_break_spaces_separator('\u{00a0}'));
        assert!(!is_break_spaces_separator('\n'));
        assert!(!is_break_spaces_separator('\u{2028}'));
    }

    #[test]
    fn break_spaces_does_not_add_a_wrap_opportunity_after_non_breaking_space() {
        let mut scratch = TextLinePlanScratch::default();
        let text = "A\u{00a0}B";
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::WrapBreakSpaces,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(lines.len(), 1);
        assert!(lines[0].overflows);
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_planner_does_not_trim_non_breaking_space_as_collapsible_whitespace() {
        let text = "\u{a0}a";
        let clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 2 },
                advance: 2.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 2, len: 1 },
                advance: 1.0,
            },
        ];

        let lines = plan_text_lines(text, &clusters, 1.0).unwrap();

        assert_eq!(lines.len(), 1);
        assert!(lines[0].overflows);
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_planner_keeps_combining_and_emoji_clusters_whole() {
        let text = "e\u{301}界👩\u{200d}💻x";
        let clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 3 },
                advance: 1.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 3, len: 3 },
                advance: 1.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 6, len: 11 },
                advance: 1.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 17, len: 1 },
                advance: 1.0,
            },
        ];
        let lines = plan_text_lines(text, &clusters, 1.0).unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 3 },
                TextRange { start: 6, len: 11 },
                TextRange { start: 17, len: 1 },
            ]
        );
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_planner_respects_opening_and_closing_punctuation_rules() {
        let text = "「日本、語。」";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 1.0).unwrap();
        let ends = lines
            .iter()
            .map(|line| (line.range.start + line.range.len) as usize)
            .collect::<Vec<_>>();

        assert!(!ends.contains(&3));
        assert!(!ends.contains(&9));
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_break_loose_adds_the_unconditional_css_cjk_opportunities() {
        let has_allowed_boundary = |text: &str, mode: LineBreakMode, byte_offset: usize| {
            line_break_opportunities_for_modes(
                text,
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                mode,
            )
            .any(|opportunity| {
                opportunity.byte_offset == byte_offset && opportunity.kind == LineBreakKind::Allowed
            })
        };

        for text in ["漢‐字", "漢ゃ字", "漢々字", "漢…字"] {
            let boundary = "漢".len();
            assert!(
                !has_allowed_boundary(text, LineBreakMode::Auto, boundary),
                "default line breaking unexpectedly permits a boundary in {text:?}"
            );
            assert!(
                has_allowed_boundary(text, LineBreakMode::Loose, boundary),
                "loose line breaking should permit a boundary in {text:?}"
            );
        }

        let word_joiner_text = "漢\u{2060}ゃ字";
        assert!(
            !has_allowed_boundary(word_joiner_text, LineBreakMode::Loose, "漢\u{2060}".len(),),
            "loose line breaking must retain the word-joiner prohibition"
        );

        for text in ["漢\u{00a0}ゃ字", "漢\u{200d}ゃ字"] {
            assert!(
                !has_allowed_boundary(text, LineBreakMode::Loose, "漢".len()),
                "loose line breaking must retain the non-breaking class in {text:?}"
            );
        }
        assert!(
            !has_allowed_boundary("漢\u{00a0}ゃ字", LineBreakMode::Loose, "漢\u{00a0}".len(),),
            "loose line breaking must retain the non-breaking glue prohibition"
        );

        assert!(
            !line_break_opportunities_for_modes(
                "漢ゃ字",
                TextWrapMode::Wrap,
                WordBreakMode::KeepAll,
                LineBreakMode::Loose,
            )
            .any(|opportunity| opportunity.byte_offset == "漢".len()),
            "word-break: keep-all must suppress the additional loose opportunity"
        );

        assert!(
            !has_allowed_boundary("A‐B", LineBreakMode::Loose, "A".len()),
            "the loose hyphen allowance requires an ideographic preceding class"
        );
        assert!(
            line_break_opportunities_for_modes(
                "A‐B",
                TextWrapMode::Wrap,
                WordBreakMode::BreakAll,
                LineBreakMode::Loose,
            )
            .any(|opportunity| opportunity.byte_offset == "A".len()),
            "break-all letter units act as ideographs for the loose hyphen allowance"
        );

        let text = "漢‐字";
        let clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 6 },
                advance: 16.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 6, len: 3 },
                advance: 8.0,
            },
        ];
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_line_break_mode(
            text,
            &clusters,
            TextLineWidths::uniform(8.0),
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            LineBreakMode::Loose,
            &[],
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 6 },
                TextRange { start: 6, len: 3 }
            ],
            "loose candidates must not split a shaped cluster"
        );
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_break_cjk_hyphen_like_rules_follow_mode_and_writing_system() {
        let has_boundary = |text: &str, context: LineBreakContext, byte_offset: usize| {
            line_break_opportunities_for_context(
                text,
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                context,
            )
            .any(|opportunity| {
                opportunity.byte_offset == byte_offset && opportunity.kind == LineBreakKind::Allowed
            })
        };

        for text in ["漢〜字", "漢゠字"] {
            let boundary = "漢".len();
            let baseline = line_break_opportunities_for_modes(
                text,
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                LineBreakMode::Auto,
            )
            .any(|opportunity| opportunity.byte_offset == boundary);
            assert_eq!(
                has_boundary(text, LineBreakContext::default(), boundary),
                baseline,
                "auto must preserve its Unicode baseline for {text:?}"
            );

            for mode in [CssLineBreakMode::Normal, CssLineBreakMode::Loose] {
                assert!(
                    has_boundary(
                        text,
                        LineBreakContext {
                            mode,
                            writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                        },
                        boundary,
                    ),
                    "{mode:?} should permit this boundary for a Chinese/Japanese writing system"
                );
                assert!(
                    !has_boundary(
                        text,
                        LineBreakContext {
                            mode,
                            writing_system: LineBreakWritingSystem::Unknown,
                        },
                        boundary,
                    ),
                    "{mode:?} must suppress the boundary for an unknown writing system"
                );
            }
            assert!(
                !has_boundary(
                    text,
                    LineBreakContext {
                        mode: CssLineBreakMode::Strict,
                        writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                    },
                    boundary,
                ),
                "strict must suppress the boundary"
            );
            assert!(
                has_boundary(
                    text,
                    LineBreakContext {
                        mode: CssLineBreakMode::Anywhere,
                        writing_system: LineBreakWritingSystem::Unknown,
                    },
                    boundary,
                ),
                "anywhere must keep its unconditional grapheme boundary"
            );
        }

        for text in ["漢\u{2060}〜字", "漢\u{00a0}゠字", "漢\u{200d}〜字"] {
            let boundary = text.find('〜').or_else(|| text.find('゠')).unwrap();
            assert!(
                !has_boundary(
                    text,
                    LineBreakContext {
                        mode: CssLineBreakMode::Normal,
                        writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                    },
                    boundary,
                ),
                "the language-conditioned rule must retain nonbreaking classes in {text:?}"
            );
        }

        let mandatory_text = "漢\n〜字";
        let mandatory_boundary = "漢\n".len();
        for mode in [
            CssLineBreakMode::Normal,
            CssLineBreakMode::Loose,
            CssLineBreakMode::Strict,
        ] {
            assert!(
                line_break_opportunities_for_context(
                    mandatory_text,
                    TextWrapMode::Wrap,
                    WordBreakMode::Normal,
                    LineBreakContext {
                        mode,
                        writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                    },
                )
                .any(|opportunity| {
                    opportunity.byte_offset == mandatory_boundary
                        && opportunity.kind == LineBreakKind::Mandatory
                })
            );
        }

        let text = "漢〜字";
        let split = "漢".len();
        let clusters = [
            ShapedClusterMetric {
                range: TextRange {
                    start: 0,
                    len: ("漢〜".len()) as u32,
                },
                advance: 16.0,
            },
            ShapedClusterMetric {
                range: TextRange {
                    start: ("漢〜".len()) as u32,
                    len: "字".len() as u32,
                },
                advance: 8.0,
            },
        ];
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            text,
            &clusters,
            TextLineWidths::uniform(8.0),
            LineBreakContext {
                mode: CssLineBreakMode::Normal,
                writing_system: LineBreakWritingSystem::ChineseOrJapanese,
            },
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .unwrap();
        assert!(
            lines
                .iter()
                .all(|line| line.range.start + line.range.len != split as u32),
            "the added opportunity must not split a shaped cluster"
        );
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn loose_centered_punctuation_breaks_are_writing_system_conditioned() {
        let cases = [
            ('・', false),
            ('：', false),
            ('；', false),
            ('･', false),
            ('‼', false),
            ('⁇', false),
            ('⁈', false),
            ('⁉', false),
            ('！', false),
            ('？', false),
        ];
        let has_boundary = |text: &str, context: LineBreakContext, byte_offset: usize| {
            line_break_opportunities_for_context(
                text,
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                context,
            )
            .any(|opportunity| {
                opportunity.byte_offset == byte_offset && opportunity.kind == LineBreakKind::Allowed
            })
        };
        for (punctuation, expected_baseline) in cases {
            let text = format!("漢{punctuation}字");
            let boundary = "漢".len();
            let baseline = line_break_opportunities(&text)
                .any(|opportunity| opportunity.byte_offset == boundary);
            assert_eq!(
                baseline, expected_baseline,
                "unexpected Unicode baseline before {punctuation}"
            );
        }

        for (punctuation, _) in cases {
            let text = format!("漢{punctuation}字");
            let boundary = "漢".len();
            let baseline = line_break_opportunities(&text)
                .any(|opportunity| opportunity.byte_offset == boundary);
            assert_eq!(
                has_boundary(
                    &text,
                    LineBreakContext {
                        mode: CssLineBreakMode::Loose,
                        writing_system: LineBreakWritingSystem::Unknown,
                    },
                    boundary,
                ),
                baseline,
                "unknown writing system must retain the Unicode baseline before {punctuation}"
            );
            assert!(
                has_boundary(
                    &text,
                    LineBreakContext {
                        mode: CssLineBreakMode::Loose,
                        writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                    },
                    boundary,
                ),
                "CJK loose mode must allow a break before {punctuation}"
            );
            for mode in [
                CssLineBreakMode::Auto,
                CssLineBreakMode::Normal,
                CssLineBreakMode::Strict,
            ] {
                assert_eq!(
                    has_boundary(
                        &text,
                        LineBreakContext {
                            mode,
                            writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                        },
                        boundary,
                    ),
                    baseline,
                    "{mode:?} must retain the Unicode baseline before {punctuation}"
                );
            }

            for prefix in ["漢\u{2060}", "漢\u{00a0}", "漢\u{200d}"] {
                let protected = format!("{prefix}{punctuation}字");
                let protected_boundary = protected.find(punctuation).unwrap();
                assert!(
                    !has_boundary(
                        &protected,
                        LineBreakContext {
                            mode: CssLineBreakMode::Loose,
                            writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                        },
                        protected_boundary,
                    ),
                    "loose centered punctuation must retain nonbreaking classes in {protected:?}"
                );
            }

            let first_cluster_len = "漢".len() + punctuation.len_utf8();
            let clusters = [
                ShapedClusterMetric {
                    range: TextRange {
                        start: 0,
                        len: first_cluster_len as u32,
                    },
                    advance: 16.0,
                },
                ShapedClusterMetric {
                    range: TextRange {
                        start: first_cluster_len as u32,
                        len: "字".len() as u32,
                    },
                    advance: 8.0,
                },
            ];
            let mut scratch = TextLinePlanScratch::default();
            let lines = plan_text_lines_with_widths_and_css_line_break(
                &text,
                &clusters,
                TextLineWidths::uniform(8.0),
                LineBreakContext {
                    mode: CssLineBreakMode::Loose,
                    writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                },
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                &[],
                &mut scratch,
            )
            .unwrap();
            assert!(
                lines
                    .iter()
                    .all(|line| line.range.start + line.range.len != boundary as u32),
                "loose centered punctuation must not split shaped cluster before {punctuation}"
            );
            assert_lines_cover_source(&text, lines);
        }
    }

    #[test]
    fn loose_east_asian_suffix_breaks_are_writing_system_conditioned() {
        const SUFFIXES_WITH_EAST_ASIAN_WIDTH: [char; 10] =
            ['°', '‰', '′', '″', '‵', '℃', '℉', '﹪', '％', '￠'];
        const NARROW_OR_NEUTRAL_SUFFIXES: [char; 4] = ['%', '¢', '٪', '‱'];
        assert_eq!(unicode_linebreak::UNICODE_VERSION, (15, 0, 0));
        let has_boundary = |text: &str, context: LineBreakContext, byte_offset: usize| {
            line_break_opportunities_for_context(
                text,
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                context,
            )
            .any(|opportunity| {
                opportunity.byte_offset == byte_offset && opportunity.kind == LineBreakKind::Allowed
            })
        };
        let cjk_loose = LineBreakContext {
            mode: CssLineBreakMode::Loose,
            writing_system: LineBreakWritingSystem::ChineseOrJapanese,
        };

        for suffix in SUFFIXES_WITH_EAST_ASIAN_WIDTH {
            assert_eq!(
                unicode_linebreak::break_property(suffix as u32),
                unicode_linebreak::BreakClass::Postfix,
                "unexpected Unicode line-break class for {suffix}"
            );
            let text = format!("漢{suffix}字");
            let boundary = "漢".len();
            assert!(
                !line_break_opportunities(&text)
                    .any(|opportunity| opportunity.byte_offset == boundary),
                "the Unicode baseline must not break before {suffix}"
            );
            assert!(
                has_boundary(&text, cjk_loose, boundary),
                "CJK loose mode must allow a break before {suffix}"
            );
            assert!(
                !has_boundary(
                    &text,
                    LineBreakContext {
                        mode: CssLineBreakMode::Loose,
                        writing_system: LineBreakWritingSystem::Unknown,
                    },
                    boundary,
                ),
                "unknown writing system must retain the Unicode baseline before {suffix}"
            );
            for mode in [
                CssLineBreakMode::Auto,
                CssLineBreakMode::Normal,
                CssLineBreakMode::Strict,
            ] {
                assert!(
                    !has_boundary(
                        &text,
                        LineBreakContext {
                            mode,
                            writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                        },
                        boundary,
                    ),
                    "{mode:?} must retain the Unicode baseline before {suffix}"
                );
            }
        }

        for suffix in NARROW_OR_NEUTRAL_SUFFIXES {
            assert_eq!(
                unicode_linebreak::break_property(suffix as u32),
                unicode_linebreak::BreakClass::Postfix,
                "unexpected Unicode line-break class for {suffix}"
            );
            let text = format!("漢{suffix}字");
            let boundary = "漢".len();
            assert!(
                !line_break_opportunities(&text)
                    .any(|opportunity| opportunity.byte_offset == boundary),
                "the Unicode baseline must not break before {suffix}"
            );
            assert!(
                !has_boundary(&text, cjk_loose, boundary),
                "CJK loose mode must not add a break before narrow or neutral {suffix}"
            );
        }

        for protected in ['\u{00a0}', '\u{2060}', '\u{200d}'] {
            let text = format!("漢{protected}％字");
            let boundary = format!("漢{protected}").len();
            assert!(
                !has_boundary(&text, cjk_loose, boundary),
                "a nonbreaking class before a suffix must suppress the new boundary"
            );
        }

        let text = "漢％字";
        let boundary = "漢".len();
        let suffix_end = "漢％".len();
        let clusters = [
            ShapedClusterMetric {
                range: TextRange {
                    start: 0,
                    len: suffix_end as u32,
                },
                advance: 16.0,
            },
            ShapedClusterMetric {
                range: TextRange {
                    start: suffix_end as u32,
                    len: "字".len() as u32,
                },
                advance: 8.0,
            },
        ];
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            text,
            &clusters,
            TextLineWidths::uniform(8.0),
            cjk_loose,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .unwrap();
        assert!(
            lines
                .iter()
                .all(|line| line.range.start + line.range.len != boundary as u32),
            "the new opportunity must not split a shaped cluster"
        );
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn loose_east_asian_prefix_breaks_are_writing_system_conditioned() {
        const PREFIXES_WITH_EAST_ASIAN_WIDTH: [char; 9] =
            ['¤', '±', '€', '№', '﹩', '＄', '￡', '￥', '￦'];
        const NARROW_OR_HALFWIDTH_PREFIXES: [char; 4] = ['$', '£', '¥', '₩'];
        assert_eq!(unicode_linebreak::UNICODE_VERSION, (15, 0, 0));
        let has_boundary = |text: &str, context: LineBreakContext, byte_offset: usize| {
            line_break_opportunities_for_context(
                text,
                TextWrapMode::Wrap,
                WordBreakMode::Normal,
                context,
            )
            .any(|opportunity| {
                opportunity.byte_offset == byte_offset && opportunity.kind == LineBreakKind::Allowed
            })
        };
        let cjk_loose = LineBreakContext {
            mode: CssLineBreakMode::Loose,
            writing_system: LineBreakWritingSystem::ChineseOrJapanese,
        };

        for prefix in PREFIXES_WITH_EAST_ASIAN_WIDTH {
            assert_eq!(
                unicode_linebreak::break_property(prefix as u32),
                unicode_linebreak::BreakClass::Prefix,
                "unexpected Unicode line-break class for {prefix}"
            );
            let text = format!("漢{prefix}字");
            let boundary = "漢".len() + prefix.len_utf8();
            assert!(
                !line_break_opportunities(&text)
                    .any(|opportunity| opportunity.byte_offset == boundary),
                "the Unicode baseline must not break after {prefix}"
            );
            assert!(
                has_boundary(&text, cjk_loose, boundary),
                "CJK loose mode must allow a break after {prefix}"
            );
            assert!(
                !has_boundary(
                    &text,
                    LineBreakContext {
                        mode: CssLineBreakMode::Loose,
                        writing_system: LineBreakWritingSystem::Unknown,
                    },
                    boundary,
                ),
                "unknown writing system must retain the Unicode baseline after {prefix}"
            );
            for mode in [
                CssLineBreakMode::Auto,
                CssLineBreakMode::Normal,
                CssLineBreakMode::Strict,
            ] {
                assert!(
                    !has_boundary(
                        &text,
                        LineBreakContext {
                            mode,
                            writing_system: LineBreakWritingSystem::ChineseOrJapanese,
                        },
                        boundary,
                    ),
                    "{mode:?} must retain the Unicode baseline after {prefix}"
                );
            }
        }

        for prefix in NARROW_OR_HALFWIDTH_PREFIXES {
            assert_eq!(
                unicode_linebreak::break_property(prefix as u32),
                unicode_linebreak::BreakClass::Prefix,
                "unexpected Unicode line-break class for {prefix}"
            );
            let text = format!("漢{prefix}字");
            let boundary = "漢".len() + prefix.len_utf8();
            assert!(
                !line_break_opportunities(&text)
                    .any(|opportunity| opportunity.byte_offset == boundary),
                "the Unicode baseline must not break after {prefix}"
            );
            assert!(
                !has_boundary(&text, cjk_loose, boundary),
                "CJK loose mode must not add a break after narrow or halfwidth {prefix}"
            );
        }

        for protected in ['\u{00a0}', '\u{2060}', '\u{200d}'] {
            let text = format!("漢¤{protected}字");
            let boundary = "漢¤".len();
            assert!(
                !has_boundary(&text, cjk_loose, boundary),
                "a nonbreaking class after a prefix must suppress the new boundary"
            );
        }

        let text = "漢＄字";
        let boundary = "漢＄".len();
        let clusters = [
            ShapedClusterMetric {
                range: TextRange {
                    start: 0,
                    len: "漢".len() as u32,
                },
                advance: 8.0,
            },
            ShapedClusterMetric {
                range: TextRange {
                    start: "漢".len() as u32,
                    len: "＄字".len() as u32,
                },
                advance: 16.0,
            },
        ];
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            text,
            &clusters,
            TextLineWidths::uniform(8.0),
            cjk_loose,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .unwrap();
        assert!(
            lines
                .iter()
                .all(|line| line.range.start + line.range.len != boundary as u32),
            "the new opportunity must not split a shaped cluster"
        );
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_planner_keeps_an_unbreakable_latin_token_intact_and_reports_overflow() {
        let text = "longlatinidentifierwithoutbreaks";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 4.0).unwrap();

        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].range,
            TextRange {
                start: 0,
                len: text.len() as u32
            }
        );
        assert!(lines[0].overflows);
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn anywhere_wraps_an_unbreakable_token_without_changing_normal_opportunities() {
        let text = "abcdefgh";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();
        let normal = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &clusters,
            None,
            None,
            None,
            3.0,
            TextWrapMode::Wrap,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(normal.len(), 1);
        assert!(normal[0].overflows);

        let anywhere = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &clusters,
            None,
            None,
            None,
            3.0,
            TextWrapMode::Anywhere,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            anywhere.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 3 },
                TextRange { start: 6, len: 2 },
            ]
        );
        assert!(anywhere.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, anywhere);
    }

    #[test]
    fn break_all_wraps_letter_runs_without_adding_punctuation_breaks() {
        let text = "abcdefgh";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            3.0,
            TextWrapMode::Wrap,
            WordBreakMode::BreakAll,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 3 },
                TextRange { start: 6, len: 2 },
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));

        let punctuation = "ab!cd";
        let lines = plan_text_lines_with_edge_widths_and_modes(
            punctuation,
            &one_cluster_per_character(punctuation),
            None,
            None,
            None,
            3.0,
            TextWrapMode::Wrap,
            WordBreakMode::BreakAll,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 2 }
            ]
        );
        assert_lines_cover_source(punctuation, lines);

        let whitespace = "ab cd";
        let lines = plan_text_lines_with_edge_widths_and_modes(
            whitespace,
            &one_cluster_per_character(whitespace),
            None,
            None,
            None,
            2.0,
            TextWrapMode::Wrap,
            WordBreakMode::BreakAll,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 2 }
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(whitespace, lines);
    }

    #[test]
    fn break_all_keeps_graphemes_shaped_clusters_and_no_wrap_intact() {
        let text = "e\u{301}x";
        let clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 3 },
                advance: 1.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 3, len: 1 },
                advance: 1.0,
            },
        ];
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            1.0,
            TextWrapMode::Wrap,
            WordBreakMode::BreakAll,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 1 }
            ]
        );

        let text = "abcdef";
        let shaped_clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 2 },
                advance: 2.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 2, len: 4 },
                advance: 4.0,
            },
        ];
        let lines = plan_text_lines_with_edge_widths_and_modes(
            text,
            &shaped_clusters,
            None,
            None,
            None,
            1.0,
            TextWrapMode::Wrap,
            WordBreakMode::BreakAll,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 2 },
                TextRange { start: 2, len: 4 }
            ]
        );
        assert!(lines.iter().all(|line| line.overflows));

        let lines = plan_text_lines_with_edge_widths_and_modes(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            1.0,
            TextWrapMode::NoWrap,
            WordBreakMode::BreakAll,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].overflows);

        let text = "ab\ncd";
        let lines = plan_text_lines_with_edge_widths_and_modes(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            1.0,
            TextWrapMode::NoWrap,
            WordBreakMode::BreakAll,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 2 }
            ]
        );
        assert!(lines.iter().all(|line| line.overflows));
    }

    #[test]
    fn keep_all_suppresses_fitting_cjk_breaks_and_relaxes_when_needed() {
        let text = "ABC 日本語";
        let clusters = one_cluster_per_character(text);
        let mut normal_scratch = TextLinePlanScratch::default();
        let normal = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            5.0,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &mut normal_scratch,
        )
        .unwrap();
        let mut keep_all_scratch = TextLinePlanScratch::default();
        let keep_all = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            5.0,
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            &mut keep_all_scratch,
        )
        .unwrap();

        assert_eq!(
            normal.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 7 },
                TextRange { start: 7, len: 6 }
            ]
        );
        assert_eq!(
            keep_all.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 4 },
                TextRange { start: 4, len: 9 }
            ]
        );
        assert_lines_cover_source(text, keep_all);

        let text = "日本語韓国語";
        let mut relaxed_scratch = TextLinePlanScratch::default();
        let relaxed = plan_text_lines_with_edge_widths_and_modes(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            &mut relaxed_scratch,
        )
        .unwrap();
        assert_eq!(
            relaxed.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 6 },
                TextRange { start: 6, len: 6 },
                TextRange { start: 12, len: 6 },
            ]
        );
        assert!(relaxed.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, relaxed);

        let text = "日本語韓国語日本語";
        let mut terminal_scratch = TextLinePlanScratch::default();
        let terminal = plan_text_lines_with_edge_widths_and_modes(
            text,
            &one_cluster_per_character(text),
            Some(4.0),
            Some(2.0),
            None,
            4.0,
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            &mut terminal_scratch,
        )
        .unwrap();
        assert_eq!(
            terminal.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 12 },
                TextRange { start: 12, len: 9 },
                TextRange { start: 21, len: 6 },
            ]
        );
        assert!(terminal.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, terminal);
    }

    #[test]
    fn line_break_anywhere_wraps_at_graphemes_and_overrides_keep_all() {
        let text = "a👩\u{200d}💻\u{2060}b";
        let opportunities = line_break_opportunities_for_modes(
            text,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            LineBreakMode::Anywhere,
        )
        .collect::<Vec<_>>();
        assert_eq!(
            opportunities
                .iter()
                .map(|opportunity| opportunity.byte_offset)
                .collect::<Vec<_>>(),
            [1, 12, 15, 16]
        );
        assert_eq!(opportunities.last().unwrap().kind, LineBreakKind::Mandatory);

        let text = "日本語";
        let mut keep_all_scratch = TextLinePlanScratch::default();
        let keep_all_anywhere = plan_text_lines_with_widths_and_line_break_mode(
            text,
            &one_cluster_per_character(text),
            TextLineWidths::uniform(1.0),
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            LineBreakMode::Anywhere,
            &[],
            &mut keep_all_scratch,
        )
        .unwrap();
        assert_eq!(
            keep_all_anywhere
                .iter()
                .map(|line| line.range)
                .collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 3 },
                TextRange { start: 6, len: 3 },
            ]
        );
        assert_lines_cover_source(text, keep_all_anywhere);

        let text = "ab cd";
        let clusters = one_cluster_per_character(text);
        let mut overflow_scratch = TextLinePlanScratch::default();
        let overflow_anywhere = plan_text_lines_with_widths_and_line_break_mode(
            text,
            &clusters,
            TextLineWidths::uniform(4.0),
            TextWrapMode::Anywhere,
            WordBreakMode::Normal,
            LineBreakMode::Auto,
            &[],
            &mut overflow_scratch,
        )
        .unwrap();
        let mut line_break_scratch = TextLinePlanScratch::default();
        let line_break_anywhere = plan_text_lines_with_widths_and_line_break_mode(
            text,
            &clusters,
            TextLineWidths::uniform(4.0),
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            LineBreakMode::Anywhere,
            &[],
            &mut line_break_scratch,
        )
        .unwrap();
        assert_eq!(overflow_anywhere[0].range.len, 3);
        assert_eq!(line_break_anywhere[0].range.len, 4);

        let text = "a\nb";
        let mut no_wrap_scratch = TextLinePlanScratch::default();
        let no_wrap = plan_text_lines_with_widths_and_line_break_mode(
            text,
            &one_cluster_per_character(text),
            TextLineWidths::uniform(1.0),
            TextWrapMode::NoWrap,
            WordBreakMode::Normal,
            LineBreakMode::Anywhere,
            &[],
            &mut no_wrap_scratch,
        )
        .unwrap();
        assert_eq!(
            no_wrap.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 2 },
                TextRange { start: 2, len: 1 }
            ]
        );

        let text = "ab";
        let mut ligature_scratch = TextLinePlanScratch::default();
        let ligature = plan_text_lines_with_widths_and_line_break_mode(
            text,
            &[ShapedClusterMetric {
                range: TextRange { start: 0, len: 2 },
                advance: 2.0,
            }],
            TextLineWidths::uniform(1.0),
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            LineBreakMode::Anywhere,
            &[],
            &mut ligature_scratch,
        )
        .unwrap();
        assert_eq!(ligature.len(), 1);
        assert!(ligature[0].overflows);
    }

    #[test]
    fn keep_all_preserves_punctuation_forced_breaks_and_wrap_mode_limits() {
        let text = "日、語";
        let punctuation_boundary = "日、".len();
        let opportunities =
            line_break_opportunities_for_mode(text, TextWrapMode::Wrap, WordBreakMode::KeepAll)
                .collect::<Vec<_>>();
        assert!(opportunities.iter().any(|opportunity| {
            opportunity.byte_offset == punctuation_boundary
                && opportunity.kind == LineBreakKind::Allowed
        }));
        assert!(
            keep_all_fallback_opportunities(text, TextWrapMode::Wrap, WordBreakMode::KeepAll)
                .next()
                .is_none()
        );

        let text = "日本語韓国語";
        let clusters = one_cluster_per_character(text);
        let mut no_wrap_scratch = TextLinePlanScratch::default();
        let no_wrap = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            2.0,
            TextWrapMode::NoWrap,
            WordBreakMode::KeepAll,
            &mut no_wrap_scratch,
        )
        .unwrap();
        assert_eq!(no_wrap.len(), 1);
        assert!(no_wrap[0].overflows);

        let mut anywhere_scratch = TextLinePlanScratch::default();
        let anywhere = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            2.0,
            TextWrapMode::Anywhere,
            WordBreakMode::KeepAll,
            &mut anywhere_scratch,
        )
        .unwrap();
        assert_eq!(anywhere.len(), 3);
        assert!(anywhere.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, anywhere);

        let forced = "日本\n語";
        let mut forced_scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths_and_modes(
            forced,
            &one_cluster_per_character(forced),
            None,
            None,
            None,
            1.0,
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            &mut forced_scratch,
        )
        .unwrap();
        assert!(lines.iter().any(|line| line.ends_with_mandatory_break));
        assert_lines_cover_source(forced, lines);
    }

    #[test]
    fn keep_all_does_not_split_a_supplied_shaping_cluster() {
        let text = "日本語";
        let clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 6 },
                advance: 2.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 6, len: 3 },
                advance: 1.0,
            },
        ];
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            1.0,
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 6 },
                TextRange { start: 6, len: 3 }
            ]
        );
        assert!(lines[0].overflows);
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn keep_all_classifies_hangul_letters_numbers_marks_and_punctuation() {
        assert!(is_keep_all_unit("A"));
        assert!(is_keep_all_unit("1"));
        assert!(is_keep_all_unit("日"));
        assert!(is_keep_all_unit("한"));
        assert!(is_keep_all_unit("A\u{301}"));
        assert!(!is_keep_all_unit("\u{301}"));
        assert!(!is_keep_all_unit("、"));
        assert!(!is_keep_all_unit(" "));

        let text = "ABC 한글";
        let clusters = one_cluster_per_character(text);
        let mut normal_scratch = TextLinePlanScratch::default();
        let normal = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            5.0,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &mut normal_scratch,
        )
        .unwrap();
        let mut keep_all_scratch = TextLinePlanScratch::default();
        let keep_all = plan_text_lines_with_edge_widths_and_modes(
            text,
            &clusters,
            None,
            None,
            None,
            5.0,
            TextWrapMode::Wrap,
            WordBreakMode::KeepAll,
            &mut keep_all_scratch,
        )
        .unwrap();

        assert_eq!(
            normal.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 7 },
                TextRange { start: 7, len: 3 }
            ]
        );
        assert_eq!(
            keep_all.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 4 },
                TextRange { start: 4, len: 6 }
            ]
        );
        assert_lines_cover_source(text, keep_all);
    }

    #[test]
    fn anywhere_wraps_only_at_grapheme_and_shaped_cluster_boundaries() {
        let text = "Ae\u{301}👨\u{200d}👩\u{200d}👧\u{200d}👦Z";
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::Anywhere,
            &mut scratch,
        )
        .unwrap();
        let grapheme_boundaries = text
            .grapheme_indices(true)
            .map(|(start, _)| start)
            .chain(std::iter::once(text.len()))
            .collect::<Vec<_>>();
        assert_lines_cover_source(text, lines);
        assert!(lines.iter().all(|line| {
            let start = line.range.start as usize;
            let end = start + line.range.len as usize;
            grapheme_boundaries.contains(&start) && grapheme_boundaries.contains(&end)
        }));

        let text = "abcdef";
        let shaped_clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 2 },
                advance: 2.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 2, len: 1 },
                advance: 1.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 3, len: 3 },
                advance: 3.0,
            },
        ];
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &shaped_clusters,
            None,
            None,
            None,
            2.0,
            TextWrapMode::Anywhere,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 2 },
                TextRange { start: 2, len: 1 },
                TextRange { start: 3, len: 3 },
            ]
        );
        assert!(lines[2].overflows);
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn anywhere_keeps_ordinary_and_mandatory_breaks() {
        let mut scratch = TextLinePlanScratch::default();
        let text = "aa abcdefgh";
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            4.0,
            TextWrapMode::Anywhere,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 4 },
                TextRange { start: 7, len: 4 },
            ]
        );

        let text = "abcdef\nx";
        let lines = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::Anywhere,
            &mut scratch,
        )
        .unwrap();
        assert_lines_cover_source(text, lines);
        assert!(lines.iter().any(|line| {
            let start = line.range.start as usize;
            let end = start + line.range.len as usize;
            text[start..end].ends_with('\n')
        }));
        assert_eq!(
            lines.last().map(|line| {
                let start = line.range.start as usize;
                &text[start..]
            }),
            Some("x")
        );
        assert!(lines.iter().all(|line| !line.overflows));
    }

    #[test]
    fn no_wrap_planner_suppresses_soft_breaks_but_keeps_mandatory_breaks() {
        let text = "aa bb\ncc";
        let mut scratch = TextLinePlanScratch::default();
        let wrapped = plan_text_lines_with_edge_widths(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            &mut scratch,
        )
        .unwrap();
        assert!(wrapped.len() > 2);

        let unwrapped = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            2.0,
            TextWrapMode::NoWrap,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            unwrapped.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 6 },
                TextRange { start: 6, len: 2 },
            ]
        );
        assert!(unwrapped[0].overflows);
        assert!(!unwrapped[1].overflows);
        assert_lines_cover_source(text, unwrapped);

        let text = "aa bb";
        let fitting = plan_text_lines_with_edge_widths_and_wrap_mode(
            text,
            &one_cluster_per_character(text),
            None,
            None,
            None,
            5.0,
            TextWrapMode::NoWrap,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(fitting.len(), 1);
        assert!(!fitting[0].overflows);
    }

    #[test]
    fn line_planner_uses_url_opportunities_without_losing_overflow_progress() {
        let text = "https://example.com/a-very-long-token";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 8.0).unwrap();
        let allowed = line_break_opportunities(text)
            .map(|opportunity| opportunity.byte_offset)
            .collect::<Vec<_>>();

        assert!(lines.iter().any(|line| line.overflows));
        assert!(
            lines
                .iter()
                .all(|line| { allowed.contains(&((line.range.start + line.range.len) as usize)) })
        );
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_planner_keeps_ranges_logical_and_mandatory_breaks_end_the_line() {
        let text = "אבג abc\ndef";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 100.0).unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 11 },
                TextRange { start: 11, len: 3 },
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_planner_covers_consecutive_and_trailing_mandatory_breaks() {
        let text = "a\n\nb";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 100.0).unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 2 },
                TextRange { start: 2, len: 1 },
                TextRange { start: 3, len: 1 },
            ]
        );
        assert_lines_cover_source(text, &lines);

        let text = "a\n";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 100.0).unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [TextRange { start: 0, len: 2 }]
        );
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_planner_streams_pending_mandatory_breaks_after_backtracking() {
        let text = "a b\nc";
        let lines = plan_text_lines(text, &one_cluster_per_character(text), 1.5).unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 2 },
                TextRange { start: 2, len: 2 },
                TextRange { start: 4, len: 1 },
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_planner_uses_boundary_specific_widths_after_forced_breaks() {
        let text = "a b cdef\ngh ijkl";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_modes(
            text,
            &clusters,
            TextLineWidths {
                maximum: 8.0,
                first_line: Some(2.0),
                after_soft_wrap: Some(8.0),
                after_mandatory_break: Some(4.0),
                last_line: Some(4.0),
                first_and_last_line: None,
            },
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 2 },
                TextRange { start: 2, len: 7 },
                TextRange { start: 9, len: 3 },
                TextRange { start: 12, len: 4 },
            ]
        );
        assert!(lines[1].ends_with_mandatory_break);
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_planner_applies_a_narrower_width_only_to_the_final_line() {
        let text = "aa bb";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths(
            text,
            &clusters,
            None,
            Some(2.0),
            None,
            4.0,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 2 },
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_planner_combines_first_and_final_widths_and_respects_mandatory_breaks() {
        let text = "aa\nbb";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths(
            text,
            &clusters,
            Some(2.0),
            Some(2.0),
            Some(2.0),
            4.0,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 2 },
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_planner_does_not_split_a_terminal_segment_that_already_fits() {
        let mut scratch = TextLinePlanScratch::default();
        let ordinary = "aa bb";
        let lines = plan_text_lines_with_edge_widths(
            ordinary,
            &one_cluster_per_character(ordinary),
            None,
            Some(6.0),
            None,
            10.0,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].range, TextRange { start: 0, len: 5 });
        assert!(!lines[0].overflows);
        assert_lines_cover_source(ordinary, lines);

        let mandatory = "aa\nbb cc";
        let lines = plan_text_lines_with_edge_widths(
            mandatory,
            &one_cluster_per_character(mandatory),
            None,
            Some(6.0),
            None,
            10.0,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|line| line.range).collect::<Vec<_>>(),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 5 }
            ]
        );
        assert!(lines.iter().all(|line| !line.overflows));
        assert_lines_cover_source(mandatory, lines);
    }

    #[test]
    fn line_planner_combines_first_and_final_widths_for_a_single_line() {
        let text = "bb";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_edge_widths(
            text,
            &clusters,
            Some(1.0),
            Some(2.0),
            Some(0.5),
            4.0,
            &mut scratch,
        )
        .unwrap();

        assert_eq!(lines.len(), 1);
        assert!(lines[0].overflows);
        assert_lines_cover_source(text, lines);
    }

    #[test]
    fn line_planner_rejects_a_break_crossed_by_any_shaped_run_cluster() {
        let text = "日本語";
        let clusters = [
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 6 },
                advance: 2.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 0, len: 3 },
                advance: 1.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 3, len: 3 },
                advance: 1.0,
            },
            ShapedClusterMetric {
                range: TextRange { start: 6, len: 3 },
                advance: 1.0,
            },
        ];
        let lines = plan_text_lines(text, &clusters, 1.0).unwrap();

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].range, TextRange { start: 0, len: 6 });
        assert_eq!(lines[1].range, TextRange { start: 6, len: 3 });
        assert!(lines[0].overflows);
        assert_lines_cover_source(text, &lines);
    }

    #[test]
    fn line_planner_validates_width_and_complete_cluster_coverage() {
        let text = "abc";
        let clusters = one_cluster_per_character(text);
        let mut scratch = TextLinePlanScratch::default();

        assert_eq!(
            plan_text_lines(text, &clusters, f32::INFINITY),
            Err(LineBreakPlanError::InvalidWidth)
        );
        assert_eq!(
            plan_text_lines_with_first_line_width(text, &clusters, -1.0, 10.0, &mut scratch),
            Err(LineBreakPlanError::InvalidWidth)
        );
        assert_eq!(
            plan_text_lines_with_edge_widths(
                text,
                &clusters,
                None,
                Some(f32::NAN),
                None,
                10.0,
                &mut scratch,
            ),
            Err(LineBreakPlanError::InvalidWidth)
        );
        assert_eq!(
            plan_text_lines(text, &clusters[..2], 10.0),
            Err(LineBreakPlanError::InvalidCluster)
        );
        assert_eq!(
            plan_text_lines(
                "",
                &[ShapedClusterMetric {
                    range: TextRange { start: 0, len: 1 },
                    advance: 1.0,
                }],
                10.0,
            ),
            Err(LineBreakPlanError::InvalidCluster)
        );
        assert_eq!(
            plan_text_lines(
                "a\nb",
                &[ShapedClusterMetric {
                    range: TextRange { start: 0, len: 3 },
                    advance: 2.0,
                }],
                10.0,
            ),
            Err(LineBreakPlanError::InvalidCluster)
        );
    }

    #[test]
    fn reusable_line_planner_scratch_matches_output_and_reports_retained_capacity() {
        let text = "日本語 long-token";
        let clusters = one_cluster_per_character(text);
        let expected = plan_text_lines(text, &clusters, 4.0).unwrap();
        let mut scratch = TextLinePlanScratch::default();

        assert_eq!(
            plan_text_lines_with_scratch(text, &clusters, 4.0, &mut scratch).unwrap(),
            expected
        );
        let retained_capacity = scratch.retained_capacity_bytes();
        assert!(retained_capacity > 0);

        for _ in 0..3 {
            assert_eq!(
                plan_text_lines_with_scratch(text, &clusters, 4.0, &mut scratch).unwrap(),
                expected
            );
            assert_eq!(scratch.retained_capacity_bytes(), retained_capacity);
        }

        plan_text_lines_with_scratch("", &[], 4.0, &mut scratch).unwrap();
        scratch.trim_to_fit();
        assert!(scratch.retained_capacity_bytes() < retained_capacity);
    }
}
