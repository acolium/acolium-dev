#![forbid(unsafe_code)]
//! Initial non-recursive normal-flow layout.

use std::num::NonZeroU32;
use std::sync::Arc;

use acro_dom::{Document, NodeKind};
use acro_foundation::{Cursor, NodeId};
use acro_geometry::{AxisClip, ClipAxes, CornerMask, CornerRadius, Point, Rect, RoundedRect, Size};
use acro_image::{ImageInfo, ImageResourceId, ImageResources};
use acro_style::{
    AbsoluteInsetEdges, AlignContent, AlignItems, AlignSelf, Border, BoxSizing, CanvasBackground,
    Color, ComputedStyle, Display, FlexBasis, FlexDirection, FlexWrap, Hyphens, JustifyContent,
    LengthPercentage, LineBreak, LineHeight, MAX_WORD_SPACING_PX, ObjectFit, ObjectPosition,
    Outline, Overflow, OverflowWrap, PointerEvents, Position, StyleTree, TabSize, TextAlign,
    TextAlignLast, TextDecorationLine, TextDecorationStyle, TextJustify, UserSelect, VerticalAlign,
    Visibility, WhiteSpace, WordBreak,
};
use acro_text::{
    CssLineBreakMode, FinalSigmaContext, FinalSigmaContextScanner, LetterSpacingMetric,
    LineBreakContext, LineBreakPlanError, LineBreakWritingSystem,
    MAX_RENDERED_TEXT_BYTES_PER_COLLECTION, MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION,
    MAX_TEXT_TRANSFORM_CONTEXT_BYTES_PER_COLLECTION, PlannedTextLine, ShapedClusterMetric,
    ShapedText, ShapedTextId, SoftHyphenBreakMode, TextCaseOperation, TextDirection,
    TextLinePlanScratch, TextLineWidths, TextResourceId, TextResources, TextResourcesBuilder,
    TextTransformOptions, TextWrapMode, WordBreakMode, effective_letter_spacing,
    is_break_spaces_separator, is_keep_all_unit, is_unicode_17_lowercase,
    is_unicode_17_typographic_letter, is_zero_width_formatting_text,
    plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens,
    unicode_17_canonical_combining_class,
};
use unicode_bidi::BidiInfo;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

pub use acro_text::TextRange;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterSpacingRequest {
    pub value: f32,
    pub apply_to_glyphs: bool,
}

pub trait TextMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size;

    fn shape_styled(
        &self,
        _text: &str,
        _font_size: f32,
        _font_weight: u16,
        _italic: bool,
        _direction: TextDirection,
    ) -> Option<Arc<ShapedText>> {
        None
    }

    fn shape_styled_for_letter_spacing(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        italic: bool,
        direction: TextDirection,
        letter_spacing: LetterSpacingRequest,
    ) -> Option<Arc<ShapedText>> {
        let mut shaped = self.shape_styled(text, font_size, font_weight, italic, direction)?;
        if letter_spacing.apply_to_glyphs
            && letter_spacing.value != 0.0
            && !acro_text::apply_shaped_letter_spacing(
                Arc::make_mut(&mut shaped),
                text,
                letter_spacing.value,
            )
        {
            return None;
        }
        Some(shaped)
    }

    fn measure_styled(&self, text: &str, font_size: f32, _font_weight: u16, _italic: bool) -> Size {
        self.measure(text, font_size)
    }

    /// Measure text when its display path emits glyphs one scalar at a time.
    /// Implementations with a distinct unshaped renderer should override this method.
    fn measure_unshaped_styled(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    ) -> Size {
        self.measure_styled(text, font_size, font_weight, italic)
    }

    /// Return the cursor advance at a UTF-8 boundary in a complete unshaped run.
    /// Renderers with contextual glyph placement should override the prefix-based default.
    fn measure_unshaped_caret_advance(
        &self,
        text: &str,
        byte_offset: usize,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    ) -> f32 {
        text.get(..byte_offset)
            .map(|prefix| {
                self.measure_unshaped_styled(prefix, font_size, font_weight, italic)
                    .width
            })
            .unwrap_or(0.0)
    }
}

struct UnshapedTextMeasurer<'a>(&'a dyn TextMeasurer);

impl TextMeasurer for UnshapedTextMeasurer<'_> {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        self.0.measure(text, font_size)
    }

    fn measure_styled(&self, text: &str, font_size: f32, font_weight: u16, italic: bool) -> Size {
        self.0.measure_styled(text, font_size, font_weight, italic)
    }

    fn measure_unshaped_styled(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    ) -> Size {
        self.0
            .measure_unshaped_styled(text, font_size, font_weight, italic)
    }

    fn measure_unshaped_caret_advance(
        &self,
        text: &str,
        byte_offset: usize,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    ) -> f32 {
        self.0
            .measure_unshaped_caret_advance(text, byte_offset, font_size, font_weight, italic)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoxFragment {
    pub node: NodeId,
    pub rect: Rect,
    pub background: Color,
    pub background_clip: acro_style::BackgroundClip,
    /// One-based index into `LayoutOutput::background_clip_paddings` for content-box fills.
    pub background_clip_padding: Option<NonZeroU32>,
    pub border: Border,
    pub outline: Outline,
    pub border_radii: [CornerRadius; 4],
    pub border_radius_corners: CornerMask,
    pub cursor: Cursor,
    pub pointer_events: PointerEvents,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextFragment {
    pub node: NodeId,
    pub source: TextResourceId,
    /// Bidi direction for source-order selection geometry.
    pub direction: TextDirection,
    pub range: TextRange,
    pub shaped_text: Option<ShapedTextId>,
    pub rect: Rect,
    /// Optional local paint clip used by single-line controls.
    pub clip_rect: Option<Rect>,
    pub baseline_y: f32,
    pub baseline_follows_line: bool,
    /// Whether this fragment participates in page text selection and copy hit regions.
    pub selectable: bool,
    /// Whether CSS user-select allows page selection of this fragment.
    pub selection_enabled: bool,
    pub color: Color,
    pub cursor: Cursor,
    pub pointer_events: PointerEvents,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    /// Additional tracking for unshaped fallback glyphs or bounded post-shaping justification.
    pub letter_spacing: f32,
    /// Extra advance after the final cluster at a supported inline text boundary.
    pub trailing_spacing: f32,
    /// Advance of a collapsed whitespace gap following this fragment.
    pub collapsed_spacing: f32,
    /// Advance of a collapsed whitespace gap immediately preceding this fragment.
    pub leading_collapsed_spacing: f32,
    pub text_decoration_line: TextDecorationLine,
    pub text_decoration_style: TextDecorationStyle,
    pub text_decoration_color: Color,
    pub link_target: Option<Arc<str>>,
    pub link_node: Option<NodeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageFragment {
    pub node: NodeId,
    pub resource: Option<ImageResourceId>,
    pub alt_text: Option<TextResourceId>,
    /// Concrete object size for `object-fit`; it may exceed `rect` and is clipped
    /// by paint. Hit testing and the element's layout continue to use `rect`.
    pub object_size: Size,
    /// Two-axis percentage or pixel-length alignment for the concrete object within `rect`;
    /// edge offsets may be percentages or pixel lengths.
    pub object_position: ObjectPosition,
    pub rect: Rect,
    pub cursor: Cursor,
    pub pointer_events: PointerEvents,
    pub link_target: Option<Arc<str>>,
    pub link_node: Option<NodeId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyTextNode {
    pub node: NodeId,
    pub source: TextResourceId,
    pub hard_breaks_before: u32,
    pub selection_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PaintItemKind {
    Box,
    Image,
    TextInputSelection,
    Text,
    TextInputCaret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PaintItem {
    pub node_order: u32,
    pub kind: PaintItemKind,
    pub fragment_index: usize,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipContext {
    /// First descendant paint order covered by this block's overflow clip.
    pub start_order: u32,
    /// Exclusive end of the block's descendant subtree.
    pub end_order: u32,
    /// Box fragment used to refresh the clip after deferred flex/table sizing completes.
    pub source_box_index: u32,
    /// Number of nested rounded clips ending at this context, including itself.
    pub depth: u32,
    /// The block's rounded padding edge in document coordinates.
    pub shape: RoundedRect,
    /// Physical axes constrained by this context.
    pub axes: ClipAxes,
    /// Whether the clip edge follows the rounded padding edge.
    pub rounded: bool,
    /// Parent clip index, or `None` for the outermost clip.
    pub parent_clip: Option<usize>,
}

impl ClipContext {
    #[must_use]
    pub fn contains(self, point: Point) -> bool {
        AxisClip::new(self.shape.rect, self.axes).contains(point)
            && (!self.rounded || self.shape.contains(point))
    }
}

pub const MAX_CLIP_CONTEXT_DEPTH: u32 = 64;
pub const MAX_CLIP_CONTEXTS: usize = 65_536;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipState {
    /// Axis-aware intersection used for coarse visibility and GPU scissors.
    pub clip: Option<AxisClip>,
    /// Innermost clip context, whose parent links cover the full rounded chain.
    pub context_id: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextInputCaretFragment {
    pub node: NodeId,
    pub rect: Rect,
    pub clip_rect: Rect,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextInputSelectionFragment {
    pub node: NodeId,
    pub rect: Rect,
    pub additional_rects: Vec<Rect>,
    pub clip_rect: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextInputHitLine {
    /// The visual row used to choose a caret line from a pointer's vertical position.
    pub rect: Rect,
    pub text_origin_x: f32,
    pub text_width: f32,
    pub source: Option<TextResourceId>,
    pub range: TextRange,
    pub shaped_text: Option<ShapedTextId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextInputHitFragment {
    pub node: NodeId,
    pub rect: Rect,
    /// Current caret geometry used to identify a wrapped visual row.
    pub caret_rect: Option<Rect>,
    pub text_origin_x: f32,
    pub text_width: f32,
    pub source: Option<TextResourceId>,
    pub range: TextRange,
    pub shaped_text: Option<ShapedTextId>,
    /// Bounded visual rows for a multiline control; empty for a single-line input.
    pub lines: Option<Arc<[TextInputHitLine]>>,
    /// Absolute visual row represented by the first retained line, including overscan.
    pub first_visual_line_index: usize,
    /// First visual row currently shown inside the control's clip.
    pub visible_visual_line_start: usize,
    pub visible_line_count: usize,
    pub total_visual_line_count: usize,
}

/// Compact wheel-scroll metadata for a multiline text control.
///
/// Unlike `TextInputHitFragment`, this does not retain per-row caret or text geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextareaScrollHitRegion {
    pub node: NodeId,
    /// Index of the finalized control box used to resolve the content rect origin.
    pub box_index: usize,
    /// Content scrollport in document coordinates after inline baseline alignment.
    pub content_rect: Rect,
    pub visible_line_count: usize,
    pub total_visual_line_count: usize,
    pub total_visual_line_count_is_exact: bool,
    pub content_width: f32,
    pub line_height: f32,
}

/// Returns the number of complete visual rows that fit in a textarea scrollport.
///
/// A partially visible row remains renderable, but does not reduce the maximum
/// row-aligned scroll position.
pub fn textarea_scrollable_line_count(content_height: f32, line_height: f32) -> usize {
    if !content_height.is_finite() || !line_height.is_finite() || line_height <= 0.0 {
        return 1;
    }
    let row_count = content_height.max(0.0) / line_height;
    if !row_count.is_finite() {
        return MAX_TEXTAREA_ROWS;
    }
    let nearest_row_count = row_count.round();
    let rounding_tolerance = f32::EPSILON * row_count.abs().max(1.0) * 4.0;
    let complete_rows = if (row_count - nearest_row_count).abs() <= rounding_tolerance {
        nearest_row_count
    } else {
        row_count.floor()
    };
    (complete_rows as usize).clamp(1, MAX_TEXTAREA_ROWS)
}

/// Bounded layout metadata for a scrollable ordinary block.
///
/// This describes the scrollport and its flow-content range; it does not apply a scroll offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockScrollPort {
    pub node: NodeId,
    /// Index of the box fragment whose padding edge defines this port.
    pub source_box_index: u32,
    pub start_order: u32,
    pub end_order: u32,
    pub clip_context_id: usize,
    pub viewport_rect: Rect,
    /// Natural normal-flow descendant height before the block's height constraint.
    pub content_height: f32,
    /// Natural normal-flow descendant width before the block's width constraint.
    pub content_width: f32,
    /// The used content-box height; padding is represented by `viewport_rect`.
    pub used_content_height: f32,
    /// The used content-box width; padding is represented by `viewport_rect`.
    pub used_content_width: f32,
    /// The flow-derived vertical range; positioned overflow is not included.
    pub max_scroll_y: f32,
    /// The flow-derived horizontal range; positioned overflow is not included.
    pub max_scroll_x: f32,
}

/// One supported non-root block/flex opacity subtree in visual preorder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutOpacityGroup {
    pub node: NodeId,
    pub parent_group: Option<u32>,
    pub start_order: u32,
    pub end_order: u32,
    pub opacity: f32,
}

pub struct ClipContextCursor<'a> {
    contexts: &'a [ClipContext],
    next_context: usize,
    active: Vec<ActiveClip>,
}

#[derive(Clone, Copy)]
struct ActiveClip {
    end_order: u32,
    clip: AxisClip,
    context_id: usize,
}

impl<'a> ClipContextCursor<'a> {
    #[must_use]
    pub fn new(contexts: &'a [ClipContext]) -> Self {
        Self {
            contexts,
            next_context: 0,
            active: Vec::new(),
        }
    }

    #[must_use]
    pub fn clip_for_order(&mut self, order: u32) -> ClipState {
        while self
            .active
            .last()
            .is_some_and(|clip| clip.end_order <= order)
        {
            self.active.pop();
        }
        while let Some(context) = self.contexts.get(self.next_context) {
            if context.start_order > order {
                break;
            }
            self.next_context += 1;
            if context.end_order <= order {
                continue;
            }
            self.active.reserve(1);
            let clip = AxisClip::new(context.shape.rect, context.axes);
            let clip = self
                .active
                .last()
                .map_or(clip, |parent| parent.clip.intersection_or_empty(clip));
            self.active.push(ActiveClip {
                end_order: context.end_order,
                clip,
                context_id: self.next_context - 1,
            });
        }
        self.active
            .last()
            .map_or(ClipState::default(), |clip| ClipState {
                clip: Some(clip.clip),
                context_id: Some(clip.context_id),
            })
    }

    #[must_use]
    pub fn capacity_bytes(&self) -> usize {
        self.active
            .capacity()
            .saturating_mul(std::mem::size_of::<ActiveClip>())
    }
}

/// Baseline-relative font metrics and the preferred contribution from `line-height`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlineMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_height: f32,
}

impl InlineMetrics {
    /// Use all shaped faces for `normal` line-height, including font fallback.
    #[must_use]
    pub fn normal_text(shaped: &ShapedText) -> Self {
        Self {
            ascent: shaped.ascent,
            descent: shaped.descent,
            line_height: shaped.line_height.max(shaped.ascent + shaped.descent),
        }
    }

    /// Use the first available face's metrics with a resolved, non-`normal` line height.
    #[must_use]
    pub const fn specified_text(shaped: &ShapedText, line_height: f32) -> Self {
        Self {
            ascent: shaped.primary_ascent,
            descent: shaped.primary_descent,
            line_height,
        }
    }

    /// The current atomic-inline rule aligns a replaced image's bottom edge to the baseline.
    #[must_use]
    pub const fn replaced_inline(height: f32) -> Self {
        Self {
            ascent: height,
            descent: 0.0,
            line_height: height,
        }
    }

    fn leading(self) -> Option<f32> {
        if !(self.ascent.is_finite()
            && self.descent.is_finite()
            && self.line_height.is_finite()
            && self.ascent >= 0.0
            && self.descent >= 0.0
            && self.line_height >= 0.0)
        {
            return None;
        }
        let leading = (self.line_height - self.ascent - self.descent) * 0.5;
        leading.is_finite().then_some(leading)
    }

    /// The line-box contribution above the aligned baseline after half-leading is applied.
    #[must_use]
    pub fn layout_ascent(self) -> Option<f32> {
        let ascent = self.ascent + self.leading()?;
        ascent.is_finite().then_some(ascent)
    }

    /// The line-box contribution below the aligned baseline after half-leading is applied.
    #[must_use]
    pub fn layout_descent(self) -> Option<f32> {
        let descent = self.descent + self.leading()?;
        descent.is_finite().then_some(descent)
    }
}

/// The shared baseline position and extents for one logical line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineBoxMetrics {
    pub ascent: f32,
    pub descent: f32,
}

impl LineBoxMetrics {
    #[must_use]
    pub fn height(self) -> f32 {
        self.ascent + self.descent
    }

    /// Return a fragment's line-box top offset from the shared line-box top.
    #[must_use]
    pub fn fragment_top(self, metrics: InlineMetrics) -> Option<f32> {
        if !self.ascent.is_finite() || !self.descent.is_finite() {
            return None;
        }
        let top = self.ascent - metrics.layout_ascent()?;
        top.is_finite().then_some(top)
    }
}

/// Compute a line's shared baseline extents from font and replaced-inline contributions.
///
/// Natural ascent/descent remain separate from leading: the difference between each preferred
/// line height and its natural metrics is divided equally above and below the baseline.
#[must_use]
pub fn line_box_metrics(items: &[InlineMetrics]) -> Option<LineBoxMetrics> {
    let mut result: Option<LineBoxMetrics> = None;
    for item in items {
        let ascent = item.layout_ascent()?;
        let descent = item.layout_descent()?;
        result = Some(match result {
            Some(mut result) => {
                result.ascent = result.ascent.max(ascent);
                result.descent = result.descent.max(descent);
                result
            }
            None => LineBoxMetrics { ascent, descent },
        });
    }
    let result = result.unwrap_or_default();
    result.height().is_finite().then_some(result)
}

struct FinalSigmaContextMap {
    contexts: Vec<FinalSigmaContext>,
    turkic_lowercase_offsets: Vec<TurkicLowercaseContextOffset>,
    turkic_lowercase_budget_fallback: bool,
    peak_capacity_bytes: usize,
}

#[derive(Clone, Copy)]
struct TurkicLowercaseContextOffset {
    node: NodeId,
    source_offset: u32,
}

impl FinalSigmaContextMap {
    fn context_offsets_for<'a>(&self, node: NodeId, scratch: &'a mut Vec<u32>) -> &'a [u32] {
        scratch.clear();
        if self.turkic_lowercase_budget_fallback {
            return scratch;
        }
        let start = self
            .turkic_lowercase_offsets
            .partition_point(|offset| offset.node.index() < node.index());
        for offset in self.turkic_lowercase_offsets[start..]
            .iter()
            .take_while(|offset| offset.node == node)
        {
            scratch.push(offset.source_offset);
        }
        scratch
    }
}

#[derive(Clone)]
struct CapitalizeNodeMarks {
    node: NodeId,
    offsets: Arc<[u32]>,
}

struct CapitalizeTextSpan {
    node: NodeId,
    start: usize,
    end: usize,
    capitalize: bool,
}

#[derive(Clone, Copy)]
struct CapitalizePoint {
    node: NodeId,
    source_offset: u32,
}

struct CapitalizeMarkMap {
    by_node: Vec<CapitalizeNodeMarks>,
    peak_capacity_bytes: usize,
    budget_fallback: bool,
}

impl CapitalizeMarkMap {
    fn offsets_for(&self, node: NodeId) -> &[u32] {
        self.by_node
            .binary_search_by_key(&node.index(), |entry| entry.node.index())
            .ok()
            .and_then(|index| self.by_node.get(index))
            .map_or(&[], |entry| entry.offsets.as_ref())
    }
}

fn build_final_sigma_context_map(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
) -> Option<FinalSigmaContextMap> {
    if !styles.has_lowercase_text_transform() {
        return None;
    }

    let mut contexts = vec![FinalSigmaContext::default(); document.len()];
    let mut text_run = Vec::new();
    let mut traversal = Vec::new();
    let mut turkic_lowercase_offsets = Vec::new();
    let mut turkic_lowercase_budget_fallback = false;
    for root in document.node_ids() {
        let Some(node) = document.node(root) else {
            continue;
        };
        let style = style_for_viewport(styles, root, viewport);
        if !is_final_sigma_context_root(document, styles, viewport, root, node.kind(), style) {
            continue;
        }
        if style.display == Display::Flex {
            collect_flex_final_sigma_contexts(
                document,
                styles,
                viewport,
                root,
                &mut contexts,
                &mut text_run,
                &mut turkic_lowercase_offsets,
                &mut turkic_lowercase_budget_fallback,
            );
        } else {
            collect_inline_final_sigma_contexts(
                document,
                styles,
                viewport,
                root,
                &mut contexts,
                &mut text_run,
                &mut traversal,
                &mut turkic_lowercase_offsets,
                &mut turkic_lowercase_budget_fallback,
            );
        }
    }

    if !turkic_lowercase_budget_fallback {
        turkic_lowercase_offsets
            .sort_unstable_by_key(|offset| (offset.node.index(), offset.source_offset));
    }
    let peak_capacity_bytes = contexts
        .capacity()
        .saturating_mul(std::mem::size_of::<FinalSigmaContext>())
        .saturating_add(
            text_run
                .capacity()
                .saturating_mul(std::mem::size_of::<NodeId>()),
        )
        .saturating_add(
            traversal
                .capacity()
                .saturating_mul(std::mem::size_of::<NodeId>()),
        )
        .saturating_add(
            turkic_lowercase_offsets
                .capacity()
                .saturating_mul(std::mem::size_of::<TurkicLowercaseContextOffset>()),
        );
    Some(FinalSigmaContextMap {
        contexts,
        turkic_lowercase_offsets,
        turkic_lowercase_budget_fallback,
        peak_capacity_bytes,
    })
}

fn build_capitalize_mark_map(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
) -> Option<CapitalizeMarkMap> {
    if !styles.has_capitalize_text_transform() {
        return None;
    }

    let mut run = String::new();
    let mut spans = Vec::new();
    let mut points = Vec::new();
    let mut traversal = Vec::new();
    let mut scanned_bytes = 0usize;
    let mut budget_fallback = false;
    for root in document.node_ids() {
        let Some(node) = document.node(root) else {
            continue;
        };
        let style = style_for_viewport(styles, root, viewport);
        if !is_final_sigma_context_root(document, styles, viewport, root, node.kind(), style) {
            continue;
        }
        if style.display == Display::Flex {
            collect_flex_capitalize_marks(
                document,
                styles,
                viewport,
                root,
                &mut run,
                &mut spans,
                &mut points,
                &mut scanned_bytes,
                &mut budget_fallback,
            );
        } else {
            collect_inline_capitalize_marks(
                document,
                styles,
                viewport,
                root,
                &mut run,
                &mut spans,
                &mut points,
                &mut traversal,
                &mut scanned_bytes,
                &mut budget_fallback,
            );
        }
        if budget_fallback {
            break;
        }
    }

    points.sort_unstable_by_key(|point| (point.node.index(), point.source_offset));
    let mut by_node = Vec::new();
    let mut cursor = 0usize;
    while cursor < points.len() {
        let node = points[cursor].node;
        let start = cursor;
        while points.get(cursor).is_some_and(|point| point.node == node) {
            cursor += 1;
        }
        let offsets = points[start..cursor]
            .iter()
            .map(|point| point.source_offset)
            .collect::<Vec<_>>();
        by_node.push(CapitalizeNodeMarks {
            node,
            offsets: offsets.into(),
        });
    }
    if budget_fallback {
        by_node.clear();
    }
    let peak_capacity_bytes = run
        .capacity()
        .saturating_add(
            spans
                .capacity()
                .saturating_mul(std::mem::size_of::<CapitalizeTextSpan>()),
        )
        .saturating_add(
            points
                .capacity()
                .saturating_mul(std::mem::size_of::<CapitalizePoint>()),
        )
        .saturating_add(
            traversal
                .capacity()
                .saturating_mul(std::mem::size_of::<NodeId>()),
        )
        .saturating_add(
            by_node
                .capacity()
                .saturating_mul(std::mem::size_of::<CapitalizeNodeMarks>()),
        )
        .saturating_add(
            by_node
                .iter()
                .map(|entry| {
                    entry
                        .offsets
                        .len()
                        .saturating_mul(std::mem::size_of::<u32>())
                })
                .fold(0usize, usize::saturating_add),
        );
    Some(CapitalizeMarkMap {
        by_node,
        peak_capacity_bytes,
        budget_fallback,
    })
}

#[allow(clippy::too_many_arguments)]
fn collect_inline_capitalize_marks(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    root: NodeId,
    run: &mut String,
    spans: &mut Vec<CapitalizeTextSpan>,
    points: &mut Vec<CapitalizePoint>,
    traversal: &mut Vec<NodeId>,
    scanned_bytes: &mut usize,
    budget_fallback: &mut bool,
) {
    run.clear();
    spans.clear();
    traversal.clear();
    let Some(root_node) = document.node(root) else {
        return;
    };
    if matches!(root_node.kind(), NodeKind::Element(element) if is_final_sigma_atomic_inline(element))
    {
        return;
    }
    let mut current = root_node.first_child();
    while current.is_some() || !traversal.is_empty() {
        let Some(node_id) = current else {
            current = traversal.pop();
            continue;
        };
        let Some(node) = document.node(node_id) else {
            current = None;
            continue;
        };
        let next_sibling = node.next_sibling();
        match node.kind() {
            NodeKind::Text(text) => {
                let style = style_for_viewport(styles, node_id, viewport);
                if style.display != Display::None {
                    append_capitalize_text(
                        node_id,
                        text,
                        styles.text_transform_components(node_id).has_capitalize(),
                        run,
                        spans,
                        scanned_bytes,
                        budget_fallback,
                    );
                }
                current = next_sibling;
            }
            NodeKind::Element(element) => {
                let style = style_for_viewport(styles, node_id, viewport);
                if style.display == Display::None
                    || matches!(style.position, Position::Absolute | Position::Fixed)
                {
                    current = next_sibling;
                } else if matches!(style.display, Display::Block | Display::Flex)
                    || is_final_sigma_atomic_inline(element)
                {
                    assign_capitalize_marks(run, spans, points, budget_fallback);
                    current = next_sibling;
                } else {
                    if let Some(next_sibling) = next_sibling {
                        if !push_capitalize_traversal(next_sibling, traversal, budget_fallback) {
                            break;
                        }
                    }
                    current = node.first_child();
                }
            }
            NodeKind::Document => {
                if let Some(next_sibling) = next_sibling {
                    if !push_capitalize_traversal(next_sibling, traversal, budget_fallback) {
                        break;
                    }
                }
                current = node.first_child();
            }
        }
        if *budget_fallback {
            break;
        }
    }
    assign_capitalize_marks(run, spans, points, budget_fallback);
}

#[allow(clippy::too_many_arguments)]
fn collect_flex_capitalize_marks(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    root: NodeId,
    run: &mut String,
    spans: &mut Vec<CapitalizeTextSpan>,
    points: &mut Vec<CapitalizePoint>,
    scanned_bytes: &mut usize,
    budget_fallback: &mut bool,
) {
    run.clear();
    spans.clear();
    let Some(root_node) = document.node(root) else {
        return;
    };
    let mut child = root_node.first_child();
    while let Some(node_id) = child {
        let Some(node) = document.node(node_id) else {
            break;
        };
        child = node.next_sibling();
        match node.kind() {
            NodeKind::Text(text) => {
                if style_for_viewport(styles, node_id, viewport).display != Display::None {
                    append_capitalize_text(
                        node_id,
                        text,
                        styles.text_transform_components(node_id).has_capitalize(),
                        run,
                        spans,
                        scanned_bytes,
                        budget_fallback,
                    );
                }
            }
            NodeKind::Element(_) => {
                let style = style_for_viewport(styles, node_id, viewport);
                if style.display != Display::None
                    && !matches!(style.position, Position::Absolute | Position::Fixed)
                {
                    assign_capitalize_marks(run, spans, points, budget_fallback);
                }
            }
            NodeKind::Document => assign_capitalize_marks(run, spans, points, budget_fallback),
        }
        if *budget_fallback {
            break;
        }
    }
    assign_capitalize_marks(run, spans, points, budget_fallback);
}

fn append_capitalize_text(
    node: NodeId,
    text: &str,
    capitalize: bool,
    run: &mut String,
    spans: &mut Vec<CapitalizeTextSpan>,
    scanned_bytes: &mut usize,
    budget_fallback: &mut bool,
) {
    if text.is_empty() {
        return;
    }
    let Some(next_scanned_bytes) = scanned_bytes.checked_add(text.len()) else {
        *budget_fallback = true;
        return;
    };
    if next_scanned_bytes > MAX_RENDERED_TEXT_BYTES_PER_COLLECTION
        || spans
            .len()
            .saturating_add(1)
            .saturating_mul(std::mem::size_of::<CapitalizeTextSpan>())
            > MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION
    {
        *budget_fallback = true;
        return;
    }
    let start = run.len();
    run.push_str(text);
    spans.push(CapitalizeTextSpan {
        node,
        start,
        end: run.len(),
        capitalize,
    });
    *scanned_bytes = next_scanned_bytes;
}

fn push_capitalize_traversal(
    node: NodeId,
    traversal: &mut Vec<NodeId>,
    budget_fallback: &mut bool,
) -> bool {
    if traversal
        .len()
        .saturating_add(1)
        .saturating_mul(std::mem::size_of::<NodeId>())
        > MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION
    {
        *budget_fallback = true;
        return false;
    }
    traversal.push(node);
    true
}

fn assign_capitalize_marks(
    run: &mut String,
    spans: &mut Vec<CapitalizeTextSpan>,
    points: &mut Vec<CapitalizePoint>,
    budget_fallback: &mut bool,
) {
    if *budget_fallback {
        run.clear();
        spans.clear();
        return;
    }
    if run.is_empty() {
        spans.clear();
        return;
    }
    let mut span_index = 0usize;
    for (word_start, word) in run.split_word_bound_indices() {
        let Some((letter_offset, letter)) = word
            .char_indices()
            .find(|(_, character)| is_unicode_17_typographic_letter(*character))
        else {
            continue;
        };
        if !is_unicode_17_lowercase(letter) {
            continue;
        }
        let absolute_offset = word_start.saturating_add(letter_offset);
        while spans
            .get(span_index)
            .is_some_and(|span| span.end <= absolute_offset)
        {
            span_index += 1;
        }
        let Some(span) = spans.get(span_index) else {
            continue;
        };
        if span.capitalize && span.start <= absolute_offset && absolute_offset < span.end {
            if let Ok(source_offset) = u32::try_from(absolute_offset - span.start) {
                if points
                    .len()
                    .saturating_add(1)
                    .saturating_mul(std::mem::size_of::<CapitalizePoint>())
                    > MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION
                {
                    points.clear();
                    *budget_fallback = true;
                    run.clear();
                    spans.clear();
                    return;
                }
                points.push(CapitalizePoint {
                    node: span.node,
                    source_offset,
                });
            }
        }
    }
    run.clear();
    spans.clear();
}

fn is_final_sigma_context_root(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    node_id: NodeId,
    kind: &NodeKind,
    style: ComputedStyle,
) -> bool {
    if style.display == Display::None {
        return false;
    }
    if matches!(kind, NodeKind::Document) {
        return true;
    }
    if !matches!(kind, NodeKind::Element(_)) {
        return false;
    }
    matches!(style.display, Display::Block | Display::Flex)
        || matches!(style.position, Position::Absolute | Position::Fixed)
        || document
            .node(node_id)
            .and_then(|node| node.parent())
            .is_some_and(|parent| {
                style_for_viewport(styles, parent, viewport).display == Display::Flex
            })
}

#[allow(clippy::too_many_arguments)]
fn collect_inline_final_sigma_contexts(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    root: NodeId,
    contexts: &mut [FinalSigmaContext],
    text_run: &mut Vec<NodeId>,
    traversal: &mut Vec<NodeId>,
    turkic_lowercase_offsets: &mut Vec<TurkicLowercaseContextOffset>,
    turkic_lowercase_budget_fallback: &mut bool,
) {
    text_run.clear();
    traversal.clear();
    let Some(root_node) = document.node(root) else {
        return;
    };
    if matches!(root_node.kind(), NodeKind::Element(element) if is_final_sigma_atomic_inline(element))
    {
        return;
    }
    let mut current = root_node.first_child();
    while current.is_some() || !traversal.is_empty() {
        let Some(node_id) = current else {
            current = traversal.pop();
            continue;
        };
        let Some(node) = document.node(node_id) else {
            current = None;
            continue;
        };
        let next_sibling = node.next_sibling();
        match node.kind() {
            NodeKind::Text(_) => {
                if style_for_viewport(styles, node_id, viewport).display != Display::None {
                    text_run.push(node_id);
                }
                current = next_sibling;
            }
            NodeKind::Element(element) => {
                let style = style_for_viewport(styles, node_id, viewport);
                if style.display == Display::None
                    || matches!(style.position, Position::Absolute | Position::Fixed)
                {
                    current = next_sibling;
                } else if matches!(style.display, Display::Block | Display::Flex)
                    || is_final_sigma_atomic_inline(element)
                {
                    assign_final_sigma_contexts(
                        document,
                        styles,
                        text_run,
                        contexts,
                        turkic_lowercase_offsets,
                        turkic_lowercase_budget_fallback,
                    );
                    current = next_sibling;
                } else {
                    if let Some(next_sibling) = next_sibling {
                        traversal.push(next_sibling);
                    }
                    current = node.first_child();
                }
            }
            NodeKind::Document => {
                if let Some(next_sibling) = next_sibling {
                    traversal.push(next_sibling);
                }
                current = node.first_child();
            }
        }
    }
    assign_final_sigma_contexts(
        document,
        styles,
        text_run,
        contexts,
        turkic_lowercase_offsets,
        turkic_lowercase_budget_fallback,
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_flex_final_sigma_contexts(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    root: NodeId,
    contexts: &mut [FinalSigmaContext],
    text_run: &mut Vec<NodeId>,
    turkic_lowercase_offsets: &mut Vec<TurkicLowercaseContextOffset>,
    turkic_lowercase_budget_fallback: &mut bool,
) {
    text_run.clear();
    let Some(root_node) = document.node(root) else {
        return;
    };
    let mut child = root_node.first_child();
    while let Some(node_id) = child {
        let Some(node) = document.node(node_id) else {
            break;
        };
        child = node.next_sibling();
        match node.kind() {
            NodeKind::Text(_) => {
                if style_for_viewport(styles, node_id, viewport).display != Display::None {
                    text_run.push(node_id);
                }
            }
            NodeKind::Element(_) => {
                let style = style_for_viewport(styles, node_id, viewport);
                if style.display != Display::None
                    && !matches!(style.position, Position::Absolute | Position::Fixed)
                {
                    assign_final_sigma_contexts(
                        document,
                        styles,
                        text_run,
                        contexts,
                        turkic_lowercase_offsets,
                        turkic_lowercase_budget_fallback,
                    );
                }
            }
            NodeKind::Document => assign_final_sigma_contexts(
                document,
                styles,
                text_run,
                contexts,
                turkic_lowercase_offsets,
                turkic_lowercase_budget_fallback,
            ),
        }
    }
    assign_final_sigma_contexts(
        document,
        styles,
        text_run,
        contexts,
        turkic_lowercase_offsets,
        turkic_lowercase_budget_fallback,
    );
}

fn assign_final_sigma_contexts(
    document: &Document,
    styles: &StyleTree,
    text_run: &mut Vec<NodeId>,
    contexts: &mut [FinalSigmaContext],
    turkic_lowercase_offsets: &mut Vec<TurkicLowercaseContextOffset>,
    turkic_lowercase_budget_fallback: &mut bool,
) {
    if text_run.is_empty() {
        return;
    }
    let mut scanner = FinalSigmaContextScanner::default();
    let mut preceding_i: Option<(NodeId, usize, bool)> = None;
    for node_id in text_run.iter().copied() {
        let Some(NodeKind::Text(text)) = document.node(node_id).map(|node| node.kind()) else {
            continue;
        };
        if let Some(context) = contexts.get_mut(node_id.index()) {
            *context = FinalSigmaContext::new(scanner.state(), false);
        }
        if styles.has_turkic_lowercase_text_transform() {
            let (transform, turkic_case_mapping) = styles.text_transform_for_node(node_id);
            let turkic_lowercase =
                turkic_case_mapping && transform.case() == acro_style::TextTransformCase::Lowercase;
            for (source_offset, character) in text.char_indices() {
                if character == '\u{0307}' && preceding_i.is_some() && turkic_lowercase {
                    push_turkic_lowercase_context_offset(
                        turkic_lowercase_offsets,
                        node_id,
                        source_offset,
                        turkic_lowercase_budget_fallback,
                    );
                }
                let combining_class = unicode_17_canonical_combining_class(character);
                if combining_class == 0 || combining_class == 230 {
                    if character != '\u{0307}' {
                        if let Some((preceding_node, preceding_offset, preceding_turkic)) =
                            preceding_i
                        {
                            if preceding_turkic {
                                push_turkic_lowercase_context_offset(
                                    turkic_lowercase_offsets,
                                    preceding_node,
                                    preceding_offset,
                                    turkic_lowercase_budget_fallback,
                                );
                            }
                        }
                    }
                    preceding_i = None;
                }
                if character == 'I' {
                    preceding_i = Some((node_id, source_offset, turkic_lowercase));
                }
            }
        }
        scanner.advance_text(text);
    }
    if let Some((preceding_node, preceding_offset, preceding_turkic)) = preceding_i {
        if preceding_turkic {
            push_turkic_lowercase_context_offset(
                turkic_lowercase_offsets,
                preceding_node,
                preceding_offset,
                turkic_lowercase_budget_fallback,
            );
        }
    }

    let mut scanner = FinalSigmaContextScanner::default();
    for node_id in text_run.iter().rev().copied() {
        let Some(NodeKind::Text(text)) = document.node(node_id).map(|node| node.kind()) else {
            continue;
        };
        if let Some(context) = contexts.get_mut(node_id.index()) {
            *context = FinalSigmaContext::new(context.preceding_cased(), scanner.state());
        }
        for character in text.chars().rev() {
            scanner.advance_character(character);
        }
    }
    text_run.clear();
}

fn push_turkic_lowercase_context_offset(
    offsets: &mut Vec<TurkicLowercaseContextOffset>,
    node: NodeId,
    source_offset: usize,
    budget_fallback: &mut bool,
) {
    let Ok(source_offset) = u32::try_from(source_offset) else {
        offsets.clear();
        *budget_fallback = true;
        return;
    };
    if *budget_fallback {
        return;
    }
    let next_bytes = offsets
        .len()
        .saturating_add(1)
        .saturating_mul(std::mem::size_of::<TurkicLowercaseContextOffset>());
    if next_bytes > MAX_TEXT_TRANSFORM_CONTEXT_BYTES_PER_COLLECTION {
        offsets.clear();
        *budget_fallback = true;
    } else {
        offsets.push(TurkicLowercaseContextOffset {
            node,
            source_offset,
        });
    }
}

fn is_final_sigma_atomic_inline(element: &acro_dom::ElementData) -> bool {
    matches!(
        element.tag_name.as_ref(),
        "audio"
            | "br"
            | "canvas"
            | "embed"
            | "iframe"
            | "img"
            | "input"
            | "object"
            | "select"
            | "textarea"
            | "video"
    )
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutOutput {
    pub boxes: Vec<BoxFragment>,
    /// Sparse content-box padding insets, indexed by `BoxFragment::background_clip_padding`.
    pub background_clip_paddings: Vec<[f32; 4]>,
    pub text: Vec<TextFragment>,
    pub images: Vec<ImageFragment>,
    pub text_input_selection: Option<TextInputSelectionFragment>,
    pub text_input_caret: Option<TextInputCaretFragment>,
    pub text_input_hit_fragment: Option<TextInputHitFragment>,
    pub textarea_scroll_hit_regions: Vec<TextareaScrollHitRegion>,
    pub block_scroll_ports: Vec<BlockScrollPort>,
    pub opacity_groups: Vec<LayoutOpacityGroup>,
    pub paint_order: Vec<PaintItem>,
    /// First visual node order occupied by viewport-fixed content, after out-of-flow ordering.
    pub viewport_fixed_start_order: Option<u32>,
    pub clip_contexts: Vec<ClipContext>,
    pub copy_text_nodes: Vec<CopyTextNode>,
    pub text_sources: TextResources,
    pub canvas_background: CanvasBackground,
    pub canvas_cursor: Option<Cursor>,
    pub content_size: Size,
    /// Peak capacity of active table-grid row and cell buffers, excluding allocator overhead.
    pub peak_table_grid_capacity_bytes: usize,
    /// Peak capacity of active inline-box contexts, excluding allocator overhead.
    pub peak_inline_box_context_capacity_bytes: usize,
    /// Peak capacity of inline-image alignment records, excluding allocator overhead.
    pub peak_inline_image_alignment_capacity_bytes: usize,
    /// Capacity of source/visual preorder and paint-order buffers, excluding allocator overhead.
    pub peak_node_order_capacity_bytes: usize,
    /// Peak capacity of active flex-item lists, excluding allocator overhead.
    pub peak_flex_item_capacity_bytes: usize,
    /// Peak capacity of temporary flex-item ordering indices, excluding allocator overhead.
    pub peak_flex_order_capacity_bytes: usize,
    /// Peak capacity of the active overflow-clip stack, excluding allocator overhead.
    pub peak_clip_stack_capacity_bytes: usize,
    /// Peak capacity of bounded textarea visual-row planning scratch, excluding allocator overhead.
    pub peak_textarea_visual_row_capacity_bytes: usize,
    /// Peak capacity of per-line word-space justification scratch, excluding allocator overhead.
    pub peak_justify_opportunity_capacity_bytes: usize,
    /// Peak capacity of bounded Unicode casing/word context maps and their traversal scratch.
    pub peak_text_transform_context_capacity_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayoutMemoryStats {
    pub box_fragment_count: usize,
    pub box_fragment_capacity_bytes: usize,
    pub background_clip_padding_count: usize,
    pub background_clip_padding_capacity_bytes: usize,
    pub text_fragment_count: usize,
    pub text_fragment_capacity_bytes: usize,
    pub image_fragment_count: usize,
    pub image_fragment_capacity_bytes: usize,
    pub textarea_scroll_hit_region_count: usize,
    pub textarea_scroll_hit_region_capacity_bytes: usize,
    pub block_scroll_port_count: usize,
    pub block_scroll_port_capacity_bytes: usize,
    pub opacity_group_count: usize,
    pub opacity_group_capacity_bytes: usize,
    pub paint_order_count: usize,
    pub paint_order_capacity_bytes: usize,
    pub clip_context_count: usize,
    pub clip_context_capacity_bytes: usize,
    pub copy_text_node_count: usize,
    pub copy_text_node_capacity_bytes: usize,
    pub peak_clip_stack_capacity_bytes: usize,
    pub peak_textarea_visual_row_capacity_bytes: usize,
    pub peak_justify_opportunity_capacity_bytes: usize,
    pub peak_text_transform_context_capacity_bytes: usize,
    pub peak_pass_scratch_capacity_bytes: usize,
}

impl LayoutMemoryStats {
    #[must_use]
    pub fn retained_bytes(self) -> usize {
        self.box_fragment_capacity_bytes
            .saturating_add(self.background_clip_padding_capacity_bytes)
            .saturating_add(self.text_fragment_capacity_bytes)
            .saturating_add(self.image_fragment_capacity_bytes)
            .saturating_add(self.textarea_scroll_hit_region_capacity_bytes)
            .saturating_add(self.block_scroll_port_capacity_bytes)
            .saturating_add(self.opacity_group_capacity_bytes)
            .saturating_add(self.paint_order_capacity_bytes)
            .saturating_add(self.clip_context_capacity_bytes)
            .saturating_add(self.copy_text_node_capacity_bytes)
    }
}

impl LayoutOutput {
    #[must_use]
    pub fn memory_stats(&self) -> LayoutMemoryStats {
        LayoutMemoryStats {
            box_fragment_count: self.boxes.len(),
            box_fragment_capacity_bytes: self
                .boxes
                .capacity()
                .saturating_mul(std::mem::size_of::<BoxFragment>()),
            background_clip_padding_count: self.background_clip_paddings.len(),
            background_clip_padding_capacity_bytes: self
                .background_clip_paddings
                .capacity()
                .saturating_mul(std::mem::size_of::<[f32; 4]>()),
            text_fragment_count: self.text.len(),
            text_fragment_capacity_bytes: self
                .text
                .capacity()
                .saturating_mul(std::mem::size_of::<TextFragment>()),
            image_fragment_count: self.images.len(),
            image_fragment_capacity_bytes: self
                .images
                .capacity()
                .saturating_mul(std::mem::size_of::<ImageFragment>()),
            textarea_scroll_hit_region_count: self.textarea_scroll_hit_regions.len(),
            textarea_scroll_hit_region_capacity_bytes: self
                .textarea_scroll_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<TextareaScrollHitRegion>()),
            block_scroll_port_count: self.block_scroll_ports.len(),
            block_scroll_port_capacity_bytes: self
                .block_scroll_ports
                .capacity()
                .saturating_mul(std::mem::size_of::<BlockScrollPort>()),
            opacity_group_count: self.opacity_groups.len(),
            opacity_group_capacity_bytes: self
                .opacity_groups
                .capacity()
                .saturating_mul(std::mem::size_of::<LayoutOpacityGroup>()),
            paint_order_count: self.paint_order.len(),
            paint_order_capacity_bytes: self
                .paint_order
                .capacity()
                .saturating_mul(std::mem::size_of::<PaintItem>()),
            clip_context_count: self.clip_contexts.len(),
            clip_context_capacity_bytes: self
                .clip_contexts
                .capacity()
                .saturating_mul(std::mem::size_of::<ClipContext>()),
            copy_text_node_count: self.copy_text_nodes.len(),
            copy_text_node_capacity_bytes: self
                .copy_text_nodes
                .capacity()
                .saturating_mul(std::mem::size_of::<CopyTextNode>()),
            peak_clip_stack_capacity_bytes: self.peak_clip_stack_capacity_bytes,
            peak_textarea_visual_row_capacity_bytes: self.peak_textarea_visual_row_capacity_bytes,
            peak_justify_opportunity_capacity_bytes: self.peak_justify_opportunity_capacity_bytes,
            peak_text_transform_context_capacity_bytes: self
                .peak_text_transform_context_capacity_bytes,
            peak_pass_scratch_capacity_bytes: self
                .peak_table_grid_capacity_bytes
                .saturating_add(self.peak_inline_box_context_capacity_bytes)
                .saturating_add(self.peak_inline_image_alignment_capacity_bytes)
                .saturating_add(self.peak_node_order_capacity_bytes)
                .saturating_add(self.peak_flex_item_capacity_bytes)
                .saturating_add(self.peak_flex_order_capacity_bytes)
                .saturating_add(self.peak_clip_stack_capacity_bytes)
                .saturating_add(self.peak_textarea_visual_row_capacity_bytes)
                .saturating_add(self.peak_justify_opportunity_capacity_bytes)
                .saturating_add(self.peak_text_transform_context_capacity_bytes),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    TextNodeTooLarge,
    TooManyTextResources,
    TooManyBoxFragments,
    TooManyBackgroundClipPaddings,
    TooManyClipContexts,
    ClipContextDepthExceeded,
    InvalidTextMetrics,
}

enum Event {
    Visit {
        node_id: NodeId,
        link_target: Option<ActiveLink>,
        ordered_list_ordinal: Option<u32>,
        parent_details_summary: Option<NodeId>,
        parent_details_open: bool,
    },
    ExitBlock {
        node_id: NodeId,
        node_order: u32,
        clip_box_index: Option<usize>,
        is_block_scroll_port: bool,
    },
    ExitInline,
    ExitTableRow,
    ExitFlexContainer,
    ExitFlexItem {
        item: FlexItem,
        output_start: FlexItemOutputStart,
    },
}

#[derive(Clone, Copy)]
struct FlexItemOutputStart {
    boxes: usize,
    text: usize,
    images: usize,
}

#[derive(Clone, Copy)]
struct FlexItem {
    node: NodeId,
    x: f32,
    y: f32,
    width: f32,
    cross_size: f32,
    align_items: AlignItems,
    stretch_height: Option<f32>,
    stretch_to_line: bool,
}

struct FlexContext {
    node: NodeId,
    content_start_x: f32,
    content_start_y: f32,
    content_width: f32,
    content_height: f32,
    items: Vec<FlexItem>,
    next_item: usize,
    retained_capacity_bytes: usize,
    order_capacity_bytes: usize,
    paint_order_changed: bool,
}

#[derive(Clone, Copy)]
struct FlexGaps {
    row: f32,
    column: f32,
}

#[derive(Clone, Copy)]
struct FlexOrdering<'a> {
    indices: &'a [usize],
    capacity_bytes: usize,
    changed: bool,
}

#[derive(Clone, Copy)]
struct FlexLine {
    start: usize,
    end: usize,
    origin: Point,
    size: Size,
}

#[derive(Clone, Copy)]
enum LineAlignment {
    Normal,
    Last,
}

#[derive(Clone, Copy)]
enum LineBreakCause {
    SoftWrap,
    Forced,
    Boundary,
}

#[derive(Clone, Debug, PartialEq)]
struct ActiveLink {
    node: NodeId,
    target: Arc<str>,
}

pub fn layout_document(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    measurer: &dyn TextMeasurer,
) -> Result<LayoutOutput, LayoutError> {
    layout_document_with_images(
        document,
        styles,
        viewport,
        measurer,
        &ImageResources::default(),
    )
}

pub fn layout_document_with_images(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
) -> Result<LayoutOutput, LayoutError> {
    layout_document_with_tab_refinement_limit(
        document,
        styles,
        viewport,
        measurer,
        images,
        MAX_TAB_PLAN_REFINEMENTS,
    )
}

fn layout_document_with_tab_refinement_limit(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    tab_plan_refinement_limit: usize,
) -> Result<LayoutOutput, LayoutError> {
    let final_sigma_context_map = build_final_sigma_context_map(document, styles, viewport);
    let capitalize_mark_map = build_capitalize_mark_map(document, styles, viewport);
    let mut output = LayoutOutput {
        canvas_background: styles.canvas_background(document),
        canvas_cursor: styles.canvas_cursor(document),
        ..LayoutOutput::default()
    };
    let mut text_input_caret_seed = None;
    let mut text_input_selection_seed = None;
    let mut text_input_hit_seed = None;
    let mut text_sources = TextResourcesBuilder::default();
    if capitalize_mark_map
        .as_ref()
        .is_some_and(|map| map.budget_fallback)
    {
        text_sources.record_transform_context_fallback();
    }
    if final_sigma_context_map
        .as_ref()
        .is_some_and(|map| map.turkic_lowercase_budget_fallback)
    {
        text_sources.record_transform_context_fallback();
    }
    let mut flow = Flow::new(viewport.width.max(0.0));
    let viewport_overflow = styles.viewport_overflow(document);
    let mut text_scratch = LayoutTextScratch::default();
    let mut turkic_context_offsets_scratch = Vec::new();
    let mut copy_hard_breaks_before_next_text = 0_u32;
    let mut node_order = vec![u32::MAX; document.len()];
    let mut flex_paint_parents = Vec::new();
    let mut has_opacity_group_candidate = false;
    let mut needs_out_of_flow_visual_order = false;
    let mut next_node_order = 0_u32;
    let mut events = vec![Event::Visit {
        node_id: document.root(),
        link_target: None,
        ordered_list_ordinal: None,
        parent_details_summary: None,
        parent_details_open: false,
    }];

    while let Some(event) = events.pop() {
        match event {
            Event::Visit {
                node_id,
                link_target,
                ordered_list_ordinal,
                parent_details_summary,
                parent_details_open,
            } => {
                let Some(node) = document.node(node_id) else {
                    continue;
                };
                if let Some(order) = node_order.get_mut(node_id.index()) {
                    *order = next_node_order;
                    next_node_order = next_node_order.saturating_add(1);
                }
                if let Some(next) = node.next_sibling() {
                    let next_ordered_list_ordinal = node.parent().and_then(|parent| {
                        let parent_is_ordered_list = matches!(
                            document.node(parent).map(|parent| parent.kind()),
                            Some(NodeKind::Element(element))
                                if element.tag_name.as_ref() == "ol"
                        );
                        parent_is_ordered_list.then(|| {
                            ordered_list_ordinal.unwrap_or(1).saturating_add(
                                if matches!(node.kind(), NodeKind::Element(element) if element.tag_name.as_ref() == "li") {
                                    1
                                } else {
                                    0
                                },
                            )
                        })
                    });
                    events.push(Event::Visit {
                        node_id: next,
                        link_target: link_target.clone(),
                        ordered_list_ordinal: next_ordered_list_ordinal,
                        parent_details_summary,
                        parent_details_open,
                    });
                }

                let mut style = style_for_viewport(styles, node_id, viewport);
                if viewport_overflow.source == Some(node_id) {
                    style.overflow_x = Overflow::Visible;
                    style.overflow_y = Overflow::Visible;
                }
                has_opacity_group_candidate |= is_opacity_group_candidate(node, style);
                let position_rank = positioned_paint_rank(style.position);
                if position_rank != 0 {
                    needs_out_of_flow_visual_order |= node.next_sibling().is_some_and(|next| {
                        position_rank
                            > positioned_paint_rank(
                                style_for_viewport(styles, next, viewport).position,
                            )
                    });
                }
                if style.display == Display::None {
                    continue;
                }
                let flex_item = flow.take_flex_item(node_id, node.parent());
                if let Some(item) = flex_item {
                    flow.begin_flex_item(item);
                    events.push(Event::ExitFlexItem {
                        item,
                        output_start: FlexItemOutputStart {
                            boxes: output.boxes.len(),
                            text: output.text.len(),
                            images: output.images.len(),
                        },
                    });
                }
                let mut text_control_is_placeholder = false;
                let mut text_control_value =
                    if style.display == Display::Inline && flex_item.is_none() {
                        match node.kind() {
                            NodeKind::Element(element)
                                if element.tag_name.eq_ignore_ascii_case("input") =>
                            {
                                if is_button_input_element(element) {
                                    document.button_input_render_value_cow(
                                        node_id,
                                        MAX_TEXT_INPUT_RENDER_BYTES,
                                    )
                                } else {
                                    document
                                        .text_input_render_value_or_placeholder_cow(
                                            node_id,
                                            MAX_TEXT_INPUT_RENDER_BYTES,
                                        )
                                        .map(|(value, is_placeholder)| {
                                            text_control_is_placeholder = is_placeholder;
                                            value
                                        })
                                }
                            }
                            NodeKind::Element(element)
                                if element.tag_name.eq_ignore_ascii_case("textarea") =>
                            {
                                document
                                    .textarea_render_value_or_placeholder_cow(
                                        node_id,
                                        MAX_TEXT_INPUT_RENDER_BYTES,
                                    )
                                    .map(|(value, is_placeholder)| {
                                        text_control_is_placeholder = is_placeholder;
                                        value
                                    })
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };
                let link_target = match node.kind() {
                    NodeKind::Element(element) => {
                        link_target_for(node_id, element, link_target.as_ref())
                    }
                    _ => link_target,
                };

                match node.kind() {
                    NodeKind::Document => {
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target,
                                ordered_list_ordinal: None,
                                parent_details_summary: document.details_summary(node_id),
                                parent_details_open: document.details_is_open(node_id)
                                    == Some(true),
                            });
                        }
                    }
                    NodeKind::Element(element)
                        if (element.tag_name.eq_ignore_ascii_case("input")
                            || element.tag_name.eq_ignore_ascii_case("textarea"))
                            && style.display == Display::Inline
                            && flex_item.is_none()
                            && text_control_value.is_some() =>
                    {
                        flow.clear_text_boundary_tail();
                        flow.flush_pending_margin();
                        let Some(value) = text_control_value.take() else {
                            continue;
                        };
                        let focused = styles.focus_target() == Some(node_id)
                            && !is_button_input_element(element);
                        let value = value.as_ref();
                        let mut measurement = measure_text_input(
                            element,
                            value,
                            style,
                            containing_block_width(&flow),
                            focused
                                || document
                                    .textarea_scroll_top_visual_line(node_id)
                                    .is_some_and(|scroll_top| scroll_top > 0),
                            measurer,
                        )?;
                        let multiline = measurement.multiline;
                        if multiline {
                            plan_textarea_visual_rows(
                                value,
                                measurement.visual_plan_value_len,
                                measurement.content_width,
                                style,
                                measurer,
                                &mut text_scratch,
                            )?;
                        }
                        let textarea_caret_offset = focused
                            .then(|| document.text_input_caret_offset(node_id))
                            .flatten()
                            .filter(|offset| *offset <= measurement.rendered_value_len);
                        let visible_line_start = if multiline {
                            textarea_visible_line_start(
                                &text_scratch.textarea_visual_rows,
                                textarea_scrollable_line_count(
                                    measurement.content_height,
                                    measurement.text_metrics.line_height,
                                ),
                                document
                                    .textarea_scroll_top_visual_line(node_id)
                                    .unwrap_or_default(),
                                textarea_caret_offset,
                            )
                        } else {
                            0
                        };
                        let border_widths = style.border.used_widths();
                        let [border_top, border_right, border_bottom, border_left] = border_widths;
                        let horizontal_edges =
                            style.padding_left + style.padding_right + border_left + border_right;
                        let vertical_edges =
                            style.padding_top + style.padding_bottom + border_top + border_bottom;
                        let outer_width = measurement.content_width + horizontal_edges;
                        let outer_height = measurement.content_height + vertical_edges;
                        let left_advance = style.margin_left + border_left + style.padding_left;
                        let right_advance = border_right + style.padding_right + style.margin_right;
                        let inline_advance =
                            left_advance + measurement.content_width + right_advance;
                        if !outer_width.is_finite()
                            || !outer_height.is_finite()
                            || !left_advance.is_finite()
                            || !right_advance.is_finite()
                            || !inline_advance.is_finite()
                        {
                            return Err(LayoutError::InvalidTextMetrics);
                        }
                        let closing_edge_width =
                            closing_inline_edge_width(&events, &flow, document, styles);
                        let space_width = if flow.pending_space && flow.x > flow.line_start_x {
                            pending_collapsed_space_width(
                                flow.pending_space_width,
                                measurer,
                                style.font_size,
                                style.font_weight,
                                style.italic,
                                style.word_spacing,
                                styles.text_transform_components(node_id).has_full_width(),
                            )?
                        } else {
                            0.0
                        };
                        if !space_width.is_finite() || space_width < 0.0 {
                            return Err(LayoutError::InvalidTextMetrics);
                        }
                        if !suppresses_soft_wrap(style.white_space)
                            && flow.x > flow.line_start_x
                            && flow.x
                                + space_width
                                + left_advance
                                + measurement.content_width
                                + right_advance
                                + closing_edge_width
                                > flow.width
                        {
                            flow.break_line(
                                &mut output.text,
                                &mut output.images,
                                &mut output.boxes,
                                LineAlignment::Normal,
                                LineBreakCause::SoftWrap,
                            );
                        }
                        if flow.pending_space && flow.x > flow.line_start_x {
                            flow.x += space_width;
                        }
                        flow.include_inline(
                            InlineMetrics::replaced_inline(outer_height),
                            output.text.len(),
                            output.images.len(),
                        );
                        flow.mark_inline_content();
                        let outer_origin_x = flow.x + style.margin_left;
                        let outer_origin_y = flow.baseline_y() - outer_height;
                        let content_origin_x = outer_origin_x + border_left + style.padding_left;
                        let content_top_inset = border_top + style.padding_top;
                        if !outer_origin_x.is_finite()
                            || !outer_origin_y.is_finite()
                            || !content_origin_x.is_finite()
                            || !(outer_origin_x + outer_width).is_finite()
                            || !(outer_origin_y + outer_height).is_finite()
                        {
                            return Err(LayoutError::InvalidTextMetrics);
                        }
                        let content_rect = Rect::new(
                            content_origin_x,
                            outer_origin_y + content_top_inset,
                            measurement.content_width,
                            measurement.content_height,
                        );
                        let text_top_from_outer_top = content_top_inset
                            + ((measurement.content_height - measurement.text_size.height)
                                .max(0.0)
                                * 0.5);
                        let text_alignment_offset = match style.text_align {
                            TextAlign::Left | TextAlign::Start | TextAlign::Justify => 0.0,
                            TextAlign::Center => {
                                (measurement.content_width - measurement.text_size.width).max(0.0)
                                    * 0.5
                            }
                            TextAlign::Right | TextAlign::End => {
                                (measurement.content_width - measurement.text_size.width).max(0.0)
                            }
                        };
                        let text_rect = Rect::new(
                            content_origin_x + text_alignment_offset,
                            outer_origin_y + text_top_from_outer_top,
                            measurement.text_size.width,
                            measurement.text_size.height,
                        );
                        let caret_advance = if focused && !multiline {
                            document
                                .text_input_caret_offset(node_id)
                                .map(|offset| {
                                    text_input_caret_advance(
                                        value,
                                        offset,
                                        &measurement,
                                        style,
                                        measurer,
                                    )
                                })
                                .transpose()?
                                .flatten()
                        } else {
                            None
                        };
                        let selection_advances = if focused && !multiline {
                            if let Some((start, end)) = document.text_input_selection_range(node_id)
                            {
                                let start = start.min(measurement.rendered_value_len);
                                let end = end.min(measurement.rendered_value_len);
                                if start < end {
                                    let start_advance = text_input_caret_advance(
                                        value,
                                        start,
                                        &measurement,
                                        style,
                                        measurer,
                                    )?;
                                    let end_advance = text_input_caret_advance(
                                        value,
                                        end,
                                        &measurement,
                                        style,
                                        measurer,
                                    )?;
                                    start_advance
                                        .zip(end_advance)
                                        .map(|(start, end)| (start.min(end), start.max(end)))
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        let text_baseline_from_outer_top =
                            text_top_from_outer_top + measurement.text_metrics.ascent;
                        let text_baseline_y = outer_origin_y + text_baseline_from_outer_top;
                        if !text_alignment_offset.is_finite()
                            || !text_top_from_outer_top.is_finite()
                            || !text_baseline_from_outer_top.is_finite()
                            || !text_baseline_y.is_finite()
                            || !text_rect.origin.x.is_finite()
                            || !text_rect.origin.y.is_finite()
                            || !(text_rect.origin.x + text_rect.size.width).is_finite()
                            || !(content_origin_x + measurement.content_width).is_finite()
                            || !(text_rect.origin.y + text_rect.size.height).is_finite()
                        {
                            return Err(LayoutError::InvalidTextMetrics);
                        }
                        let box_index = output.boxes.len();
                        flow.line_box_start.get_or_insert(box_index);
                        let mut outer_rect =
                            Rect::new(outer_origin_x, outer_origin_y, outer_width, outer_height);
                        offset_rect(&mut outer_rect, flow.output_offset_x, flow.output_offset_y);
                        output.boxes.push(BoxFragment {
                            node: node_id,
                            rect: outer_rect,
                            background: style.background,
                            background_clip: style.background_clip,
                            background_clip_padding: None,
                            border: style.border,
                            outline: style.outline,
                            border_radii: used_border_radii(style, outer_rect),
                            border_radius_corners: CornerMask::ALL,
                            cursor: if style.cursor == Cursor::Auto {
                                if is_button_input_element(element) {
                                    Cursor::Pointer
                                } else {
                                    Cursor::Text
                                }
                            } else {
                                style.cursor
                            },
                            pointer_events: style.pointer_events,
                        });
                        if multiline {
                            let line_height = measurement.text_metrics.line_height;
                            if line_height.is_finite() && line_height > 0.0 {
                                output
                                    .textarea_scroll_hit_regions
                                    .push(TextareaScrollHitRegion {
                                        node: node_id,
                                        box_index,
                                        content_rect: Rect::new(
                                            border_left + style.padding_left,
                                            content_top_inset,
                                            measurement.content_width,
                                            measurement.content_height,
                                        ),
                                        visible_line_count: measurement.visible_line_count,
                                        total_visual_line_count: text_scratch
                                            .textarea_visual_rows
                                            .len(),
                                        total_visual_line_count_is_exact: measurement
                                            .visual_plan_value_len
                                            == measurement.rendered_value_len,
                                        content_width: measurement.content_width,
                                        line_height,
                                    });
                            }
                        }
                        if let Some(caret_advance) = caret_advance {
                            text_input_caret_seed = Some(TextInputCaretSeed {
                                node: node_id,
                                box_index,
                                caret_x_from_outer: border_left
                                    + style.padding_left
                                    + text_alignment_offset
                                    + caret_advance,
                                caret_y_from_outer: text_top_from_outer_top,
                                caret_height: measurement.text_size.height,
                                content_left_from_outer: border_left + style.padding_left,
                                content_top_from_outer: content_top_inset,
                                content_size: Size::new(
                                    measurement.content_width,
                                    measurement.content_height,
                                ),
                                color: style.caret_color.used_color(style.color),
                            });
                        }
                        if let Some((selection_start, selection_end)) = selection_advances {
                            let selection_width = selection_end - selection_start;
                            if selection_width > 0.0 {
                                text_input_selection_seed = Some(TextInputSelectionSeed {
                                    node: node_id,
                                    box_index,
                                    rect: TextInputSelectionRectSeed {
                                        x_from_outer: border_left
                                            + style.padding_left
                                            + text_alignment_offset
                                            + selection_start,
                                        y_from_outer: text_top_from_outer_top,
                                        width: selection_width,
                                        height: measurement.text_size.height,
                                    },
                                    additional_rects: Vec::new(),
                                    content_left_from_outer: border_left + style.padding_left,
                                    content_top_from_outer: content_top_inset,
                                    content_size: Size::new(
                                        measurement.content_width,
                                        measurement.content_height,
                                    ),
                                });
                            }
                        }
                        let mut text_input_lines = Vec::with_capacity(if focused && multiline {
                            measurement
                                .visible_line_count
                                .saturating_add(2)
                                .min(MAX_TEXTAREA_ROWS + 2)
                        } else {
                            0
                        });
                        let mut text_fragment_style = style;
                        text_fragment_style.text_decoration_line = TextDecorationLine::None;
                        if text_control_is_placeholder {
                            if let Some((line, decoration_style, decoration_color)) =
                                styles.placeholder_text_decoration(node_id)
                            {
                                text_fragment_style.text_decoration_line = line;
                                text_fragment_style.text_decoration_style = decoration_style;
                                text_fragment_style.text_decoration_color = decoration_color;
                            }
                        }
                        let text_index = append_text_input_fragment(
                            TextInputFragmentContext {
                                node: node_id,
                                style: text_fragment_style,
                                color: if text_control_is_placeholder {
                                    styles.placeholder_color(node_id).unwrap_or(style.color)
                                } else {
                                    style.color
                                },
                                measurer,
                                scratch: &mut text_scratch,
                            },
                            value,
                            &mut measurement,
                            TextInputFragmentGeometry {
                                rect: text_rect,
                                clip_rect: content_rect,
                                baseline_y: text_baseline_y,
                                outer_origin_x,
                                outer_origin_y,
                            },
                            visible_line_start,
                            TextInputFragmentOutput {
                                text_resources: &mut text_sources,
                                fragments: &mut output.text,
                                hit_lines: (focused && multiline).then_some(&mut text_input_lines),
                            },
                        )?;
                        if focused && multiline {
                            if let Some(offset) = textarea_caret_offset {
                                if let Some((x, y, height)) = text_input_line_caret_position(
                                    value,
                                    offset,
                                    &text_input_lines,
                                    style,
                                    measurer,
                                )? {
                                    text_input_caret_seed = Some(TextInputCaretSeed {
                                        node: node_id,
                                        box_index,
                                        caret_x_from_outer: x,
                                        caret_y_from_outer: y,
                                        caret_height: height,
                                        content_left_from_outer: border_left + style.padding_left,
                                        content_top_from_outer: content_top_inset,
                                        content_size: Size::new(
                                            measurement.content_width,
                                            measurement.content_height,
                                        ),
                                        color: style.caret_color.used_color(style.color),
                                    });
                                }
                            }
                            if let Some((start, end)) = document.text_input_selection_range(node_id)
                            {
                                let start = start.min(measurement.rendered_value_len);
                                let end = end.min(measurement.rendered_value_len);
                                let rects = text_input_line_selection_rects(
                                    value,
                                    start.min(end),
                                    start.max(end),
                                    &text_input_lines,
                                    style,
                                    measurer,
                                )?;
                                let mut rects = rects.into_iter();
                                if let Some(rect) = rects.next() {
                                    text_input_selection_seed = Some(TextInputSelectionSeed {
                                        node: node_id,
                                        box_index,
                                        rect,
                                        additional_rects: rects.collect(),
                                        content_left_from_outer: border_left + style.padding_left,
                                        content_top_from_outer: content_top_inset,
                                        content_size: Size::new(
                                            measurement.content_width,
                                            measurement.content_height,
                                        ),
                                    });
                                }
                            }
                        }
                        if focused {
                            let (source, range, shaped_text) = if text_control_is_placeholder {
                                (None, TextRange { start: 0, len: 0 }, None)
                            } else {
                                text_index.and_then(|index| output.text.get(index)).map_or(
                                    (None, TextRange { start: 0, len: 0 }, None),
                                    |fragment| {
                                        (
                                            Some(fragment.source),
                                            fragment.range,
                                            fragment.shaped_text,
                                        )
                                    },
                                )
                            };
                            text_input_hit_seed = Some(TextInputHitSeed {
                                node: node_id,
                                box_index,
                                text_origin_x_from_outer: text_rect.origin.x - outer_origin_x,
                                text_width: text_rect.size.width,
                                content_left_from_outer: border_left + style.padding_left,
                                content_size: Size::new(
                                    measurement.content_width,
                                    measurement.content_height,
                                ),
                                source,
                                range,
                                shaped_text,
                                lines: text_input_lines,
                                first_visual_line_index: visible_line_start.saturating_sub(1),
                                visible_visual_line_start: visible_line_start,
                                visible_line_count: measurement.visible_line_count,
                                total_visual_line_count: text_scratch.textarea_visual_rows.len(),
                            });
                        }
                        flow.inline_image_alignments.push(InlineImageAlignment {
                            image_index: None,
                            text_index,
                            box_index: Some(box_index),
                            vertical_align: style.vertical_align,
                            outer_height,
                            content_top_inset,
                            text_top_from_outer_top: text_index.map(|_| text_top_from_outer_top),
                            text_baseline_from_outer_top: text_index
                                .map(|_| text_baseline_from_outer_top),
                        });
                        flow.peak_inline_image_alignment_capacity_bytes =
                            flow.peak_inline_image_alignment_capacity_bytes.max(
                                flow.inline_image_alignments
                                    .capacity()
                                    .saturating_mul(std::mem::size_of::<InlineImageAlignment>()),
                            );
                        flow.x += inline_advance;
                        if !flow.x.is_finite() {
                            return Err(LayoutError::InvalidTextMetrics);
                        }
                        flow.pending_space = false;
                        flow.pending_space_width = None;
                        flow.pending_space_justify_allowed = false;
                    }
                    NodeKind::Element(element)
                        if element.tag_name.as_ref() == "tr"
                            && flow.in_table()
                            && nearest_table(document, node_id)
                                == flow.tables.last().map(|table| table.node) =>
                    {
                        flow.break_line(
                            &mut output.text,
                            &mut output.images,
                            &mut output.boxes,
                            LineAlignment::Last,
                            LineBreakCause::Boundary,
                        );
                        copy_hard_breaks_before_next_text =
                            copy_hard_breaks_before_next_text.max(1);
                        flow.flush_pending_margin();
                        flow.begin_table_row(node_id);
                        events.push(Event::ExitTableRow);
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target.clone(),
                                ordered_list_ordinal: None,
                                parent_details_summary: document.details_summary(node_id),
                                parent_details_open: document.details_is_open(node_id)
                                    == Some(true),
                            });
                        }
                    }
                    NodeKind::Element(element)
                        if matches!(element.tag_name.as_ref(), "td" | "th")
                            && flow.current_table_row_node() == node.parent() =>
                    {
                        let border_widths = style.border.used_widths();
                        let vertical_edges = style.padding_top
                            + style.padding_bottom
                            + border_widths[0]
                            + border_widths[2];
                        flow.break_line(
                            &mut output.text,
                            &mut output.images,
                            &mut output.boxes,
                            LineAlignment::Last,
                            LineBreakCause::Boundary,
                        );
                        copy_hard_breaks_before_next_text =
                            copy_hard_breaks_before_next_text.max(1);
                        flow.flush_pending_margin();
                        let (row_index, cell_x, row_y, cell_width) = flow.next_table_cell(node_id);
                        let previous_line_start_x = flow.line_start_x;
                        let previous_width = flow.width;
                        let previous_text_align = flow.text_align;
                        let previous_text_align_last = flow.text_align_last;
                        let previous_text_justify_allowed = flow.text_justify_allowed;
                        let previous_tab_stop_font = flow.tab_stop_font;
                        let previous_output_offset = flow.enter_position(
                            style.position,
                            style.relative_offset_x,
                            style.relative_offset_y,
                        );
                        let box_index = output.boxes.len();
                        let mut rect = Rect::new(cell_x, row_y, cell_width, 0.0);
                        offset_rect(&mut rect, flow.output_offset_x, flow.output_offset_y);
                        output.boxes.push(BoxFragment {
                            node: node_id,
                            rect,
                            background: style.background,
                            background_clip: style.background_clip,
                            background_clip_padding: None,
                            border: style.border,
                            outline: style.outline,
                            border_radii: used_border_radii(style, rect),
                            border_radius_corners: CornerMask::ALL,
                            cursor: style.cursor,
                            pointer_events: style.pointer_events,
                        });
                        let content_start_y = row_y + border_widths[0] + style.padding_top;
                        let content_start_x = cell_x + border_widths[3] + style.padding_left;
                        let content_width = (cell_width
                            - border_widths[1]
                            - style.padding_right
                            - border_widths[3]
                            - style.padding_left)
                            .max(0.0);
                        let text_indent = style
                            .resolve_text_indent(content_width)
                            .ok_or(LayoutError::InvalidTextMetrics)?;
                        let tracks_horizontal_extent = flow
                            .blocks
                            .last()
                            .is_some_and(|parent| parent.tracks_horizontal_extent);
                        flow.blocks.push(BlockContext {
                            box_index: Some(box_index),
                            start_y: row_y,
                            content_start_y,
                            content_start_x,
                            used_content_width: content_width,
                            text_indent,
                            text_indent_each_line: style.text_indent_each_line,
                            text_indent_hanging: style.text_indent_hanging,
                            content_right: content_start_x + content_width,
                            border_right_x: cell_x + cell_width,
                            specified_height: style.height.map(|height| {
                                content_box_size(height, style.box_sizing, vertical_edges)
                            }),
                            min_height: content_box_size(
                                style.min_height,
                                style.box_sizing,
                                vertical_edges,
                            ),
                            max_height: style.max_height.map(|height| {
                                content_box_size(height, style.box_sizing, vertical_edges)
                            }),
                            padding_top: style.padding_top,
                            padding_bottom: style.padding_bottom,
                            border_top: border_widths[0],
                            border_bottom: border_widths[2],
                            margin_bottom: MarginStrut::default(),
                            top_strut: MarginStrut::default(),
                            top_collapsed_with_parent: false,
                            allows_margin_collapse: false,
                            previous_line_start_x,
                            previous_width,
                            previous_text_align,
                            previous_text_align_last,
                            previous_text_justify_allowed,
                            previous_tab_stop_font,
                            previous_output_offset_x: previous_output_offset.0,
                            previous_output_offset_y: previous_output_offset.1,
                            role: BlockRole::TableCell(row_index),
                            has_in_flow_content: false,
                            last_child_is_block: false,
                            tracks_horizontal_extent,
                            clips_overflow_x: false,
                            clips_overflow_y: false,
                            is_block_scroll_port: false,
                            positioned_scroll_bottom: None,
                        });
                        flow.tab_stop_font = TabStopFont::from_style(style);
                        flow.block_depth += 1;
                        events.push(Event::ExitBlock {
                            node_id,
                            node_order: node_order[node_id.index()],
                            clip_box_index: None,
                            is_block_scroll_port: false,
                        });
                        flow.y = content_start_y;
                        flow.line_start_x = content_start_x;
                        flow.x = flow.line_start_x;
                        flow.width = cell_x + cell_width - border_widths[1] - style.padding_right;
                        flow.text_align = style.text_align;
                        flow.text_align_last = style.text_align_last;
                        flow.text_justify_allowed = previous_text_justify_allowed
                            && style.display != Display::Flex
                            && flex_item.is_none();
                        flow.indent_first_formatted_line(if style.text_indent_hanging {
                            0.0
                        } else {
                            text_indent
                        })?;
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target.clone(),
                                ordered_list_ordinal: None,
                                parent_details_summary: document.details_summary(node_id),
                                parent_details_open: document.details_is_open(node_id)
                                    == Some(true),
                            });
                        }
                    }
                    NodeKind::Element(element) if element.tag_name.as_ref() == "br" => {
                        flow.flush_pending_margin();
                        flow.mark_inline_content();
                        let measured_height = measurer
                            .measure_styled(" ", style.font_size, style.font_weight, style.italic)
                            .height;
                        flow.line_height = flow.line_height.max(used_line_height(
                            style.line_height,
                            style.font_size,
                            measured_height,
                        ));
                        flow.break_line(
                            &mut output.text,
                            &mut output.images,
                            &mut output.boxes,
                            LineAlignment::Last,
                            LineBreakCause::Forced,
                        );
                        copy_hard_breaks_before_next_text =
                            copy_hard_breaks_before_next_text.saturating_add(1);
                    }
                    NodeKind::Element(element)
                        if element.tag_name.as_ref() == "img"
                            && (style.display == Display::Block || flex_item.is_some()) =>
                    {
                        let border_widths = style.border.used_widths();
                        let horizontal_edges = style.padding_left
                            + style.padding_right
                            + border_widths[1]
                            + border_widths[3];
                        let image_info = image_info(element, images);
                        let alt_text = image_alt_text_source(element, &mut text_sources)?;
                        let (image_width, height) =
                            image_size(element, style, image_info, containing_block_width(&flow));
                        let base_outer_width = image_width + horizontal_edges;
                        let width = flex_item
                            .filter(|item| item.width != base_outer_width)
                            .map_or(image_width, |item| (item.width - horizontal_edges).max(0.0));
                        let previous_line_start_x = flow.line_start_x;
                        let previous_width = flow.width;
                        let previous_text_align = flow.text_align;
                        let previous_text_align_last = flow.text_align_last;
                        let previous_text_justify_allowed = flow.text_justify_allowed;
                        flow.break_line(
                            &mut output.text,
                            &mut output.images,
                            &mut output.boxes,
                            LineAlignment::Last,
                            LineBreakCause::Boundary,
                        );
                        copy_hard_breaks_before_next_text =
                            copy_hard_breaks_before_next_text.max(1);
                        let (top_strut, top_collapsed_with_parent, start_y) = flow.begin_block(
                            style.margin_top,
                            element.tag_name.as_ref() != "html"
                                && style.padding_top == 0.0
                                && border_widths[0] == 0.0,
                            &mut output.boxes,
                        );
                        let previous_output_offset = flow.enter_position(
                            style.position,
                            style.relative_offset_x,
                            style.relative_offset_y,
                        );
                        flow.y += border_widths[0] + style.padding_top;
                        let content_start_y = flow.y;
                        let normal_rect = Rect::new(
                            flow.line_start_x
                                + style.margin_left
                                + border_widths[3]
                                + style.padding_left,
                            flow.y,
                            width,
                            height,
                        );
                        let mut box_rect = Rect::new(
                            flow.line_start_x + style.margin_left,
                            start_y,
                            width
                                + style.padding_left
                                + style.padding_right
                                + border_widths[3]
                                + border_widths[1],
                            0.0,
                        );
                        let content_start_x = normal_rect.origin.x;
                        let content_right = normal_rect.origin.x + normal_rect.size.width;
                        let border_right_x = box_rect.origin.x + box_rect.size.width;
                        let tracks_horizontal_extent = flow
                            .blocks
                            .last()
                            .is_some_and(|parent| parent.tracks_horizontal_extent);
                        offset_rect(&mut box_rect, flow.output_offset_x, flow.output_offset_y);
                        let box_index = output.boxes.len();
                        output.boxes.push(BoxFragment {
                            node: node_id,
                            rect: box_rect,
                            background: style.background,
                            background_clip: style.background_clip,
                            background_clip_padding: None,
                            border: style.border,
                            outline: style.outline,
                            border_radii: [CornerRadius::default(); 4],
                            border_radius_corners: CornerMask::NONE,
                            cursor: style.cursor,
                            pointer_events: style.pointer_events,
                        });
                        let mut rect = normal_rect;
                        offset_rect(&mut rect, flow.output_offset_x, flow.output_offset_y);
                        output.images.push(ImageFragment {
                            node: node_id,
                            resource: image_info.map(|info| info.id),
                            alt_text,
                            object_size: image_object_size(rect, style.object_fit, image_info),
                            object_position: style.object_position,
                            rect,
                            cursor: style.cursor,
                            pointer_events: style.pointer_events,
                            link_target: link_target.as_ref().map(|link| Arc::clone(&link.target)),
                            link_node: link_target.as_ref().map(|link| link.node),
                        });
                        let text_output_start = output.text.len();
                        if image_info.is_none() {
                            if let Some(source) = alt_text {
                                append_image_alt_text(
                                    node_id,
                                    element,
                                    source,
                                    style,
                                    normal_rect,
                                    measurer,
                                    &mut text_sources,
                                    &mut output.copy_text_nodes,
                                    &mut copy_hard_breaks_before_next_text,
                                    &mut output.text,
                                )?;
                            }
                        }
                        offset_text_fragments(
                            &mut output.text[text_output_start..],
                            flow.output_offset_x,
                            flow.output_offset_y,
                        );
                        flow.y += height;
                        flow.blocks.push(BlockContext {
                            box_index: Some(box_index),
                            start_y,
                            content_start_y,
                            content_start_x,
                            used_content_width: width,
                            text_indent: 0.0,
                            text_indent_each_line: false,
                            text_indent_hanging: false,
                            content_right,
                            border_right_x,
                            specified_height: None,
                            min_height: 0.0,
                            max_height: None,
                            padding_top: style.padding_top,
                            padding_bottom: style.padding_bottom,
                            border_top: border_widths[0],
                            border_bottom: border_widths[2],
                            margin_bottom: MarginStrut::from_margin(style.margin_bottom),
                            top_strut,
                            top_collapsed_with_parent,
                            allows_margin_collapse: element.tag_name.as_ref() != "html",
                            previous_line_start_x,
                            previous_width,
                            previous_text_align,
                            previous_text_align_last,
                            previous_text_justify_allowed,
                            previous_tab_stop_font: flow.tab_stop_font,
                            previous_output_offset_x: previous_output_offset.0,
                            previous_output_offset_y: previous_output_offset.1,
                            role: BlockRole::Normal,
                            has_in_flow_content: true,
                            last_child_is_block: false,
                            tracks_horizontal_extent,
                            clips_overflow_x: false,
                            clips_overflow_y: false,
                            is_block_scroll_port: false,
                            positioned_scroll_bottom: None,
                        });
                        flow.tab_stop_font = TabStopFont::from_style(style);
                        flow.block_depth += 1;
                        events.push(Event::ExitBlock {
                            node_id,
                            node_order: node_order[node_id.index()],
                            clip_box_index: None,
                            is_block_scroll_port: false,
                        });
                        flow.x = flow.line_start_x;
                    }
                    NodeKind::Element(element) if element.tag_name.as_ref() == "img" => {
                        flow.flush_pending_margin();
                        let image_info = image_info(element, images);
                        let alt_text = image_alt_text_source(element, &mut text_sources)?;
                        let (width, height) =
                            image_size(element, style, image_info, containing_block_width(&flow));
                        let closing_edge_width =
                            closing_inline_edge_width(&events, &flow, document, styles);
                        let image_index = output.images.len();
                        let rect = place_inline_image(
                            node_id,
                            width,
                            height,
                            style,
                            styles.text_transform_components(node_id).has_full_width(),
                            image_index,
                            measurer,
                            &mut flow,
                            &mut output.text,
                            &mut output.images,
                            &mut output.boxes,
                            closing_edge_width,
                        )?;
                        flow.mark_inline_content();
                        output.images.push(ImageFragment {
                            node: node_id,
                            resource: image_info.map(|info| info.id),
                            alt_text,
                            object_size: image_object_size(rect, style.object_fit, image_info),
                            object_position: style.object_position,
                            rect,
                            cursor: style.cursor,
                            pointer_events: style.pointer_events,
                            link_target: link_target.as_ref().map(|link| Arc::clone(&link.target)),
                            link_node: link_target.as_ref().map(|link| link.node),
                        });
                        if image_info.is_none() {
                            let text_output_start = output.text.len();
                            if let Some(source) = alt_text {
                                append_image_alt_text(
                                    node_id,
                                    element,
                                    source,
                                    style,
                                    rect,
                                    measurer,
                                    &mut text_sources,
                                    &mut output.copy_text_nodes,
                                    &mut copy_hard_breaks_before_next_text,
                                    &mut output.text,
                                )?;
                            }
                            offset_text_fragments(
                                &mut output.text[text_output_start..],
                                flow.output_offset_x,
                                flow.output_offset_y,
                            );
                        }
                    }
                    NodeKind::Element(element)
                        if style.display == Display::Block
                            || style.display == Display::Flex
                            || flex_item.is_some()
                            || element.tag_name.as_ref() == "table"
                            || (element.tag_name.as_ref() == "caption" && flow.in_table()) =>
                    {
                        let clip_axes = (element.tag_name.as_ref() != "table"
                            && matches!(style.display, Display::Block | Display::Flex))
                        .then(|| overflow_clip_axes(style))
                        .flatten();
                        let clips_overflow_x = clip_axes.is_some_and(|axes| axes.x);
                        let clips_overflow_y = clip_axes.is_some_and(|axes| axes.y);
                        let contains_child_margins = (style.overflow_x == Overflow::Hidden
                            && style.overflow_y == Overflow::Hidden)
                            || (element.tag_name.as_ref() != "table"
                                && matches!(style.display, Display::Block | Display::Flex)
                                && overflow_establishes_independent_formatting_context(style));
                        let border_widths = style.border.used_widths();
                        let previous_line_start_x = flow.line_start_x;
                        let previous_width = flow.width;
                        let previous_text_align = flow.text_align;
                        let previous_text_align_last = flow.text_align_last;
                        let previous_text_justify_allowed = flow.text_justify_allowed;
                        let previous_tab_stop_font = flow.tab_stop_font;
                        flow.break_line(
                            &mut output.text,
                            &mut output.images,
                            &mut output.boxes,
                            LineAlignment::Last,
                            LineBreakCause::Boundary,
                        );
                        copy_hard_breaks_before_next_text =
                            copy_hard_breaks_before_next_text.max(1);
                        let positioned_origin =
                            if matches!(style.position, Position::Absolute | Position::Fixed) {
                                Some(positioned_block_origin(
                                    document,
                                    &flow,
                                    &output.boxes,
                                    styles,
                                    PositionedBlockPosition {
                                        node: node_id,
                                        style,
                                        inset_edges: styles.absolute_inset_edges(node_id),
                                        viewport,
                                        fixed: style.position == Position::Fixed,
                                    },
                                )?)
                            } else {
                                None
                            };
                        let positioned_restore = positioned_origin.map(|origin| {
                            let restore = (
                                flow.y,
                                flow.pending_block_margin.take().map(|(_, margin)| margin),
                                flow.overflow_bottom,
                            );
                            if style.position == Position::Fixed {
                                flow.overflow_bottom = None;
                            }
                            flow.y = origin.y;
                            restore
                        });
                        let (top_strut, top_collapsed_with_parent, start_y) =
                            if positioned_origin.is_some() {
                                (MarginStrut::default(), false, flow.y)
                            } else {
                                flow.begin_block(
                                    style.margin_top,
                                    element.tag_name.as_ref() != "html"
                                        && !contains_child_margins
                                        && style.padding_top == 0.0
                                        && border_widths[0] == 0.0,
                                    &mut output.boxes,
                                )
                            };
                        let box_x = positioned_origin
                            .map_or(flow.line_start_x + style.margin_left, |origin| origin.x);
                        let width_basis = containing_block_width(&flow);
                        let horizontal_edges = style.padding_left
                            + style.padding_right
                            + border_widths[1]
                            + border_widths[3];
                        let vertical_edges = style.padding_top
                            + style.padding_bottom
                            + border_widths[0]
                            + border_widths[2];
                        let auto_width = || {
                            (flow.width
                                - box_x
                                - style.margin_right
                                - style.padding_left
                                - style.padding_right
                                - border_widths[1]
                                - border_widths[3])
                                .max(0.0)
                        };
                        let tentative_width = if style.width_auto {
                            auto_width()
                        } else {
                            style
                                .width
                                .and_then(|width| resolve_width_value(width, width_basis))
                                .map(|width| {
                                    content_box_size(width, style.box_sizing, horizontal_edges)
                                })
                                .unwrap_or_else(auto_width)
                        };
                        let min_width = resolve_width_value(style.min_width, width_basis)
                            .map(|width| {
                                content_box_size(width, style.box_sizing, horizontal_edges)
                            })
                            .unwrap_or(0.0)
                            .max(0.0);
                        let max_width = style
                            .max_width
                            .and_then(|width| resolve_width_value(width, width_basis))
                            .map(|width| {
                                content_box_size(width, style.box_sizing, horizontal_edges)
                            });
                        let base_content_width =
                            constrain_dimension(tentative_width, min_width, max_width);
                        let base_box_width = base_content_width + horizontal_edges;
                        let content_width = flex_item
                            .filter(|item| item.width != base_box_width)
                            .map_or(base_content_width, |item| {
                                (item.width - horizontal_edges).max(0.0)
                            });
                        let supports_text_indent =
                            style.display != Display::Flex && element.tag_name.as_ref() != "table";
                        let text_indent = if supports_text_indent {
                            style
                                .resolve_text_indent(content_width)
                                .ok_or(LayoutError::InvalidTextMetrics)?
                        } else {
                            0.0
                        };
                        let box_width = content_width
                            + style.padding_left
                            + style.padding_right
                            + border_widths[1]
                            + border_widths[3];
                        let content_start_x = box_x + border_widths[3] + style.padding_left;
                        let content_right = content_start_x + content_width;
                        let border_right_x = box_x + box_width;
                        let is_block_scroll_port = style.display == Display::Block
                            && flex_item.is_none()
                            && viewport_overflow.source != Some(node_id)
                            && (matches!(style.overflow_y, Overflow::Auto | Overflow::Scroll)
                                || matches!(style.overflow_x, Overflow::Auto | Overflow::Scroll));
                        let tracks_horizontal_extent = is_block_scroll_port
                            || flow
                                .blocks
                                .last()
                                .is_some_and(|parent| parent.tracks_horizontal_extent);
                        let previous_output_offset = if style.position == Position::Fixed {
                            let previous = (flow.output_offset_x, flow.output_offset_y);
                            flow.output_offset_x = 0.0;
                            flow.output_offset_y = 0.0;
                            previous
                        } else {
                            flow.enter_position(
                                style.position,
                                style.relative_offset_x,
                                style.relative_offset_y,
                            )
                        };
                        let box_index = output.boxes.len();
                        let mut box_rect = Rect::new(box_x, start_y, box_width, 0.0);
                        offset_rect(&mut box_rect, flow.output_offset_x, flow.output_offset_y);
                        output.boxes.push(BoxFragment {
                            node: node_id,
                            rect: box_rect,
                            background: style.background,
                            background_clip: style.background_clip,
                            background_clip_padding: None,
                            border: style.border,
                            outline: style.outline,
                            border_radii: used_border_radii(style, box_rect),
                            border_radius_corners: CornerMask::ALL,
                            cursor: style.cursor,
                            pointer_events: style.pointer_events,
                        });
                        let content_start_y = flow.y + border_widths[0] + style.padding_top;
                        flow.blocks.push(BlockContext {
                            box_index: Some(box_index),
                            start_y,
                            content_start_x,
                            used_content_width: content_width,
                            text_indent,
                            text_indent_each_line: supports_text_indent
                                && style.text_indent_each_line,
                            text_indent_hanging: supports_text_indent && style.text_indent_hanging,
                            content_right,
                            border_right_x,
                            specified_height: style.height.map(|height| {
                                content_box_size(height, style.box_sizing, vertical_edges)
                            }),
                            min_height: content_box_size(
                                style.min_height,
                                style.box_sizing,
                                vertical_edges,
                            ),
                            max_height: style.max_height.map(|height| {
                                content_box_size(height, style.box_sizing, vertical_edges)
                            }),
                            padding_top: style.padding_top,
                            padding_bottom: style.padding_bottom,
                            border_top: border_widths[0],
                            border_bottom: border_widths[2],
                            margin_bottom: MarginStrut::from_margin(style.margin_bottom),
                            top_strut,
                            top_collapsed_with_parent,
                            allows_margin_collapse: !matches!(
                                style.position,
                                Position::Absolute | Position::Fixed
                            ) && style.display != Display::Flex
                                && !contains_child_margins
                                && element.tag_name.as_ref() != "html",
                            previous_line_start_x,
                            previous_width,
                            previous_text_align,
                            previous_text_align_last,
                            previous_text_justify_allowed,
                            previous_tab_stop_font,
                            previous_output_offset_x: previous_output_offset.0,
                            previous_output_offset_y: previous_output_offset.1,
                            role: match positioned_restore {
                                Some((
                                    previous_y,
                                    previous_pending_block_margin,
                                    previous_overflow_bottom,
                                )) if style.position == Position::Fixed => BlockRole::Fixed {
                                    previous_y,
                                    previous_pending_block_margin,
                                    previous_overflow_bottom,
                                },
                                Some((previous_y, previous_pending_block_margin, _)) => {
                                    BlockRole::Absolute {
                                        previous_y,
                                        previous_pending_block_margin,
                                    }
                                }
                                None if element.tag_name.as_ref() == "table" => BlockRole::Table,
                                None => BlockRole::Normal,
                            },
                            content_start_y,
                            has_in_flow_content: false,
                            last_child_is_block: false,
                            tracks_horizontal_extent,
                            clips_overflow_x,
                            clips_overflow_y,
                            is_block_scroll_port,
                            positioned_scroll_bottom: None,
                        });
                        flow.active_block_scroll_port_count += usize::from(is_block_scroll_port);
                        flow.active_y_clip_count += usize::from(clips_overflow_y);
                        flow.tab_stop_font = TabStopFont::from_style(style);
                        flow.block_depth += 1;
                        events.push(Event::ExitBlock {
                            node_id,
                            node_order: node_order[node_id.index()],
                            clip_box_index: clip_axes.map(|_| box_index),
                            is_block_scroll_port,
                        });
                        flow.y = content_start_y;
                        flow.line_start_x = content_start_x;
                        flow.x = flow.line_start_x;
                        flow.width = flow.line_start_x + content_width;
                        flow.text_align = style.text_align;
                        flow.text_align_last = if style.display == Display::Flex {
                            TextAlignLast::Auto
                        } else {
                            style.text_align_last
                        };
                        flow.text_justify_allowed = previous_text_justify_allowed
                            && style.display != Display::Flex
                            && flex_item.is_none();
                        if style.display == Display::Flex && !flow.in_table() {
                            if let Some(flex_context) = build_flex_context(
                                document,
                                styles,
                                images,
                                FlexLayoutStart {
                                    node: node_id,
                                    content_start: Point::new(flow.line_start_x, content_start_y),
                                    content_width,
                                },
                                style,
                                viewport,
                            ) {
                                if flex_context.paint_order_changed {
                                    if flex_paint_parents.is_empty() {
                                        flex_paint_parents.resize(document.len(), false);
                                    }
                                    if let Some(is_flex_parent) =
                                        flex_paint_parents.get_mut(node_id.index())
                                    {
                                        *is_flex_parent = true;
                                    }
                                }
                                flow.begin_flex_container(flex_context);
                                events.push(Event::ExitFlexContainer);
                            }
                        }
                        if element.tag_name.as_ref() == "table" {
                            flow.begin_table(
                                node_id,
                                build_table_grid(document, styles, node_id),
                                flow.line_start_x,
                                content_width,
                            );
                        }
                        match element.tag_name.as_ref() {
                            "ul" | "ol" => flow.indent(24.0),
                            _ if element.tag_name.as_ref() == "li"
                                || element.tag_name.eq_ignore_ascii_case("summary") =>
                            {
                                if let Some(label) = list_marker_label(
                                    document,
                                    node_id,
                                    ordered_list_ordinal,
                                    parent_details_summary == Some(node_id),
                                    parent_details_open,
                                ) {
                                    let source = text_sources
                                        .push(&label)
                                        .map_err(|_| LayoutError::TooManyTextResources)?;
                                    if style.visibility == Visibility::Visible {
                                        output.copy_text_nodes.push(CopyTextNode {
                                            node: node_id,
                                            source,
                                            hard_breaks_before: std::mem::take(
                                                &mut copy_hard_breaks_before_next_text,
                                            ),
                                            selection_enabled: style.user_select
                                                != UserSelect::None,
                                        });
                                    }
                                    let range_len = u32::try_from(label.len())
                                        .map_err(|_| LayoutError::TextNodeTooLarge)?;
                                    let shaped = measurer.shape_styled(
                                        &label,
                                        style.font_size,
                                        style.font_weight,
                                        style.italic,
                                        TextDirection::LeftToRight,
                                    );
                                    let size = shaped.as_ref().map_or_else(
                                        || {
                                            measurer.measure_styled(
                                                &label,
                                                style.font_size,
                                                style.font_weight,
                                                style.italic,
                                            )
                                        },
                                        |shaped| Size::new(shaped.advance, shaped.line_height),
                                    );
                                    let metrics = text_inline_metrics(
                                        shaped.as_ref().map(Arc::as_ref),
                                        style.line_height,
                                        style.font_size,
                                        size.height,
                                    );
                                    flow.include_inline(
                                        metrics,
                                        output.text.len(),
                                        output.images.len(),
                                    );
                                    flow.mark_inline_content();
                                    let shaped_text = shaped
                                        .map(|shaped| text_sources.push_shaped(shaped))
                                        .transpose()
                                        .map_err(|_| LayoutError::TooManyTextResources)?;
                                    output.text.push(TextFragment {
                                        node: node_id,
                                        source,
                                        direction: TextDirection::LeftToRight,
                                        range: TextRange {
                                            start: 0,
                                            len: range_len,
                                        },
                                        shaped_text,
                                        rect: Rect::new(
                                            flow.line_start_x,
                                            flow.baseline_y() - metrics.ascent,
                                            size.width,
                                            size.height,
                                        ),
                                        clip_rect: None,
                                        baseline_y: flow.baseline_y(),
                                        baseline_follows_line: true,
                                        selectable: true,
                                        selection_enabled: style.user_select != UserSelect::None,
                                        color: style.color,
                                        text_decoration_line: style.text_decoration_line,
                                        text_decoration_style: style.text_decoration_style,
                                        text_decoration_color: style.text_decoration_color,
                                        cursor: style.cursor,
                                        pointer_events: style.pointer_events,
                                        font_size: style.font_size,
                                        font_weight: style.font_weight,
                                        italic: style.italic,
                                        letter_spacing: 0.0,
                                        trailing_spacing: 0.0,
                                        collapsed_spacing: 0.0,
                                        leading_collapsed_spacing: 0.0,
                                        link_target: link_target
                                            .as_ref()
                                            .map(|link| Arc::clone(&link.target)),
                                        link_node: link_target.as_ref().map(|link| link.node),
                                    });
                                    flow.indent(24.0);
                                }
                            }
                            _ => {}
                        }
                        flow.indent_first_formatted_line(if style.text_indent_hanging {
                            0.0
                        } else {
                            text_indent
                        })?;
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target.clone(),
                                ordered_list_ordinal: (element.tag_name.as_ref() == "ol")
                                    .then_some(1),
                                parent_details_summary: document.details_summary(node_id),
                                parent_details_open: document.details_is_open(node_id)
                                    == Some(true),
                            });
                        }
                    }
                    NodeKind::Element(element) => {
                        let tracks_inline_box =
                            inline_style_affects_layout(style) || style.outline.is_painted();
                        if tracks_inline_box {
                            flow.begin_inline(
                                node_id,
                                ResolvedInlineStyle {
                                    computed: style,
                                    full_width_transform: styles
                                        .text_transform_components(node_id)
                                        .has_full_width(),
                                },
                                measurer,
                                &mut output.text,
                                &mut output.images,
                                &mut output.boxes,
                            )?;
                            events.push(Event::ExitInline);
                        }
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target.clone(),
                                ordered_list_ordinal: (element.tag_name.as_ref() == "ol")
                                    .then_some(1),
                                parent_details_summary: document.details_summary(node_id),
                                parent_details_open: document.details_is_open(node_id)
                                    == Some(true),
                            });
                        }
                    }
                    NodeKind::Text(text) => {
                        let has_in_flow_content = has_in_flow_text_content(text, style.white_space);
                        let (text_transform, turkic_case_mapping) =
                            styles.text_transform_for_node(node_id);
                        let full_width_transform = text_transform.has_full_width();
                        let full_size_kana_transform = text_transform.has_full_size_kana();
                        if has_in_flow_content {
                            flow.flush_pending_margin();
                            flow.mark_block_content();
                        }
                        let case = match text_transform.case() {
                            acro_style::TextTransformCase::None => TextCaseOperation::None,
                            acro_style::TextTransformCase::Lowercase => {
                                TextCaseOperation::Lowercase
                            }
                            acro_style::TextTransformCase::Uppercase => {
                                TextCaseOperation::Uppercase
                            }
                        };
                        let options = TextTransformOptions::new(
                            case,
                            text_transform.has_full_width(),
                            full_size_kana_transform,
                            full_width_transform && preserves_whitespace(style.white_space),
                        )
                        .with_capitalize(text_transform.has_capitalize())
                        .with_turkic_case_mapping(turkic_case_mapping);
                        let transform_compatible_grapheme_context = case == TextCaseOperation::None
                            && !text_transform.has_capitalize()
                            && !full_width_transform
                            && !full_size_kana_transform;
                        let (source, rendered_text) = if case == TextCaseOperation::None
                            && !text_transform.has_capitalize()
                            && !full_width_transform
                            && !full_size_kana_transform
                        {
                            text_sources
                                .push_shared(Arc::clone(text))
                                .map(|source| (source, None))
                        } else {
                            let final_sigma_context = final_sigma_context_map
                                .as_ref()
                                .and_then(|map| map.contexts.get(node_id.index()))
                                .copied()
                                .unwrap_or_default();
                            let turkic_context_offsets =
                                if turkic_case_mapping && case == TextCaseOperation::Lowercase {
                                    final_sigma_context_map.as_ref().map_or(&[][..], |map| {
                                        map.context_offsets_for(
                                            node_id,
                                            &mut turkic_context_offsets_scratch,
                                        )
                                    })
                                } else {
                                    &[][..]
                                };
                            let capitalization_offsets = if text_transform.has_capitalize() {
                                capitalize_mark_map
                                    .as_ref()
                                    .map_or(&[][..], |map| map.offsets_for(node_id))
                            } else {
                                &[][..]
                            };
                            let context_offsets =
                                if turkic_case_mapping && case == TextCaseOperation::Lowercase {
                                    turkic_context_offsets
                                } else {
                                    capitalization_offsets
                                };
                            text_sources.push_text_transform_shared_with_context_offsets(
                                Arc::clone(text),
                                options,
                                final_sigma_context,
                                context_offsets,
                            )
                        }
                        .map_err(|_| LayoutError::TooManyTextResources)?;
                        if style.visibility == Visibility::Visible {
                            output.copy_text_nodes.push(CopyTextNode {
                                node: node_id,
                                source,
                                hard_breaks_before: std::mem::take(
                                    &mut copy_hard_breaks_before_next_text,
                                ),
                                selection_enabled: style.user_select != UserSelect::None,
                            });
                        }
                        // A collapsible-only text node emits no terminal word. Looking
                        // ahead from every such node can rescan a long whitespace suffix.
                        let closing_edge_width = if has_in_flow_content {
                            closing_inline_edge_width(&events, &flow, document, styles)
                        } else {
                            0.0
                        };
                        let following_keep_all_width = if rendered_text.is_none()
                            && case == TextCaseOperation::None
                            && !text_transform.has_capitalize()
                            && !full_width_transform
                            && !full_size_kana_transform
                            && style.word_break == WordBreak::KeepAll
                            && style.line_break != LineBreak::Anywhere
                            && style.overflow_wrap == OverflowWrap::Normal
                            && style.white_space == WhiteSpace::Normal
                            && style.letter_spacing == 0.0
                            && style.word_spacing == 0.0
                            && closing_edge_width == 0.0
                        {
                            following_keep_all_inline_width(
                                document, styles, viewport, node_id, style, measurer,
                            )
                        } else {
                            None
                        };
                        layout_text(
                            node_id,
                            source,
                            rendered_text.as_deref().unwrap_or(text),
                            style.font_size,
                            style.line_height,
                            style.color,
                            style.text_decoration_line,
                            style.text_decoration_style,
                            style.text_decoration_color,
                            style.cursor,
                            style.pointer_events,
                            style.user_select != UserSelect::None,
                            style.font_weight,
                            style.italic,
                            style.word_spacing,
                            full_width_transform,
                            style.letter_spacing,
                            style.white_space,
                            style.tab_size,
                            style.overflow_wrap,
                            style.word_break,
                            LineBreakContext {
                                mode: match style.line_break {
                                    LineBreak::Auto => CssLineBreakMode::Auto,
                                    LineBreak::Loose => CssLineBreakMode::Loose,
                                    LineBreak::Normal => CssLineBreakMode::Normal,
                                    LineBreak::Strict => CssLineBreakMode::Strict,
                                    LineBreak::Anywhere => CssLineBreakMode::Anywhere,
                                },
                                writing_system: if styles.has_cjk_line_break_writing_system(node_id)
                                {
                                    LineBreakWritingSystem::ChineseOrJapanese
                                } else {
                                    LineBreakWritingSystem::Unknown
                                },
                            },
                            styles.text_justify(node_id),
                            styles.hyphens(node_id),
                            link_target.as_ref(),
                            measurer,
                            &mut text_sources,
                            &mut flow,
                            &mut output.text,
                            &mut output.boxes,
                            &mut output.images,
                            &mut text_scratch,
                            transform_compatible_grapheme_context,
                            following_keep_all_width.unwrap_or(0.0),
                            closing_edge_width,
                            tab_plan_refinement_limit,
                        )?;
                    }
                }
            }
            Event::ExitBlock {
                node_id,
                node_order: block_order,
                clip_box_index,
                is_block_scroll_port,
            } => {
                let positioned_scroll_content_height = flow.blocks.last().and_then(|context| {
                    context
                        .positioned_scroll_bottom
                        .map(|bottom| (bottom - context.content_start_y).max(0.0))
                });
                let (content_height, client_height, content_width, client_width) =
                    flow.finish_block(&mut output.boxes, &mut output.text, &mut output.images);
                if let Some(box_index) = clip_box_index {
                    if let Some(fragment) = output.boxes.get(box_index) {
                        let style = styles.get(node_id);
                        let border = style.border.used_widths();
                        let rect = fragment.rect;
                        let axes = overflow_clip_axes(style)
                            .expect("clip context requires a computed overflow clip axis");
                        let source_box_index = u32::try_from(box_index)
                            .map_err(|_| LayoutError::TooManyBoxFragments)?;
                        let clip_context_id = output.clip_contexts.len();
                        let viewport_rect = RoundedRect::masked(
                            rect,
                            used_border_radii(style, rect),
                            CornerMask::ALL,
                        )
                        .inset(border)
                        .rect;
                        output.clip_contexts.push(ClipContext {
                            start_order: block_order.saturating_add(1),
                            end_order: next_node_order,
                            source_box_index,
                            depth: 0,
                            shape: RoundedRect::masked(
                                rect,
                                used_border_radii(style, rect),
                                CornerMask::ALL,
                            )
                            .inset(border),
                            axes,
                            rounded: axes == ClipAxes::BOTH,
                            parent_clip: None,
                        });
                        if is_block_scroll_port {
                            let content_height = positioned_scroll_content_height
                                .map_or(content_height, |positioned| {
                                    content_height.max(positioned)
                                });
                            let max_scroll_x = (content_width - client_width).max(0.0);
                            if !content_width.is_finite()
                                || !client_width.is_finite()
                                || !max_scroll_x.is_finite()
                            {
                                return Err(LayoutError::InvalidTextMetrics);
                            }
                            output.block_scroll_ports.push(BlockScrollPort {
                                node: node_id,
                                source_box_index,
                                start_order: block_order.saturating_add(1),
                                end_order: next_node_order,
                                clip_context_id,
                                viewport_rect,
                                content_height,
                                content_width,
                                used_content_height: client_height,
                                used_content_width: client_width,
                                max_scroll_y: (content_height - client_height).max(0.0),
                                max_scroll_x,
                            });
                        }
                    }
                }
                copy_hard_breaks_before_next_text = copy_hard_breaks_before_next_text.max(1);
            }
            Event::ExitInline => {
                flow.finish_inline(&mut output.boxes);
            }
            Event::ExitTableRow => {
                flow.break_line(
                    &mut output.text,
                    &mut output.images,
                    &mut output.boxes,
                    LineAlignment::Last,
                    LineBreakCause::Boundary,
                );
                copy_hard_breaks_before_next_text = copy_hard_breaks_before_next_text.max(1);
                flow.flush_pending_margin();
                flow.finish_table_row(&mut output.boxes);
            }
            Event::ExitFlexContainer => flow.finish_flex_container(),
            Event::ExitFlexItem { item, output_start } => flow.finish_flex_item(
                item,
                output_start,
                &mut output.boxes,
                &mut output.text,
                &mut output.images,
            ),
        }
    }

    flow.flush_pending_margin();
    flow.break_line(
        &mut output.text,
        &mut output.images,
        &mut output.boxes,
        LineAlignment::Last,
        LineBreakCause::Boundary,
    );
    if flow.invalid_text_metrics {
        return Err(LayoutError::InvalidTextMetrics);
    }
    for fragment in &mut output.boxes {
        let style = styles.get(fragment.node);
        let is_replaced_image = matches!(
            document.node(fragment.node).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("img")
        );
        fragment.border_radii = if is_replaced_image {
            [CornerRadius::default(); 4]
        } else {
            used_border_radii(style, fragment.rect)
        };
        assign_background_clip_padding(
            style,
            output.canvas_background.source,
            fragment,
            is_replaced_image,
            &mut output.background_clip_paddings,
        )?;
    }
    for context in &mut output.clip_contexts {
        if let Some(fragment) = usize::try_from(context.source_box_index)
            .ok()
            .and_then(|box_index| output.boxes.get(box_index))
        {
            context.shape =
                RoundedRect::masked(fragment.rect, fragment.border_radii, CornerMask::ALL)
                    .inset(fragment.border.used_widths());
        }
    }
    output.text_input_caret = text_input_caret_seed.and_then(|seed| {
        let outer_rect = output.boxes.get(seed.box_index)?.rect;
        let caret = TextInputCaretFragment {
            node: seed.node,
            rect: Rect::new(
                outer_rect.origin.x + seed.caret_x_from_outer,
                outer_rect.origin.y + seed.caret_y_from_outer,
                1.0,
                seed.caret_height,
            ),
            clip_rect: Rect::new(
                outer_rect.origin.x + seed.content_left_from_outer,
                outer_rect.origin.y + seed.content_top_from_outer,
                seed.content_size.width,
                seed.content_size.height,
            ),
            color: seed.color,
        };
        (caret.rect.origin.x.is_finite()
            && caret.rect.origin.y.is_finite()
            && caret.rect.size.width.is_finite()
            && caret.rect.size.height.is_finite()
            && caret.rect.size.height > 0.0
            && caret.clip_rect.origin.x.is_finite()
            && caret.clip_rect.origin.y.is_finite()
            && caret.clip_rect.size.width.is_finite()
            && caret.clip_rect.size.height.is_finite())
        .then_some(caret)
    });
    output.text_input_selection = text_input_selection_seed.and_then(|seed| {
        let outer_rect = output.boxes.get(seed.box_index)?.rect;
        let make_rect = |rect: TextInputSelectionRectSeed| {
            Rect::new(
                outer_rect.origin.x + rect.x_from_outer,
                outer_rect.origin.y + rect.y_from_outer,
                rect.width,
                rect.height,
            )
        };
        let valid_rect = |rect: &Rect| {
            rect.origin.x.is_finite()
                && rect.origin.y.is_finite()
                && rect.size.width.is_finite()
                && rect.size.width > 0.0
                && rect.size.height.is_finite()
                && rect.size.height > 0.0
        };
        let mut rects = std::iter::once(seed.rect).chain(seed.additional_rects);
        let rect = make_rect(rects.next()?);
        if !valid_rect(&rect) {
            return None;
        }
        let selection = TextInputSelectionFragment {
            node: seed.node,
            rect,
            additional_rects: rects.map(make_rect).filter(valid_rect).collect(),
            clip_rect: Rect::new(
                outer_rect.origin.x + seed.content_left_from_outer,
                outer_rect.origin.y + seed.content_top_from_outer,
                seed.content_size.width,
                seed.content_size.height,
            ),
        };
        (selection.clip_rect.origin.x.is_finite()
            && selection.clip_rect.origin.y.is_finite()
            && selection.clip_rect.size.width.is_finite()
            && selection.clip_rect.size.height.is_finite())
        .then_some(selection)
    });
    output.text_input_hit_fragment = text_input_hit_seed.and_then(|seed| {
        let outer_rect = output.boxes.get(seed.box_index)?.rect;
        let lines = if seed.lines.is_empty() {
            None
        } else {
            Some(
                seed.lines
                    .into_iter()
                    .map(|line| TextInputHitLine {
                        rect: Rect::new(
                            outer_rect.origin.x + seed.content_left_from_outer,
                            outer_rect.origin.y + line.y_from_outer,
                            seed.content_size.width,
                            line.line_height,
                        ),
                        text_origin_x: outer_rect.origin.x + line.text_origin_x_from_outer,
                        text_width: line.text_width,
                        source: line.source,
                        range: line.range,
                        shaped_text: line.shaped_text,
                    })
                    .collect::<Vec<_>>()
                    .into(),
            )
        };
        let fragment = TextInputHitFragment {
            node: seed.node,
            rect: outer_rect,
            caret_rect: output
                .text_input_caret
                .filter(|caret| caret.node == seed.node)
                .map(|caret| caret.rect),
            text_origin_x: outer_rect.origin.x + seed.text_origin_x_from_outer,
            text_width: seed.text_width,
            source: seed.source,
            range: seed.range,
            shaped_text: seed.shaped_text,
            lines,
            first_visual_line_index: seed.first_visual_line_index,
            visible_visual_line_start: seed.visible_visual_line_start,
            visible_line_count: seed.visible_line_count,
            total_visual_line_count: seed.total_visual_line_count,
        };
        (fragment.text_origin_x.is_finite()).then_some(fragment)
    });
    output.peak_table_grid_capacity_bytes = flow.peak_table_grid_capacity_bytes;
    output.peak_inline_box_context_capacity_bytes = flow.peak_inline_box_context_capacity_bytes;
    output.peak_inline_image_alignment_capacity_bytes =
        flow.peak_inline_image_alignment_capacity_bytes;
    output.peak_flex_item_capacity_bytes = flow.peak_flex_item_capacity_bytes;
    output.peak_flex_order_capacity_bytes = flow.peak_flex_order_capacity_bytes;
    output.peak_justify_opportunity_capacity_bytes = flow.peak_justify_opportunity_capacity_bytes;
    let mut clip_subtree_lengths = Vec::new();
    let visual_order_scratch_bytes = if flex_paint_parents.is_empty()
        && !has_opacity_group_candidate
        && !needs_out_of_flow_visual_order
    {
        0
    } else {
        clip_subtree_lengths.reserve(output.clip_contexts.len());
        clip_subtree_lengths.extend(
            output
                .clip_contexts
                .iter()
                .map(|context| context.end_order.saturating_sub(context.start_order)),
        );
        let scratch_bytes = build_visual_node_order(
            document,
            styles,
            &flex_paint_parents,
            &mut node_order,
            next_node_order as usize,
            &mut output.opacity_groups,
            viewport,
        );
        for (context, subtree_len) in output.clip_contexts.iter_mut().zip(&clip_subtree_lengths) {
            if let Some(fragment) = usize::try_from(context.source_box_index)
                .ok()
                .and_then(|box_index| output.boxes.get(box_index))
            {
                context.start_order = node_order[fragment.node.index()].saturating_add(1);
                context.end_order = context.start_order.saturating_add(*subtree_len);
            }
        }
        for port in &mut output.block_scroll_ports {
            let subtree_len = port.end_order.saturating_sub(port.start_order);
            if let Some(fragment) = usize::try_from(port.source_box_index)
                .ok()
                .and_then(|box_index| output.boxes.get(box_index))
            {
                port.start_order = node_order[fragment.node.index()].saturating_add(1);
                port.end_order = port.start_order.saturating_add(subtree_len);
            }
        }
        scratch_bytes
    };
    output
        .clip_contexts
        .sort_unstable_by_key(|context| context.start_order);
    output
        .block_scroll_ports
        .sort_unstable_by_key(|port| port.start_order);
    let mut next_scroll_port = 0;
    for (clip_context_id, context) in output.clip_contexts.iter().enumerate() {
        while output
            .block_scroll_ports
            .get(next_scroll_port)
            .is_some_and(|port| port.start_order < context.start_order)
        {
            next_scroll_port += 1;
        }
        if let Some(port) = output.block_scroll_ports.get_mut(next_scroll_port) {
            if port.start_order == context.start_order
                && port.source_box_index == context.source_box_index
            {
                port.clip_context_id = clip_context_id;
                port.viewport_rect = context.shape.rect;
                next_scroll_port += 1;
            }
        }
    }
    debug_assert_eq!(next_scroll_port, output.block_scroll_ports.len());
    let clip_parent_stack_capacity_bytes = assign_clip_context_parents(&mut output.clip_contexts)?;
    output.viewport_fixed_start_order = document
        .node_ids()
        .filter(|node_id| {
            style_for_viewport(styles, *node_id, viewport).position == Position::Fixed
        })
        .filter_map(|node_id| node_order.get(node_id.index()).copied())
        .min();
    let (paint_order, order_scratch_bytes) = build_paint_order(
        &output.boxes,
        &output.images,
        &output.text,
        TextInputPaintNodes {
            selection: output
                .text_input_selection
                .as_ref()
                .map(|selection| selection.node),
            caret: output.text_input_caret.map(|caret| caret.node),
        },
        &node_order,
        next_node_order as usize,
        styles,
    );
    output.paint_order = paint_order;
    let mut clip_cursor = ClipContextCursor::new(&output.clip_contexts);
    let (visible_right, visible_bottom) = output.paint_order.iter().fold(
        (
            viewport.width.max(0.0),
            flow.overflow_bottom
                .map_or(flow.y, |bottom| flow.y.max(bottom)),
        ),
        |(visible_right, visible_bottom), item| {
            if output
                .viewport_fixed_start_order
                .is_some_and(|start| item.node_order >= start)
            {
                return (visible_right, visible_bottom);
            }
            let rect = match item.kind {
                PaintItemKind::Box => output
                    .boxes
                    .get(item.fragment_index)
                    .map(|fragment| fragment.rect),
                PaintItemKind::Image => output
                    .images
                    .get(item.fragment_index)
                    .map(|fragment| fragment.rect),
                PaintItemKind::Text => output
                    .text
                    .get(item.fragment_index)
                    .map(|fragment| fragment.rect),
                PaintItemKind::TextInputCaret => None,
                PaintItemKind::TextInputSelection => None,
            };
            let Some(rect) = rect else {
                return (visible_right, visible_bottom);
            };
            let clip = clip_cursor.clip_for_order(item.node_order).clip;
            let Some(rect) = clip.map_or(Some(rect), |clip| clip.intersect_rect(rect)) else {
                return (visible_right, visible_bottom);
            };
            let right = rect.origin.x + rect.size.width;
            let bottom = rect.origin.y + rect.size.height;
            (
                if right.is_finite() {
                    visible_right.max(right)
                } else {
                    visible_right
                },
                if bottom.is_finite() {
                    visible_bottom.max(bottom)
                } else {
                    visible_bottom
                },
            )
        },
    );
    output.content_size = Size::new(visible_right, visible_bottom);
    output.peak_node_order_capacity_bytes = node_order
        .capacity()
        .saturating_mul(std::mem::size_of::<u32>())
        .saturating_add(
            flex_paint_parents
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>()),
        )
        .saturating_add(
            clip_subtree_lengths
                .capacity()
                .saturating_mul(std::mem::size_of::<u32>()),
        )
        .saturating_add(visual_order_scratch_bytes)
        .saturating_add(order_scratch_bytes);
    output.peak_clip_stack_capacity_bytes =
        clip_parent_stack_capacity_bytes.max(clip_cursor.capacity_bytes());
    output.peak_textarea_visual_row_capacity_bytes = text_scratch
        .textarea_visual_rows
        .capacity()
        .saturating_mul(std::mem::size_of::<TextareaVisualRow>());
    output.peak_text_transform_context_capacity_bytes = final_sigma_context_map
        .as_ref()
        .map_or(0, |map| map.peak_capacity_bytes)
        .saturating_add(
            capitalize_mark_map
                .as_ref()
                .map_or(0, |map| map.peak_capacity_bytes),
        )
        .saturating_add(
            turkic_context_offsets_scratch
                .capacity()
                .saturating_mul(std::mem::size_of::<u32>()),
        );
    for region in &mut output.textarea_scroll_hit_regions {
        let Some(box_fragment) = output.boxes.get(region.box_index) else {
            return Err(LayoutError::TooManyBoxFragments);
        };
        region.content_rect.origin.x += box_fragment.rect.origin.x;
        region.content_rect.origin.y += box_fragment.rect.origin.y;
    }
    output
        .textarea_scroll_hit_regions
        .sort_unstable_by_key(|region| region.node);
    output.text_sources = text_sources.finish();
    Ok(output)
}

fn build_paint_order(
    boxes: &[BoxFragment],
    images: &[ImageFragment],
    text: &[TextFragment],
    text_input_nodes: TextInputPaintNodes,
    node_order: &[u32],
    node_count: usize,
    styles: &StyleTree,
) -> (Vec<PaintItem>, usize) {
    let mut end_offsets = vec![0_usize; node_count];
    for fragment in boxes {
        end_offsets[node_order[fragment.node.index()] as usize] += 1;
    }
    for fragment in images {
        end_offsets[node_order[fragment.node.index()] as usize] += 1;
    }
    for fragment in text {
        end_offsets[node_order[fragment.node.index()] as usize] += 1;
    }
    if let Some(node) = text_input_nodes.caret {
        end_offsets[node_order[node.index()] as usize] += 1;
    }
    if let Some(node) = text_input_nodes.selection {
        end_offsets[node_order[node.index()] as usize] += 1;
    }
    let mut item_count = 0_usize;
    for end_offset in &mut end_offsets {
        item_count = item_count.saturating_add(*end_offset);
        *end_offset = item_count;
    }
    let scratch_bytes = end_offsets
        .capacity()
        .saturating_mul(std::mem::size_of::<usize>());
    let mut paint_order = vec![
        PaintItem {
            node_order: 0,
            kind: PaintItemKind::Box,
            fragment_index: 0,
            visible: false,
        };
        item_count
    ];
    if let Some(node) = text_input_nodes.caret {
        let order = node_order[node.index()];
        let slot = &mut end_offsets[order as usize];
        *slot -= 1;
        paint_order[*slot] = PaintItem {
            node_order: order,
            kind: PaintItemKind::TextInputCaret,
            fragment_index: 0,
            visible: styles.get(node).visibility == Visibility::Visible,
        };
    }
    for (fragment_index, fragment) in text.iter().enumerate().rev() {
        let order = node_order[fragment.node.index()];
        let slot = &mut end_offsets[order as usize];
        *slot -= 1;
        paint_order[*slot] = PaintItem {
            node_order: order,
            kind: PaintItemKind::Text,
            fragment_index,
            visible: styles.get(fragment.node).visibility == Visibility::Visible,
        };
    }
    if let Some(node) = text_input_nodes.selection {
        let order = node_order[node.index()];
        let slot = &mut end_offsets[order as usize];
        *slot -= 1;
        paint_order[*slot] = PaintItem {
            node_order: order,
            kind: PaintItemKind::TextInputSelection,
            fragment_index: 0,
            visible: styles.get(node).visibility == Visibility::Visible,
        };
    }
    for (fragment_index, fragment) in images.iter().enumerate().rev() {
        let order = node_order[fragment.node.index()];
        let slot = &mut end_offsets[order as usize];
        *slot -= 1;
        paint_order[*slot] = PaintItem {
            node_order: order,
            kind: PaintItemKind::Image,
            fragment_index,
            visible: styles.get(fragment.node).visibility == Visibility::Visible,
        };
    }
    for (fragment_index, fragment) in boxes.iter().enumerate().rev() {
        let order = node_order[fragment.node.index()];
        let slot = &mut end_offsets[order as usize];
        *slot -= 1;
        paint_order[*slot] = PaintItem {
            node_order: order,
            kind: PaintItemKind::Box,
            fragment_index,
            visible: styles.get(fragment.node).visibility == Visibility::Visible,
        };
    }
    (paint_order, scratch_bytes)
}

fn build_visual_node_order(
    document: &Document,
    styles: &StyleTree,
    flex_paint_parents: &[bool],
    node_order: &mut [u32],
    expected_node_count: usize,
    opacity_groups: &mut Vec<LayoutOpacityGroup>,
    viewport: Size,
) -> usize {
    enum VisualOrderEvent {
        Visit(NodeId),
        ExitOpacityGroup(usize),
    }

    let mut pending = Vec::new();
    let mut children = Vec::new();
    let mut active_opacity_groups = Vec::new();
    let mut next_order = 0_u32;
    pending.push(VisualOrderEvent::Visit(document.root()));

    while let Some(event) = pending.pop() {
        let node_id = match event {
            VisualOrderEvent::Visit(node_id) => node_id,
            VisualOrderEvent::ExitOpacityGroup(group_index) => {
                if let Some(group) = opacity_groups.get_mut(group_index) {
                    group.end_order = next_order;
                }
                active_opacity_groups.pop();
                continue;
            }
        };
        let Some(node) = document.node(node_id) else {
            continue;
        };
        if let Some(order) = node_order.get_mut(node_id.index()) {
            *order = next_order;
            next_order = next_order.saturating_add(1);
        }
        let style = style_for_viewport(styles, node_id, viewport);
        if style.display == Display::None {
            continue;
        }

        let group_index = if is_opacity_group_candidate(node, style) {
            let group_index = opacity_groups.len();
            opacity_groups.push(LayoutOpacityGroup {
                node: node_id,
                parent_group: active_opacity_groups.last().map(|index| *index as u32),
                start_order: next_order.saturating_sub(1),
                end_order: next_order,
                opacity: style.opacity,
            });
            active_opacity_groups.push(group_index);
            Some(group_index)
        } else {
            None
        };

        children.clear();
        let mut child = node.first_child();
        while let Some(child_id) = child {
            children.push(child_id);
            child = document
                .node(child_id)
                .and_then(|child_node| child_node.next_sibling());
        }
        if flex_paint_parents
            .get(node_id.index())
            .copied()
            .unwrap_or(false)
        {
            children.sort_unstable_by_key(|child_id| {
                let position = style_for_viewport(styles, *child_id, viewport).position;
                let position_rank = positioned_paint_rank(position);
                (
                    position_rank,
                    if position_rank == 0 {
                        style_for_viewport(styles, *child_id, viewport).order
                    } else {
                        0
                    },
                    node_order
                        .get(child_id.index())
                        .copied()
                        .unwrap_or(u32::MAX),
                )
            });
        } else if children.iter().any(|child_id| {
            positioned_paint_rank(style_for_viewport(styles, *child_id, viewport).position) != 0
        }) {
            children.sort_unstable_by_key(|child_id| {
                (
                    positioned_paint_rank(style_for_viewport(styles, *child_id, viewport).position),
                    node_order
                        .get(child_id.index())
                        .copied()
                        .unwrap_or(u32::MAX),
                )
            });
        }
        if let Some(group_index) = group_index {
            pending.push(VisualOrderEvent::ExitOpacityGroup(group_index));
        }
        pending.extend(children.iter().rev().copied().map(VisualOrderEvent::Visit));
    }

    debug_assert_eq!(next_order as usize, expected_node_count);
    pending
        .capacity()
        .saturating_mul(std::mem::size_of::<VisualOrderEvent>())
        .saturating_add(
            children
                .capacity()
                .saturating_mul(std::mem::size_of::<NodeId>()),
        )
        .saturating_add(
            active_opacity_groups
                .capacity()
                .saturating_mul(std::mem::size_of::<usize>()),
        )
}

fn positioned_paint_rank(position: Position) -> u8 {
    match position {
        Position::Static | Position::Relative => 0,
        Position::Absolute => 1,
        Position::Fixed => 2,
    }
}

fn style_for_viewport(styles: &StyleTree, node: NodeId, viewport: Size) -> ComputedStyle {
    let mut style = styles.get(node);
    if style.position != Position::Fixed {
        return style;
    }
    let insets = styles.absolute_inset_edges(node);
    if !insets.horizontal_percentage && !insets.vertical_percentage {
        return style;
    }
    let horizontal = if insets.horizontal_percentage {
        LengthPercentage::Percentage(style.relative_offset_x).resolve(viewport.width.max(0.0))
    } else {
        Some(style.relative_offset_x)
    };
    let vertical = if insets.vertical_percentage {
        LengthPercentage::Percentage(style.relative_offset_y).resolve(viewport.height.max(0.0))
    } else {
        Some(style.relative_offset_y)
    };
    let (Some(horizontal), Some(vertical)) = (horizontal, vertical) else {
        style.position = Position::Static;
        style.relative_offset_x = 0.0;
        style.relative_offset_y = 0.0;
        return style;
    };
    style.relative_offset_x = horizontal;
    style.relative_offset_y = vertical;
    style
}

fn is_opacity_group_candidate(node: &acro_dom::Node, style: ComputedStyle) -> bool {
    if style.opacity >= 1.0 || !matches!(style.display, Display::Block | Display::Flex) {
        return false;
    }
    matches!(node.kind(), NodeKind::Element(element)
        if !element.tag_name.eq_ignore_ascii_case("html")
            && !element.tag_name.eq_ignore_ascii_case("body"))
}

fn link_target_for(
    node: NodeId,
    element: &acro_dom::ElementData,
    inherited: Option<&ActiveLink>,
) -> Option<ActiveLink> {
    if element.tag_name.as_ref() == "a" {
        if let Some(href) = element
            .attributes
            .iter()
            .find(|attribute| &*attribute.name == "href")
        {
            return Some(ActiveLink {
                node,
                target: Arc::from(href.value.as_ref()),
            });
        }
    }
    inherited.cloned()
}

fn image_attribute<'a>(element: &'a acro_dom::ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value.as_ref())
}

fn image_attribute_source(element: &acro_dom::ElementData, name: &str) -> Option<Arc<str>> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| Arc::clone(&attribute.value))
}

fn image_alt_text_source(
    element: &acro_dom::ElementData,
    text_resources: &mut TextResourcesBuilder,
) -> Result<Option<TextResourceId>, LayoutError> {
    image_attribute_source(element, "alt")
        .map(|alt| {
            text_resources
                .push_shared(alt)
                .map_err(|_| LayoutError::TooManyTextResources)
        })
        .transpose()
}

fn image_info(element: &acro_dom::ElementData, images: &ImageResources) -> Option<ImageInfo> {
    images.resolve(image_attribute(element, "src")?)
}

fn image_dimension(element: &acro_dom::ElementData, name: &str) -> Option<f32> {
    image_attribute(element, name)
        .and_then(|value| {
            value
                .trim_matches(|character: char| character.is_ascii_whitespace())
                .parse::<u32>()
                .ok()
        })
        .map(|dimension| dimension as f32)
}

#[derive(Clone, Copy)]
struct PositionedBlockPosition {
    node: NodeId,
    style: ComputedStyle,
    inset_edges: AbsoluteInsetEdges,
    viewport: Size,
    fixed: bool,
}

fn positioned_block_origin(
    document: &Document,
    flow: &Flow,
    boxes: &[BoxFragment],
    styles: &StyleTree,
    positioning: PositionedBlockPosition,
) -> Result<Point, LayoutError> {
    let PositionedBlockPosition {
        node: node_id,
        style,
        inset_edges,
        viewport,
        fixed,
    } = positioning;
    let horizontal_edges = style.padding_left
        + style.padding_right
        + style.border.used_widths()[1]
        + style.border.used_widths()[3];
    let vertical_edges = style.padding_top
        + style.padding_bottom
        + style.border.used_widths()[0]
        + style.border.used_widths()[2];
    let child_border_width = match style.width {
        Some(LengthPercentage::Length(width)) if width.is_finite() && width >= 0.0 => {
            content_box_size(width, style.box_sizing, horizontal_edges) + horizontal_edges
        }
        _ => return Err(LayoutError::InvalidTextMetrics),
    };
    let child_border_height = match style.height {
        Some(height) if height.is_finite() && height >= 0.0 && !style.height_auto => {
            content_box_size(height, style.box_sizing, vertical_edges) + vertical_edges
        }
        _ => return Err(LayoutError::InvalidTextMetrics),
    };
    let parent_id = document
        .node(node_id)
        .and_then(|node| node.parent())
        .ok_or(LayoutError::InvalidTextMetrics)?;
    let parent_style = styles.get(parent_id);
    let (padding_origin_x, padding_origin_y, padding_width, padding_height) = if !fixed
        && matches!(
            parent_style.position,
            Position::Relative | Position::Absolute | Position::Fixed
        ) {
        let context = flow.blocks.last().ok_or(LayoutError::InvalidTextMetrics)?;
        let fragment = context
            .box_index
            .and_then(|box_index| boxes.get(box_index))
            .filter(|fragment| fragment.node == parent_id)
            .ok_or(LayoutError::InvalidTextMetrics)?;
        let border = parent_style.border.used_widths();
        let padding_width = fragment.rect.size.width - border[1] - border[3];
        let padding_height = context.specified_height.map(|height| {
            constrain_dimension(height, context.min_height, context.max_height)
                + context.padding_top
                + context.padding_bottom
        });
        (
            fragment.rect.origin.x - flow.output_offset_x + border[3],
            fragment.rect.origin.y - flow.output_offset_y + border[0],
            padding_width,
            padding_height,
        )
    } else {
        (
            0.0,
            0.0,
            viewport.width.max(0.0),
            Some(viewport.height.max(0.0)),
        )
    };
    let x = if inset_edges.right {
        padding_origin_x + padding_width - style.relative_offset_x - child_border_width
    } else {
        padding_origin_x + style.relative_offset_x
    };
    let y = if inset_edges.bottom {
        padding_origin_y + padding_height.ok_or(LayoutError::InvalidTextMetrics)?
            - style.relative_offset_y
            - child_border_height
    } else {
        padding_origin_y + style.relative_offset_y
    };
    if !horizontal_edges.is_finite()
        || !vertical_edges.is_finite()
        || !child_border_width.is_finite()
        || !child_border_height.is_finite()
        || !padding_origin_x.is_finite()
        || !padding_origin_y.is_finite()
        || !padding_width.is_finite()
        || padding_height.is_some_and(|height| !height.is_finite())
        || !x.is_finite()
        || !y.is_finite()
    {
        return Err(LayoutError::InvalidTextMetrics);
    }
    Ok(Point::new(x, y))
}

fn containing_block_width(flow: &Flow) -> Option<f32> {
    let width = flow.width - flow.line_start_x;
    width.is_finite().then_some(width.max(0.0))
}

fn resolve_width_value(value: LengthPercentage, basis: Option<f32>) -> Option<f32> {
    match value {
        LengthPercentage::Length(value) => value.is_finite().then_some(value),
        LengthPercentage::Percentage(_) => basis.and_then(|basis| value.resolve(basis)),
    }
}

fn content_box_size(value: f32, box_sizing: BoxSizing, edges: f32) -> f32 {
    match box_sizing {
        BoxSizing::ContentBox => value,
        BoxSizing::BorderBox => (value - edges).max(0.0),
    }
}

fn image_size(
    element: &acro_dom::ElementData,
    style: acro_style::ComputedStyle,
    image_info: Option<ImageInfo>,
    containing_width: Option<f32>,
) -> (f32, f32) {
    let border_widths = style.border.used_widths();
    let horizontal_edges =
        style.padding_left + style.padding_right + border_widths[1] + border_widths[3];
    let vertical_edges =
        style.padding_top + style.padding_bottom + border_widths[0] + border_widths[2];
    let width = (if style.width_auto {
        None
    } else if let Some(width) = style.width {
        resolve_width_value(width, containing_width)
    } else {
        image_dimension(element, "width")
    })
    .map(|width| content_box_size(width, style.box_sizing, horizontal_edges));
    let height = (if style.height_auto {
        None
    } else {
        style.height.or_else(|| image_dimension(element, "height"))
    })
    .map(|height| content_box_size(height, style.box_sizing, vertical_edges));
    let min_width = resolve_width_value(style.min_width, containing_width)
        .map(|width| content_box_size(width, style.box_sizing, horizontal_edges))
        .unwrap_or(0.0)
        .max(0.0);
    let max_width = style
        .max_width
        .and_then(|width| resolve_width_value(width, containing_width))
        .map(|width| content_box_size(width, style.box_sizing, horizontal_edges));
    let min_height = content_box_size(style.min_height, style.box_sizing, vertical_edges);
    let max_height = style
        .max_height
        .map(|height| content_box_size(height, style.box_sizing, vertical_edges));
    let intrinsic = image_info.map(|info| (info.width as f32, info.height as f32));
    let size = match (width, height, intrinsic) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some((intrinsic_width, intrinsic_height))) => {
            (width, width * intrinsic_height / intrinsic_width)
        }
        (None, Some(height), Some((intrinsic_width, intrinsic_height))) => {
            (height * intrinsic_width / intrinsic_height, height)
        }
        (Some(width), None, None) => (width, 150.0),
        (None, Some(height), None) => (300.0, height),
        (None, None, Some(intrinsic)) => intrinsic,
        (None, None, None) => (300.0, 150.0),
    };
    let Some((intrinsic_width, intrinsic_height)) =
        intrinsic.filter(|(width, height)| *width > 0.0 && *height > 0.0)
    else {
        return (
            constrain_dimension(size.0, min_width, max_width),
            constrain_dimension(size.1, min_height, max_height),
        );
    };

    match (width.is_some(), height.is_some()) {
        (false, false) => {
            constrain_replaced_intrinsic_size(size, min_width, max_width, min_height, max_height)
        }
        (true, false) => {
            let width = constrain_dimension(size.0, min_width, max_width);
            let height = constrain_dimension(
                width * intrinsic_height / intrinsic_width,
                min_height,
                max_height,
            );
            (width, height)
        }
        (false, true) => {
            let height = constrain_dimension(size.1, min_height, max_height);
            let width = constrain_dimension(
                height * intrinsic_width / intrinsic_height,
                min_width,
                max_width,
            );
            (width, height)
        }
        (true, true) => (
            constrain_dimension(size.0, min_width, max_width),
            constrain_dimension(size.1, min_height, max_height),
        ),
    }
}

fn image_object_size(rect: Rect, object_fit: ObjectFit, image_info: Option<ImageInfo>) -> Size {
    if object_fit == ObjectFit::Fill {
        return rect.size;
    }
    let Some(image_info) = image_info.filter(|info| info.width > 0 && info.height > 0) else {
        return rect.size;
    };
    if !rect.size.width.is_finite()
        || !rect.size.height.is_finite()
        || rect.size.width < 0.0
        || rect.size.height < 0.0
    {
        return rect.size;
    }

    let intrinsic_width = f64::from(image_info.width);
    let intrinsic_height = f64::from(image_info.height);
    let box_width = f64::from(rect.size.width);
    let box_height = f64::from(rect.size.height);
    let (scale, covers_box) = match object_fit {
        ObjectFit::Fill => return rect.size,
        ObjectFit::None => return Size::new(intrinsic_width as f32, intrinsic_height as f32),
        ObjectFit::Contain => (
            (box_width / intrinsic_width).min(box_height / intrinsic_height),
            false,
        ),
        ObjectFit::ScaleDown => (
            (box_width / intrinsic_width)
                .min(box_height / intrinsic_height)
                .min(1.0),
            false,
        ),
        ObjectFit::Cover => (
            (box_width / intrinsic_width).max(box_height / intrinsic_height),
            true,
        ),
    };
    let scaled_width = intrinsic_width * scale;
    let scaled_height = intrinsic_height * scale;
    let (width, height) = if covers_box {
        (
            (scaled_width as f32).max(rect.size.width),
            (scaled_height as f32).max(rect.size.height),
        )
    } else {
        (
            scaled_width.min(box_width) as f32,
            scaled_height.min(box_height) as f32,
        )
    };
    if width.is_finite() && height.is_finite() {
        Size::new(width, height)
    } else {
        rect.size
    }
}

const DEFAULT_TEXT_INPUT_COLUMNS: usize = 20;
const MAX_TEXT_INPUT_COLUMNS: usize = 256;
const MAX_TEXT_INPUT_RENDER_BYTES: usize = 4096;
const DEFAULT_TEXTAREA_ROWS: usize = 2;
const MAX_TEXTAREA_ROWS: usize = 256;

struct TextInputMeasurement {
    shaped: Option<Arc<ShapedText>>,
    text_size: Size,
    text_metrics: InlineMetrics,
    content_width: f32,
    content_height: f32,
    rendered_value_len: usize,
    visual_plan_value_len: usize,
    multiline: bool,
    visible_line_count: usize,
}

#[derive(Clone, Copy)]
struct TextInputPaintNodes {
    selection: Option<NodeId>,
    caret: Option<NodeId>,
}

#[derive(Clone, Copy)]
struct TextInputCaretSeed {
    node: NodeId,
    box_index: usize,
    caret_x_from_outer: f32,
    caret_y_from_outer: f32,
    caret_height: f32,
    content_left_from_outer: f32,
    content_top_from_outer: f32,
    content_size: Size,
    color: Color,
}

struct TextInputSelectionSeed {
    node: NodeId,
    box_index: usize,
    rect: TextInputSelectionRectSeed,
    additional_rects: Vec<TextInputSelectionRectSeed>,
    content_left_from_outer: f32,
    content_top_from_outer: f32,
    content_size: Size,
}

#[derive(Clone, Copy)]
struct TextInputSelectionRectSeed {
    x_from_outer: f32,
    y_from_outer: f32,
    width: f32,
    height: f32,
}

struct TextInputHitSeed {
    node: NodeId,
    box_index: usize,
    text_origin_x_from_outer: f32,
    text_width: f32,
    content_left_from_outer: f32,
    content_size: Size,
    source: Option<TextResourceId>,
    range: TextRange,
    shaped_text: Option<ShapedTextId>,
    lines: Vec<TextInputHitLineSeed>,
    first_visual_line_index: usize,
    visible_visual_line_start: usize,
    visible_line_count: usize,
    total_visual_line_count: usize,
}

struct TextInputHitLineSeed {
    text_origin_x_from_outer: f32,
    y_from_outer: f32,
    line_height: f32,
    text_width: f32,
    source: Option<TextResourceId>,
    range: TextRange,
    shaped_text: Option<ShapedTextId>,
    shaped: Option<Arc<ShapedText>>,
    hard_break_after: bool,
}

#[derive(Clone, Copy)]
struct TextareaVisualRow {
    range: TextRange,
    hard_break_after: bool,
}

fn measure_text_input(
    element: &acro_dom::ElementData,
    value: &str,
    style: ComputedStyle,
    containing_width: Option<f32>,
    render_full_textarea_value: bool,
    measurer: &dyn TextMeasurer,
) -> Result<TextInputMeasurement, LayoutError> {
    let multiline = element.tag_name.eq_ignore_ascii_case("textarea");
    let border_widths = style.border.used_widths();
    let horizontal_edges =
        style.padding_left + style.padding_right + border_widths[1] + border_widths[3];
    let vertical_edges =
        style.padding_top + style.padding_bottom + border_widths[0] + border_widths[2];
    if !horizontal_edges.is_finite() || !vertical_edges.is_finite() {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let intrinsic_char_width = measurer
        .measure_styled("0", style.font_size, style.font_weight, style.italic)
        .width;
    if !intrinsic_char_width.is_finite() || intrinsic_char_width < 0.0 {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let columns = if multiline {
        textarea_columns(element)
    } else if is_button_input_element(element) {
        value
            .graphemes(true)
            .count()
            .clamp(1, MAX_TEXT_INPUT_COLUMNS)
    } else {
        text_input_columns(element)
    };
    let rows = if multiline { textarea_rows(element) } else { 1 };
    let intrinsic_width = intrinsic_char_width * columns as f32;
    let specified_width = if style.width_auto {
        None
    } else {
        style
            .width
            .and_then(|width| resolve_width_value(width, containing_width))
    };
    let min_width = resolve_width_value(style.min_width, containing_width)
        .map(|width| content_box_size(width, style.box_sizing, horizontal_edges))
        .unwrap_or(0.0)
        .max(0.0);
    let max_width = style
        .max_width
        .and_then(|width| resolve_width_value(width, containing_width))
        .map(|width| content_box_size(width, style.box_sizing, horizontal_edges));
    let content_width = constrain_dimension(
        specified_width
            .map(|width| content_box_size(width, style.box_sizing, horizontal_edges))
            .unwrap_or(intrinsic_width),
        min_width,
        max_width,
    );

    let estimated_character_width = (intrinsic_char_width * 0.5).max(f32::MIN_POSITIVE);
    let initial_window_character_limit = ((content_width / estimated_character_width).ceil()
        as usize)
        .max(columns)
        .saturating_mul(rows)
        .min(MAX_TEXT_INPUT_RENDER_BYTES);
    let visible_character_limit = if multiline {
        MAX_TEXT_INPUT_RENDER_BYTES
    } else {
        initial_window_character_limit
    };
    let rendered_value_len = text_input_rendered_prefix_len(value, visible_character_limit);
    let visual_plan_value_len = if multiline && !render_full_textarea_value {
        text_input_rendered_prefix_len(value, initial_window_character_limit)
    } else {
        rendered_value_len
    };
    let rendered_value = &value[..rendered_value_len];
    let shaped = if multiline || rendered_value.is_empty() {
        None
    } else {
        measurer.shape_styled(
            rendered_value,
            style.font_size,
            style.font_weight,
            style.italic,
            TextDirection::LeftToRight,
        )
    };
    let measured = if let Some(shaped) = shaped.as_ref() {
        Size::new(shaped.advance, shaped.line_height)
    } else {
        measurer.measure_styled(
            if multiline || rendered_value.is_empty() {
                "M"
            } else {
                rendered_value
            },
            style.font_size,
            style.font_weight,
            style.italic,
        )
    };
    if !measured.width.is_finite()
        || measured.width < 0.0
        || !measured.height.is_finite()
        || measured.height < 0.0
    {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let text_metrics = text_inline_metrics(
        shaped.as_deref(),
        style.line_height,
        style.font_size,
        measured.height,
    );
    if text_metrics.layout_ascent().is_none() || text_metrics.layout_descent().is_none() {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let specified_height = (!style.height_auto)
        .then_some(style.height)
        .flatten()
        .map(|height| content_box_size(height, style.box_sizing, vertical_edges));
    let min_height = content_box_size(style.min_height, style.box_sizing, vertical_edges).max(0.0);
    let max_height = style
        .max_height
        .map(|height| content_box_size(height, style.box_sizing, vertical_edges));
    let content_height = constrain_dimension(
        specified_height.unwrap_or(text_metrics.line_height * rows as f32),
        min_height,
        max_height,
    );
    let visible_line_count = if multiline {
        ((content_height / text_metrics.line_height.max(f32::MIN_POSITIVE)).ceil() as usize)
            .clamp(1, MAX_TEXTAREA_ROWS)
    } else {
        1
    };
    let text_size = if multiline {
        Size::new(content_width, content_height)
    } else {
        Size::new(
            if rendered_value.is_empty() {
                0.0
            } else {
                measured.width
            },
            text_metrics.line_height,
        )
    };
    if !intrinsic_width.is_finite() || !content_width.is_finite() || !content_height.is_finite() {
        return Err(LayoutError::InvalidTextMetrics);
    }

    Ok(TextInputMeasurement {
        shaped,
        text_size,
        text_metrics,
        content_width,
        content_height,
        rendered_value_len,
        visual_plan_value_len,
        multiline,
        visible_line_count,
    })
}

fn text_input_caret_advance(
    value: &str,
    offset: usize,
    measurement: &TextInputMeasurement,
    style: ComputedStyle,
    measurer: &dyn TextMeasurer,
) -> Result<Option<f32>, LayoutError> {
    text_input_caret_advance_for_shape(
        value,
        offset,
        measurement.rendered_value_len,
        measurement.shaped.as_deref(),
        style,
        measurer,
    )
}

fn text_input_caret_advance_for_shape(
    value: &str,
    offset: usize,
    rendered_value_len: usize,
    shaped: Option<&ShapedText>,
    style: ComputedStyle,
    measurer: &dyn TextMeasurer,
) -> Result<Option<f32>, LayoutError> {
    if offset > rendered_value_len || !value.is_char_boundary(offset) {
        return Ok(None);
    }
    if offset == 0 {
        return Ok(Some(0.0));
    }

    if let Some(shaped) = shaped {
        let mut advance = 0.0_f32;
        for run in &shaped.runs {
            if run.direction != TextDirection::LeftToRight {
                return Ok(None);
            }
            for glyph in &run.glyphs {
                let start = glyph.cluster.start as usize;
                let end = start
                    .checked_add(glyph.cluster.len as usize)
                    .ok_or(LayoutError::InvalidTextMetrics)?;
                if end > rendered_value_len
                    || !value.is_char_boundary(start)
                    || !value.is_char_boundary(end)
                {
                    return Err(LayoutError::InvalidTextMetrics);
                }
                if start < offset && offset < end {
                    let measured = measurer.measure_styled(
                        &value[..offset],
                        style.font_size,
                        style.font_weight,
                        style.italic,
                    );
                    if !measured.width.is_finite() || measured.width < 0.0 {
                        return Err(LayoutError::InvalidTextMetrics);
                    }
                    let mut cluster_advance = 0.0_f32;
                    for cluster_glyph in run
                        .glyphs
                        .iter()
                        .filter(|cluster_glyph| cluster_glyph.cluster == glyph.cluster)
                    {
                        let glyph_advance = cluster_glyph.x_advance.abs();
                        if !glyph_advance.is_finite() {
                            return Err(LayoutError::InvalidTextMetrics);
                        }
                        cluster_advance += glyph_advance;
                        if !cluster_advance.is_finite() {
                            return Err(LayoutError::InvalidTextMetrics);
                        }
                    }
                    let upper_bound = advance + cluster_advance;
                    if !upper_bound.is_finite() {
                        return Err(LayoutError::InvalidTextMetrics);
                    }
                    return Ok(Some(measured.width.max(advance).min(upper_bound)));
                }
                if end <= offset {
                    let glyph_advance = glyph.x_advance.abs();
                    if !glyph_advance.is_finite() {
                        return Err(LayoutError::InvalidTextMetrics);
                    }
                    advance += glyph_advance;
                    if !advance.is_finite() {
                        return Err(LayoutError::InvalidTextMetrics);
                    }
                }
            }
        }
        return Ok(Some(advance));
    }

    let measured = measurer.measure_styled(
        &value[..offset],
        style.font_size,
        style.font_weight,
        style.italic,
    );
    if !measured.width.is_finite() || measured.width < 0.0 {
        return Err(LayoutError::InvalidTextMetrics);
    }
    Ok(Some(measured.width))
}

fn text_input_line_caret_position(
    value: &str,
    offset: usize,
    lines: &[TextInputHitLineSeed],
    style: ComputedStyle,
    measurer: &dyn TextMeasurer,
) -> Result<Option<(f32, f32, f32)>, LayoutError> {
    for (index, line) in lines.iter().enumerate() {
        let start = line.range.start as usize;
        let end = start
            .checked_add(line.range.len as usize)
            .ok_or(LayoutError::InvalidTextMetrics)?;
        if offset < start || offset > end {
            continue;
        }
        if offset == end
            && !line.hard_break_after
            && lines
                .get(index + 1)
                .is_some_and(|next| next.range.start as usize == offset)
        {
            continue;
        }
        let Some(text) = value.get(start..end) else {
            return Err(LayoutError::InvalidTextMetrics);
        };
        let Some(advance) = text_input_caret_advance_for_shape(
            text,
            offset - start,
            text.len(),
            line.shaped.as_deref(),
            style,
            measurer,
        )?
        else {
            return Ok(None);
        };
        return Ok(Some((
            line.text_origin_x_from_outer + advance,
            line.y_from_outer,
            line.line_height,
        )));
    }
    Ok(None)
}

fn text_input_line_selection_rects(
    value: &str,
    selection_start: usize,
    selection_end: usize,
    lines: &[TextInputHitLineSeed],
    style: ComputedStyle,
    measurer: &dyn TextMeasurer,
) -> Result<Vec<TextInputSelectionRectSeed>, LayoutError> {
    if selection_start >= selection_end {
        return Ok(Vec::new());
    }
    let mut rects = Vec::with_capacity(lines.len().min(8));
    for line in lines {
        let start = line.range.start as usize;
        let end = start
            .checked_add(line.range.len as usize)
            .ok_or(LayoutError::InvalidTextMetrics)?;
        let selected_start = selection_start.max(start).min(end);
        let selected_end = selection_end.min(end);
        let break_selected = line.hard_break_after
            && selection_start <= end
            && selection_end > end
            && value.as_bytes().get(end) == Some(&b'\n');
        if selected_start >= selected_end && !break_selected {
            continue;
        }
        let Some(text) = value.get(start..end) else {
            return Err(LayoutError::InvalidTextMetrics);
        };
        let Some(start_advance) = text_input_caret_advance_for_shape(
            text,
            selected_start - start,
            text.len(),
            line.shaped.as_deref(),
            style,
            measurer,
        )?
        else {
            continue;
        };
        let Some(end_advance) = text_input_caret_advance_for_shape(
            text,
            selected_end - start,
            text.len(),
            line.shaped.as_deref(),
            style,
            measurer,
        )?
        else {
            continue;
        };
        let left = start_advance.min(end_advance);
        let width = (start_advance - end_advance).abs() + if break_selected { 1.0 } else { 0.0 };
        if width > 0.0 {
            rects.push(TextInputSelectionRectSeed {
                x_from_outer: line.text_origin_x_from_outer + left,
                y_from_outer: line.y_from_outer,
                width,
                height: line.line_height,
            });
        }
    }
    Ok(rects)
}

/// Counts the visual rows in a normalized textarea value's bounded render prefix.
///
/// This is intended for interaction paths that need an exact scroll limit. Ordinary layout can
/// retain only its visible and overscan row window until scrolling is requested.
pub fn textarea_visual_line_count(
    value: &str,
    content_width: f32,
    style: ComputedStyle,
    measurer: &dyn TextMeasurer,
) -> Result<usize, LayoutError> {
    if !content_width.is_finite() || content_width < 0.0 {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let rendered_value_len = text_input_rendered_prefix_len(value, MAX_TEXT_INPUT_RENDER_BYTES);
    let mut scratch = LayoutTextScratch::default();
    plan_textarea_visual_rows(
        value,
        rendered_value_len,
        content_width,
        style,
        measurer,
        &mut scratch,
    )?;
    Ok(scratch.textarea_visual_rows.len())
}

fn plan_textarea_visual_rows(
    value: &str,
    rendered_value_len: usize,
    content_width: f32,
    style: ComputedStyle,
    measurer: &dyn TextMeasurer,
    scratch: &mut LayoutTextScratch,
) -> Result<(), LayoutError> {
    let rendered_value = &value[..rendered_value_len];
    let minimum_capacity = rendered_value.len().saturating_add(1);
    scratch.textarea_visual_rows.clear();
    if scratch.textarea_visual_rows.capacity() < minimum_capacity {
        scratch.textarea_visual_rows.reserve_exact(minimum_capacity);
    }

    let mut hard_line_start = 0usize;
    for source_line in rendered_value.split('\n') {
        if source_line.is_empty() {
            scratch.textarea_visual_rows.push(TextareaVisualRow {
                range: TextRange {
                    start: u32::try_from(hard_line_start)
                        .map_err(|_| LayoutError::TextNodeTooLarge)?,
                    len: 0,
                },
                hard_break_after: hard_line_start < rendered_value.len(),
            });
            hard_line_start = hard_line_start
                .saturating_add(source_line.len())
                .saturating_add(1);
            continue;
        }

        scratch.cluster_metrics.clear();
        scratch.prepared_segments.clear();
        let invalid_shaped_range = append_segment_cluster_metrics(
            source_line,
            0..source_line.len(),
            TextDirection::LeftToRight,
            style.font_size,
            style.font_weight,
            style.italic,
            0.0,
            measurer,
            &mut scratch.cluster_metrics,
            &mut scratch.letter_spacing_metrics,
            &mut scratch.prepared_segments,
        )?;
        if invalid_shaped_range {
            scratch.cluster_metrics.clear();
            scratch.letter_spacing_metrics.clear();
            scratch.prepared_segments.clear();
            let fallback_measurer = UnshapedTextMeasurer(measurer);
            let still_invalid = append_segment_cluster_metrics(
                source_line,
                0..source_line.len(),
                TextDirection::LeftToRight,
                style.font_size,
                style.font_weight,
                style.italic,
                0.0,
                &fallback_measurer,
                &mut scratch.cluster_metrics,
                &mut scratch.letter_spacing_metrics,
                &mut scratch.prepared_segments,
            )?;
            debug_assert!(!still_invalid);
        }
        let planned_lines = plan_layout_text_lines(
            source_line,
            &scratch.cluster_metrics,
            &[],
            None,
            None,
            None,
            content_width,
            None,
            None,
            TextWrapMode::Anywhere,
            WordBreakMode::Normal,
            LineBreakContext::default(),
            &mut scratch.line_plan,
        )?;
        for line in planned_lines {
            let line_start = line.range.start as usize;
            let line_end = line_start
                .checked_add(line.range.len as usize)
                .ok_or(LayoutError::InvalidTextMetrics)?;
            scratch.textarea_visual_rows.push(TextareaVisualRow {
                range: TextRange {
                    start: u32::try_from(hard_line_start + line_start)
                        .map_err(|_| LayoutError::TextNodeTooLarge)?,
                    len: line.range.len,
                },
                hard_break_after: line_end == source_line.len()
                    && hard_line_start + source_line.len() < rendered_value.len(),
            });
        }
        hard_line_start = hard_line_start
            .saturating_add(source_line.len())
            .saturating_add(1);
    }
    Ok(())
}

fn textarea_visual_line_for_offset(rows: &[TextareaVisualRow], offset: usize) -> usize {
    for (index, row) in rows.iter().enumerate() {
        let start = row.range.start as usize;
        let Some(end) = start.checked_add(row.range.len as usize) else {
            continue;
        };
        if offset < start || offset > end {
            continue;
        }
        if offset == end
            && !row.hard_break_after
            && rows
                .get(index + 1)
                .is_some_and(|next| next.range.start as usize == offset)
        {
            continue;
        }
        return index;
    }
    rows.len().saturating_sub(1)
}

fn textarea_visible_line_start(
    rows: &[TextareaVisualRow],
    scrollable_line_count: usize,
    scroll_top_visual_line: usize,
    caret_offset: Option<usize>,
) -> usize {
    let maximum_start = rows.len().saturating_sub(scrollable_line_count);
    let mut visible_start = scroll_top_visual_line.min(maximum_start);
    if let Some(caret_offset) = caret_offset {
        let caret_line = textarea_visual_line_for_offset(rows, caret_offset);
        if caret_line < visible_start {
            visible_start = caret_line;
        } else if caret_line >= visible_start.saturating_add(scrollable_line_count) {
            visible_start = caret_line
                .saturating_add(1)
                .saturating_sub(scrollable_line_count);
        }
    }
    visible_start.min(maximum_start)
}

fn text_input_rendered_prefix_len(value: &str, maximum_characters: usize) -> usize {
    let mut end = 0usize;
    for (character_count, (start, grapheme)) in value.grapheme_indices(true).enumerate() {
        let next_end = start + grapheme.len();
        if character_count == maximum_characters || next_end > MAX_TEXT_INPUT_RENDER_BYTES {
            break;
        }
        end = next_end;
    }
    end
}

fn text_input_columns(element: &acro_dom::ElementData) -> usize {
    image_attribute(element, "size")
        .and_then(parse_text_input_columns)
        .unwrap_or(DEFAULT_TEXT_INPUT_COLUMNS)
}

fn is_button_input_element(element: &acro_dom::ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && image_attribute(element, "type").is_some_and(|input_type| {
            input_type.eq_ignore_ascii_case("button") || input_type.eq_ignore_ascii_case("reset")
        })
}

fn textarea_columns(element: &acro_dom::ElementData) -> usize {
    image_attribute(element, "cols")
        .and_then(parse_text_input_columns)
        .unwrap_or(DEFAULT_TEXT_INPUT_COLUMNS)
}

fn textarea_rows(element: &acro_dom::ElementData) -> usize {
    image_attribute(element, "rows")
        .and_then(|source| parse_bounded_positive_integer(source, MAX_TEXTAREA_ROWS))
        .unwrap_or(DEFAULT_TEXTAREA_ROWS)
}

fn parse_bounded_positive_integer(source: &str, maximum: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut cursor = 0;
    while bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' '))
    {
        cursor += 1;
    }
    if bytes.get(cursor) == Some(&b'+') {
        cursor += 1;
    }
    let digit_start = cursor;
    let mut value = 0usize;
    while let Some(byte @ b'0'..=b'9') = bytes.get(cursor).copied() {
        value = value
            .saturating_mul(10)
            .saturating_add(usize::from(byte - b'0'))
            .min(maximum.saturating_add(1));
        cursor += 1;
    }
    if cursor == digit_start {
        return None;
    }
    while bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' '))
    {
        cursor += 1;
    }
    (cursor == bytes.len() && value > 0).then_some(value.min(maximum))
}

fn parse_text_input_columns(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut cursor = 0;
    while bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' '))
    {
        cursor += 1;
    }
    if bytes.get(cursor) == Some(&b'+') {
        cursor += 1;
    }
    let digit_start = cursor;
    let mut value = 0usize;
    while let Some(byte @ b'0'..=b'9') = bytes.get(cursor).copied() {
        value = value
            .saturating_mul(10)
            .saturating_add(usize::from(byte - b'0'))
            .min(MAX_TEXT_INPUT_COLUMNS + 1);
        cursor += 1;
    }
    if cursor == digit_start {
        return None;
    }
    while bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' '))
    {
        cursor += 1;
    }
    if cursor != bytes.len() || value == 0 {
        return None;
    }
    Some(value.min(MAX_TEXT_INPUT_COLUMNS))
}

struct TextInputFragmentGeometry {
    rect: Rect,
    clip_rect: Rect,
    baseline_y: f32,
    outer_origin_x: f32,
    outer_origin_y: f32,
}

struct TextInputFragmentContext<'a> {
    node: NodeId,
    style: ComputedStyle,
    color: Color,
    measurer: &'a dyn TextMeasurer,
    scratch: &'a mut LayoutTextScratch,
}

struct TextInputFragmentOutput<'a> {
    text_resources: &'a mut TextResourcesBuilder,
    fragments: &'a mut Vec<TextFragment>,
    hit_lines: Option<&'a mut Vec<TextInputHitLineSeed>>,
}

fn append_text_input_fragment(
    context: TextInputFragmentContext<'_>,
    value: &str,
    measurement: &mut TextInputMeasurement,
    geometry: TextInputFragmentGeometry,
    visible_line_start: usize,
    output: TextInputFragmentOutput<'_>,
) -> Result<Option<usize>, LayoutError> {
    let TextInputFragmentOutput {
        text_resources,
        fragments,
        mut hit_lines,
    } = output;
    if measurement.multiline {
        let rendered_value = &value[..measurement.rendered_value_len];
        let source = if rendered_value.is_empty() {
            None
        } else {
            Some(
                text_resources
                    .push(rendered_value)
                    .map_err(|_| LayoutError::TooManyTextResources)?,
            )
        };
        let rows = &context.scratch.textarea_visual_rows;
        let first_hit_line_index = visible_line_start.saturating_sub(1);
        let visible_line_end = visible_line_start
            .saturating_add(measurement.visible_line_count)
            .min(rows.len());
        let hit_line_end = visible_line_end.saturating_add(1).min(rows.len());
        let mut first_fragment = None;
        for (visual_line_index, row) in rows
            .iter()
            .copied()
            .enumerate()
            .take(hit_line_end)
            .skip(first_hit_line_index)
        {
            let start = row.range.start as usize;
            let end = start
                .checked_add(row.range.len as usize)
                .ok_or(LayoutError::InvalidTextMetrics)?;
            let line_text = rendered_value
                .get(start..end)
                .ok_or(LayoutError::InvalidTextMetrics)?;
            let shaped = if line_text.is_empty() {
                None
            } else {
                context.measurer.shape_styled(
                    line_text,
                    context.style.font_size,
                    context.style.font_weight,
                    context.style.italic,
                    TextDirection::LeftToRight,
                )
            };
            let size = if line_text.is_empty() {
                Size::new(0.0, measurement.text_metrics.line_height)
            } else {
                shaped.as_ref().map_or_else(
                    || {
                        context.measurer.measure_styled(
                            line_text,
                            context.style.font_size,
                            context.style.font_weight,
                            context.style.italic,
                        )
                    },
                    |shaped| Size::new(shaped.advance, shaped.line_height),
                )
            };
            if !size.width.is_finite()
                || size.width < 0.0
                || !size.height.is_finite()
                || size.height < 0.0
            {
                return Err(LayoutError::InvalidTextMetrics);
            }
            let shaped_text = shaped
                .as_ref()
                .map(Arc::clone)
                .map(|shaped| text_resources.push_shaped(shaped))
                .transpose()
                .map_err(|_| LayoutError::TooManyTextResources)?;
            let screen_line_index = visual_line_index as isize - visible_line_start as isize;
            let line_y_offset = screen_line_index as f32 * measurement.text_metrics.line_height;
            if let Some(lines) = hit_lines.as_deref_mut() {
                lines.push(TextInputHitLineSeed {
                    text_origin_x_from_outer: geometry.rect.origin.x - geometry.outer_origin_x,
                    y_from_outer: geometry.rect.origin.y - geometry.outer_origin_y + line_y_offset,
                    line_height: measurement.text_metrics.line_height,
                    text_width: size.width,
                    source,
                    range: row.range,
                    shaped_text,
                    shaped: shaped.clone(),
                    hard_break_after: row.hard_break_after,
                });
            }
            if visual_line_index < visible_line_start || visual_line_index >= visible_line_end {
                continue;
            }
            if line_text.is_empty() {
                continue;
            }
            let index = fragments.len();
            fragments.push(TextFragment {
                node: context.node,
                source: source.expect("non-empty textarea rows have a text resource"),
                direction: TextDirection::LeftToRight,
                range: row.range,
                shaped_text,
                rect: Rect::new(
                    geometry.rect.origin.x,
                    geometry.rect.origin.y + line_y_offset,
                    size.width,
                    size.height,
                ),
                clip_rect: Some(geometry.clip_rect),
                baseline_y: geometry.baseline_y + line_y_offset,
                baseline_follows_line: false,
                selectable: false,
                selection_enabled: true,
                color: context.color,
                text_decoration_line: context.style.text_decoration_line,
                text_decoration_style: context.style.text_decoration_style,
                text_decoration_color: context.style.text_decoration_color,
                cursor: context.style.cursor,
                pointer_events: context.style.pointer_events,
                font_size: context.style.font_size,
                font_weight: context.style.font_weight,
                italic: context.style.italic,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                link_target: None,
                link_node: None,
            });
            first_fragment.get_or_insert(index);
        }
        return Ok(first_fragment);
    }
    if measurement.rendered_value_len == 0 {
        return Ok(None);
    }
    let range_len =
        u32::try_from(measurement.rendered_value_len).map_err(|_| LayoutError::TextNodeTooLarge)?;
    let source_text = if measurement.rendered_value_len == value.len() {
        value.to_owned()
    } else {
        value[..measurement.rendered_value_len].to_owned()
    };
    let source = text_resources
        .push_owned(source_text)
        .map_err(|_| LayoutError::TooManyTextResources)?;
    let shaped_text = measurement
        .shaped
        .take()
        .map(|shaped| text_resources.push_shaped(shaped))
        .transpose()
        .map_err(|_| LayoutError::TooManyTextResources)?;
    let index = fragments.len();
    fragments.push(TextFragment {
        node: context.node,
        source,
        direction: TextDirection::LeftToRight,
        range: TextRange {
            start: 0,
            len: range_len,
        },
        shaped_text,
        rect: geometry.rect,
        clip_rect: Some(geometry.clip_rect),
        baseline_y: geometry.baseline_y,
        baseline_follows_line: false,
        selectable: false,
        selection_enabled: true,
        color: context.color,
        text_decoration_line: context.style.text_decoration_line,
        text_decoration_style: context.style.text_decoration_style,
        text_decoration_color: context.style.text_decoration_color,
        cursor: context.style.cursor,
        pointer_events: context.style.pointer_events,
        font_size: context.style.font_size,
        font_weight: context.style.font_weight,
        italic: context.style.italic,
        letter_spacing: 0.0,
        trailing_spacing: 0.0,
        collapsed_spacing: 0.0,
        leading_collapsed_spacing: 0.0,
        link_target: None,
        link_node: None,
    });
    Ok(Some(index))
}

fn definite_flex_block_item_height(style: ComputedStyle, vertical_edges: f32) -> Option<f32> {
    let specified_height = style.height.filter(|_| !style.height_auto)?;
    let minimum = content_box_size(style.min_height, style.box_sizing, vertical_edges).max(0.0);
    let maximum = style
        .max_height
        .map(|height| content_box_size(height, style.box_sizing, vertical_edges));
    let height = constrain_dimension(
        content_box_size(specified_height, style.box_sizing, vertical_edges),
        minimum,
        maximum,
    );
    let used_height = height + vertical_edges;
    (used_height.is_finite() && used_height >= 0.0).then_some(used_height)
}

#[derive(Clone, Copy)]
struct FlexLayoutStart {
    node: NodeId,
    content_start: Point,
    content_width: f32,
}

fn build_flex_context(
    document: &Document,
    styles: &StyleTree,
    images: &ImageResources,
    start: FlexLayoutStart,
    style: ComputedStyle,
    viewport: Size,
) -> Option<FlexContext> {
    let FlexLayoutStart {
        node: node_id,
        content_start,
        content_width,
    } = start;
    if style.display != Display::Flex {
        return None;
    }
    if !matches!(
        style.flex_direction,
        FlexDirection::Row | FlexDirection::RowReverse
    ) {
        return None;
    }
    if !content_start.x.is_finite()
        || !content_start.y.is_finite()
        || !content_width.is_finite()
        || content_width < 0.0
    {
        return None;
    }

    let vertical_edges = style.padding_top
        + style.padding_bottom
        + style.border.used_widths()[0]
        + style.border.used_widths()[2];
    if !vertical_edges.is_finite() {
        return None;
    }
    let minimum_content_height =
        content_box_size(style.min_height, style.box_sizing, vertical_edges).max(0.0);
    let maximum_content_height = style
        .max_height
        .map(|height| content_box_size(height, style.box_sizing, vertical_edges));
    let definite_content_height = style.height.filter(|_| !style.height_auto).map(|height| {
        constrain_dimension(
            content_box_size(height, style.box_sizing, vertical_edges),
            minimum_content_height,
            maximum_content_height,
        )
    });
    if definite_content_height.is_some_and(|height| !height.is_finite() || height < 0.0) {
        return None;
    }
    let height_is_auto = definite_content_height.is_none();
    let wraps = style.flex_wrap != FlexWrap::NoWrap;
    if wraps && (minimum_content_height > 0.0 || style.max_height.is_some()) {
        return None;
    }
    let gaps = resolve_flex_gaps(style, content_width, definite_content_height, wraps)?;

    let mut items = Vec::new();
    let mut total_width = 0.0_f32;
    let mut total_grow = 0.0_f64;
    let mut total_shrink = 0.0_f64;
    let mut shrink_unsupported = false;
    let mut tallest_item_height = 0.0_f32;
    let mut previous_order = None;
    let mut paint_order_changed = false;
    let mut has_out_of_flow_item = false;
    let mut has_fixed_item = false;
    let mut has_in_flow_after_out_of_flow = false;
    let mut child = document.node(node_id)?.first_child();
    while let Some(child_id) = child {
        let child_node = document.node(child_id)?;
        let child_style = style_for_viewport(styles, child_id, viewport);
        child = child_node.next_sibling();

        if child_style.display == Display::None {
            continue;
        }
        if matches!(child_style.position, Position::Absolute | Position::Fixed) {
            if child_style.position == Position::Absolute && has_fixed_item {
                paint_order_changed = true;
            }
            has_out_of_flow_item = true;
            has_fixed_item |= child_style.position == Position::Fixed;
            continue;
        }
        has_in_flow_after_out_of_flow |= has_out_of_flow_item;
        let NodeKind::Element(element) = child_node.kind() else {
            match child_node.kind() {
                NodeKind::Text(text)
                    if !has_in_flow_text_content(text, child_style.white_space) =>
                {
                    continue;
                }
                _ => return None,
            }
        };

        if child_style.margin_left != 0.0
            || child_style.margin_right != 0.0
            || child_style.margin_top != 0.0
            || child_style.margin_bottom != 0.0
            || child_style.position != Position::Static
        {
            return None;
        }

        let is_image = element.tag_name.as_ref() == "img";
        let flex_basis = match child_style.flex_basis {
            FlexBasis::Auto => None,
            FlexBasis::Length(value) if value.is_finite() && value >= 0.0 => Some(value),
            FlexBasis::Length(_) => return None,
            FlexBasis::Percentage(value) if value.is_finite() && value >= 0.0 => {
                Some(LengthPercentage::Percentage(value).resolve(content_width)?)
            }
            FlexBasis::Percentage(_) => return None,
        };
        if flex_basis.is_some()
            && (wraps
                || child_style.min_width != LengthPercentage::Length(0.0)
                || child_style.max_width.is_some())
        {
            return None;
        }
        if flex_basis.is_some() && is_image {
            let has_fixed_width = !child_style.width_auto
                && (child_style.width.is_some() || image_dimension(element, "width").is_some());
            let has_fixed_height = !child_style.height_auto
                && (child_style.height.is_some() || image_dimension(element, "height").is_some());
            if !has_fixed_width || !has_fixed_height {
                return None;
            }
        }
        if !is_image
            && matches!(
                element.tag_name.as_ref(),
                "br" | "caption"
                    | "li"
                    | "ol"
                    | "table"
                    | "tbody"
                    | "td"
                    | "tfoot"
                    | "th"
                    | "thead"
                    | "tr"
                    | "ul"
            )
        {
            return None;
        }

        if child_style.flex_grow > 0.0 {
            if wraps
                || child_style.min_width != LengthPercentage::Length(0.0)
                || child_style.max_width.is_some()
            {
                return None;
            }
            if is_image {
                let has_fixed_width = !child_style.width_auto
                    && (child_style.width.is_some() || image_dimension(element, "width").is_some());
                let has_fixed_height = !child_style.height_auto
                    && (child_style.height.is_some()
                        || image_dimension(element, "height").is_some());
                if !has_fixed_width
                    || !has_fixed_height
                    || child_style.min_height != 0.0
                    || child_style.max_height.is_some()
                {
                    return None;
                }
            }
        }
        if child_style.flex_shrink > 0.0 {
            if child_style.min_width != LengthPercentage::Length(0.0)
                || child_style.max_width.is_some()
            {
                shrink_unsupported = true;
            }
            if is_image {
                let has_fixed_width = !child_style.width_auto
                    && (child_style.width.is_some() || image_dimension(element, "width").is_some());
                let has_fixed_height = !child_style.height_auto
                    && (child_style.height.is_some()
                        || image_dimension(element, "height").is_some());
                if !has_fixed_width
                    || !has_fixed_height
                    || child_style.min_height != 0.0
                    || child_style.max_height.is_some()
                {
                    shrink_unsupported = true;
                }
            }
        }

        let border_widths = child_style.border.used_widths();
        let horizontal_edges = child_style.padding_left
            + child_style.padding_right
            + border_widths[1]
            + border_widths[3];
        let vertical_edges = child_style.padding_top
            + child_style.padding_bottom
            + border_widths[0]
            + border_widths[2];
        if !horizontal_edges.is_finite() || !vertical_edges.is_finite() {
            return None;
        }
        let item_image_info = if is_image {
            image_info(element, images)
        } else {
            None
        };
        let image_dimensions = if is_image {
            Some(image_size(
                element,
                child_style,
                item_image_info,
                Some(content_width),
            ))
        } else {
            None
        };
        let base_width = if let Some((image_width, _)) = image_dimensions {
            image_width + horizontal_edges
        } else {
            let width = child_style
                .width
                .and_then(|width| resolve_width_value(width, Some(content_width)))?;
            let tentative = content_box_size(width, child_style.box_sizing, horizontal_edges);
            let min_width = resolve_width_value(child_style.min_width, Some(content_width))
                .map(|width| content_box_size(width, child_style.box_sizing, horizontal_edges))
                .unwrap_or(0.0)
                .max(0.0);
            let max_width = child_style
                .max_width
                .and_then(|width| resolve_width_value(width, Some(content_width)))
                .map(|width| content_box_size(width, child_style.box_sizing, horizontal_edges));
            if child_style.width_auto || child_style.width.is_none() {
                return None;
            }
            constrain_dimension(tentative, min_width, max_width) + horizontal_edges
        };
        let width = flex_basis.map_or(base_width, |basis| {
            content_box_size(basis, child_style.box_sizing, horizontal_edges) + horizontal_edges
        });
        if !width.is_finite() || width < 0.0 {
            return None;
        }
        let mut known_item_height = None;
        if wraps {
            let item_height = if is_image {
                let has_known_size = item_image_info.is_some()
                    || (!child_style.height_auto
                        && (child_style.height.is_some()
                            || image_dimension(element, "height").is_some()));
                if !has_known_size {
                    return None;
                }
                image_dimensions?.1 + vertical_edges
            } else if let Some(height) =
                definite_flex_block_item_height(child_style, vertical_edges)
            {
                height
            } else if !height_is_auto
                && child_style.height.is_none()
                && child_node.first_child().is_none()
                && child_style.min_height == 0.0
                && child_style.max_height.is_none()
            {
                vertical_edges
            } else {
                return None;
            };
            if !item_height.is_finite() || item_height < 0.0 {
                return None;
            }
            tallest_item_height = tallest_item_height.max(item_height);
            known_item_height = Some(item_height);
        } else if height_is_auto {
            let item_height = if is_image {
                let has_known_size = item_image_info.is_some()
                    || (!child_style.height_auto
                        && (child_style.height.is_some()
                            || image_dimension(element, "height").is_some()));
                if !has_known_size {
                    return None;
                }
                let used_height = image_dimensions?.1 + vertical_edges;
                (used_height.is_finite() && used_height >= 0.0).then_some(used_height)?
            } else {
                definite_flex_block_item_height(child_style, vertical_edges)?
            };
            tallest_item_height = tallest_item_height.max(item_height);
            known_item_height = Some(item_height);
        }
        if !wraps {
            total_width += width;
            if !total_width.is_finite() {
                return None;
            }
        }
        let align_items = match child_style.align_self {
            AlignSelf::Auto => style.align_items,
            AlignSelf::FlexStart => AlignItems::FlexStart,
            AlignSelf::Start => AlignItems::Start,
            AlignSelf::Center => AlignItems::Center,
            AlignSelf::FlexEnd => AlignItems::FlexEnd,
            AlignSelf::End => AlignItems::End,
            AlignSelf::Stretch => AlignItems::Stretch,
        };
        let align_items = if style.flex_wrap == FlexWrap::WrapReverse {
            match align_items {
                AlignItems::FlexStart => AlignItems::FlexEnd,
                AlignItems::FlexEnd => AlignItems::FlexStart,
                align_items => align_items,
            }
        } else {
            align_items
        };
        let stretch_height = if !height_is_auto
            && !wraps
            && align_items == AlignItems::Stretch
            && !is_image
            && child_style.height.is_none()
        {
            let content_height = definite_content_height?;
            let min_height = content_box_size(
                child_style.min_height,
                child_style.box_sizing,
                vertical_edges,
            )
            .max(0.0);
            let max_height = child_style
                .max_height
                .map(|height| content_box_size(height, child_style.box_sizing, vertical_edges));
            Some(
                constrain_dimension(
                    (content_height - vertical_edges).max(0.0),
                    min_height,
                    max_height,
                ) + vertical_edges,
            )
        } else {
            None
        };
        let stretch_to_line = wraps
            && !height_is_auto
            && !is_image
            && child_style.height.is_none()
            && child_node.first_child().is_none()
            && child_style.min_height == 0.0
            && child_style.max_height.is_none()
            && align_items == AlignItems::Stretch;
        items.push(FlexItem {
            node: child_id,
            x: 0.0,
            y: content_start.y,
            width,
            cross_size: if wraps {
                known_item_height?
            } else {
                definite_content_height.unwrap_or(tallest_item_height)
            },
            align_items,
            stretch_height,
            stretch_to_line,
        });
        paint_order_changed |= previous_order.is_some_and(|previous| child_style.order < previous);
        previous_order = Some(child_style.order);
        total_grow += f64::from(child_style.flex_grow);
        total_shrink += f64::from(child_style.flex_shrink);
        if !total_grow.is_finite() || !total_shrink.is_finite() {
            return None;
        }
    }

    paint_order_changed |= has_out_of_flow_item && has_in_flow_after_out_of_flow;

    let mut ordered_items = Vec::new();
    if paint_order_changed {
        ordered_items.extend(0..items.len());
        ordered_items.sort_unstable_by_key(|index| (styles.get(items[*index].node).order, *index));
    }
    let order_capacity_bytes = ordered_items
        .capacity()
        .saturating_mul(std::mem::size_of::<usize>());
    if wraps {
        return build_wrapped_flex_context(
            node_id,
            content_start,
            content_width,
            style,
            gaps,
            items,
            definite_content_height,
            FlexOrdering {
                indices: &ordered_items,
                capacity_bytes: order_capacity_bytes,
                changed: paint_order_changed,
            },
        );
    }

    let content_height = definite_content_height.unwrap_or_else(|| {
        constrain_dimension(
            tallest_item_height,
            minimum_content_height,
            maximum_content_height,
        )
    });
    if !content_height.is_finite() || content_height < 0.0 {
        return None;
    }
    for item in &mut items {
        item.cross_size = content_height;
    }

    let item_count = items.len();
    let fixed_gap_count = item_count.saturating_sub(1) as f32;
    let fixed_gap_space = gaps.column * fixed_gap_count;
    if !fixed_gap_space.is_finite() {
        return None;
    }
    let initial_free_space = content_width - total_width - fixed_gap_space;
    if !initial_free_space.is_finite() {
        return None;
    }
    let free_space = if initial_free_space > 0.0 && total_grow > 0.0 {
        for item in &mut items {
            let factor = f64::from(styles.get(item.node).flex_grow);
            let share = if total_grow < 1.0 {
                factor
            } else {
                factor / total_grow
            };
            let width = f64::from(item.width) + f64::from(initial_free_space) * share;
            if !width.is_finite() || width > f64::from(f32::MAX) {
                return None;
            }
            item.width = width as f32;
        }
        let total_width = items.iter().map(|item| item.width).sum::<f32>();
        if !total_width.is_finite() {
            return None;
        }
        (content_width - total_width - fixed_gap_space).max(0.0)
    } else if initial_free_space < 0.0 && total_shrink > 0.0 {
        if shrink_unsupported {
            return None;
        }
        let mut total_scaled_shrink = 0.0_f64;
        for item in &items {
            let factor = f64::from(styles.get(item.node).flex_shrink);
            if factor == 0.0 {
                continue;
            }
            let child_style = styles.get(item.node);
            let border_widths = child_style.border.used_widths();
            let horizontal_edges = child_style.padding_left
                + child_style.padding_right
                + border_widths[1]
                + border_widths[3];
            let inner_base_size = item.width - horizontal_edges;
            if !horizontal_edges.is_finite()
                || !inner_base_size.is_finite()
                || inner_base_size < 0.0
            {
                return None;
            }
            total_scaled_shrink += factor * f64::from(inner_base_size);
        }
        if !total_scaled_shrink.is_finite() {
            return None;
        }
        if total_scaled_shrink > 0.0 {
            let requested_shrink = f64::from(-initial_free_space) * total_shrink.min(1.0);
            for item in &mut items {
                let factor = f64::from(styles.get(item.node).flex_shrink);
                if factor == 0.0 {
                    continue;
                }
                let child_style = styles.get(item.node);
                let border_widths = child_style.border.used_widths();
                let horizontal_edges = child_style.padding_left
                    + child_style.padding_right
                    + border_widths[1]
                    + border_widths[3];
                let inner_base_size = f64::from(item.width - horizontal_edges);
                let scaled_factor = factor * inner_base_size;
                let shrink = requested_shrink * scaled_factor / total_scaled_shrink;
                let target_content_width = inner_base_size - shrink;
                if !target_content_width.is_finite()
                    || target_content_width < 0.0
                    || target_content_width > f64::from(f32::MAX)
                {
                    return None;
                }
                let target_width = target_content_width as f32 + horizontal_edges;
                if !target_width.is_finite() {
                    return None;
                }
                item.width = target_width;
            }
        }
        let total_width = items.iter().map(|item| item.width).sum::<f32>();
        if !total_width.is_finite() {
            return None;
        }
        let remaining_free_space = content_width - total_width - fixed_gap_space;
        if total_shrink >= 1.0 {
            remaining_free_space.max(0.0)
        } else {
            remaining_free_space
        }
    } else {
        initial_free_space
    };
    if !free_space.is_finite() {
        return None;
    }
    let (initial_offset, between_space) = justify_content_offsets(
        free_space,
        item_count,
        style.justify_content,
        style.flex_direction,
    );

    let mut cursor_x = content_start.x + initial_offset;
    if !cursor_x.is_finite() {
        return None;
    }
    for position in 0..item_count {
        let item_index = flex_item_index(&ordered_items, position);
        let item = &mut items[item_index];
        item.x = if style.flex_direction == FlexDirection::RowReverse {
            content_start.x + content_width - (cursor_x - content_start.x) - item.width
        } else {
            cursor_x
        };
        if !item.x.is_finite() || !(item.x + item.width).is_finite() {
            return None;
        }
        if position < item_count.saturating_sub(1) {
            cursor_x += item.width + gaps.column + between_space;
            if !cursor_x.is_finite() {
                return None;
            }
        }
    }

    let retained_capacity_bytes = items
        .capacity()
        .saturating_mul(std::mem::size_of::<FlexItem>());
    Some(FlexContext {
        node: node_id,
        content_start_x: content_start.x,
        content_start_y: content_start.y,
        content_width,
        content_height,
        items,
        next_item: 0,
        retained_capacity_bytes,
        order_capacity_bytes,
        paint_order_changed,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_wrapped_flex_context(
    node_id: NodeId,
    content_start: Point,
    content_width: f32,
    style: ComputedStyle,
    gaps: FlexGaps,
    mut items: Vec<FlexItem>,
    definite_content_height: Option<f32>,
    ordering: FlexOrdering<'_>,
) -> Option<FlexContext> {
    if !gaps.row.is_finite() || gaps.row < 0.0 || !gaps.column.is_finite() || gaps.column < 0.0 {
        return None;
    }

    let mut content_height = 0.0_f32;
    let mut line_y = content_start.y;
    let mut line_start = 0;
    let mut line_width = 0.0_f32;
    let mut line_height = 0.0_f32;
    let mut line_count = 0;

    for index in 0..items.len() {
        let item = items[flex_item_index(ordering.indices, index)];
        let next_width = if index == line_start {
            item.width
        } else {
            line_width + gaps.column + item.width
        };
        if !next_width.is_finite() {
            return None;
        }

        if index > line_start && next_width > content_width {
            position_wrapped_flex_line(
                &mut items,
                ordering.indices,
                FlexLine {
                    start: line_start,
                    end: index,
                    origin: Point::new(content_start.x, line_y),
                    size: Size::new(line_width, line_height),
                },
                content_width,
                style,
                gaps,
            )?;
            line_count += 1;
            let line_advance = line_height + gaps.row;
            content_height += line_advance;
            line_y += line_advance;
            if !content_height.is_finite() || !line_y.is_finite() {
                return None;
            }
            line_start = index;
            line_width = item.width;
            line_height = item.cross_size;
        } else {
            line_width = next_width;
            line_height = line_height.max(item.cross_size);
        }
    }

    if line_start < items.len() {
        let line_end = items.len();
        position_wrapped_flex_line(
            &mut items,
            ordering.indices,
            FlexLine {
                start: line_start,
                end: line_end,
                origin: Point::new(content_start.x, line_y),
                size: Size::new(line_width, line_height),
            },
            content_width,
            style,
            gaps,
        )?;
        content_height += line_height;
        line_count += 1;
    }
    if !content_height.is_finite() || content_height < 0.0 {
        return None;
    }
    let container_height = definite_content_height.unwrap_or(content_height);
    if let Some(definite_height) = definite_content_height {
        let free_space = definite_height - content_height;
        if !free_space.is_finite() {
            return None;
        }
        let (initial_offset, between_space, line_stretch) =
            align_content_distribution(free_space, line_count, style.align_content);
        reposition_wrapped_flex_lines(
            &mut items,
            ordering.indices,
            content_start,
            content_width,
            definite_height,
            style,
            gaps,
            initial_offset,
            between_space,
            line_stretch,
        )?;
    } else if style.flex_wrap == FlexWrap::WrapReverse {
        for item in &mut items {
            let line_offset = item.y - content_start.y;
            let reversed_offset = content_height - line_offset - item.cross_size;
            let reversed_y = content_start.y + reversed_offset;
            if !line_offset.is_finite() || !reversed_offset.is_finite() || !reversed_y.is_finite() {
                return None;
            }
            item.y = reversed_y;
        }
    }

    let retained_capacity_bytes = items
        .capacity()
        .saturating_mul(std::mem::size_of::<FlexItem>());
    Some(FlexContext {
        node: node_id,
        content_start_x: content_start.x,
        content_start_y: content_start.y,
        content_width,
        content_height: container_height,
        items,
        next_item: 0,
        retained_capacity_bytes,
        order_capacity_bytes: ordering.capacity_bytes,
        paint_order_changed: ordering.changed,
    })
}

fn resolve_flex_gaps(
    style: ComputedStyle,
    content_width: f32,
    definite_content_height: Option<f32>,
    wraps: bool,
) -> Option<FlexGaps> {
    let column = style.column_gap.resolve(content_width)?;
    let row = if !wraps {
        0.0
    } else {
        match style.row_gap {
            LengthPercentage::Length(value) => value,
            LengthPercentage::Percentage(_) => {
                definite_content_height.map_or(Some(0.0), |height| style.row_gap.resolve(height))?
            }
        }
    };
    (row.is_finite() && row >= 0.0 && column.is_finite() && column >= 0.0)
        .then_some(FlexGaps { row, column })
}

fn align_content_distribution(
    free_space: f32,
    line_count: usize,
    align_content: AlignContent,
) -> (f32, f32, f32) {
    if line_count == 0 {
        return (0.0, 0.0, 0.0);
    }
    let count = line_count as f32;
    match align_content {
        AlignContent::FlexStart => (0.0, 0.0, 0.0),
        AlignContent::FlexEnd => (free_space, 0.0, 0.0),
        AlignContent::Center => (free_space / 2.0, 0.0, 0.0),
        AlignContent::SpaceBetween if free_space > 0.0 && line_count > 1 => {
            (0.0, free_space / (count - 1.0), 0.0)
        }
        AlignContent::SpaceBetween | AlignContent::Stretch if free_space <= 0.0 => (0.0, 0.0, 0.0),
        AlignContent::SpaceBetween => (0.0, 0.0, 0.0),
        AlignContent::SpaceAround if free_space < 0.0 => (free_space / 2.0, 0.0, 0.0),
        AlignContent::SpaceAround => (free_space / (2.0 * count), free_space / count, 0.0),
        AlignContent::Stretch => (0.0, 0.0, free_space / count),
    }
}

#[allow(clippy::too_many_arguments)]
fn reposition_wrapped_flex_lines(
    items: &mut [FlexItem],
    ordered_items: &[usize],
    content_start: Point,
    content_width: f32,
    container_height: f32,
    style: ComputedStyle,
    gaps: FlexGaps,
    initial_offset: f32,
    between_space: f32,
    line_stretch: f32,
) -> Option<()> {
    if items.is_empty() {
        return Some(());
    }

    let mut line_start = 0;
    let first = items[flex_item_index(ordered_items, 0)];
    let mut line_width = first.width;
    let mut line_height = first.cross_size;
    let mut line_offset = 0.0_f32;
    let mut line_index = 0_usize;
    let mut position = 1;

    while position <= items.len() {
        let next_width = if position < items.len() {
            let next_item = items[flex_item_index(ordered_items, position)];
            line_width + gaps.column + next_item.width
        } else {
            f32::INFINITY
        };
        if position == items.len() || next_width > content_width {
            let stretched_height = line_height + line_stretch;
            let logical_offset = initial_offset + line_offset + between_space * line_index as f32;
            let physical_offset = if style.flex_wrap == FlexWrap::WrapReverse {
                container_height - logical_offset - stretched_height
            } else {
                logical_offset
            };
            let line_y = content_start.y + physical_offset;
            if !stretched_height.is_finite() || !line_y.is_finite() {
                return None;
            }
            for ordered_position in line_start..position {
                let item_index = flex_item_index(ordered_items, ordered_position);
                let item = &mut items[item_index];
                if item.stretch_to_line {
                    item.stretch_height = Some(stretched_height);
                }
            }
            position_wrapped_flex_line(
                items,
                ordered_items,
                FlexLine {
                    start: line_start,
                    end: position,
                    origin: Point::new(content_start.x, line_y),
                    size: Size::new(line_width, stretched_height),
                },
                content_width,
                style,
                gaps,
            )?;
            line_offset += line_height + line_stretch + gaps.row;
            if !line_offset.is_finite() {
                return None;
            }
            line_index += 1;
            line_start = position;
            if position == items.len() {
                break;
            }
            if position < items.len() {
                let next_item = items[flex_item_index(ordered_items, position)];
                line_width = next_item.width;
                line_height = next_item.cross_size;
                position += 1;
            }
        } else {
            let next_item = items[flex_item_index(ordered_items, position)];
            line_width = next_width;
            line_height = line_height.max(next_item.cross_size);
            position += 1;
        }
    }
    Some(())
}

fn flex_item_index(ordered_items: &[usize], position: usize) -> usize {
    ordered_items.get(position).copied().unwrap_or(position)
}

fn justify_content_offsets(
    free_space: f32,
    item_count: usize,
    justify_content: JustifyContent,
    flex_direction: FlexDirection,
) -> (f32, f32) {
    let reversed = flex_direction == FlexDirection::RowReverse;
    let (justify_content, safe) = match justify_content {
        JustifyContent::SafeCenter => (JustifyContent::Center, true),
        JustifyContent::SafeStart => (JustifyContent::Start, true),
        JustifyContent::SafeEnd => (JustifyContent::End, true),
        JustifyContent::SafeFlexStart => (JustifyContent::FlexStart, true),
        JustifyContent::SafeFlexEnd => (JustifyContent::FlexEnd, true),
        JustifyContent::SafeLeft => (JustifyContent::Left, true),
        JustifyContent::SafeRight => (JustifyContent::Right, true),
        JustifyContent::UnsafeCenter => (JustifyContent::Center, false),
        JustifyContent::UnsafeStart => (JustifyContent::Start, false),
        JustifyContent::UnsafeEnd => (JustifyContent::End, false),
        JustifyContent::UnsafeFlexStart => (JustifyContent::FlexStart, false),
        JustifyContent::UnsafeFlexEnd => (JustifyContent::FlexEnd, false),
        JustifyContent::UnsafeLeft => (JustifyContent::Left, false),
        JustifyContent::UnsafeRight => (JustifyContent::Right, false),
        value => (value, false),
    };
    let justify_content = if safe && free_space < 0.0 {
        JustifyContent::FlexStart
    } else {
        justify_content
    };
    let initial_offset = match justify_content {
        JustifyContent::Start if reversed => free_space,
        JustifyContent::Normal
        | JustifyContent::Start
        | JustifyContent::FlexStart
        | JustifyContent::SpaceBetween => 0.0,
        JustifyContent::End if reversed => 0.0,
        JustifyContent::End => free_space,
        JustifyContent::FlexEnd => free_space,
        JustifyContent::Left if reversed => free_space,
        JustifyContent::Left => 0.0,
        JustifyContent::Right if reversed => 0.0,
        JustifyContent::Right => free_space,
        JustifyContent::Center => free_space / 2.0,
        JustifyContent::SafeCenter
        | JustifyContent::SafeStart
        | JustifyContent::SafeEnd
        | JustifyContent::SafeFlexStart
        | JustifyContent::SafeFlexEnd
        | JustifyContent::SafeLeft
        | JustifyContent::SafeRight
        | JustifyContent::UnsafeCenter
        | JustifyContent::UnsafeStart
        | JustifyContent::UnsafeEnd
        | JustifyContent::UnsafeFlexStart
        | JustifyContent::UnsafeFlexEnd
        | JustifyContent::UnsafeLeft
        | JustifyContent::UnsafeRight => {
            unreachable!("overflow modifiers are normalized before offset calculation")
        }
        JustifyContent::SpaceAround if free_space > 0.0 && item_count > 0 => {
            free_space / (2.0 * item_count as f32)
        }
        JustifyContent::SpaceAround => 0.0,
        JustifyContent::SpaceEvenly if free_space <= 0.0 => 0.0,
        JustifyContent::SpaceEvenly => free_space / (item_count as f32 + 1.0),
    };
    let between_space = if free_space > 0.0 && item_count > 1 {
        match justify_content {
            JustifyContent::SpaceBetween => free_space / (item_count - 1) as f32,
            JustifyContent::SpaceAround => free_space / item_count as f32,
            JustifyContent::SpaceEvenly => free_space / (item_count as f32 + 1.0),
            JustifyContent::Start
            | JustifyContent::Normal
            | JustifyContent::FlexStart
            | JustifyContent::Center
            | JustifyContent::End
            | JustifyContent::FlexEnd
            | JustifyContent::Left
            | JustifyContent::Right
            | JustifyContent::SafeCenter
            | JustifyContent::SafeStart
            | JustifyContent::SafeEnd
            | JustifyContent::SafeFlexStart
            | JustifyContent::SafeFlexEnd
            | JustifyContent::SafeLeft
            | JustifyContent::SafeRight
            | JustifyContent::UnsafeCenter
            | JustifyContent::UnsafeStart
            | JustifyContent::UnsafeEnd
            | JustifyContent::UnsafeFlexStart
            | JustifyContent::UnsafeFlexEnd
            | JustifyContent::UnsafeLeft
            | JustifyContent::UnsafeRight => 0.0,
        }
    } else {
        0.0
    };
    (initial_offset, between_space)
}

fn position_wrapped_flex_line(
    items: &mut [FlexItem],
    ordered_items: &[usize],
    line: FlexLine,
    content_width: f32,
    style: ComputedStyle,
    gaps: FlexGaps,
) -> Option<()> {
    if line.start >= line.end {
        return Some(());
    }
    let item_count = line.end - line.start;
    let free_space = content_width - line.size.width;
    if !free_space.is_finite() {
        return None;
    }
    let (initial_offset, between_space) = justify_content_offsets(
        free_space,
        item_count,
        style.justify_content,
        style.flex_direction,
    );

    let mut cursor_x = line.origin.x + initial_offset;
    if !cursor_x.is_finite() {
        return None;
    }
    for index in 0..item_count {
        let item_index = flex_item_index(ordered_items, line.start + index);
        let item = &mut items[item_index];
        item.x = if style.flex_direction == FlexDirection::RowReverse {
            line.origin.x + content_width - (cursor_x - line.origin.x) - item.width
        } else {
            cursor_x
        };
        item.y = line.origin.y;
        item.cross_size = line.size.height;
        if !item.x.is_finite() || !(item.x + item.width).is_finite() {
            return None;
        }
        if index + 1 < item_count {
            cursor_x += item.width + gaps.column + between_space;
            if !cursor_x.is_finite() {
                return None;
            }
        }
    }
    Some(())
}

fn constrain_replaced_intrinsic_size(
    (width, height): (f32, f32),
    min_width: f32,
    max_width: Option<f32>,
    min_height: f32,
    max_height: Option<f32>,
) -> (f32, f32) {
    let max_width = max_width.unwrap_or(f32::INFINITY).max(min_width);
    let max_height = max_height.unwrap_or(f32::INFINITY).max(min_height);
    let width_ratio = width / height;
    let height_ratio = height / width;
    let width_over_max = width > max_width;
    let width_under_min = width < min_width;
    let height_over_max = height > max_height;
    let height_under_min = height < min_height;

    if width_over_max && height_over_max {
        if max_width / width <= max_height / height {
            (max_width, (max_width * height_ratio).max(min_height))
        } else {
            ((max_height * width_ratio).max(min_width), max_height)
        }
    } else if width_under_min && height_under_min {
        if min_width / width <= min_height / height {
            ((min_height * width_ratio).min(max_width), min_height)
        } else {
            (min_width, (min_width * height_ratio).min(max_height))
        }
    } else if width_over_max && height_under_min {
        (max_width, min_height)
    } else if width_under_min && height_over_max {
        (min_width, max_height)
    } else if width_over_max {
        (max_width, (max_width * height_ratio).max(min_height))
    } else if width_under_min {
        (min_width, (min_width * height_ratio).min(max_height))
    } else if height_over_max {
        ((max_height * width_ratio).max(min_width), max_height)
    } else if height_under_min {
        ((min_height * width_ratio).min(max_width), min_height)
    } else {
        (width, height)
    }
}

#[allow(clippy::too_many_arguments)]
fn append_image_alt_text(
    node: NodeId,
    element: &acro_dom::ElementData,
    source: TextResourceId,
    style: acro_style::ComputedStyle,
    rect: Rect,
    measurer: &dyn TextMeasurer,
    text_resources: &mut TextResourcesBuilder,
    copy_text_nodes: &mut Vec<CopyTextNode>,
    hard_breaks_before_next_text: &mut u32,
    fragments: &mut Vec<TextFragment>,
) -> Result<(), LayoutError> {
    let Some(alt) = image_attribute(element, "alt").filter(|alt| !alt.is_empty()) else {
        return Ok(());
    };
    if style.visibility == Visibility::Visible {
        copy_text_nodes.push(CopyTextNode {
            node,
            source,
            hard_breaks_before: std::mem::take(hard_breaks_before_next_text),
            selection_enabled: style.user_select != UserSelect::None,
        });
    }
    let range_len = u32::try_from(alt.len()).map_err(|_| LayoutError::TextNodeTooLarge)?;
    let shaped = measurer.shape_styled(
        alt,
        style.font_size,
        style.font_weight,
        style.italic,
        TextDirection::LeftToRight,
    );
    let size = shaped.as_ref().map_or_else(
        || measurer.measure_styled(alt, style.font_size, style.font_weight, style.italic),
        |shaped| Size::new(shaped.advance, shaped.line_height),
    );
    let metrics = text_inline_metrics(
        shaped.as_deref(),
        style.line_height,
        style.font_size,
        size.height,
    );
    let baseline_y = rect.origin.y + metrics.ascent;
    let shaped_text = shaped
        .map(|shaped| text_resources.push_shaped(shaped))
        .transpose()
        .map_err(|_| LayoutError::TooManyTextResources)?;
    fragments.push(TextFragment {
        node,
        source,
        direction: TextDirection::LeftToRight,
        range: TextRange {
            start: 0,
            len: range_len,
        },
        shaped_text,
        rect: Rect::new(rect.origin.x, rect.origin.y, size.width, size.height),
        clip_rect: None,
        baseline_y,
        baseline_follows_line: false,
        selectable: true,
        selection_enabled: style.user_select != UserSelect::None,
        color: style.color,
        text_decoration_line: TextDecorationLine::None,
        text_decoration_style: style.text_decoration_style,
        text_decoration_color: style.text_decoration_color,
        cursor: style.cursor,
        pointer_events: style.pointer_events,
        font_size: style.font_size,
        font_weight: style.font_weight,
        italic: style.italic,
        letter_spacing: 0.0,
        trailing_spacing: 0.0,
        collapsed_spacing: 0.0,
        leading_collapsed_spacing: 0.0,
        link_target: None,
        link_node: None,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn place_inline_image(
    node: NodeId,
    width: f32,
    height: f32,
    style: ComputedStyle,
    full_width_transform: bool,
    image_index: usize,
    measurer: &dyn TextMeasurer,
    flow: &mut Flow,
    text_fragments: &mut [TextFragment],
    image_fragments: &mut [ImageFragment],
    boxes: &mut Vec<BoxFragment>,
    closing_edge_width: f32,
) -> Result<Rect, LayoutError> {
    flow.clear_text_boundary_tail();
    let space_width = if flow.pending_space && flow.x > flow.line_start_x {
        pending_collapsed_space_width(
            flow.pending_space_width,
            measurer,
            style.font_size,
            style.font_weight,
            style.italic,
            style.word_spacing,
            full_width_transform,
        )?
    } else {
        0.0
    };

    let [border_top, border_right, border_bottom, border_left] = style.border.used_widths();
    let left_advance = style.margin_left + border_left + style.padding_left;
    let outer_width = width + style.padding_left + style.padding_right + border_left + border_right;
    let outer_height =
        height + style.padding_top + style.padding_bottom + border_top + border_bottom;
    let right_advance = border_right + style.padding_right + style.margin_right;
    if !suppresses_soft_wrap(style.white_space)
        && flow.x > flow.line_start_x
        && flow.x + space_width + left_advance + width + right_advance + closing_edge_width
            > flow.width
    {
        flow.break_line(
            text_fragments,
            image_fragments,
            boxes,
            LineAlignment::Normal,
            LineBreakCause::SoftWrap,
        );
    }
    if flow.pending_space && flow.x > flow.line_start_x {
        flow.x += space_width;
        flow.note_justify_opportunity(flow.pending_space_justify_allowed);
    }

    let outer_origin_x = flow.x + style.margin_left;
    let content_origin_x = outer_origin_x + border_left + style.padding_left;
    flow.include_inline(
        InlineMetrics::replaced_inline(outer_height),
        text_fragments.len(),
        image_fragments.len(),
    );
    let baseline_y = flow.baseline_y();
    let outer_origin_y = baseline_y - outer_height;
    let rect = Rect::new(
        content_origin_x,
        outer_origin_y + border_top + style.padding_top,
        width,
        height,
    );
    let has_border = [border_top, border_right, border_bottom, border_left]
        .into_iter()
        .any(|border| border > 0.0);
    let box_index = if style.background.a != 0 || has_border || style.outline.is_painted() {
        let mut box_rect = Rect::new(outer_origin_x, outer_origin_y, outer_width, outer_height);
        offset_rect(&mut box_rect, flow.output_offset_x, flow.output_offset_y);
        let box_index = boxes.len();
        flow.line_box_start.get_or_insert(box_index);
        boxes.push(BoxFragment {
            node,
            rect: box_rect,
            background: style.background,
            background_clip: style.background_clip,
            background_clip_padding: None,
            border: style.border,
            outline: style.outline,
            border_radii: [CornerRadius::default(); 4],
            border_radius_corners: CornerMask::NONE,
            cursor: style.cursor,
            pointer_events: style.pointer_events,
        });
        Some(box_index)
    } else {
        None
    };
    flow.inline_image_alignments.push(InlineImageAlignment {
        image_index: Some(image_index),
        text_index: None,
        box_index,
        vertical_align: style.vertical_align,
        outer_height,
        content_top_inset: border_top + style.padding_top,
        text_top_from_outer_top: None,
        text_baseline_from_outer_top: None,
    });
    flow.peak_inline_image_alignment_capacity_bytes =
        flow.peak_inline_image_alignment_capacity_bytes.max(
            flow.inline_image_alignments
                .capacity()
                .saturating_mul(std::mem::size_of::<InlineImageAlignment>()),
        );
    flow.x += left_advance + width + right_advance;
    flow.pending_space = false;
    flow.pending_space_width = None;
    flow.pending_space_justify_allowed = false;
    Ok(rect)
}

fn measured_collapsed_space_width(
    measurer: &dyn TextMeasurer,
    font_size: f32,
    font_weight: u16,
    italic: bool,
    word_spacing: f32,
    full_width_space: bool,
) -> Result<f32, LayoutError> {
    let word_spacing = if full_width_space { 0.0 } else { word_spacing };
    if !word_spacing.is_finite() || word_spacing.abs() > MAX_WORD_SPACING_PX {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let font_space_width = measurer
        .measure_styled(
            if full_width_space { "\u{3000}" } else { " " },
            font_size,
            font_weight,
            italic,
        )
        .width;
    if !font_space_width.is_finite() || font_space_width < 0.0 {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let used_width = (f64::from(font_space_width) + f64::from(word_spacing))
        .clamp(0.0, f64::from(f32::MAX)) as f32;
    if !used_width.is_finite() {
        return Err(LayoutError::InvalidTextMetrics);
    }
    Ok(used_width)
}

fn pending_collapsed_space_width(
    pending_width: Option<f32>,
    measurer: &dyn TextMeasurer,
    font_size: f32,
    font_weight: u16,
    italic: bool,
    word_spacing: f32,
    full_width_space: bool,
) -> Result<f32, LayoutError> {
    if let Some(width) = pending_width {
        if !width.is_finite() || width < 0.0 {
            return Err(LayoutError::InvalidTextMetrics);
        }
        return Ok(width);
    }
    measured_collapsed_space_width(
        measurer,
        font_size,
        font_weight,
        italic,
        word_spacing,
        full_width_space,
    )
}

fn list_marker_label(
    document: &Document,
    item: NodeId,
    ordered_list_ordinal: Option<u32>,
    is_first_details_summary: bool,
    parent_details_open: bool,
) -> Option<String> {
    let parent = document.node(item)?.parent()?;
    let NodeKind::Element(list) = document.node(parent)?.kind() else {
        return None;
    };
    match list.tag_name.as_ref() {
        "ul" if matches!(document.node(item)?.kind(), NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("li")) => {
            Some("•".to_owned())
        }
        "ol" if matches!(document.node(item)?.kind(), NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("li")) => {
            Some(format!("{}.", ordered_list_ordinal?))
        }
        _ if list.tag_name.eq_ignore_ascii_case("details") && is_first_details_summary => {
            Some(if parent_details_open { "▼" } else { "▶" }.to_owned())
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct DirectionalTextSegment {
    start: usize,
    end: usize,
    direction: TextDirection,
    visual_order: usize,
}

struct PendingTextSegment {
    start: usize,
    end: usize,
    direction: TextDirection,
    shaped: Option<Arc<ShapedText>>,
    size: Size,
    metrics: InlineMetrics,
    letter_spacing: f32,
    carrier_advance: Option<f32>,
}

struct PreparedTextSegment {
    start: usize,
    end: usize,
    direction: TextDirection,
    shaped: Option<Arc<ShapedText>>,
    size: Size,
}

#[derive(Default)]
struct LayoutTextScratch {
    line_plan: TextLinePlanScratch,
    textarea_visual_rows: Vec<TextareaVisualRow>,
    planner_text: String,
    cluster_metrics: Vec<ShapedClusterMetric>,
    letter_spacing_metrics: Vec<LetterSpacingMetric>,
    prepared_segments: Vec<PreparedTextSegment>,
    space_width: Option<f32>,
    words: Vec<(usize, usize, bool)>,
    visual_order: Vec<usize>,
    included_words: Vec<bool>,
    visual_runs: Vec<DirectionalTextSegment>,
    logical_runs: Vec<DirectionalTextSegment>,
    segments: Vec<DirectionalTextSegment>,
    word_segment_ranges: Vec<(usize, usize)>,
    pending_segments: Vec<PendingTextSegment>,
    grapheme_boundary_context: String,
    grapheme_boundary_probe: String,
    grapheme_boundary_style: Option<GraphemeBoundaryStyle>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct GraphemeBoundaryStyle {
    font_size_bits: u32,
    font_weight: u16,
    italic: bool,
}

impl GraphemeBoundaryStyle {
    fn new(font_size: f32, font_weight: u16, italic: bool) -> Self {
        Self {
            font_size_bits: font_size.to_bits(),
            font_weight,
            italic,
        }
    }
}

const MAX_TAB_PLAN_REFINEMENTS: usize = 8;
const MAX_KEEP_ALL_LOOKAHEAD_NODES: usize = 64;
const MAX_KEEP_ALL_LOOKAHEAD_BYTES: usize = 512;
const MAX_GRAPHEME_BOUNDARY_CONTEXT_BYTES: usize = 512;

fn grapheme_continues_across_resource_boundary(
    previous_context: &str,
    current_text: &str,
    probe: &mut String,
) -> bool {
    if previous_context.is_empty() || current_text.is_empty() {
        return false;
    }
    let mut current_end = current_text.len().min(MAX_GRAPHEME_BOUNDARY_CONTEXT_BYTES);
    while !current_text.is_char_boundary(current_end) {
        current_end -= 1;
    }
    if current_end == 0 {
        return false;
    }
    let previous_last = previous_context.chars().next_back();
    let current_first = current_text[..current_end].chars().next();
    if let (Some(previous), Some(current)) = (previous_last, current_first)
        && previous.is_ascii()
        && current.is_ascii()
        && (previous != '\r' || current != '\n')
    {
        return false;
    }
    probe.clear();
    probe.push_str(previous_context);
    probe.push_str(&current_text[..current_end]);
    let boundary_offset = previous_context.len();
    // A nonzero chunk offset marks older, bounded-away text as unknown. If Unicode
    // segmentation requests that context, retaining the current grapheme is safest.
    let chunk_start = 1;
    let mut cursor = GraphemeCursor::new(
        chunk_start + boundary_offset,
        chunk_start + probe.len(),
        true,
    );
    !matches!(cursor.is_boundary(probe, chunk_start), Ok(true))
}

fn update_grapheme_boundary_context(
    context: &mut String,
    probe: &mut String,
    text: &str,
    continues_previous: bool,
) {
    if !continues_previous {
        context.clear();
    }
    if text.len() >= MAX_GRAPHEME_BOUNDARY_CONTEXT_BYTES {
        context.clear();
        let mut suffix_start = text.len() - MAX_GRAPHEME_BOUNDARY_CONTEXT_BYTES;
        while !text.is_char_boundary(suffix_start) {
            suffix_start += 1;
        }
        context.push_str(&text[suffix_start..]);
        return;
    }
    context.push_str(text);
    if context.len() > MAX_GRAPHEME_BOUNDARY_CONTEXT_BYTES {
        let mut suffix_start = context.len() - MAX_GRAPHEME_BOUNDARY_CONTEXT_BYTES;
        while !context.is_char_boundary(suffix_start) {
            suffix_start += 1;
        }
        probe.clear();
        probe.push_str(&context[suffix_start..]);
        context.clear();
        context.push_str(probe);
    }
}

fn text_inline_metrics(
    shaped: Option<&ShapedText>,
    line_height: LineHeight,
    font_size: f32,
    measured_height: f32,
) -> InlineMetrics {
    let natural_height = if measured_height.is_finite() {
        measured_height.max(0.0)
    } else {
        0.0
    };
    let preferred_line_height = used_line_height(line_height, font_size, natural_height);
    let shaped_metrics = shaped.map(|shaped| match line_height {
        LineHeight::Normal => InlineMetrics::normal_text(shaped),
        LineHeight::Number(_) | LineHeight::Length(_) => {
            InlineMetrics::specified_text(shaped, preferred_line_height)
        }
    });
    if let Some(metrics) = shaped_metrics.filter(|metrics| {
        metrics.ascent.is_finite()
            && metrics.descent.is_finite()
            && metrics.line_height.is_finite()
            && metrics.ascent >= 0.0
            && metrics.descent >= 0.0
            && metrics.line_height >= 0.0
    }) {
        return metrics;
    }

    InlineMetrics {
        ascent: natural_height * 0.75,
        descent: natural_height * 0.25,
        line_height: preferred_line_height,
    }
}

/// Keep distinct representable positions separate while treating signed zero as one coordinate.
fn same_inline_position(left: f32, right: f32) -> bool {
    left == right
}

#[allow(clippy::too_many_arguments)]
fn layout_text(
    node: NodeId,
    source: TextResourceId,
    text: &str,
    font_size: f32,
    line_height: LineHeight,
    color: Color,
    text_decoration_line: TextDecorationLine,
    text_decoration_style: TextDecorationStyle,
    text_decoration_color: Color,
    cursor: Cursor,
    pointer_events: PointerEvents,
    selection_enabled: bool,
    font_weight: u16,
    italic: bool,
    word_spacing: f32,
    full_width_transform: bool,
    letter_spacing: f32,
    white_space: WhiteSpace,
    tab_size: TabSize,
    overflow_wrap: OverflowWrap,
    word_break: WordBreak,
    line_break_context: LineBreakContext,
    text_justify: TextJustify,
    hyphens: Hyphens,
    link_target: Option<&ActiveLink>,
    measurer: &dyn TextMeasurer,
    text_resources: &mut TextResourcesBuilder,
    flow: &mut Flow,
    fragments: &mut Vec<TextFragment>,
    boxes: &mut Vec<BoxFragment>,
    images: &mut [ImageFragment],
    scratch: &mut LayoutTextScratch,
    transform_compatible_grapheme_context: bool,
    following_keep_all_width: f32,
    closing_edge_width: f32,
    tab_plan_refinement_limit: usize,
) -> Result<(), LayoutError> {
    let justify_spaces = matches!(text_justify, TextJustify::Auto | TextJustify::InterWord);
    let justify_characters = text_justify == TextJustify::InterCharacter;
    normalize_planner_whitespace(text, white_space, &mut scratch.planner_text);
    let preserves_whitespace = preserves_whitespace(white_space);
    let letter_spacing = if preserves_whitespace {
        0.0
    } else {
        letter_spacing
    };
    let bidi_text = if preserves_whitespace {
        scratch.planner_text.as_str()
    } else {
        text
    };
    let bidi = BidiInfo::new(bidi_text, None);
    collect_logical_visual_runs(&bidi, &mut scratch.logical_runs);
    scratch.prepared_segments.clear();
    let initial_line_advance = if preserves_whitespace {
        let mut advance = (flow.x - flow.line_start_x).max(0.0);
        if flow.pending_space && flow.x > flow.line_start_x {
            let pending_space = pending_collapsed_space_width(
                flow.pending_space_width,
                measurer,
                font_size,
                font_weight,
                italic,
                word_spacing,
                full_width_transform,
            )?;
            if !pending_space.is_finite() || pending_space < 0.0 {
                return Err(LayoutError::InvalidTextMetrics);
            }
            advance += pending_space;
        }
        if !advance.is_finite() {
            return Err(LayoutError::InvalidTextMetrics);
        }
        advance
    } else {
        0.0
    };
    let tab_metrics = if preserves_whitespace && text.contains('\t') {
        let text_font = TabStopFont {
            font_size,
            font_weight,
            italic,
        };
        let text_space_size = measurer.measure_styled(" ", font_size, font_weight, italic);
        let tab_space_width = if tab_size.is_length() {
            0.0
        } else if text_font == flow.tab_stop_font {
            text_space_size.width
        } else {
            measurer
                .measure_styled(
                    " ",
                    flow.tab_stop_font.font_size,
                    flow.tab_stop_font.font_weight,
                    flow.tab_stop_font.italic,
                )
                .width
        };
        let tab_interval = tab_size.interval(tab_space_width);
        let tab_ch_width = measurer
            .measure_styled("0", font_size, font_weight, italic)
            .width;
        if !tab_interval.is_finite()
            || tab_interval < 0.0
            || !tab_ch_width.is_finite()
            || tab_ch_width < 0.0
            || !text_space_size.height.is_finite()
            || text_space_size.height < 0.0
        {
            return Err(LayoutError::InvalidTextMetrics);
        }
        Some((tab_interval, text_space_size.height, tab_ch_width))
    } else {
        None
    };
    let invalid_shaped_range = collect_cluster_metrics(
        bidi_text,
        &bidi,
        &scratch.logical_runs,
        white_space,
        initial_line_advance,
        tab_metrics,
        font_size,
        font_weight,
        italic,
        word_spacing,
        full_width_transform,
        letter_spacing,
        measurer,
        &mut scratch.cluster_metrics,
        &mut scratch.letter_spacing_metrics,
        &mut scratch.prepared_segments,
        &mut scratch.space_width,
    )?;
    let range_mapping_valid = if invalid_shaped_range || !text_resources.has_crosswalk(source) {
        true
    } else {
        merge_case_expansion_clusters(source, text_resources, &mut scratch.cluster_metrics)?
    };
    if invalid_shaped_range || !range_mapping_valid {
        let fallback_text = text_resources
            .fallback_to_source(source)
            .ok_or(LayoutError::InvalidTextMetrics)?;
        let fallback_measurer = UnshapedTextMeasurer(measurer);
        return layout_text(
            node,
            source,
            &fallback_text,
            font_size,
            line_height,
            color,
            text_decoration_line,
            text_decoration_style,
            text_decoration_color,
            cursor,
            pointer_events,
            selection_enabled,
            font_weight,
            italic,
            word_spacing,
            false,
            letter_spacing,
            white_space,
            tab_size,
            overflow_wrap,
            word_break,
            line_break_context,
            text_justify,
            hyphens,
            link_target,
            &fallback_measurer,
            text_resources,
            flow,
            fragments,
            boxes,
            images,
            scratch,
            transform_compatible_grapheme_context,
            following_keep_all_width,
            closing_edge_width,
            tab_plan_refinement_limit,
        );
    }

    let grapheme_boundary_style = GraphemeBoundaryStyle::new(font_size, font_weight, italic);
    let can_track_grapheme_boundary = transform_compatible_grapheme_context
        && ((word_break == WordBreak::BreakAll && overflow_wrap == OverflowWrap::Normal)
            || line_break_context.mode == CssLineBreakMode::Anywhere)
        && (white_space == WhiteSpace::Normal
            || (line_break_context.mode == CssLineBreakMode::Anywhere
                && !suppresses_soft_wrap(white_space)))
        && word_spacing == 0.0
        && letter_spacing == 0.0
        && !full_width_transform;
    if !text.is_empty() && !can_track_grapheme_boundary {
        scratch.grapheme_boundary_context.clear();
        scratch.grapheme_boundary_style = None;
    }
    let continues_grapheme_from_previous = can_track_grapheme_boundary
        && !text.is_empty()
        && !flow.pending_space
        && !starts_with_collapsible_text(text)
        && flow.text_boundary_tail.is_some_and(|tail| {
            same_inline_position(tail.end_x, flow.x)
                && scratch.grapheme_boundary_style == Some(grapheme_boundary_style)
        })
        && grapheme_continues_across_resource_boundary(
            &scratch.grapheme_boundary_context,
            text,
            &mut scratch.grapheme_boundary_probe,
        );

    let first_boundary_unit = first_letter_spacing_unit(text, &scratch.cluster_metrics, &bidi);
    if preserves_whitespace || flow.pending_space || starts_with_collapsible_text(text) {
        flow.clear_text_boundary_tail();
    }
    let mut boundary_spacing = first_boundary_unit
        .and_then(|(_, direction)| {
            let tail = flow.text_boundary_tail?;
            // Inline flow is placed left-to-right, so an RTL logical end is not at this boundary.
            if direction != TextDirection::LeftToRight
                || !same_inline_position(tail.end_x, flow.x)
                || tail.direction != direction
            {
                return None;
            }
            let spacing = (tail.letter_spacing + letter_spacing) * 0.5;
            Some(effective_letter_spacing(tail.carrier_advance, spacing))
        })
        .unwrap_or(0.0);
    if first_boundary_unit.is_some_and(|(_, direction)| {
        direction != TextDirection::LeftToRight
            || flow
                .text_boundary_tail
                .is_some_and(|tail| tail.direction != direction)
    }) {
        flow.clear_text_boundary_tail();
    }
    if flow
        .text_boundary_tail
        .is_some_and(|tail| !same_inline_position(tail.end_x, flow.x))
    {
        flow.clear_text_boundary_tail();
        boundary_spacing = 0.0;
    }

    if scratch.space_width.is_none()
        && (flow.pending_space
            || (!preserves_whitespace && text.chars().any(is_collapsible_whitespace)))
    {
        let width = if preserves_whitespace {
            measurer
                .measure_styled(" ", font_size, font_weight, italic)
                .width
        } else {
            measured_collapsed_space_width(
                measurer,
                font_size,
                font_weight,
                italic,
                word_spacing,
                full_width_transform,
            )?
        };
        if !width.is_finite() || width < 0.0 {
            return Err(LayoutError::InvalidTextMetrics);
        }
        scratch.space_width = Some(width);
    }

    let base_line_start_x = flow
        .first_line_unindented_start_x
        .unwrap_or(flow.line_start_x);
    let available_width = (flow.width - base_line_start_x).max(0.0);
    let (text_indent, each_line_indent, hanging_indent) = flow.active_text_indent();
    let after_soft_wrap_width = hanging_indent.then(|| (available_width - text_indent).max(0.0));
    let after_mandatory_break_width =
        (each_line_indent != hanging_indent).then(|| (available_width - text_indent).max(0.0));
    if word_break == WordBreak::KeepAll
        && overflow_wrap == OverflowWrap::Normal
        && white_space == WhiteSpace::Normal
        && word_spacing == 0.0
        && letter_spacing == 0.0
        && !full_width_transform
        && closing_edge_width == 0.0
    {
        extend_keep_all_planner_edge(
            &scratch.planner_text,
            following_keep_all_width,
            available_width,
            &mut scratch.cluster_metrics,
        );
    }
    let starts_midline = flow.x > flow.line_start_x;
    let first_line_width = if starts_midline || flow.first_line_unindented_start_x.is_some() {
        let pending_space_width = if flow.pending_space {
            pending_collapsed_space_width(
                flow.pending_space_width,
                measurer,
                font_size,
                font_weight,
                italic,
                word_spacing,
                full_width_transform,
            )?
        } else {
            0.0
        };
        Some((flow.width - flow.x - pending_space_width - boundary_spacing).max(0.0))
    } else {
        None
    };
    let last_line_width = (closing_edge_width.is_finite() && closing_edge_width != 0.0)
        .then(|| (available_width - closing_edge_width).max(0.0));
    let first_and_last_line_width = first_line_width
        .and_then(|width| last_line_width.map(|_| (width - closing_edge_width).max(0.0)));
    let wrap_mode = if suppresses_soft_wrap(white_space) {
        TextWrapMode::NoWrap
    } else if white_space == WhiteSpace::PreWrap {
        match overflow_wrap {
            OverflowWrap::Normal => TextWrapMode::WrapPreservedWhitespace,
            OverflowWrap::Anywhere | OverflowWrap::BreakWord => {
                TextWrapMode::AnywherePreservedWhitespace
            }
        }
    } else if white_space == WhiteSpace::BreakSpaces {
        match overflow_wrap {
            OverflowWrap::Normal => TextWrapMode::WrapBreakSpaces,
            OverflowWrap::Anywhere | OverflowWrap::BreakWord => TextWrapMode::AnywhereBreakSpaces,
        }
    } else {
        match overflow_wrap {
            OverflowWrap::Normal => TextWrapMode::Wrap,
            OverflowWrap::Anywhere | OverflowWrap::BreakWord => TextWrapMode::Anywhere,
        }
    };
    let word_break_mode = match word_break {
        WordBreak::Normal => WordBreakMode::Normal,
        WordBreak::KeepAll => WordBreakMode::KeepAll,
        WordBreak::BreakAll => WordBreakMode::BreakAll,
    };
    let can_render_manual_soft_hyphen = hyphens == Hyphens::Manual
        && text.contains('\u{00ad}')
        && !scratch
            .logical_runs
            .iter()
            .any(|run| run.direction != TextDirection::LeftToRight)
        && wrap_mode != TextWrapMode::NoWrap
        && !matches!(
            wrap_mode,
            TextWrapMode::Anywhere
                | TextWrapMode::AnywherePreservedWhitespace
                | TextWrapMode::AnywhereBreakSpaces
        )
        && word_break_mode != WordBreakMode::BreakAll
        && line_break_context.mode != CssLineBreakMode::Anywhere;
    let mut manual_soft_hyphen_rendering = None;
    let soft_hyphen_mode = if hyphens == Hyphens::None {
        SoftHyphenBreakMode::Suppress
    } else if can_render_manual_soft_hyphen {
        let shaped = if letter_spacing == 0.0 {
            measurer.shape_styled(
                "\u{2010}",
                font_size,
                font_weight,
                italic,
                TextDirection::LeftToRight,
            )
        } else {
            measurer.shape_styled_for_letter_spacing(
                "\u{2010}",
                font_size,
                font_weight,
                italic,
                TextDirection::LeftToRight,
                LetterSpacingRequest {
                    value: letter_spacing,
                    apply_to_glyphs: true,
                },
            )
        }
        .filter(|shaped| {
            shaped_ranges_are_valid(shaped, "\u{2010}")
                && shaped.advance.is_finite()
                && shaped.advance >= 0.0
                && shaped.line_height.is_finite()
                && shaped.line_height >= 0.0
        });
        let mut size = shaped.as_ref().map_or_else(
            || measurer.measure_styled("\u{2010}", font_size, font_weight, italic),
            |shaped| Size::new(shaped.advance, shaped.line_height),
        );
        let fallback_letter_spacing = if shaped.is_none() && letter_spacing != 0.0 {
            let spacing = effective_letter_spacing(size.width, letter_spacing);
            size.width += spacing;
            spacing
        } else {
            0.0
        };
        if !size.width.is_finite()
            || size.width < 0.0
            || !size.height.is_finite()
            || size.height < 0.0
        {
            return Err(LayoutError::InvalidTextMetrics);
        }
        let hyphen_advance = size.width;
        manual_soft_hyphen_rendering = Some((size, shaped, fallback_letter_spacing));
        SoftHyphenBreakMode::Manual { hyphen_advance }
    } else {
        SoftHyphenBreakMode::PreserveUnicode
    };
    let mut planner_line_advance = initial_line_advance;
    let mut midline_line_break = false;
    let mut first_line_width = first_line_width;
    let mut first_and_last_line_width = first_and_last_line_width;
    let mut planned_lines = plan_layout_text_lines_with_soft_hyphens(
        &scratch.planner_text,
        &scratch.cluster_metrics,
        &scratch.letter_spacing_metrics,
        first_line_width,
        last_line_width,
        first_and_last_line_width,
        available_width,
        after_soft_wrap_width,
        after_mandatory_break_width,
        wrap_mode,
        word_break_mode,
        line_break_context,
        soft_hyphen_mode,
        &mut scratch.line_plan,
    )?;
    if wrap_mode != TextWrapMode::NoWrap
        && starts_midline
        && planned_lines.first().is_some_and(|line| line.overflows)
        && !continues_grapheme_from_previous
    {
        flow.break_line(
            fragments,
            images,
            boxes,
            LineAlignment::Normal,
            LineBreakCause::SoftWrap,
        );
        boundary_spacing = 0.0;
        planner_line_advance = 0.0;
        midline_line_break = true;
        first_line_width = Some((flow.width - flow.x).max(0.0));
        first_and_last_line_width = last_line_width
            .map(|_| (first_line_width.unwrap_or(0.0) - closing_edge_width).max(0.0));
        planned_lines = plan_layout_text_lines_with_soft_hyphens(
            &scratch.planner_text,
            &scratch.cluster_metrics,
            &scratch.letter_spacing_metrics,
            first_line_width,
            last_line_width,
            first_and_last_line_width,
            available_width,
            after_soft_wrap_width,
            after_mandatory_break_width,
            wrap_mode,
            word_break_mode,
            line_break_context,
            soft_hyphen_mode,
            &mut scratch.line_plan,
        )?;
    }
    let mut allow_emitted_soft_wraps = wrap_mode != TextWrapMode::NoWrap;
    if tab_metrics.is_some() && wrap_mode != TextWrapMode::NoWrap {
        let mut tab_plan_converged = false;
        for _ in 0..tab_plan_refinement_limit {
            let changed = refresh_planned_tab_advances(
                &scratch.planner_text,
                planned_lines,
                &mut scratch.cluster_metrics,
                planner_line_advance,
                tab_metrics.ok_or(LayoutError::InvalidTextMetrics)?,
            )?;
            if !changed {
                tab_plan_converged = true;
                break;
            }
            planned_lines = plan_layout_text_lines_with_soft_hyphens(
                &scratch.planner_text,
                &scratch.cluster_metrics,
                &scratch.letter_spacing_metrics,
                first_line_width,
                last_line_width,
                first_and_last_line_width,
                available_width,
                after_soft_wrap_width,
                after_mandatory_break_width,
                wrap_mode,
                word_break_mode,
                line_break_context,
                soft_hyphen_mode,
                &mut scratch.line_plan,
            )?;
            if !midline_line_break
                && starts_midline
                && planned_lines.first().is_some_and(|line| line.overflows)
                && !continues_grapheme_from_previous
            {
                flow.break_line(
                    fragments,
                    images,
                    boxes,
                    LineAlignment::Normal,
                    LineBreakCause::SoftWrap,
                );
                boundary_spacing = 0.0;
                planner_line_advance = 0.0;
                midline_line_break = true;
                first_line_width = Some((flow.width - flow.x).max(0.0));
                first_and_last_line_width = last_line_width
                    .map(|_| (first_line_width.unwrap_or(0.0) - closing_edge_width).max(0.0));
                planned_lines = plan_layout_text_lines_with_soft_hyphens(
                    &scratch.planner_text,
                    &scratch.cluster_metrics,
                    &scratch.letter_spacing_metrics,
                    first_line_width,
                    last_line_width,
                    first_and_last_line_width,
                    available_width,
                    after_soft_wrap_width,
                    after_mandatory_break_width,
                    wrap_mode,
                    word_break_mode,
                    line_break_context,
                    soft_hyphen_mode,
                    &mut scratch.line_plan,
                )?;
            }
        }
        if !tab_plan_converged {
            allow_emitted_soft_wraps = false;
            let tab_metrics = tab_metrics.ok_or(LayoutError::InvalidTextMetrics)?;
            planned_lines = plan_text_lines_without_soft_wrap_with_soft_hyphens(
                &scratch.planner_text,
                &mut scratch.cluster_metrics,
                first_line_width,
                last_line_width,
                first_and_last_line_width,
                available_width,
                after_soft_wrap_width,
                after_mandatory_break_width,
                word_break_mode,
                line_break_context,
                soft_hyphen_mode,
                planner_line_advance,
                tab_metrics,
                &mut scratch.line_plan,
            )?;
            if !midline_line_break
                && starts_midline
                && planned_lines.first().is_some_and(|line| line.overflows)
                && !continues_grapheme_from_previous
            {
                flow.break_line(
                    fragments,
                    images,
                    boxes,
                    LineAlignment::Normal,
                    LineBreakCause::SoftWrap,
                );
                planner_line_advance = 0.0;
                first_line_width = Some((flow.width - flow.x).max(0.0));
                first_and_last_line_width = last_line_width
                    .map(|_| (first_line_width.unwrap_or(0.0) - closing_edge_width).max(0.0));
                planned_lines = plan_text_lines_without_soft_wrap_with_soft_hyphens(
                    &scratch.planner_text,
                    &mut scratch.cluster_metrics,
                    first_line_width,
                    last_line_width,
                    first_and_last_line_width,
                    available_width,
                    after_soft_wrap_width,
                    after_mandatory_break_width,
                    word_break_mode,
                    line_break_context,
                    soft_hyphen_mode,
                    planner_line_advance,
                    tab_metrics,
                    &mut scratch.line_plan,
                )?;
            }
        }
    }
    if boundary_spacing != 0.0
        && first_boundary_unit.is_some_and(|(range, _)| {
            !planned_lines
                .first()
                .is_some_and(|line| planned_line_contains(*line, range))
        })
    {
        boundary_spacing = 0.0;
        if starts_midline && !midline_line_break {
            let pending_space_width = if flow.pending_space {
                pending_collapsed_space_width(
                    flow.pending_space_width,
                    measurer,
                    font_size,
                    font_weight,
                    italic,
                    word_spacing,
                    full_width_transform,
                )?
            } else {
                0.0
            };
            first_line_width = Some((flow.width - flow.x - pending_space_width).max(0.0));
            first_and_last_line_width = last_line_width
                .map(|_| (first_line_width.unwrap_or(0.0) - closing_edge_width).max(0.0));
            planned_lines = plan_layout_text_lines_with_soft_hyphens(
                &scratch.planner_text,
                &scratch.cluster_metrics,
                &scratch.letter_spacing_metrics,
                first_line_width,
                last_line_width,
                first_and_last_line_width,
                available_width,
                after_soft_wrap_width,
                after_mandatory_break_width,
                wrap_mode,
                word_break_mode,
                line_break_context,
                soft_hyphen_mode,
                &mut scratch.line_plan,
            )?;
        }
    }
    let line_count = planned_lines.len();
    let mut manual_hyphen_source = None;
    let mut manual_hyphen_shaped_text = None;

    for (line_index, line) in planned_lines.iter().copied().enumerate() {
        let line_start = line.range.start as usize;
        let line_end = line_start + line.range.len as usize;
        let line_range = line_start..line_end;
        collect_line_words(text, line_range.clone(), white_space, &mut scratch.words);
        collect_line_visual_runs(&bidi, line_range, &mut scratch.visual_runs);
        if preserves_whitespace
            || scratch
                .visual_runs
                .iter()
                .any(|run| run.direction != TextDirection::LeftToRight)
        {
            flow.line_justify_eligible = false;
        }
        collect_visual_word_order(
            &scratch.words,
            &scratch.visual_runs,
            &mut scratch.visual_order,
            &mut scratch.included_words,
        );
        collect_word_segments(
            &scratch.words,
            &scratch.visual_runs,
            &mut scratch.segments,
            &mut scratch.word_segment_ranges,
        );

        let mut emitted_word = false;
        for (visual_index, &word_index) in scratch.visual_order.iter().enumerate() {
            let (first_segment, end_segment) = scratch.word_segment_ranges[word_index];
            if first_segment == end_segment {
                continue;
            }
            let (_, _, original_space_before) = scratch.words[word_index];
            let boundary_for_word = if line_index == 0
                && first_boundary_unit.is_some_and(|(range, _)| {
                    let word_start = scratch.words[word_index].0 as u32;
                    let word_end = scratch.words[word_index].1 as u32;
                    word_start <= range.start && range.start < word_end
                }) {
                boundary_spacing
            } else {
                0.0
            };
            emit_directional_word(
                node,
                source,
                text,
                &scratch.segments[first_segment..end_segment],
                !preserves_whitespace && (visual_index > 0 || original_space_before),
                font_size,
                line_height,
                color,
                text_decoration_color,
                cursor,
                pointer_events,
                selection_enabled,
                font_weight,
                italic,
                letter_spacing,
                text_decoration_line,
                text_decoration_style,
                wrap_mode,
                allow_emitted_soft_wraps,
                (!preserves_whitespace
                    || (white_space == WhiteSpace::PreWrap && original_space_before))
                    && !(continues_grapheme_from_previous
                        && line_index == 0
                        && scratch.words[word_index].0 == 0),
                justify_spaces,
                justify_characters,
                link_target,
                measurer,
                text_resources,
                flow,
                fragments,
                boxes,
                images,
                &scratch.prepared_segments,
                scratch.space_width.unwrap_or(0.0),
                tab_metrics,
                &mut scratch.pending_segments,
                &scratch.cluster_metrics,
                boundary_for_word,
            )?;
            emitted_word = true;
        }

        if line_index + 1 < line_count
            && text
                .get(line_start..line_end)
                .is_some_and(|line_text| line_text.ends_with('\u{00ad}'))
        {
            if let Some((size, shaped, fallback_letter_spacing)) =
                manual_soft_hyphen_rendering.as_ref()
            {
                let source = if let Some(source) = manual_hyphen_source {
                    source
                } else {
                    let source = text_resources
                        .push("\u{2010}")
                        .map_err(|_| LayoutError::TooManyTextResources)?;
                    manual_hyphen_source = Some(source);
                    source
                };
                let shaped_text = if let Some(shaped) = shaped {
                    if let Some(id) = manual_hyphen_shaped_text {
                        Some(id)
                    } else {
                        let id = text_resources
                            .push_shaped(Arc::clone(shaped))
                            .map_err(|_| LayoutError::TooManyTextResources)?;
                        manual_hyphen_shaped_text = Some(id);
                        Some(id)
                    }
                } else {
                    None
                };
                let metrics =
                    text_inline_metrics(shaped.as_deref(), line_height, font_size, size.height);
                flow.include_inline(metrics, fragments.len(), images.len());
                let rect = Rect::new(
                    flow.x,
                    flow.baseline_y() - metrics.ascent,
                    size.width,
                    size.height,
                );
                if !rect.origin.x.is_finite()
                    || !rect.origin.y.is_finite()
                    || !rect.size.width.is_finite()
                    || rect.size.width < 0.0
                    || !rect.size.height.is_finite()
                    || rect.size.height < 0.0
                    || !flow.x.is_finite()
                {
                    return Err(LayoutError::InvalidTextMetrics);
                }
                flow.mark_inline_content();
                flow.mark_inline_box_content();
                fragments.push(TextFragment {
                    node,
                    source,
                    direction: TextDirection::LeftToRight,
                    range: TextRange { start: 0, len: 3 },
                    shaped_text,
                    rect,
                    clip_rect: None,
                    baseline_y: flow.baseline_y(),
                    baseline_follows_line: true,
                    selectable: true,
                    selection_enabled: false,
                    color,
                    cursor,
                    pointer_events,
                    font_size,
                    font_weight,
                    italic,
                    letter_spacing: if shaped_text.is_none() {
                        *fallback_letter_spacing
                    } else {
                        0.0
                    },
                    trailing_spacing: 0.0,
                    collapsed_spacing: 0.0,
                    leading_collapsed_spacing: 0.0,
                    text_decoration_line,
                    text_decoration_style,
                    text_decoration_color,
                    link_target: link_target.map(|link| Arc::clone(&link.target)),
                    link_node: link_target.map(|link| link.node),
                });
                flow.x += size.width;
                if !flow.x.is_finite() {
                    return Err(LayoutError::InvalidTextMetrics);
                }
            }
        }

        if line_index + 1 < line_count {
            if !emitted_word && flow.x <= flow.line_start_x && flow.line_height == 0.0 {
                let measured_height = measurer
                    .measure_styled(" ", font_size, font_weight, italic)
                    .height;
                flow.line_height = used_line_height(line_height, font_size, measured_height);
            }
            flow.break_line(
                fragments,
                images,
                boxes,
                if line.ends_with_mandatory_break {
                    LineAlignment::Last
                } else {
                    LineAlignment::Normal
                },
                if line.ends_with_mandatory_break {
                    LineBreakCause::Forced
                } else {
                    LineBreakCause::SoftWrap
                },
            );
        }
    }
    if !preserves_whitespace
        && text.chars().last().is_some_and(is_collapsible_whitespace)
        && !flow.pending_space
    {
        flow.pending_space = true;
        flow.pending_space_width =
            Some(scratch.space_width.ok_or(LayoutError::InvalidTextMetrics)?);
        flow.pending_space_justify_allowed = justify_spaces;
    }
    if matches!(
        white_space,
        WhiteSpace::Pre | WhiteSpace::PreLine | WhiteSpace::PreWrap | WhiteSpace::BreakSpaces
    ) && text.ends_with('\n')
    {
        if flow.x <= flow.line_start_x && flow.line_height == 0.0 {
            let measured_height = measurer
                .measure_styled(" ", font_size, font_weight, italic)
                .height;
            flow.line_height = used_line_height(line_height, font_size, measured_height);
        }
        flow.break_line(
            fragments,
            images,
            boxes,
            LineAlignment::Last,
            LineBreakCause::Forced,
        );
    }
    if text.is_empty() {
        // Empty text resources do not break an otherwise adjacent inline text run.
    } else if can_track_grapheme_boundary
        && !flow.pending_space
        && flow.text_boundary_tail.is_some()
    {
        update_grapheme_boundary_context(
            &mut scratch.grapheme_boundary_context,
            &mut scratch.grapheme_boundary_probe,
            text,
            continues_grapheme_from_previous,
        );
        scratch.grapheme_boundary_style = Some(grapheme_boundary_style);
    } else {
        scratch.grapheme_boundary_context.clear();
        scratch.grapheme_boundary_style = None;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn plan_layout_text_lines<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    letter_spacing: &[LetterSpacingMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    after_soft_wrap_width: Option<f32>,
    after_mandatory_break_width: Option<f32>,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LayoutError> {
    plan_layout_text_lines_with_soft_hyphens(
        text,
        clusters,
        letter_spacing,
        first_line_width,
        last_line_width,
        first_and_last_line_width,
        max_width,
        after_soft_wrap_width,
        after_mandatory_break_width,
        wrap_mode,
        word_break_mode,
        line_break_context,
        SoftHyphenBreakMode::PreserveUnicode,
        scratch,
    )
}

#[allow(clippy::too_many_arguments)]
fn plan_layout_text_lines_with_soft_hyphens<'a>(
    text: &str,
    clusters: &[ShapedClusterMetric],
    letter_spacing: &[LetterSpacingMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    after_soft_wrap_width: Option<f32>,
    after_mandatory_break_width: Option<f32>,
    wrap_mode: TextWrapMode,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    soft_hyphen_mode: SoftHyphenBreakMode,
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LayoutError> {
    plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
        text,
        clusters,
        TextLineWidths {
            maximum: max_width,
            first_line: first_line_width,
            after_soft_wrap: after_soft_wrap_width,
            after_mandatory_break: after_mandatory_break_width,
            last_line: last_line_width,
            first_and_last_line: first_and_last_line_width,
        },
        line_break_context,
        wrap_mode,
        word_break_mode,
        letter_spacing,
        soft_hyphen_mode,
        scratch,
    )
    .map_err(|error| match error {
        LineBreakPlanError::TextTooLarge => LayoutError::TextNodeTooLarge,
        LineBreakPlanError::InvalidWidth | LineBreakPlanError::InvalidCluster => {
            LayoutError::InvalidTextMetrics
        }
    })
}

fn refresh_planned_tab_advances(
    text: &str,
    lines: &[PlannedTextLine],
    clusters: &mut [ShapedClusterMetric],
    initial_line_advance: f32,
    tab_metrics: (f32, f32, f32),
) -> Result<bool, LayoutError> {
    let (tab_interval, _, tab_ch_width) = tab_metrics;
    let mut changed = false;
    let mut cluster_index = 0;
    for (line_index, line) in lines.iter().enumerate() {
        let line_start = line.range.start as usize;
        let line_end = line_start
            .checked_add(line.range.len as usize)
            .ok_or(LayoutError::InvalidTextMetrics)?;
        let mut line_advance = if line_index == 0 {
            initial_line_advance
        } else {
            0.0
        };
        while cluster_index < clusters.len() {
            let cluster = clusters[cluster_index];
            let cluster_start = cluster.range.start as usize;
            let cluster_end = cluster_start
                .checked_add(cluster.range.len as usize)
                .ok_or(LayoutError::InvalidTextMetrics)?;
            if cluster_start >= line_end {
                break;
            }
            if cluster_end > line_end || cluster_start < line_start {
                return Err(LayoutError::InvalidTextMetrics);
            }
            let cluster_text = text
                .get(cluster_start..cluster_end)
                .ok_or(LayoutError::InvalidTextMetrics)?;
            if cluster_text == "\n" {
                line_advance = 0.0;
            } else if cluster_text == "\t" {
                let advance = tab_stop_advance(line_advance, tab_interval, tab_ch_width)?;
                changed |= advance.to_bits() != cluster.advance.to_bits();
                clusters[cluster_index].advance = advance;
                line_advance += advance;
            } else {
                line_advance += cluster.advance;
            }
            if !line_advance.is_finite() {
                return Err(LayoutError::InvalidTextMetrics);
            }
            cluster_index += 1;
        }
    }
    if cluster_index != clusters.len() {
        return Err(LayoutError::InvalidTextMetrics);
    }
    Ok(changed)
}

#[allow(clippy::too_many_arguments)]
#[cfg(test)]
fn plan_text_lines_without_soft_wrap<'a>(
    text: &str,
    clusters: &mut [ShapedClusterMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    after_soft_wrap_width: Option<f32>,
    after_mandatory_break_width: Option<f32>,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    initial_line_advance: f32,
    tab_metrics: (f32, f32, f32),
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LayoutError> {
    plan_text_lines_without_soft_wrap_with_soft_hyphens(
        text,
        clusters,
        first_line_width,
        last_line_width,
        first_and_last_line_width,
        max_width,
        after_soft_wrap_width,
        after_mandatory_break_width,
        word_break_mode,
        line_break_context,
        SoftHyphenBreakMode::PreserveUnicode,
        initial_line_advance,
        tab_metrics,
        scratch,
    )
}

#[allow(clippy::too_many_arguments)]
fn plan_text_lines_without_soft_wrap_with_soft_hyphens<'a>(
    text: &str,
    clusters: &mut [ShapedClusterMetric],
    first_line_width: Option<f32>,
    last_line_width: Option<f32>,
    first_and_last_line_width: Option<f32>,
    max_width: f32,
    after_soft_wrap_width: Option<f32>,
    after_mandatory_break_width: Option<f32>,
    word_break_mode: WordBreakMode,
    line_break_context: LineBreakContext,
    soft_hyphen_mode: SoftHyphenBreakMode,
    initial_line_advance: f32,
    tab_metrics: (f32, f32, f32),
    scratch: &'a mut TextLinePlanScratch,
) -> Result<&'a [PlannedTextLine], LayoutError> {
    let lines = plan_layout_text_lines_with_soft_hyphens(
        text,
        clusters,
        &[],
        first_line_width,
        last_line_width,
        first_and_last_line_width,
        max_width,
        after_soft_wrap_width,
        after_mandatory_break_width,
        TextWrapMode::NoWrap,
        word_break_mode,
        line_break_context,
        soft_hyphen_mode,
        scratch,
    )?;
    refresh_planned_tab_advances(text, lines, clusters, initial_line_advance, tab_metrics)?;
    plan_layout_text_lines_with_soft_hyphens(
        text,
        clusters,
        &[],
        first_line_width,
        last_line_width,
        first_and_last_line_width,
        max_width,
        after_soft_wrap_width,
        after_mandatory_break_width,
        TextWrapMode::NoWrap,
        word_break_mode,
        line_break_context,
        soft_hyphen_mode,
        scratch,
    )
}

fn collect_logical_visual_runs(bidi: &BidiInfo<'_>, runs: &mut Vec<DirectionalTextSegment>) {
    runs.clear();
    for paragraph in &bidi.paragraphs {
        let (_, paragraph_runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        runs.extend(
            paragraph_runs
                .into_iter()
                .map(|range| DirectionalTextSegment {
                    start: range.start,
                    end: range.end,
                    direction: text_direction_at(bidi, range.start),
                    visual_order: 0,
                }),
        );
    }
    runs.sort_unstable_by_key(|run| run.start);
}

#[allow(clippy::too_many_arguments)]
fn collect_cluster_metrics(
    text: &str,
    bidi: &BidiInfo<'_>,
    logical_runs: &[DirectionalTextSegment],
    white_space: WhiteSpace,
    initial_line_advance: f32,
    tab_metrics: Option<(f32, f32, f32)>,
    font_size: f32,
    font_weight: u16,
    italic: bool,
    word_spacing: f32,
    full_width_transform: bool,
    letter_spacing: f32,
    measurer: &dyn TextMeasurer,
    metrics: &mut Vec<ShapedClusterMetric>,
    letter_spacing_metrics: &mut Vec<LetterSpacingMetric>,
    prepared_segments: &mut Vec<PreparedTextSegment>,
    space_width: &mut Option<f32>,
) -> Result<bool, LayoutError> {
    metrics.clear();
    letter_spacing_metrics.clear();
    prepared_segments.clear();
    *space_width = None;
    let preserves_whitespace = preserves_whitespace(white_space);
    let mut collapsed_space_widths = [None, None];
    let mut offset = 0usize;
    let mut line_advance = initial_line_advance;
    while offset < text.len() {
        let character = text[offset..]
            .chars()
            .next()
            .ok_or(LayoutError::InvalidTextMetrics)?;
        if preserves_whitespace && character == '\n' {
            metrics.push(ShapedClusterMetric {
                range: cluster_range(offset, offset + character.len_utf8())?,
                advance: 0.0,
            });
            line_advance = 0.0;
            offset += character.len_utf8();
            continue;
        }
        if preserves_whitespace && character == '\t' {
            let (tab_interval, tab_line_height, tab_ch_width) =
                tab_metrics.ok_or(LayoutError::InvalidTextMetrics)?;
            let tab_advance = tab_stop_advance(line_advance, tab_interval, tab_ch_width)?;
            let end = offset + character.len_utf8();
            let direction = text_direction_at(bidi, offset);
            metrics.push(ShapedClusterMetric {
                range: cluster_range(offset, end)?,
                advance: tab_advance,
            });
            prepared_segments.push(PreparedTextSegment {
                start: offset,
                end,
                direction,
                shaped: None,
                size: Size::new(tab_advance, tab_line_height),
            });
            line_advance += tab_advance;
            if !line_advance.is_finite() {
                return Err(LayoutError::InvalidTextMetrics);
            }
            offset = end;
            continue;
        }
        if !preserves_whitespace && is_collapsible_whitespace(character) {
            let run_start = offset;
            while offset < text.len()
                && text[offset..]
                    .chars()
                    .next()
                    .is_some_and(is_collapsible_whitespace)
            {
                offset += text[offset..]
                    .chars()
                    .next()
                    .ok_or(LayoutError::InvalidTextMetrics)?
                    .len_utf8();
            }
            let full_width_space = full_width_transform
                && !(white_space == WhiteSpace::PreLine && text[run_start..offset].contains('\n'));
            let width_cache = &mut collapsed_space_widths[usize::from(full_width_space)];
            let space_advance = if let Some(width) = *width_cache {
                width
            } else {
                let width = measured_collapsed_space_width(
                    measurer,
                    font_size,
                    font_weight,
                    italic,
                    word_spacing,
                    full_width_space,
                )?;
                *width_cache = Some(width);
                width
            };
            *space_width = Some(space_advance);
            if !space_advance.is_finite() || space_advance < 0.0 {
                return Err(LayoutError::InvalidTextMetrics);
            }
            let mut first = true;
            for (relative_start, grapheme) in text[run_start..offset].grapheme_indices(true) {
                let start = run_start + relative_start;
                metrics.push(ShapedClusterMetric {
                    range: cluster_range(start, start + grapheme.len())?,
                    advance: if std::mem::replace(&mut first, false) {
                        space_advance
                    } else {
                        0.0
                    },
                });
            }
            continue;
        }

        let token_start = offset;
        let first_metric = metrics.len();
        if white_space == WhiteSpace::BreakSpaces && is_break_spaces_separator(character) {
            offset += text[offset..]
                .graphemes(true)
                .next()
                .ok_or(LayoutError::InvalidTextMetrics)?
                .len();
        } else {
            while offset < text.len() {
                let character = text[offset..]
                    .chars()
                    .next()
                    .ok_or(LayoutError::InvalidTextMetrics)?;
                let continues_token = if preserves_whitespace {
                    if white_space == WhiteSpace::PreWrap {
                        if token_start < text.len() && text[token_start..].starts_with(' ') {
                            character == ' '
                        } else {
                            !matches!(character, '\n' | '\t' | ' ')
                        }
                    } else if white_space == WhiteSpace::BreakSpaces {
                        !is_break_spaces_separator(character)
                    } else {
                        !matches!(character, '\n' | '\t')
                    }
                } else {
                    !is_collapsible_whitespace(character)
                };
                if !continues_token {
                    break;
                }
                offset += character.len_utf8();
            }
        }
        let token_end = offset;
        let first_run = logical_runs.partition_point(|run| run.end <= token_start);
        let mut covered_end = token_start;
        for run in logical_runs[first_run..]
            .iter()
            .take_while(|run| run.start < token_end)
        {
            let segment_start = covered_end.max(run.start).max(token_start);
            let segment_end = run.end.min(token_end);
            if segment_start > covered_end
                && append_segment_cluster_metrics(
                    text,
                    covered_end..segment_start,
                    text_direction_at(bidi, covered_end),
                    font_size,
                    font_weight,
                    italic,
                    letter_spacing,
                    measurer,
                    metrics,
                    letter_spacing_metrics,
                    prepared_segments,
                )?
            {
                return Ok(true);
            }
            if segment_end > segment_start {
                if append_segment_cluster_metrics(
                    text,
                    segment_start..segment_end,
                    run.direction,
                    font_size,
                    font_weight,
                    italic,
                    letter_spacing,
                    measurer,
                    metrics,
                    letter_spacing_metrics,
                    prepared_segments,
                )? {
                    return Ok(true);
                }
                covered_end = segment_end;
            }
        }
        if covered_end < token_end
            && append_segment_cluster_metrics(
                text,
                covered_end..token_end,
                text_direction_at(bidi, covered_end),
                font_size,
                font_weight,
                italic,
                letter_spacing,
                measurer,
                metrics,
                letter_spacing_metrics,
                prepared_segments,
            )?
        {
            return Ok(true);
        }
        if preserves_whitespace {
            line_advance += metrics[first_metric..]
                .iter()
                .map(|metric| metric.advance)
                .sum::<f32>();
            if !line_advance.is_finite() {
                return Err(LayoutError::InvalidTextMetrics);
            }
        }
    }
    letter_spacing_metrics.sort_unstable_by_key(|metric| (metric.range.start, metric.range.len));
    Ok(false)
}

#[allow(clippy::too_many_arguments)]
fn append_segment_cluster_metrics(
    text: &str,
    range: std::ops::Range<usize>,
    direction: TextDirection,
    font_size: f32,
    font_weight: u16,
    italic: bool,
    letter_spacing: f32,
    measurer: &dyn TextMeasurer,
    metrics: &mut Vec<ShapedClusterMetric>,
    letter_spacing_metrics: &mut Vec<LetterSpacingMetric>,
    prepared_segments: &mut Vec<PreparedTextSegment>,
) -> Result<bool, LayoutError> {
    let source = text
        .get(range.clone())
        .ok_or(LayoutError::InvalidTextMetrics)?;
    let shaped = measurer.shape_styled_for_letter_spacing(
        source,
        font_size,
        font_weight,
        italic,
        direction,
        LetterSpacingRequest {
            value: letter_spacing,
            apply_to_glyphs: false,
        },
    );
    if shaped
        .as_ref()
        .is_some_and(|shaped| !shaped_ranges_are_valid(shaped, source))
    {
        return Ok(true);
    }
    let size = shaped.as_ref().map_or_else(
        || measurer.measure_styled(source, font_size, font_weight, italic),
        |shaped| Size::new(shaped.advance, shaped.line_height),
    );
    if !size.width.is_finite() || size.width < 0.0 {
        return Err(LayoutError::InvalidTextMetrics);
    }
    prepared_segments.push(PreparedTextSegment {
        start: range.start,
        end: range.end,
        direction,
        shaped: shaped.clone(),
        size,
    });

    if let Some(shaped) = shaped {
        #[derive(Clone, Copy)]
        struct TrackingGroup {
            range: TextRange,
            carrier_advance: f32,
        }

        let mut previous_group: Option<TrackingGroup> = None;
        for run in &shaped.runs {
            let mut glyph_index = 0;
            while glyph_index < run.glyphs.len() {
                let cluster = run.glyphs[glyph_index].cluster;
                let mut advance = 0.0;
                let mut carrier_advance = 0.0;
                while glyph_index < run.glyphs.len() && run.glyphs[glyph_index].cluster == cluster {
                    let glyph_advance = run.glyphs[glyph_index].x_advance.abs();
                    advance += glyph_advance;
                    if glyph_advance > 0.0 {
                        carrier_advance = glyph_advance;
                    }
                    glyph_index += 1;
                }
                if cluster.len == 0 {
                    continue;
                }
                let relative_start = cluster.start as usize;
                let relative_end = relative_start
                    .checked_add(cluster.len as usize)
                    .ok_or(LayoutError::TextNodeTooLarge)?;
                if relative_end > source.len() {
                    return Err(LayoutError::InvalidTextMetrics);
                }
                let start = range
                    .start
                    .checked_add(relative_start)
                    .ok_or(LayoutError::TextNodeTooLarge)?;
                let end = range
                    .start
                    .checked_add(relative_end)
                    .ok_or(LayoutError::TextNodeTooLarge)?;
                if !advance.is_finite() || start < range.start || end > range.end {
                    return Err(LayoutError::InvalidTextMetrics);
                }
                let cluster_range = cluster_range(start, end)?;
                metrics.push(ShapedClusterMetric {
                    range: cluster_range,
                    advance,
                });

                let cluster_text = &source[relative_start..relative_end];
                if advance == 0.0 && is_zero_width_formatting_text(cluster_text) {
                    continue;
                }
                let current_group = TrackingGroup {
                    range: cluster_range,
                    carrier_advance,
                };
                if let Some(mut previous) = previous_group {
                    let previous_end = previous.range.start.saturating_add(previous.range.len);
                    let current_end = current_group
                        .range
                        .start
                        .saturating_add(current_group.range.len);
                    if current_group.range.start < previous_end
                        && previous.range.start < current_end
                    {
                        let union_start = previous.range.start.min(current_group.range.start);
                        let union_end = previous_end.max(current_end);
                        previous.range = TextRange {
                            start: union_start,
                            len: union_end.saturating_sub(union_start),
                        };
                        if current_group.carrier_advance > 0.0 {
                            previous.carrier_advance = current_group.carrier_advance;
                        }
                        previous_group = Some(previous);
                    } else {
                        let gap =
                            effective_letter_spacing(previous.carrier_advance, letter_spacing);
                        if gap != 0.0 {
                            let gap_start = previous.range.start.min(current_group.range.start);
                            let gap_end = previous_end.max(current_end);
                            letter_spacing_metrics.push(LetterSpacingMetric {
                                range: TextRange {
                                    start: gap_start,
                                    len: gap_end.saturating_sub(gap_start),
                                },
                                advance: gap,
                            });
                        }
                        previous_group = Some(current_group);
                    }
                } else {
                    previous_group = Some(current_group);
                }
            }
        }
        for (relative_start, grapheme) in source.grapheme_indices(true) {
            let start = range.start + relative_start;
            metrics.push(ShapedClusterMetric {
                range: cluster_range(start, start + grapheme.len())?,
                advance: 0.0,
            });
        }
    } else {
        if letter_spacing != 0.0 {
            let visible_count = source
                .graphemes(true)
                .filter(|grapheme| !is_zero_width_formatting_text(grapheme))
                .count();
            let carrier_advance = if visible_count == 0 {
                0.0
            } else {
                size.width / visible_count as f32
            };
            let gap = effective_letter_spacing(carrier_advance, letter_spacing);
            let mut previous_range: Option<usize> = None;
            for (relative_start, grapheme) in source.grapheme_indices(true) {
                if is_zero_width_formatting_text(grapheme) {
                    metrics.push(ShapedClusterMetric {
                        range: cluster_range(
                            range.start + relative_start,
                            range.start + relative_start + grapheme.len(),
                        )?,
                        advance: 0.0,
                    });
                    continue;
                }
                let start = range.start + relative_start;
                let end = start + grapheme.len();
                metrics.push(ShapedClusterMetric {
                    range: cluster_range(start, end)?,
                    advance: carrier_advance,
                });
                if let Some(previous_start) = previous_range {
                    if gap != 0.0 {
                        letter_spacing_metrics.push(LetterSpacingMetric {
                            range: TextRange {
                                start: u32::try_from(previous_start)
                                    .map_err(|_| LayoutError::TextNodeTooLarge)?,
                                len: u32::try_from(end - previous_start)
                                    .map_err(|_| LayoutError::TextNodeTooLarge)?,
                            },
                            advance: gap,
                        });
                    }
                }
                previous_range = Some(start);
            }
            return Ok(false);
        }
        let total_weight = source.chars().count();
        let mut remaining_weight = total_weight;
        let mut remaining_advance = size.width;
        for (relative_start, grapheme) in source.grapheme_indices(true) {
            let start = range.start + relative_start;
            let weight = grapheme.chars().count();
            let advance = if weight == remaining_weight {
                remaining_advance
            } else if remaining_weight == 0 {
                0.0
            } else {
                size.width * weight as f32 / total_weight as f32
            };
            remaining_advance = (remaining_advance - advance).max(0.0);
            remaining_weight = remaining_weight.saturating_sub(weight);
            metrics.push(ShapedClusterMetric {
                range: cluster_range(start, start + grapheme.len())?,
                advance,
            });
        }
    }
    Ok(false)
}

fn shaped_ranges_are_valid(shaped: &ShapedText, source: &str) -> bool {
    shaped.runs.iter().all(|run| {
        run.glyphs.iter().all(|glyph| {
            let start = glyph.cluster.start as usize;
            let Some(end) = start.checked_add(glyph.cluster.len as usize) else {
                return false;
            };
            glyph.cluster.len > 0 && source.get(start..end).is_some()
        })
    })
}

fn cluster_range(start: usize, end: usize) -> Result<TextRange, LayoutError> {
    Ok(TextRange {
        start: u32::try_from(start).map_err(|_| LayoutError::TextNodeTooLarge)?,
        len: u32::try_from(end - start).map_err(|_| LayoutError::TextNodeTooLarge)?,
    })
}

fn fallback_letter_spacing_and_width(
    text: &str,
    base_width: f32,
    letter_spacing: f32,
) -> (f32, f32) {
    let visible_groups = text
        .graphemes(true)
        .filter(|grapheme| !is_zero_width_formatting_text(grapheme))
        .count();
    if visible_groups < 2 {
        return (0.0, base_width);
    }
    let carrier_advance = base_width / visible_groups as f32;
    let spacing = effective_letter_spacing(carrier_advance, letter_spacing);
    let width = base_width + spacing * (visible_groups - 1) as f32;
    (spacing, width.max(0.0))
}

fn collect_line_words(
    text: &str,
    range: std::ops::Range<usize>,
    white_space: WhiteSpace,
    words: &mut Vec<(usize, usize, bool)>,
) {
    words.clear();
    if white_space == WhiteSpace::BreakSpaces {
        let line_end = if text[range.clone()].ends_with('\n') {
            range.end - '\n'.len_utf8()
        } else {
            range.end
        };
        let mut word_start = None;
        for (relative_start, grapheme) in text[range.start..line_end].grapheme_indices(true) {
            let start = range.start + relative_start;
            let end = start + grapheme.len();
            let is_space = grapheme
                .chars()
                .next()
                .is_some_and(is_break_spaces_separator);
            if is_space {
                if let Some(word_start) = word_start.take() {
                    words.push((word_start, start, false));
                }
                words.push((start, end, false));
            } else if word_start.is_none() {
                word_start = Some(start);
            }
        }
        if let Some(word_start) = word_start {
            words.push((word_start, line_end, false));
        }
        return;
    }
    if white_space == WhiteSpace::PreWrap {
        let line_end = if text[range.clone()].ends_with('\n') {
            range.end - '\n'.len_utf8()
        } else {
            range.end
        };
        let mut word_start = range.start;
        let mut has_preceding_tab = false;
        let mut is_space_sequence = text[range.start..line_end].starts_with(' ');
        for (relative_start, character) in text[range.start..line_end].char_indices() {
            let offset = range.start + relative_start;
            let end = offset + character.len_utf8();
            if character == '\t' {
                if word_start < offset {
                    words.push((word_start, offset, has_preceding_tab));
                }
                words.push((offset, end, has_preceding_tab));
                word_start = end;
                has_preceding_tab = true;
                is_space_sequence = false;
            } else if (character == ' ') != is_space_sequence {
                if word_start < offset {
                    words.push((word_start, offset, has_preceding_tab));
                }
                word_start = offset;
                is_space_sequence = character == ' ';
            }
        }
        if word_start < line_end {
            words.push((word_start, line_end, has_preceding_tab));
        }
        return;
    }
    if white_space == WhiteSpace::Pre {
        let line_end = if text[range.clone()].ends_with('\n') {
            range.end - '\n'.len_utf8()
        } else {
            range.end
        };
        let mut word_start = range.start;
        for (relative_start, character) in text[range.start..line_end].char_indices() {
            let offset = range.start + relative_start;
            let end = offset + character.len_utf8();
            if character == '\t' {
                if word_start < offset {
                    words.push((word_start, offset, false));
                }
                words.push((offset, end, false));
                word_start = end;
            }
        }
        if word_start < line_end {
            words.push((word_start, line_end, false));
        }
        return;
    }
    let mut word_start = None;
    let mut space_before = false;
    for (relative_start, character) in text[range.clone()].char_indices() {
        let start = range.start + relative_start;
        if is_collapsible_whitespace(character) {
            if let Some(word_start) = word_start.take() {
                words.push((word_start, start, space_before));
            }
            space_before = true;
        } else if word_start.is_none() {
            word_start = Some(start);
        }
    }
    if let Some(word_start) = word_start {
        words.push((word_start, range.end, space_before));
    }
}

fn collect_line_visual_runs(
    bidi: &BidiInfo<'_>,
    range: std::ops::Range<usize>,
    runs: &mut Vec<DirectionalTextSegment>,
) {
    runs.clear();
    for paragraph in &bidi.paragraphs {
        let start = range.start.max(paragraph.range.start);
        let end = range.end.min(paragraph.range.end);
        if start >= end {
            continue;
        }
        let (_, visual_runs) = bidi.visual_runs(paragraph, start..end);
        for visual_run in visual_runs {
            runs.push(DirectionalTextSegment {
                start: visual_run.start,
                end: visual_run.end,
                direction: text_direction_at(bidi, visual_run.start),
                visual_order: runs.len(),
            });
        }
    }
}

fn collect_visual_word_order(
    words: &[(usize, usize, bool)],
    visual_runs: &[DirectionalTextSegment],
    order: &mut Vec<usize>,
    included: &mut Vec<bool>,
) {
    order.clear();
    included.clear();
    included.resize(words.len(), false);
    for run in visual_runs {
        let first = words.partition_point(|(_, end, _)| *end <= run.start);
        let end = words.partition_point(|(start, _, _)| *start < run.end);
        let indices = first..end;
        if run.direction == TextDirection::RightToLeft {
            for index in indices.rev() {
                if words[index].0 < run.end && words[index].1 > run.start && !included[index] {
                    included[index] = true;
                    order.push(index);
                }
            }
        } else {
            for index in indices {
                if words[index].0 < run.end && words[index].1 > run.start && !included[index] {
                    included[index] = true;
                    order.push(index);
                }
            }
        }
    }
    order.extend(
        included
            .iter()
            .enumerate()
            .filter_map(|(index, included)| (!included).then_some(index)),
    );
}

fn collect_word_segments(
    words: &[(usize, usize, bool)],
    visual_runs: &[DirectionalTextSegment],
    segments: &mut Vec<DirectionalTextSegment>,
    word_segment_ranges: &mut Vec<(usize, usize)>,
) {
    segments.clear();
    word_segment_ranges.clear();
    for (word_start, word_end, _) in words {
        let first_segment = segments.len();
        for run in visual_runs {
            let start = (*word_start).max(run.start);
            let end = (*word_end).min(run.end);
            if start < end {
                segments.push(DirectionalTextSegment {
                    start,
                    end,
                    direction: run.direction,
                    visual_order: run.visual_order,
                });
            }
        }
        segments[first_segment..].sort_unstable_by_key(|segment| segment.visual_order);
        word_segment_ranges.push((first_segment, segments.len()));
    }
}

fn text_direction_at(bidi: &BidiInfo<'_>, byte_index: usize) -> TextDirection {
    if bidi
        .levels
        .get(byte_index)
        .is_some_and(|level| level.is_rtl())
    {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    }
}

fn is_collapsible_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
}

fn has_in_flow_text_content(text: &str, white_space: WhiteSpace) -> bool {
    if preserves_whitespace(white_space) {
        return !text.is_empty();
    }
    text.chars().any(|character| {
        !is_collapsible_whitespace(character)
            || (white_space == WhiteSpace::PreLine && character == '\n')
    })
}

fn normalize_planner_whitespace(text: &str, white_space: WhiteSpace, planner_text: &mut String) {
    planner_text.clear();
    planner_text.extend(text.chars().map(|character| {
        if character == '\r' {
            ' '
        } else if preserves_whitespace(white_space) {
            character
        } else if is_collapsible_whitespace(character)
            && !(white_space == WhiteSpace::PreLine && character == '\n')
        {
            ' '
        } else {
            character
        }
    }));
}

fn suppresses_soft_wrap(white_space: WhiteSpace) -> bool {
    matches!(white_space, WhiteSpace::NoWrap | WhiteSpace::Pre)
}

fn preserves_whitespace(white_space: WhiteSpace) -> bool {
    matches!(
        white_space,
        WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::BreakSpaces
    )
}

fn tab_stop_advance(
    line_advance: f32,
    tab_interval: f32,
    tab_ch_width: f32,
) -> Result<f32, LayoutError> {
    if !line_advance.is_finite()
        || line_advance < 0.0
        || !tab_interval.is_finite()
        || tab_interval < 0.0
        || !tab_ch_width.is_finite()
        || tab_ch_width < 0.0
    {
        return Err(LayoutError::InvalidTextMetrics);
    }
    let mut tab_advance = if tab_interval == 0.0 {
        0.0
    } else {
        let interval = f64::from(tab_interval);
        let remainder = f64::from(line_advance).rem_euclid(interval);
        if remainder == 0.0 {
            interval as f32
        } else {
            (interval - remainder) as f32
        }
    };
    if tab_advance < tab_ch_width * 0.5 {
        tab_advance =
            (f64::from(tab_advance) + f64::from(tab_interval)).min(f64::from(f32::MAX)) as f32;
    }
    let remaining_line_range = f64::from(f32::MAX) - f64::from(line_advance);
    if f64::from(tab_advance) > remaining_line_range {
        tab_advance = remaining_line_range.max(0.0) as f32;
    }
    while !(line_advance + tab_advance).is_finite() {
        let bits = tab_advance.to_bits();
        if bits == 0 {
            return Err(LayoutError::InvalidTextMetrics);
        }
        tab_advance = f32::from_bits(bits - 1);
    }
    if !tab_advance.is_finite() || tab_advance < 0.0 {
        return Err(LayoutError::InvalidTextMetrics);
    }
    Ok(tab_advance)
}

#[allow(clippy::too_many_arguments)]
fn emit_directional_word(
    node: NodeId,
    source: TextResourceId,
    text: &str,
    segments: &[DirectionalTextSegment],
    space_before: bool,
    font_size: f32,
    line_height: LineHeight,
    color: Color,
    text_decoration_color: Color,
    cursor: Cursor,
    pointer_events: PointerEvents,
    selection_enabled: bool,
    font_weight: u16,
    italic: bool,
    letter_spacing: f32,
    text_decoration_line: TextDecorationLine,
    text_decoration_style: TextDecorationStyle,
    wrap_mode: TextWrapMode,
    allow_soft_wrap: bool,
    wrap_if_overflow: bool,
    justify_spaces: bool,
    justify_characters: bool,
    link_target: Option<&ActiveLink>,
    measurer: &dyn TextMeasurer,
    text_resources: &mut TextResourcesBuilder,
    flow: &mut Flow,
    fragments: &mut Vec<TextFragment>,
    boxes: &mut Vec<BoxFragment>,
    images: &mut [ImageFragment],
    prepared_segments: &[PreparedTextSegment],
    collapsed_space_width: f32,
    tab_metrics: Option<(f32, f32, f32)>,
    pending_segments: &mut Vec<PendingTextSegment>,
    cluster_metrics: &[ShapedClusterMetric],
    mut boundary_spacing: f32,
) -> Result<(), LayoutError> {
    if space_before && !flow.pending_space {
        flow.clear_text_boundary_tail();
        flow.pending_space = true;
        flow.pending_space_width = Some(collapsed_space_width);
        flow.pending_space_justify_allowed = justify_spaces;
    }

    pending_segments.clear();
    let mut word_width = 0.0;
    let preserves_whitespace = matches!(
        wrap_mode,
        TextWrapMode::WrapPreservedWhitespace
            | TextWrapMode::AnywherePreservedWhitespace
            | TextWrapMode::WrapBreakSpaces
            | TextWrapMode::AnywhereBreakSpaces
    );
    let preserved_tab_word = preserves_whitespace
        && segments.len() == 1
        && &text[segments[0].start..segments[0].end] == "\t";
    let preserved_whitespace_word = preserves_whitespace
        && segments.iter().all(|segment| {
            text[segment.start..segment.end]
                .chars()
                .all(is_break_spaces_separator)
        });
    for segment in segments {
        let segment_text = &text[segment.start..segment.end];
        let prepared = find_prepared_segment(prepared_segments, *segment);
        let (shaped, mut size, fallback_letter_spacing) = if letter_spacing != 0.0 {
            let shaped = measurer.shape_styled_for_letter_spacing(
                segment_text,
                font_size,
                font_weight,
                italic,
                segment.direction,
                LetterSpacingRequest {
                    value: letter_spacing,
                    apply_to_glyphs: true,
                },
            );
            let mut size = shaped.as_ref().map_or_else(
                || measurer.measure_styled(segment_text, font_size, font_weight, italic),
                |shaped| Size::new(shaped.advance, shaped.line_height),
            );
            let fallback_letter_spacing = if shaped.is_none() {
                let (used_spacing, width) =
                    fallback_letter_spacing_and_width(segment_text, size.width, letter_spacing);
                size.width = width;
                used_spacing
            } else {
                0.0
            };
            (shaped, size, fallback_letter_spacing)
        } else if let Some(prepared) = prepared {
            (prepared.shaped.clone(), prepared.size, 0.0)
        } else {
            let shaped = measurer.shape_styled(
                segment_text,
                font_size,
                font_weight,
                italic,
                segment.direction,
            );
            let size = shaped.as_ref().map_or_else(
                || measurer.measure_styled(segment_text, font_size, font_weight, italic),
                |shaped| Size::new(shaped.advance, shaped.line_height),
            );
            (shaped, size, 0.0)
        };
        if preserved_tab_word {
            let (tab_space_width, tab_line_height, tab_ch_width) =
                tab_metrics.ok_or(LayoutError::InvalidTextMetrics)?;
            let line_advance = (flow.x - flow.line_start_x).max(0.0)
                + if flow.pending_space && flow.x > flow.line_start_x {
                    flow.pending_space_width.unwrap_or(collapsed_space_width)
                } else {
                    0.0
                };
            size.width = tab_stop_advance(line_advance, tab_space_width, tab_ch_width)?;
            size.height = tab_line_height;
        }
        if !size.width.is_finite() || size.width < 0.0 {
            return Err(LayoutError::InvalidTextMetrics);
        }
        word_width += size.width;
        let metrics = text_inline_metrics(shaped.as_deref(), line_height, font_size, size.height);
        pending_segments.push(PendingTextSegment {
            start: segment.start,
            end: segment.end,
            direction: segment.direction,
            shaped,
            size,
            metrics,
            letter_spacing: fallback_letter_spacing,
            carrier_advance: last_visible_unit_advance(
                text,
                cluster_metrics,
                segment.start,
                segment.end,
            ),
        });
    }
    let space_width = if flow.pending_space && flow.x > flow.line_start_x {
        flow.pending_space_width.unwrap_or(collapsed_space_width)
    } else {
        0.0
    };

    if wrap_if_overflow
        && allow_soft_wrap
        && !preserved_whitespace_word
        && flow.line_box.is_some()
        && flow.x + space_width + boundary_spacing + word_width > flow.width
    {
        flow.break_line(
            fragments,
            images,
            boxes,
            LineAlignment::Normal,
            LineBreakCause::SoftWrap,
        );
        boundary_spacing = 0.0;
    }
    if boundary_spacing != 0.0 {
        let Some(tail) = flow.text_boundary_tail else {
            return Err(LayoutError::InvalidTextMetrics);
        };
        let Some(previous) = fragments.get_mut(tail.fragment_index) else {
            return Err(LayoutError::InvalidTextMetrics);
        };
        let end_x = flow.x + boundary_spacing;
        if !end_x.is_finite() || previous.trailing_spacing != 0.0 {
            return Err(LayoutError::InvalidTextMetrics);
        }
        previous.trailing_spacing = boundary_spacing;
        flow.x = end_x;
        flow.text_boundary_tail = Some(TextBoundaryTail { end_x, ..tail });
    }
    let mut leading_collapsed_spacing = 0.0;
    if flow.pending_space && flow.x > flow.line_start_x {
        if space_width > 0.0 {
            if let Some(fragment_index) = fragments.len().checked_sub(1) {
                if flow
                    .line_text_start
                    .is_some_and(|line_start| fragment_index >= line_start)
                {
                    let current_range: Option<(usize, usize)> =
                        segments.iter().fold(None, |range, segment| {
                            Some(match range {
                                Some((start, end)) => {
                                    (start.min(segment.start), end.max(segment.end))
                                }
                                None => (segment.start, segment.end),
                            })
                        });
                    if let (Some(previous), Some((current_start, current_end))) =
                        (fragments.get_mut(fragment_index), current_range)
                    {
                        let previous_start = previous.range.start as usize;
                        let previous_end = previous.range.start.saturating_add(previous.range.len);
                        let previous_precedes_current = if previous.source == source {
                            if previous_end as usize <= current_start {
                                Some(true)
                            } else if current_end <= previous_start {
                                Some(false)
                            } else {
                                None
                            }
                        } else {
                            match previous.source.index().cmp(&source.index()) {
                                std::cmp::Ordering::Less => Some(true),
                                std::cmp::Ordering::Greater => Some(false),
                                std::cmp::Ordering::Equal => None,
                            }
                        };
                        let interaction_owner_matches = previous.link_node
                            == link_target.map(|link| link.node)
                            && previous.link_target.as_deref()
                                == link_target.map(|link| link.target.as_ref())
                            && previous.cursor == cursor
                            && previous.pointer_events == pointer_events
                            && previous.selection_enabled == selection_enabled;
                        let previous_right = previous.rect.origin.x
                            + previous.rect.size.width
                            + previous.trailing_spacing
                            + previous.collapsed_spacing;
                        if previous_precedes_current.is_some()
                            && interaction_owner_matches
                            && same_inline_position(previous_right, flow.x)
                        {
                            if previous_precedes_current == Some(true) {
                                let collapsed_spacing = previous.collapsed_spacing + space_width;
                                if !collapsed_spacing.is_finite() {
                                    return Err(LayoutError::InvalidTextMetrics);
                                }
                                previous.collapsed_spacing = collapsed_spacing;
                            } else {
                                leading_collapsed_spacing = space_width;
                            }
                        }
                    }
                }
            }
        }
        flow.x += space_width;
        flow.note_justify_opportunity(flow.pending_space_justify_allowed);
    }
    flow.mark_inline_box_content();

    for pending in pending_segments.iter() {
        flow.include_inline(pending.metrics, fragments.len(), images.len());
    }

    for (pending_index, pending) in pending_segments.iter_mut().enumerate() {
        if justify_characters
            && (flow.text_align == TextAlign::Justify
                || flow.text_align_last == TextAlignLast::Justify)
            && flow.text_justify_allowed
            && flow.flex_containers.is_empty()
            && flow.line_justify_eligible
        {
            flow.note_inter_character_opportunities(
                pending.shaped.as_deref(),
                &text[pending.start..pending.end],
                flow.x,
            );
        }
        let range_start =
            u32::try_from(pending.start).map_err(|_| LayoutError::TextNodeTooLarge)?;
        let range_len = u32::try_from(pending.end - pending.start)
            .map_err(|_| LayoutError::TextNodeTooLarge)?;
        let shaped_text = pending
            .shaped
            .take()
            .map(|shaped| text_resources.push_shaped(shaped))
            .transpose()
            .map_err(|_| LayoutError::TooManyTextResources)?;
        let rect = Rect {
            origin: Point::new(flow.x, flow.baseline_y() - pending.metrics.ascent),
            size: pending.size,
        };
        fragments.push(TextFragment {
            node,
            source,
            direction: pending.direction,
            range: TextRange {
                start: range_start,
                len: range_len,
            },
            shaped_text,
            rect,
            clip_rect: None,
            baseline_y: flow.baseline_y(),
            baseline_follows_line: true,
            selectable: true,
            selection_enabled,
            color,
            text_decoration_color,
            cursor,
            pointer_events,
            font_size,
            font_weight,
            italic,
            letter_spacing: if shaped_text.is_none() {
                pending.letter_spacing
            } else {
                0.0
            },
            trailing_spacing: 0.0,
            collapsed_spacing: 0.0,
            leading_collapsed_spacing: if pending_index == 0 {
                leading_collapsed_spacing
            } else {
                0.0
            },
            text_decoration_line,
            text_decoration_style,
            link_target: link_target.map(|link| Arc::clone(&link.target)),
            link_node: link_target.map(|link| link.node),
        });
        flow.x += pending.size.width;
        if let Some(carrier_advance) = pending.carrier_advance {
            if !carrier_advance.is_finite() || carrier_advance < 0.0 {
                return Err(LayoutError::InvalidTextMetrics);
            }
            if let Some(fragment_index) = fragments.len().checked_sub(1) {
                flow.text_boundary_tail = Some(TextBoundaryTail {
                    fragment_index,
                    direction: pending.direction,
                    letter_spacing,
                    carrier_advance,
                    end_x: flow.x,
                });
            }
        }
    }
    flow.pending_space = false;
    flow.pending_space_width = None;
    flow.pending_space_justify_allowed = false;
    Ok(())
}

fn find_prepared_segment(
    prepared_segments: &[PreparedTextSegment],
    segment: DirectionalTextSegment,
) -> Option<&PreparedTextSegment> {
    let first = prepared_segments.partition_point(|prepared| prepared.end <= segment.start);
    prepared_segments[first..]
        .iter()
        .take_while(|prepared| prepared.start < segment.end)
        .find(|prepared| {
            prepared.start == segment.start
                && prepared.end == segment.end
                && prepared.direction == segment.direction
        })
}

fn merge_case_expansion_clusters(
    source: TextResourceId,
    text_resources: &TextResourcesBuilder,
    metrics: &mut Vec<ShapedClusterMetric>,
) -> Result<bool, LayoutError> {
    if metrics.is_empty() {
        return Ok(true);
    }
    let Some(mut mapper) = text_resources.range_mapper_for_rendered(source, metrics[0].range.start)
    else {
        return Ok(false);
    };
    let mut write = 0usize;
    let mut previous_source_range = None;
    let mut previous_rendered_end = 0u32;
    for read in 0..metrics.len() {
        let current = metrics[read];
        if current.range.len == 0 {
            return Ok(false);
        }
        let Some(source_range) = mapper.source_range_for_rendered(current.range) else {
            return Ok(false);
        };
        let can_merge = write.checked_sub(1).is_some_and(|index| {
            let previous = metrics[index];
            current.range.len > 0
                && current.range.start == previous_rendered_end
                && previous_source_range == Some(source_range)
                && current.advance.is_finite()
                && previous.advance.is_finite()
        });
        if can_merge {
            let previous_index = write
                .checked_sub(1)
                .ok_or(LayoutError::InvalidTextMetrics)?;
            let previous = &mut metrics[previous_index];
            let combined_advance = previous.advance + current.advance;
            let Some(combined_end) = current.range.start.checked_add(current.range.len) else {
                return Ok(false);
            };
            let Some(combined_len) = combined_end.checked_sub(previous.range.start) else {
                return Ok(false);
            };
            if !combined_advance.is_finite() {
                return Err(LayoutError::InvalidTextMetrics);
            }
            previous.range.len = combined_len;
            previous.advance = combined_advance;
        } else {
            metrics[write] = current;
            write += 1;
            previous_source_range = Some(source_range);
        }
        let Some(rendered_end) = current.range.start.checked_add(current.range.len) else {
            return Ok(false);
        };
        previous_rendered_end = rendered_end;
    }
    metrics.truncate(write);
    Ok(true)
}

fn first_letter_spacing_unit(
    text: &str,
    metrics: &[ShapedClusterMetric],
    bidi: &BidiInfo<'_>,
) -> Option<(TextRange, TextDirection)> {
    for metric in metrics {
        let start = metric.range.start as usize;
        let end = start.checked_add(metric.range.len as usize)?;
        let cluster = text.get(start..end)?;
        if is_zero_width_formatting_text(cluster) {
            continue;
        }
        if cluster.chars().all(is_collapsible_whitespace) {
            return None;
        }
        return Some((metric.range, text_direction_at(bidi, start)));
    }
    None
}

fn last_visible_unit_advance(
    text: &str,
    metrics: &[ShapedClusterMetric],
    start: usize,
    end: usize,
) -> Option<f32> {
    let segment = text.get(start..end)?;
    let (relative_start, grapheme) = segment
        .grapheme_indices(true)
        .rfind(|(_, grapheme)| !is_zero_width_formatting_text(grapheme))?;
    let unit_start = start + relative_start;
    let unit_end = unit_start + grapheme.len();
    metrics
        .iter()
        .filter(|metric| {
            let metric_start = metric.range.start as usize;
            let metric_end = metric_start.saturating_add(metric.range.len as usize);
            metric_start <= unit_start && unit_end <= metric_end
        })
        .max_by_key(|metric| (metric.range.len, metric.advance > 0.0))
        .map(|metric| metric.advance)
}

fn starts_with_collapsible_text(text: &str) -> bool {
    text.graphemes(true)
        .find(|grapheme| !is_zero_width_formatting_text(grapheme))
        .is_some_and(|grapheme| grapheme.chars().all(is_collapsible_whitespace))
}

fn leading_keep_all_prefix_len(text: &str, byte_limit: usize) -> Option<usize> {
    let mut bounded_end = text.len().min(byte_limit);
    while !text.is_char_boundary(bounded_end) {
        bounded_end -= 1;
    }
    let truncated = bounded_end < text.len();
    let bounded_text = &text[..bounded_end];
    let mut end = 0;
    for (start, grapheme) in bounded_text.grapheme_indices(true) {
        if truncated && start + grapheme.len() == bounded_text.len() {
            return None;
        }
        if !is_keep_all_unit(grapheme) {
            return Some(end);
        }
        end = start + grapheme.len();
    }
    (!truncated).then_some(end)
}

fn trailing_keep_all_suffix_start(text: &str) -> usize {
    if text.len() > MAX_KEEP_ALL_LOOKAHEAD_BYTES {
        return text.len();
    }
    let mut start = text.len();
    for (offset, grapheme) in text.grapheme_indices(true).rev() {
        if !is_keep_all_unit(grapheme) {
            break;
        }
        start = offset;
    }
    start
}

fn ends_with_keep_all_unit(text: &str) -> bool {
    if text.len() > MAX_KEEP_ALL_LOOKAHEAD_BYTES {
        return false;
    }
    text.graphemes(true)
        .next_back()
        .is_some_and(is_keep_all_unit)
}

fn next_inline_flow_node(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    node_id: NodeId,
) -> Option<NodeId> {
    let mut current = node_id;
    for _ in 0..MAX_KEEP_ALL_LOOKAHEAD_NODES {
        let node = document.node(current)?;
        if let Some(next_sibling) = node.next_sibling() {
            return Some(next_sibling);
        }
        let parent = node.parent()?;
        let parent_node = document.node(parent)?;
        if !matches!(parent_node.kind(), NodeKind::Element(_))
            || style_for_viewport(styles, parent, viewport).display != Display::Inline
        {
            return None;
        }
        current = parent;
    }
    None
}

fn is_keep_all_atomic_inline_tag(tag_name: &str) -> bool {
    [
        "br", "img", "input", "textarea", "select", "button", "iframe", "video", "audio", "canvas",
        "object", "embed",
    ]
    .iter()
    .any(|candidate| tag_name.eq_ignore_ascii_case(candidate))
}

fn following_keep_all_inline_width(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    current_node: NodeId,
    current_style: ComputedStyle,
    measurer: &dyn TextMeasurer,
) -> Option<f32> {
    if current_style.word_break != WordBreak::KeepAll
        || current_style.overflow_wrap != OverflowWrap::Normal
        || current_style.white_space != WhiteSpace::Normal
        || current_style.letter_spacing != 0.0
        || current_style.word_spacing != 0.0
    {
        return None;
    }
    let current_text = match document.node(current_node)?.kind() {
        NodeKind::Text(text) => text,
        _ => return None,
    };
    if !ends_with_keep_all_unit(current_text) {
        return None;
    }

    let mut width = 0.0_f32;
    let mut bytes = 0usize;
    let mut nodes = 0usize;
    let mut candidate = next_inline_flow_node(document, styles, viewport, current_node);
    while let Some(node_id) = candidate {
        nodes = nodes.saturating_add(1);
        if nodes > MAX_KEEP_ALL_LOOKAHEAD_NODES {
            return None;
        }
        let node = document.node(node_id)?;
        let style = style_for_viewport(styles, node_id, viewport);
        if style.display == Display::None
            || matches!(style.position, Position::Absolute | Position::Fixed)
        {
            candidate = next_inline_flow_node(document, styles, viewport, node_id);
            continue;
        }
        match node.kind() {
            NodeKind::Text(text) => {
                if style.word_break != WordBreak::KeepAll
                    || style.overflow_wrap != OverflowWrap::Normal
                    || style.white_space != current_style.white_space
                    || style.letter_spacing != 0.0
                    || style.word_spacing != 0.0
                {
                    return None;
                }
                let transform = styles.text_transform_components(node_id);
                if transform.case() != acro_style::TextTransformCase::None
                    || transform.has_full_width()
                    || transform.has_full_size_kana()
                {
                    return None;
                }
                let remaining_bytes = MAX_KEEP_ALL_LOOKAHEAD_BYTES.saturating_sub(bytes);
                let prefix_len = leading_keep_all_prefix_len(text, remaining_bytes)?;
                if text.is_empty() {
                    candidate = next_inline_flow_node(document, styles, viewport, node_id);
                    continue;
                }
                if prefix_len == 0 {
                    break;
                }
                bytes = bytes.saturating_add(prefix_len);
                if bytes > MAX_KEEP_ALL_LOOKAHEAD_BYTES {
                    return None;
                }
                let size = measurer.measure_styled(
                    &text[..prefix_len],
                    style.font_size,
                    style.font_weight,
                    style.italic,
                );
                if !size.width.is_finite() || size.width < 0.0 {
                    return None;
                }
                width += size.width;
                if !width.is_finite() {
                    return None;
                }
                if prefix_len != text.len() {
                    break;
                }
                candidate = next_inline_flow_node(document, styles, viewport, node_id);
            }
            NodeKind::Element(element) => {
                if style.display != Display::Inline
                    || style.position != Position::Static
                    || inline_style_affects_layout(style)
                    || style.outline.is_painted()
                    || is_keep_all_atomic_inline_tag(&element.tag_name)
                {
                    return None;
                }
                candidate = node
                    .first_child()
                    .or_else(|| next_inline_flow_node(document, styles, viewport, node_id));
            }
            NodeKind::Document => return None,
        }
    }
    (width > 0.0).then_some(width)
}

fn extend_keep_all_planner_edge(
    text: &str,
    future_width: f32,
    max_width: f32,
    metrics: &mut [ShapedClusterMetric],
) {
    if !future_width.is_finite() || future_width <= 0.0 {
        return;
    }
    let suffix_start = trailing_keep_all_suffix_start(text);
    if suffix_start == text.len() {
        return;
    }
    let mut suffix_width = 0.0_f32;
    for metric in metrics.iter() {
        let start = metric.range.start as usize;
        let end = start.saturating_add(metric.range.len as usize);
        if end <= suffix_start {
            continue;
        }
        if start < suffix_start {
            return;
        }
        suffix_width += metric.advance;
    }
    if !suffix_width.is_finite() || suffix_width + future_width > max_width {
        return;
    }
    let Some(last) = metrics.last_mut() else {
        return;
    };
    let last_end = (last.range.start as usize).saturating_add(last.range.len as usize);
    if last_end != text.len() {
        return;
    }
    last.advance += future_width;
}

fn planned_line_contains(line: PlannedTextLine, range: TextRange) -> bool {
    let line_start = line.range.start;
    let line_end = line_start.saturating_add(line.range.len);
    let range_end = range.start.saturating_add(range.len);
    line_start <= range.start && range_end <= line_end
}

fn used_line_height(value: LineHeight, font_size: f32, measured_height: f32) -> f32 {
    let resolved = match value {
        LineHeight::Normal => measured_height,
        LineHeight::Number(multiplier) => font_size * multiplier,
        LineHeight::Length(length) => length,
    };
    if resolved.is_finite() {
        resolved.max(0.0)
    } else {
        measured_height.max(0.0)
    }
}

fn constrain_dimension(value: f32, minimum: f32, maximum: Option<f32>) -> f32 {
    let value = value.max(minimum);
    maximum.map_or(value, |maximum| value.min(maximum.max(minimum)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct MarginStrut {
    positive: f32,
    negative: f32,
}

impl MarginStrut {
    fn from_margin(margin: f32) -> Self {
        Self {
            positive: margin.max(0.0),
            negative: margin.min(0.0),
        }
    }

    fn merge(self, other: Self) -> Self {
        Self {
            positive: self.positive.max(other.positive),
            negative: self.negative.min(other.negative),
        }
    }

    fn resolve(self) -> f32 {
        self.positive + self.negative
    }
}

#[derive(Clone, Copy)]
struct BlockContext {
    box_index: Option<usize>,
    start_y: f32,
    content_start_y: f32,
    content_start_x: f32,
    used_content_width: f32,
    text_indent: f32,
    text_indent_each_line: bool,
    text_indent_hanging: bool,
    content_right: f32,
    border_right_x: f32,
    specified_height: Option<f32>,
    min_height: f32,
    max_height: Option<f32>,
    padding_top: f32,
    padding_bottom: f32,
    border_top: f32,
    border_bottom: f32,
    margin_bottom: MarginStrut,
    top_strut: MarginStrut,
    top_collapsed_with_parent: bool,
    allows_margin_collapse: bool,
    previous_line_start_x: f32,
    previous_width: f32,
    previous_text_align: TextAlign,
    previous_text_align_last: TextAlignLast,
    previous_text_justify_allowed: bool,
    previous_tab_stop_font: TabStopFont,
    previous_output_offset_x: f32,
    previous_output_offset_y: f32,
    role: BlockRole,
    has_in_flow_content: bool,
    last_child_is_block: bool,
    tracks_horizontal_extent: bool,
    clips_overflow_x: bool,
    clips_overflow_y: bool,
    is_block_scroll_port: bool,
    positioned_scroll_bottom: Option<f32>,
}

#[derive(Clone, Copy, PartialEq)]
struct TabStopFont {
    font_size: f32,
    font_weight: u16,
    italic: bool,
}

impl TabStopFont {
    fn from_style(style: ComputedStyle) -> Self {
        Self {
            font_size: style.font_size,
            font_weight: style.font_weight,
            italic: style.italic,
        }
    }
}

#[derive(Clone, Copy)]
enum BlockRole {
    Normal,
    Table,
    Absolute {
        previous_y: f32,
        previous_pending_block_margin: Option<MarginStrut>,
    },
    Fixed {
        previous_y: f32,
        previous_pending_block_margin: Option<MarginStrut>,
        previous_overflow_bottom: Option<f32>,
    },
    TableCell(usize),
}

struct TableContext {
    node: NodeId,
    content_start_x: f32,
    column_width: f32,
    grid: TableGrid,
    next_row_index: usize,
    retained_capacity_bytes: usize,
}

#[derive(Default)]
struct TableGrid {
    column_count: usize,
    rows: Vec<TableGridRow>,
    cells: Vec<TableGridCell>,
}

#[derive(Clone, Copy, Default)]
struct TableGridRow {
    cell_start: usize,
    cell_end: usize,
}

#[derive(Clone, Copy)]
struct TableGridCell {
    node: NodeId,
    // A span remains one interval so wide attributes do not allocate per-column slots.
    column_start: usize,
    column_span: usize,
}

impl TableGrid {
    fn retained_capacity_bytes(&self) -> usize {
        self.rows
            .capacity()
            .saturating_mul(std::mem::size_of::<TableGridRow>())
            .saturating_add(
                self.cells
                    .capacity()
                    .saturating_mul(std::mem::size_of::<TableGridCell>()),
            )
    }
}

struct TableRowContext {
    node: NodeId,
    table_index: usize,
    start_y: f32,
    next_column: usize,
    next_cell_index: usize,
    cell_end: usize,
    max_height: f32,
    cell_box_start: usize,
}

#[derive(Clone, Copy)]
struct InlineBoxContext {
    node: NodeId,
    background: Color,
    background_clip: acro_style::BackgroundClip,
    border: Border,
    outline: Outline,
    cursor: Cursor,
    pointer_events: PointerEvents,
    padding_top: f32,
    padding_right: f32,
    padding_bottom: f32,
    padding_left: f32,
    margin_left: f32,
    margin_right: f32,
    fragment_origin_x: f32,
    content_start_x: f32,
    first_fragment: bool,
    has_content: bool,
    continues_after_break: bool,
    box_index: Option<usize>,
}

impl InlineBoxContext {
    fn right_edge_advance(self) -> f32 {
        let [_, border_right, _, _] = self.border.used_widths();
        self.margin_right + self.padding_right + border_right
    }
}

#[derive(Clone, Copy)]
struct InlineImageAlignment {
    image_index: Option<usize>,
    text_index: Option<usize>,
    box_index: Option<usize>,
    vertical_align: VerticalAlign,
    outer_height: f32,
    content_top_inset: f32,
    text_top_from_outer_top: Option<f32>,
    text_baseline_from_outer_top: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JustificationOpportunityKind {
    WordSpace,
    CharacterBoundary,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct JustificationOpportunity {
    position: f32,
    kind: JustificationOpportunityKind,
}

#[derive(Clone, Copy)]
struct TextBoundaryTail {
    fragment_index: usize,
    direction: TextDirection,
    letter_spacing: f32,
    carrier_advance: f32,
    end_x: f32,
}

#[derive(Clone, Copy)]
struct ResolvedInlineStyle {
    computed: ComputedStyle,
    full_width_transform: bool,
}

struct Flow {
    width: f32,
    x: f32,
    line_start_x: f32,
    first_line_unindented_start_x: Option<f32>,
    text_align: TextAlign,
    text_align_last: TextAlignLast,
    text_justify_allowed: bool,
    tab_stop_font: TabStopFont,
    y: f32,
    line_height: f32,
    line_box: Option<LineBoxMetrics>,
    line_text_start: Option<usize>,
    line_image_start: Option<usize>,
    line_box_start: Option<usize>,
    invalid_text_metrics: bool,
    pending_space: bool,
    pending_space_width: Option<f32>,
    pending_space_justify_allowed: bool,
    text_boundary_tail: Option<TextBoundaryTail>,
    block_depth: usize,
    pending_block_margin: Option<(usize, MarginStrut)>,
    blocks: Vec<BlockContext>,
    active_block_scroll_port_count: usize,
    active_y_clip_count: usize,
    overflow_bottom: Option<f32>,
    output_offset_x: f32,
    output_offset_y: f32,
    tables: Vec<TableContext>,
    table_rows: Vec<TableRowContext>,
    table_cell_box_indices: Vec<usize>,
    active_table_grid_capacity_bytes: usize,
    peak_table_grid_capacity_bytes: usize,
    inline_boxes: Vec<InlineBoxContext>,
    peak_inline_box_context_capacity_bytes: usize,
    inline_image_alignments: Vec<InlineImageAlignment>,
    peak_inline_image_alignment_capacity_bytes: usize,
    justify_opportunities: Vec<JustificationOpportunity>,
    peak_justify_opportunity_capacity_bytes: usize,
    line_justify_eligible: bool,
    flex_containers: Vec<FlexContext>,
    active_flex_item_capacity_bytes: usize,
    peak_flex_item_capacity_bytes: usize,
    peak_flex_order_capacity_bytes: usize,
}

fn inline_style_affects_layout(style: ComputedStyle) -> bool {
    let border_widths = style.border.used_widths();
    style.background.a != 0
        || border_widths.into_iter().any(|width| width > 0.0)
        || style.margin_left != 0.0
        || style.margin_right != 0.0
        || style.padding_top != 0.0
        || style.padding_right != 0.0
        || style.padding_bottom != 0.0
        || style.padding_left != 0.0
}

fn overflow_clip_axes(style: ComputedStyle) -> Option<ClipAxes> {
    match (style.overflow_x, style.overflow_y) {
        (Overflow::Visible, Overflow::Visible) => None,
        (Overflow::Clip, Overflow::Visible) => Some(ClipAxes::X),
        (Overflow::Visible, Overflow::Clip) => Some(ClipAxes::Y),
        _ => Some(ClipAxes::BOTH),
    }
}

fn overflow_establishes_independent_formatting_context(style: ComputedStyle) -> bool {
    !matches!(
        (style.overflow_x, style.overflow_y),
        (Overflow::Visible, Overflow::Visible)
            | (Overflow::Visible, Overflow::Clip)
            | (Overflow::Clip, Overflow::Visible)
            | (Overflow::Clip, Overflow::Clip)
    )
}

fn used_border_radii(style: ComputedStyle, rect: Rect) -> [CornerRadius; 4] {
    style.border_radii.map(|radius| {
        CornerRadius::new(
            radius
                .horizontal
                .resolve(rect.size.width)
                .unwrap_or_default(),
            radius
                .vertical
                .resolve(rect.size.height)
                .unwrap_or_default(),
        )
    })
}

fn assign_background_clip_padding(
    style: ComputedStyle,
    canvas_background_source: Option<NodeId>,
    fragment: &mut BoxFragment,
    is_replaced_image: bool,
    paddings: &mut Vec<[f32; 4]>,
) -> Result<(), LayoutError> {
    if Some(fragment.node) == canvas_background_source
        || fragment.background.a == 0
        || style.background_clip != acro_style::BackgroundClip::ContentBox
    {
        return Ok(());
    }
    let inline_edges = style.display == Display::Inline && !is_replaced_image;
    let padding = [
        style.padding_top,
        if inline_edges && !fragment.border_radius_corners.includes_right_side() {
            0.0
        } else {
            style.padding_right
        },
        style.padding_bottom,
        if inline_edges && !fragment.border_radius_corners.includes_left_side() {
            0.0
        } else {
            style.padding_left
        },
    ];
    if padding == [0.0; 4] {
        return Ok(());
    }
    if paddings.len() == paddings.capacity() {
        paddings
            .try_reserve(1)
            .map_err(|_| LayoutError::TooManyBackgroundClipPaddings)?;
    }
    let index = u32::try_from(paddings.len())
        .ok()
        .and_then(|index| index.checked_add(1))
        .and_then(NonZeroU32::new)
        .ok_or(LayoutError::TooManyBackgroundClipPaddings)?;
    paddings.push(padding);
    fragment.background_clip_padding = Some(index);
    Ok(())
}

fn assign_clip_context_parents(contexts: &mut [ClipContext]) -> Result<usize, LayoutError> {
    if contexts.len() > MAX_CLIP_CONTEXTS {
        return Err(LayoutError::TooManyClipContexts);
    }

    let mut active = Vec::<(u32, usize)>::new();
    for (index, context) in contexts.iter_mut().enumerate() {
        while active
            .last()
            .is_some_and(|(end_order, _)| *end_order <= context.start_order)
        {
            active.pop();
        }
        let depth = u32::try_from(active.len())
            .ok()
            .and_then(|depth| depth.checked_add(1))
            .ok_or(LayoutError::ClipContextDepthExceeded)?;
        if depth > MAX_CLIP_CONTEXT_DEPTH {
            return Err(LayoutError::ClipContextDepthExceeded);
        }
        context.parent_clip = active.last().map(|(_, parent_index)| *parent_index);
        context.depth = depth;
        active.push((context.end_order, index));
    }
    Ok(active
        .capacity()
        .saturating_mul(std::mem::size_of::<(u32, usize)>()))
}

fn inline_fragment_corner_mask(first_fragment: bool, include_right_edge: bool) -> CornerMask {
    CornerMask::new(
        first_fragment,
        include_right_edge,
        include_right_edge,
        first_fragment,
    )
}

fn closing_inline_edge_width(
    events: &[Event],
    flow: &Flow,
    document: &Document,
    styles: &StyleTree,
) -> f32 {
    let mut closing_count = 0;
    for event in events.iter().rev() {
        match event {
            Event::ExitInline => closing_count += 1,
            Event::Visit { node_id, .. } => {
                if styles.get(*node_id).display == Display::None {
                    continue;
                }
                if matches!(
                    document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Text(text))
                        if !has_in_flow_text_content(text, styles.get(*node_id).white_space)
                ) {
                    // The next sibling is not on the event stack until this whitespace
                    // node is visited. Do not mistake it for the end of the wrapper.
                    let mut sibling = document.node(*node_id).and_then(|node| node.next_sibling());
                    let mut has_later_content = false;
                    while let Some(sibling_id) = sibling {
                        if node_has_in_flow_content(document, styles, sibling_id) {
                            has_later_content = true;
                            break;
                        }
                        sibling = document
                            .node(sibling_id)
                            .and_then(|sibling| sibling.next_sibling());
                    }
                    if !has_later_content {
                        continue;
                    }
                    break;
                }
                if !node_has_in_flow_content(document, styles, *node_id) {
                    continue;
                }
                break;
            }
            Event::ExitBlock { .. }
            | Event::ExitTableRow
            | Event::ExitFlexContainer
            | Event::ExitFlexItem { .. } => break,
        }
    }

    flow.inline_boxes
        .iter()
        .rev()
        .take(closing_count)
        .map(|context| context.right_edge_advance())
        .sum()
}

fn node_has_in_flow_content(document: &Document, styles: &StyleTree, root: NodeId) -> bool {
    let mut current = Some(root);
    while let Some(node_id) = current {
        let Some(node) = document.node(node_id) else {
            return false;
        };
        let style = styles.get(node_id);
        if style.display == Display::None {
            current = next_within_subtree(document, root, node_id);
            continue;
        }
        if style.display == Display::Block || inline_style_affects_layout(style) {
            return true;
        }
        if match node.kind() {
            NodeKind::Text(text) => has_in_flow_text_content(text, style.white_space),
            NodeKind::Element(element) => matches!(element.tag_name.as_ref(), "br" | "img"),
            NodeKind::Document => false,
        } {
            return true;
        }
        current = node
            .first_child()
            .or_else(|| next_within_subtree(document, root, node_id));
    }
    false
}

fn next_within_subtree(document: &Document, root: NodeId, node_id: NodeId) -> Option<NodeId> {
    let mut current = node_id;
    while current != root {
        let node = document.node(current)?;
        if let Some(next_sibling) = node.next_sibling() {
            return Some(next_sibling);
        }
        current = node.parent()?;
    }
    None
}

impl Flow {
    fn clear_text_boundary_tail(&mut self) {
        self.text_boundary_tail = None;
    }

    fn new(width: f32) -> Self {
        Self {
            width,
            x: 0.0,
            line_start_x: 0.0,
            first_line_unindented_start_x: None,
            text_align: TextAlign::Left,
            text_align_last: TextAlignLast::Auto,
            text_justify_allowed: true,
            tab_stop_font: TabStopFont {
                font_size: 16.0,
                font_weight: 400,
                italic: false,
            },
            y: 0.0,
            line_height: 0.0,
            line_box: None,
            line_text_start: None,
            line_image_start: None,
            line_box_start: None,
            invalid_text_metrics: false,
            pending_space: false,
            pending_space_width: None,
            pending_space_justify_allowed: false,
            text_boundary_tail: None,
            block_depth: 0,
            pending_block_margin: None,
            blocks: Vec::new(),
            active_block_scroll_port_count: 0,
            active_y_clip_count: 0,
            overflow_bottom: None,
            output_offset_x: 0.0,
            output_offset_y: 0.0,
            tables: Vec::new(),
            table_rows: Vec::new(),
            table_cell_box_indices: Vec::new(),
            active_table_grid_capacity_bytes: 0,
            peak_table_grid_capacity_bytes: 0,
            inline_boxes: Vec::new(),
            peak_inline_box_context_capacity_bytes: 0,
            inline_image_alignments: Vec::new(),
            peak_inline_image_alignment_capacity_bytes: 0,
            justify_opportunities: Vec::new(),
            peak_justify_opportunity_capacity_bytes: 0,
            line_justify_eligible: true,
            flex_containers: Vec::new(),
            active_flex_item_capacity_bytes: 0,
            peak_flex_item_capacity_bytes: 0,
            peak_flex_order_capacity_bytes: 0,
        }
    }

    fn in_table(&self) -> bool {
        !self.tables.is_empty()
    }

    fn begin_flex_container(&mut self, context: FlexContext) {
        self.peak_flex_order_capacity_bytes = self
            .peak_flex_order_capacity_bytes
            .max(context.order_capacity_bytes);
        self.active_flex_item_capacity_bytes = self
            .active_flex_item_capacity_bytes
            .saturating_add(context.retained_capacity_bytes);
        self.peak_flex_item_capacity_bytes = self
            .peak_flex_item_capacity_bytes
            .max(self.active_flex_item_capacity_bytes);
        self.flex_containers.push(context);
    }

    fn take_flex_item(&mut self, node: NodeId, parent: Option<NodeId>) -> Option<FlexItem> {
        let context = self.flex_containers.last_mut()?;
        if parent != Some(context.node) {
            return None;
        }
        let item = *context.items.get(context.next_item)?;
        if item.node != node {
            return None;
        }
        context.next_item += 1;
        Some(item)
    }

    fn begin_flex_item(&mut self, item: FlexItem) {
        self.clear_text_boundary_tail();
        if let Some(context) = self.flex_containers.last() {
            self.y = item.y;
            self.line_start_x = item.x;
            self.x = item.x;
            self.width = item.x + context.content_width;
            self.pending_space = false;
            self.pending_space_width = None;
            self.pending_space_justify_allowed = false;
            self.line_height = 0.0;
            self.line_box = None;
            self.line_text_start = None;
            self.line_image_start = None;
            self.line_box_start = None;
        }
    }

    fn finish_flex_item(
        &mut self,
        item: FlexItem,
        output_start: FlexItemOutputStart,
        boxes: &mut [BoxFragment],
        text: &mut [TextFragment],
        images: &mut [ImageFragment],
    ) {
        let root_box_index = boxes
            .get(output_start.boxes..)
            .and_then(|fragments| {
                fragments
                    .iter()
                    .position(|fragment| fragment.node == item.node)
            })
            .map(|index| output_start.boxes + index);
        let mut item_height = root_box_index
            .and_then(|index| boxes.get(index))
            .map_or(0.0, |fragment| fragment.rect.size.height);

        if let (Some(height), Some(index)) = (item.stretch_height, root_box_index) {
            if let Some(fragment) = boxes.get_mut(index) {
                fragment.rect.size.height = height;
                item_height = height;
            }
        }

        let offset_y = match item.align_items {
            AlignItems::FlexStart | AlignItems::Start | AlignItems::Stretch => 0.0,
            AlignItems::Center => (item.cross_size - item_height) / 2.0,
            AlignItems::FlexEnd | AlignItems::End => item.cross_size - item_height,
        };
        if offset_y != 0.0 {
            for fragment in boxes.get_mut(output_start.boxes..).unwrap_or_default() {
                offset_rect(&mut fragment.rect, 0.0, offset_y);
            }
            for fragment in text.get_mut(output_start.text..).unwrap_or_default() {
                offset_rect(&mut fragment.rect, 0.0, offset_y);
                fragment.baseline_y = offset_coordinate(fragment.baseline_y, offset_y);
            }
            for fragment in images.get_mut(output_start.images..).unwrap_or_default() {
                offset_rect(&mut fragment.rect, 0.0, offset_y);
            }
        }

        self.clear_text_boundary_tail();
        if let Some(context) = self.flex_containers.last() {
            self.y = item.y;
            self.line_start_x = context.content_start_x;
            self.x = context.content_start_x;
            self.width = context.content_start_x + context.content_width;
            self.pending_space = false;
            self.pending_space_width = None;
            self.pending_space_justify_allowed = false;
            self.line_height = 0.0;
            self.line_box = None;
            self.line_text_start = None;
            self.line_image_start = None;
            self.line_box_start = None;
            self.pending_block_margin = None;
        }
    }

    fn finish_flex_container(&mut self) {
        let Some(context) = self.flex_containers.pop() else {
            return;
        };
        self.clear_text_boundary_tail();
        self.active_flex_item_capacity_bytes = self
            .active_flex_item_capacity_bytes
            .saturating_sub(context.retained_capacity_bytes);
        self.y = context.content_start_y + context.content_height;
        self.line_start_x = context.content_start_x;
        self.x = context.content_start_x;
        self.width = context.content_start_x + context.content_width;
        self.pending_space = false;
        self.pending_space_width = None;
        self.pending_space_justify_allowed = false;
        self.line_height = 0.0;
        self.line_box = None;
        self.line_text_start = None;
        self.line_image_start = None;
        self.line_box_start = None;
    }

    fn current_table_row_node(&self) -> Option<NodeId> {
        self.table_rows.last().map(|row| row.node)
    }

    fn begin_table(
        &mut self,
        node: NodeId,
        grid: TableGrid,
        content_start_x: f32,
        content_width: f32,
    ) {
        let retained_capacity_bytes = grid.retained_capacity_bytes();
        self.active_table_grid_capacity_bytes = self
            .active_table_grid_capacity_bytes
            .saturating_add(retained_capacity_bytes);
        self.peak_table_grid_capacity_bytes = self
            .peak_table_grid_capacity_bytes
            .max(self.active_table_grid_capacity_bytes);
        let column_count = grid.column_count.max(1);
        let column_width = content_width / column_count as f32;
        self.tables.push(TableContext {
            node,
            content_start_x,
            column_width,
            grid,
            next_row_index: 0,
            retained_capacity_bytes,
        });
    }

    fn begin_table_row(&mut self, node: NodeId) {
        let table_index = self
            .tables
            .len()
            .checked_sub(1)
            .expect("table rows must be inside a table");
        let row_grid = self.tables[table_index]
            .grid
            .rows
            .get(self.tables[table_index].next_row_index)
            .copied()
            .unwrap_or_default();
        self.tables[table_index].next_row_index += 1;
        self.table_rows.push(TableRowContext {
            node,
            table_index,
            start_y: self.y,
            next_column: 0,
            next_cell_index: row_grid.cell_start,
            cell_end: row_grid.cell_end,
            max_height: 0.0,
            cell_box_start: self.table_cell_box_indices.len(),
        });
    }

    fn next_table_cell(&mut self, node: NodeId) -> (usize, f32, f32, f32) {
        let row_index = self
            .table_rows
            .len()
            .checked_sub(1)
            .expect("table cells must be inside a row");
        let (table_index, cell_index, cell_end, fallback_column, row_y) = {
            let row = &mut self.table_rows[row_index];
            let cell_index = row.next_cell_index;
            row.next_cell_index = row.next_cell_index.saturating_add(1);
            (
                row.table_index,
                cell_index,
                row.cell_end,
                row.next_column,
                row.start_y,
            )
        };
        let table = &self.tables[table_index];
        let placement = (cell_index < cell_end)
            .then(|| table.grid.cells.get(cell_index))
            .flatten()
            .filter(|placement| placement.node == node);
        let (column, column_span) = placement.map_or((fallback_column, 1), |placement| {
            (placement.column_start, placement.column_span)
        });
        self.table_rows[row_index].next_column = column.saturating_add(column_span);
        let x = table.content_start_x + table.column_width * column as f32;
        let width = table.column_width * column_span as f32;
        (row_index, x, row_y, width)
    }

    fn finish_table_row(&mut self, boxes: &mut [BoxFragment]) {
        let Some(row) = self.table_rows.pop() else {
            return;
        };
        self.clear_text_boundary_tail();
        for box_index in self.table_cell_box_indices.drain(row.cell_box_start..) {
            if let Some(cell) = boxes.get_mut(box_index) {
                cell.rect.size.height = row.max_height;
            }
        }
        self.y = row.start_y + row.max_height;
        self.x = self.line_start_x;
    }

    fn break_line(
        &mut self,
        text_fragments: &mut [TextFragment],
        image_fragments: &mut [ImageFragment],
        boxes: &mut Vec<BoxFragment>,
        line_alignment: LineAlignment,
        cause: LineBreakCause,
    ) {
        let available_width = self.width - self.line_start_x;
        let mut line_width = self.x - self.line_start_x;
        let mut alignment_offset = 0.0;
        let justify_requested = match line_alignment {
            LineAlignment::Normal => self.text_align == TextAlign::Justify,
            LineAlignment::Last => self.text_align_last == TextAlignLast::Justify,
        };
        if justify_requested
            && self.text_justify_allowed
            && self.flex_containers.is_empty()
            && self.line_justify_eligible
            && !self.justify_opportunities.is_empty()
            && available_width.is_finite()
            && line_width.is_finite()
            && line_width > 0.0
            && line_width < available_width
        {
            let extra = available_width - line_width;
            self.distribute_justified_line(extra, text_fragments, image_fragments, boxes);
            line_width = available_width;
        }
        if available_width.is_finite()
            && line_width.is_finite()
            && line_width > 0.0
            && line_width <= available_width
        {
            let alignment = match line_alignment {
                LineAlignment::Normal => match self.text_align {
                    TextAlign::Justify
                        if self.text_justify_allowed && self.flex_containers.is_empty() =>
                    {
                        self.text_align_last_alignment()
                    }
                    TextAlign::Justify => TextAlign::Start,
                    alignment => alignment,
                },
                LineAlignment::Last => self.text_align_last_alignment(),
            };
            alignment_offset = match alignment {
                TextAlign::Left | TextAlign::Start => 0.0,
                TextAlign::Center => (available_width - line_width) * 0.5,
                TextAlign::Right | TextAlign::End => available_width - line_width,
                TextAlign::Justify => (available_width - line_width) * 0.5,
            };
            if alignment_offset > 0.0 {
                if let Some(start) = self.line_text_start {
                    for fragment in text_fragments.iter_mut().skip(start) {
                        fragment.rect.origin.x += alignment_offset;
                    }
                }
                if let Some(start) = self.line_image_start {
                    for fragment in image_fragments.iter_mut().skip(start) {
                        fragment.rect.origin.x += alignment_offset;
                    }
                }
                if let Some(start) = self.line_box_start {
                    for fragment in boxes.iter_mut().skip(start) {
                        fragment.rect.origin.x += alignment_offset;
                    }
                }
            }
        }
        for index in 0..self.inline_boxes.len() {
            let context = self.inline_boxes[index];
            if context.has_content {
                self.append_inline_fragment(context, false, alignment_offset, boxes);
                let context = &mut self.inline_boxes[index];
                context.fragment_origin_x = self.line_start_x;
                context.content_start_x = self.line_start_x;
                context.first_fragment = false;
                context.has_content = false;
                context.continues_after_break = true;
                context.box_index = None;
            }
        }
        if let Some(line_box) = self.line_box {
            let baseline_y = self.y + line_box.ascent;
            if let Some(start) = self.line_text_start {
                for fragment in text_fragments.iter_mut().skip(start) {
                    if fragment.baseline_follows_line {
                        fragment.rect.origin.y += baseline_y - fragment.baseline_y;
                        fragment.baseline_y = baseline_y;
                    }
                }
            }
        }
        let line_height = self
            .line_box
            .map_or(self.line_height, |line_box| line_box.height().max(0.0));
        for alignment in &self.inline_image_alignments {
            let outer_y = match alignment.vertical_align {
                VerticalAlign::Baseline => {
                    self.y + self.line_box.map_or(0.0, |line_box| line_box.ascent)
                        - alignment.outer_height
                }
                VerticalAlign::Top => self.y,
                VerticalAlign::Bottom => self.y + line_height - alignment.outer_height,
            };
            if let Some(image_index) = alignment.image_index {
                if let Some(image) = image_fragments.get_mut(image_index) {
                    image.rect.origin.y = outer_y + alignment.content_top_inset;
                }
            }
            if let (Some(text_index), Some(text_top_offset), Some(baseline_offset)) = (
                alignment.text_index,
                alignment.text_top_from_outer_top,
                alignment.text_baseline_from_outer_top,
            ) {
                if let Some(fragment) = text_fragments.get_mut(text_index) {
                    let baseline_y = outer_y + baseline_offset;
                    let text_top_y = outer_y + text_top_offset;
                    let clip_top_y = outer_y + alignment.content_top_inset;
                    if !outer_y.is_finite()
                        || !baseline_y.is_finite()
                        || !text_top_y.is_finite()
                        || !(text_top_y + fragment.rect.size.height).is_finite()
                        || !clip_top_y.is_finite()
                    {
                        self.invalid_text_metrics = true;
                    }
                    fragment.baseline_y = baseline_y;
                    fragment.rect.origin.y = text_top_y;
                    if let Some(clip_rect) = &mut fragment.clip_rect {
                        clip_rect.origin.y = clip_top_y;
                    }
                }
            }
            if let Some(box_index) = alignment.box_index {
                if let Some(box_fragment) = boxes.get_mut(box_index) {
                    box_fragment.rect.origin.y = outer_y + self.output_offset_y;
                }
            }
        }
        if let Some(context) = self
            .blocks
            .last_mut()
            .filter(|context| context.tracks_horizontal_extent)
        {
            let content_right = self.x + alignment_offset;
            if content_right.is_finite() {
                context.content_right = context.content_right.max(content_right);
            }
        }
        self.inline_image_alignments.clear();
        if self.output_offset_x != 0.0 || self.output_offset_y != 0.0 {
            if let Some(start) = self.line_text_start {
                offset_text_fragments(
                    &mut text_fragments[start..],
                    self.output_offset_x,
                    self.output_offset_y,
                );
            }
            if let Some(start) = self.line_image_start {
                for fragment in &mut image_fragments[start..] {
                    offset_rect(
                        &mut fragment.rect,
                        self.output_offset_x,
                        self.output_offset_y,
                    );
                }
            }
        }
        if self.x > self.line_start_x || self.line_height > 0.0 {
            self.y += self.line_height;
        }
        if let Some(start_x) = self.first_line_unindented_start_x.take() {
            self.line_start_x = start_x;
        }
        self.x = self.line_start_x;
        self.line_height = 0.0;
        self.line_box = None;
        self.line_text_start = None;
        self.line_image_start = None;
        self.line_box_start = None;
        self.pending_space = false;
        self.pending_space_width = None;
        self.pending_space_justify_allowed = false;
        self.clear_text_boundary_tail();
        self.justify_opportunities.clear();
        self.line_justify_eligible = true;
        let next_line_indent = self.text_indent_after_break(cause);
        if next_line_indent != 0.0 && self.indent_first_formatted_line(next_line_indent).is_err() {
            self.invalid_text_metrics = true;
        }
        for index in 0..self.inline_boxes.len() {
            let mut context = self.inline_boxes[index];
            if context.continues_after_break {
                context.continues_after_break = false;
                context.box_index = self.reserve_inline_fragment(context, boxes);
                self.inline_boxes[index] = context;
            } else if !context.has_content {
                let [_, _, _, border_left] = context.border.used_widths();
                let left_advance = if context.first_fragment {
                    context.margin_left + border_left + context.padding_left
                } else {
                    0.0
                };
                let left_margin = if context.first_fragment {
                    context.margin_left
                } else {
                    0.0
                };
                context.fragment_origin_x = self.x + left_margin;
                self.x += left_advance;
                context.content_start_x = self.x;
                if let Some(box_index) = context.box_index {
                    if let Some(fragment) = boxes.get_mut(box_index) {
                        fragment.rect.origin = Point::new(
                            context.fragment_origin_x + self.output_offset_x,
                            self.output_offset_y,
                        );
                    }
                }
                self.inline_boxes[index] = context;
            }
        }
    }

    fn baseline_y(&self) -> f32 {
        self.y + self.line_box.map_or(0.0, |line_box| line_box.ascent)
    }

    fn include_inline(
        &mut self,
        metrics: InlineMetrics,
        text_fragment_count: usize,
        image_fragment_count: usize,
    ) {
        let Some(ascent) = metrics.layout_ascent() else {
            return;
        };
        let Some(descent) = metrics.layout_descent() else {
            return;
        };

        let mut line_box = self.line_box.unwrap_or(LineBoxMetrics { ascent, descent });
        if self.line_box.is_some() {
            line_box.ascent = line_box.ascent.max(ascent);
            line_box.descent = line_box.descent.max(descent);
        }
        self.line_box = Some(line_box);
        self.line_height = self.line_height.max(line_box.height().max(0.0));

        self.line_text_start.get_or_insert(text_fragment_count);
        self.line_image_start.get_or_insert(image_fragment_count);
    }

    fn indent(&mut self, amount: f32) {
        self.line_start_x = (self.line_start_x + amount).min(self.width);
        self.x = self.line_start_x;
    }

    fn enter_position(
        &mut self,
        position: Position,
        relative_offset_x: f32,
        relative_offset_y: f32,
    ) -> (f32, f32) {
        let previous = (self.output_offset_x, self.output_offset_y);
        if position == Position::Relative {
            self.output_offset_x = offset_coordinate(self.output_offset_x, relative_offset_x);
            self.output_offset_y = offset_coordinate(self.output_offset_y, relative_offset_y);
        }
        previous
    }

    fn begin_block(
        &mut self,
        margin_top: f32,
        can_collapse_top: bool,
        boxes: &mut [BoxFragment],
    ) -> (MarginStrut, bool, f32) {
        let mut top_strut = MarginStrut::from_margin(margin_top);
        if let Some((depth, pending)) = self.pending_block_margin.take() {
            if depth == self.block_depth {
                top_strut = top_strut.merge(pending);
            } else {
                self.y += pending.resolve();
            }
        }

        let parent_can_collapse = self.blocks.last().is_some_and(|parent| {
            parent.allows_margin_collapse
                && !parent.has_in_flow_content
                && parent.padding_top == 0.0
                && parent.border_top == 0.0
                && can_collapse_top
        });
        if parent_can_collapse {
            self.merge_open_top_chain(top_strut, boxes);
            let inherited = self.blocks.last().unwrap().top_strut;
            return (inherited, true, self.y);
        }

        self.y += top_strut.resolve();
        (top_strut, false, self.y)
    }

    fn merge_open_top_chain(&mut self, contribution: MarginStrut, boxes: &mut [BoxFragment]) {
        let Some(mut index) = self.blocks.len().checked_sub(1) else {
            return;
        };
        let first_index = index;
        let mut first_delta = 0.0;
        loop {
            let context = &mut self.blocks[index];
            let previous = context.top_strut;
            context.top_strut = context.top_strut.merge(contribution);
            let delta = context.top_strut.resolve() - previous.resolve();
            if index == first_index {
                first_delta = delta;
            }
            context.start_y += delta;
            context.content_start_y += delta;
            if let Some(box_index) = context.box_index {
                boxes[box_index].rect.origin.y += delta;
            }
            if !context.top_collapsed_with_parent || index == 0 {
                break;
            }
            index -= 1;
        }
        self.y += first_delta;
    }

    fn set_block_margin_bottom(&mut self, margin_bottom: MarginStrut) {
        self.pending_block_margin = Some((self.block_depth, margin_bottom));
    }

    fn indent_first_formatted_line(&mut self, indent: f32) -> Result<(), LayoutError> {
        if indent == 0.0 {
            return Ok(());
        }
        let indented_start_x = self.line_start_x + indent;
        if !indented_start_x.is_finite() {
            return Err(LayoutError::InvalidTextMetrics);
        }
        self.first_line_unindented_start_x = Some(self.line_start_x);
        self.line_start_x = indented_start_x;
        self.x = indented_start_x;
        Ok(())
    }

    fn active_text_indent(&self) -> (f32, bool, bool) {
        self.blocks.last().map_or((0.0, false, false), |context| {
            (
                context.text_indent,
                context.text_indent_each_line,
                context.text_indent_hanging,
            )
        })
    }

    fn text_indent_after_break(&self, cause: LineBreakCause) -> f32 {
        let Some(context) = self.blocks.last() else {
            return 0.0;
        };
        match (
            cause,
            context.text_indent_hanging,
            context.text_indent_each_line,
        ) {
            (LineBreakCause::SoftWrap, true, _) => context.text_indent,
            (LineBreakCause::Forced, true, false) | (LineBreakCause::Forced, false, true) => {
                context.text_indent
            }
            _ => 0.0,
        }
    }

    fn mark_inline_content(&mut self) {
        self.mark_block_content();
        self.mark_inline_box_content();
    }

    fn mark_block_content(&mut self) {
        if let Some(block) = self.blocks.last_mut() {
            block.has_in_flow_content = true;
            block.last_child_is_block = false;
        }
    }

    fn mark_inline_box_content(&mut self) {
        for inline_box in &mut self.inline_boxes {
            inline_box.has_content = true;
        }
    }

    fn begin_inline(
        &mut self,
        node: NodeId,
        resolved_style: ResolvedInlineStyle,
        measurer: &dyn TextMeasurer,
        text: &mut [TextFragment],
        images: &mut [ImageFragment],
        boxes: &mut Vec<BoxFragment>,
    ) -> Result<(), LayoutError> {
        let ResolvedInlineStyle {
            computed: style,
            full_width_transform,
        } = resolved_style;
        let mut consumed_space = false;
        let mut consumed_space_justify_allowed = false;
        if self.pending_space {
            if self.x > self.line_start_x {
                let space_width = pending_collapsed_space_width(
                    self.pending_space_width,
                    measurer,
                    style.font_size,
                    style.font_weight,
                    style.italic,
                    style.word_spacing,
                    full_width_transform,
                )?;
                self.x += space_width;
                consumed_space = true;
                consumed_space_justify_allowed = self.pending_space_justify_allowed;
            }
            self.pending_space = false;
            self.pending_space_width = None;
            self.pending_space_justify_allowed = false;
        }

        let [_, _, _, border_left] = style.border.used_widths();
        let left_advance = style.margin_left + border_left + style.padding_left;
        if self.x > self.line_start_x && self.x + left_advance > self.width {
            self.break_line(
                text,
                images,
                boxes,
                LineAlignment::Normal,
                LineBreakCause::SoftWrap,
            );
        } else if consumed_space {
            self.note_justify_opportunity(consumed_space_justify_allowed);
        }

        let fragment_origin_x = self.x + style.margin_left;
        self.x += left_advance;
        self.inline_boxes.push(InlineBoxContext {
            node,
            background: style.background,
            background_clip: style.background_clip,
            border: style.border,
            outline: style.outline,
            cursor: style.cursor,
            pointer_events: style.pointer_events,
            padding_top: style.padding_top,
            padding_right: style.padding_right,
            padding_bottom: style.padding_bottom,
            padding_left: style.padding_left,
            margin_left: style.margin_left,
            margin_right: style.margin_right,
            fragment_origin_x,
            content_start_x: self.x,
            first_fragment: true,
            has_content: false,
            continues_after_break: false,
            box_index: None,
        });
        let index = self.inline_boxes.len() - 1;
        self.inline_boxes[index].box_index =
            self.reserve_inline_fragment(self.inline_boxes[index], boxes);
        self.peak_inline_box_context_capacity_bytes =
            self.peak_inline_box_context_capacity_bytes.max(
                self.inline_boxes
                    .capacity()
                    .saturating_mul(std::mem::size_of::<InlineBoxContext>()),
            );
        Ok(())
    }

    fn finish_inline(&mut self, boxes: &mut [BoxFragment]) {
        let Some(context) = self.inline_boxes.pop() else {
            return;
        };
        if context.has_content {
            self.append_inline_fragment(context, true, 0.0, boxes);
        }
        self.x += context.right_edge_advance();
    }

    fn note_justify_opportunity(&mut self, space_justify_allowed: bool) {
        if space_justify_allowed
            && (self.text_align == TextAlign::Justify
                || self.text_align_last == TextAlignLast::Justify)
            && self.text_justify_allowed
            && self.flex_containers.is_empty()
            && self.line_justify_eligible
        {
            self.justify_opportunities.push(JustificationOpportunity {
                position: self.x,
                kind: JustificationOpportunityKind::WordSpace,
            });
            self.record_justify_opportunity_capacity();
        }
    }

    fn note_inter_character_opportunities(
        &mut self,
        shaped: Option<&ShapedText>,
        text: &str,
        origin_x: f32,
    ) {
        let Some(shaped) = shaped else {
            return;
        };
        let Some(run) = shaped.runs.first().filter(|_| shaped.runs.len() == 1) else {
            return;
        };
        if run.direction != TextDirection::LeftToRight || !shaped_ranges_are_valid(shaped, text) {
            return;
        }
        if !origin_x.is_finite() {
            return;
        }

        let opportunity_start = self.justify_opportunities.len();
        let mut glyph_index = 0;
        let mut source_offset = 0usize;
        let mut cursor_x = origin_x;
        let mut previous_cluster = false;
        while glyph_index < run.glyphs.len() {
            let cluster = run.glyphs[glyph_index].cluster;
            let cluster_start = cluster.start as usize;
            let Some(cluster_end) = cluster_start.checked_add(cluster.len as usize) else {
                self.discard_inter_character_opportunities(opportunity_start);
                return;
            };
            if cluster.len == 0 || cluster_start != source_offset {
                self.discard_inter_character_opportunities(opportunity_start);
                return;
            }

            let mut cluster_advance = 0.0;
            while glyph_index < run.glyphs.len() && run.glyphs[glyph_index].cluster == cluster {
                let advance = run.glyphs[glyph_index].x_advance.abs();
                cluster_advance += advance;
                glyph_index += 1;
            }
            if !cluster_advance.is_finite()
                || cluster_advance <= 0.0
                || text.get(cluster_start..cluster_end).is_none()
            {
                self.discard_inter_character_opportunities(opportunity_start);
                return;
            }

            let mut grapheme_end = cluster_start;
            while grapheme_end < cluster_end {
                let Some(grapheme) = text[grapheme_end..].graphemes(true).next() else {
                    self.discard_inter_character_opportunities(opportunity_start);
                    return;
                };
                if is_zero_width_formatting_text(grapheme) {
                    self.discard_inter_character_opportunities(opportunity_start);
                    return;
                }
                grapheme_end += grapheme.len();
                if grapheme_end > cluster_end {
                    self.discard_inter_character_opportunities(opportunity_start);
                    return;
                }
            }
            if grapheme_end != cluster_end {
                self.discard_inter_character_opportunities(opportunity_start);
                return;
            }

            if previous_cluster {
                self.justify_opportunities.push(JustificationOpportunity {
                    position: cursor_x,
                    kind: JustificationOpportunityKind::CharacterBoundary,
                });
            }
            cursor_x += cluster_advance;
            if !cursor_x.is_finite() {
                self.discard_inter_character_opportunities(opportunity_start);
                return;
            }
            source_offset = cluster_end;
            previous_cluster = true;
        }
        if !previous_cluster || source_offset != text.len() {
            self.discard_inter_character_opportunities(opportunity_start);
            return;
        }
        self.record_justify_opportunity_capacity();
    }

    fn discard_inter_character_opportunities(&mut self, start: usize) {
        self.justify_opportunities.truncate(start);
        self.record_justify_opportunity_capacity();
    }

    fn record_justify_opportunity_capacity(&mut self) {
        self.peak_justify_opportunity_capacity_bytes =
            self.peak_justify_opportunity_capacity_bytes.max(
                self.justify_opportunities
                    .capacity()
                    .saturating_mul(std::mem::size_of::<JustificationOpportunity>()),
            );
    }

    fn distribute_justified_line(
        &mut self,
        extra: f32,
        text_fragments: &mut [TextFragment],
        image_fragments: &mut [ImageFragment],
        boxes: &mut [BoxFragment],
    ) {
        let opportunity_count = self.justify_opportunities.len();
        let shared_extra = extra / opportunity_count as f32;
        if let Some(start) = self.line_text_start {
            for fragment in text_fragments.iter_mut().skip(start) {
                let origin_x = fragment.rect.origin.x;
                let right_x = origin_x + fragment.rect.size.width;
                let character_opportunity_start = self
                    .justify_opportunities
                    .partition_point(|opportunity| opportunity.position <= origin_x);
                let character_opportunity_end = self
                    .justify_opportunities
                    .partition_point(|opportunity| opportunity.position < right_x);
                let character_opportunity_count = self.justify_opportunities
                    [character_opportunity_start..character_opportunity_end]
                    .iter()
                    .filter(|opportunity| {
                        opportunity.kind == JustificationOpportunityKind::CharacterBoundary
                    })
                    .count();
                fragment.rect.origin.x += Self::justification_offset(
                    &self.justify_opportunities,
                    origin_x,
                    shared_extra,
                    extra,
                );
                if character_opportunity_count > 0 {
                    fragment.rect.size.width += shared_extra * character_opportunity_count as f32;
                    fragment.letter_spacing += shared_extra;
                }
            }
        }
        if let Some(start) = self.line_image_start {
            for fragment in image_fragments.iter_mut().skip(start) {
                fragment.rect.origin.x += Self::justification_offset(
                    &self.justify_opportunities,
                    fragment.rect.origin.x,
                    shared_extra,
                    extra,
                );
            }
        }
        if let Some(start) = self.line_box_start {
            for fragment in boxes.iter_mut().skip(start) {
                let left = fragment.rect.origin.x - self.output_offset_x;
                let right = left + fragment.rect.size.width;
                let left_offset = Self::justification_offset(
                    &self.justify_opportunities,
                    left,
                    shared_extra,
                    extra,
                );
                let right_offset = Self::justification_offset(
                    &self.justify_opportunities,
                    right,
                    shared_extra,
                    extra,
                );
                fragment.rect.origin.x += left_offset;
                fragment.rect.size.width += right_offset - left_offset;
            }
        }
        for context in &mut self.inline_boxes {
            context.fragment_origin_x += Self::justification_offset(
                &self.justify_opportunities,
                context.fragment_origin_x,
                shared_extra,
                extra,
            );
            context.content_start_x += Self::justification_offset(
                &self.justify_opportunities,
                context.content_start_x,
                shared_extra,
                extra,
            );
        }
        self.x += extra;
    }

    fn justification_offset(
        opportunities: &[JustificationOpportunity],
        x: f32,
        shared_extra: f32,
        extra: f32,
    ) -> f32 {
        let opportunities_before =
            opportunities.partition_point(|opportunity| opportunity.position <= x);
        if opportunities_before == opportunities.len() {
            extra
        } else {
            shared_extra * opportunities_before as f32
        }
    }

    fn text_align_last_alignment(&self) -> TextAlign {
        match self.text_align_last {
            TextAlignLast::Auto => match self.text_align {
                TextAlign::Justify => TextAlign::Start,
                alignment => alignment,
            },
            TextAlignLast::Left => TextAlign::Left,
            TextAlignLast::Center => TextAlign::Center,
            TextAlignLast::Right => TextAlign::Right,
            TextAlignLast::Start => TextAlign::Start,
            TextAlignLast::End => TextAlign::End,
            TextAlignLast::Justify => TextAlign::Justify,
        }
    }

    fn reserve_inline_fragment(
        &mut self,
        context: InlineBoxContext,
        boxes: &mut Vec<BoxFragment>,
    ) -> Option<usize> {
        let [border_top, border_right, border_bottom, border_left] = context.border.used_widths();
        let border_left = if context.first_fragment {
            border_left
        } else {
            0.0
        };
        if context.background.a == 0
            && !context.outline.is_painted()
            && border_top == 0.0
            && border_right == 0.0
            && border_bottom == 0.0
            && border_left == 0.0
        {
            return None;
        }

        let mut border = context.border;
        border.widths = [border_top, 0.0, border_bottom, border_left];
        let rect = Rect::new(
            context.fragment_origin_x + self.output_offset_x,
            self.output_offset_y,
            0.0,
            0.0,
        );
        let box_index = boxes.len();
        self.line_box_start.get_or_insert(box_index);
        boxes.push(BoxFragment {
            node: context.node,
            rect,
            background: context.background,
            background_clip: context.background_clip,
            background_clip_padding: None,
            border,
            outline: context.outline,
            border_radii: [CornerRadius::default(); 4],
            border_radius_corners: inline_fragment_corner_mask(context.first_fragment, false),
            cursor: context.cursor,
            pointer_events: context.pointer_events,
        });
        Some(box_index)
    }

    fn append_inline_fragment(
        &mut self,
        context: InlineBoxContext,
        include_right_edge: bool,
        align_offset_x: f32,
        boxes: &mut [BoxFragment],
    ) {
        let [border_top, border_right, border_bottom, border_left] = context.border.used_widths();
        let left_border = if context.first_fragment {
            border_left
        } else {
            0.0
        };
        let left_padding = if context.first_fragment {
            context.padding_left
        } else {
            0.0
        };
        let right_border = if include_right_edge {
            border_right
        } else {
            0.0
        };
        let right_padding = if include_right_edge {
            context.padding_right
        } else {
            0.0
        };
        let content_width = (self.x - context.content_start_x).max(0.0);
        let line_height = self.line_height.max(
            self.line_box
                .map_or(0.0, |line_box| line_box.height().max(0.0)),
        );
        let rect = Rect::new(
            context.fragment_origin_x + align_offset_x,
            self.y - border_top - context.padding_top,
            left_border + left_padding + content_width + right_padding + right_border,
            line_height + border_top + context.padding_top + border_bottom + context.padding_bottom,
        );
        let Some(box_index) = context.box_index else {
            return;
        };

        let mut border = context.border;
        border.widths = [border_top, right_border, border_bottom, left_border];
        let mut rect = rect;
        offset_rect(&mut rect, self.output_offset_x, self.output_offset_y);
        if let Some(fragment) = boxes.get_mut(box_index) {
            fragment.rect = rect;
            fragment.background = context.background;
            fragment.background_clip = context.background_clip;
            fragment.border = border;
            fragment.border_radius_corners =
                inline_fragment_corner_mask(context.first_fragment, include_right_edge);
        }
    }

    fn finish_block(
        &mut self,
        boxes: &mut Vec<BoxFragment>,
        text: &mut [TextFragment],
        images: &mut [ImageFragment],
    ) -> (f32, f32, f32, f32) {
        self.break_line(
            text,
            images,
            boxes,
            LineAlignment::Last,
            LineBreakCause::Boundary,
        );
        let context = *self
            .blocks
            .last()
            .expect("block exit must match block entry");
        let child_bottom = match self.pending_block_margin.take() {
            Some((depth, margin)) if depth == self.block_depth => Some(margin),
            Some((_, margin)) => {
                self.y += margin.resolve();
                None
            }
            None => None,
        };

        let empty_collapses_through = context.allows_margin_collapse
            && !context.has_in_flow_content
            && context.padding_top == 0.0
            && context.padding_bottom == 0.0
            && context.border_top == 0.0
            && context.border_bottom == 0.0
            && context.min_height == 0.0
            && context.specified_height.is_none_or(|height| height == 0.0);

        if empty_collapses_through {
            let mut contribution = context.margin_bottom;
            if let Some(child_bottom) = child_bottom {
                contribution = contribution.merge(child_bottom);
            }
            if context.top_collapsed_with_parent {
                self.merge_open_top_chain(contribution, boxes);
            } else {
                self.y -= context.top_strut.resolve();
                let collapsed = context.top_strut.merge(contribution);
                if let Some(box_index) = context.box_index {
                    boxes[box_index].rect.size.height = 0.0;
                }
                self.pop_block(context, true, None);
                self.set_block_margin_bottom(collapsed);
                return (
                    0.0,
                    0.0,
                    context.used_content_width,
                    context.used_content_width,
                );
            }
            if let Some(box_index) = context.box_index {
                boxes[box_index].rect.size.height = 0.0;
            }
            self.pop_block(context, true, None);
            return (
                0.0,
                0.0,
                context.used_content_width,
                context.used_content_width,
            );
        }

        let bottom_strut = if context.allows_margin_collapse
            && context.specified_height.is_none()
            && context.min_height == 0.0
            && context.padding_bottom == 0.0
            && context.border_bottom == 0.0
            && context.last_child_is_block
        {
            child_bottom.map_or(context.margin_bottom, |child| {
                child.merge(context.margin_bottom)
            })
        } else {
            if let Some(child_bottom) = child_bottom {
                self.y += child_bottom.resolve();
            }
            context.margin_bottom
        };

        let content_height = (self.y - context.content_start_y).max(0.0);
        let content_width = (context.content_right - context.content_start_x)
            .max(context.used_content_width)
            .max(0.0);
        let tentative_height = context.specified_height.unwrap_or(content_height);
        let used_height =
            constrain_dimension(tentative_height, context.min_height, context.max_height);
        let out_of_flow_scroll_bottom = matches!(context.role, BlockRole::Absolute { .. })
            .then(|| {
                let content_bottom = context.content_start_y
                    + content_height.max(used_height)
                    + context.padding_bottom
                    + context.border_bottom;
                if context.clips_overflow_y {
                    context.content_start_y
                        + used_height
                        + context.padding_bottom
                        + context.border_bottom
                } else {
                    content_bottom
                }
            })
            .filter(|bottom| bottom.is_finite());
        if matches!(context.role, BlockRole::Absolute { .. }) && out_of_flow_scroll_bottom.is_none()
        {
            self.invalid_text_metrics = true;
        }
        let content_bottom = context.content_start_y + used_height;
        if self.y > content_bottom && self.active_y_clip_count == 0 {
            self.overflow_bottom = Some(
                self.overflow_bottom
                    .map_or(self.y, |bottom| bottom.max(self.y)),
            );
        }
        self.y = content_bottom;
        self.y += context.padding_bottom;
        self.y += context.border_bottom;
        if let Some(box_index) = context.box_index {
            boxes[box_index].rect.size.height = (self.y - context.start_y).max(0.0);
        }
        self.pop_block(context, false, out_of_flow_scroll_bottom);
        if out_of_flow_scroll_bottom.is_none() {
            self.set_block_margin_bottom(bottom_strut);
        }
        (
            content_height,
            used_height,
            content_width,
            context.used_content_width,
        )
    }

    fn pop_block(
        &mut self,
        context: BlockContext,
        collapsed_empty: bool,
        out_of_flow_scroll_bottom: Option<f32>,
    ) {
        let out_of_flow_restore = match context.role {
            BlockRole::Absolute {
                previous_y,
                previous_pending_block_margin,
            } => Some((previous_y, previous_pending_block_margin, None)),
            BlockRole::Fixed {
                previous_y,
                previous_pending_block_margin,
                previous_overflow_bottom,
            } => Some((
                previous_y,
                previous_pending_block_margin,
                Some(previous_overflow_bottom),
            )),
            _ => None,
        };
        match context.role {
            BlockRole::Normal => {}
            BlockRole::Table => {
                if let Some(table) = self.tables.pop() {
                    self.active_table_grid_capacity_bytes = self
                        .active_table_grid_capacity_bytes
                        .saturating_sub(table.retained_capacity_bytes);
                }
            }
            BlockRole::TableCell(row_index) => {
                let cell_height = (self.y - context.start_y).max(0.0);
                if let Some(row) = self.table_rows.get_mut(row_index) {
                    row.max_height = row.max_height.max(cell_height);
                    if let Some(box_index) = context.box_index {
                        self.table_cell_box_indices.push(box_index);
                    }
                    self.y = row.start_y;
                }
            }
            BlockRole::Absolute { .. } | BlockRole::Fixed { .. } => {}
        }
        self.blocks.pop();
        self.block_depth = self.block_depth.saturating_sub(1);
        self.active_block_scroll_port_count = self
            .active_block_scroll_port_count
            .saturating_sub(usize::from(context.is_block_scroll_port));
        self.active_y_clip_count = self
            .active_y_clip_count
            .saturating_sub(usize::from(context.clips_overflow_y));
        self.width = context.previous_width;
        self.line_start_x = context.previous_line_start_x;
        self.text_align = context.previous_text_align;
        self.text_align_last = context.previous_text_align_last;
        self.text_justify_allowed = context.previous_text_justify_allowed;
        self.tab_stop_font = context.previous_tab_stop_font;
        self.output_offset_x = context.previous_output_offset_x;
        self.output_offset_y = context.previous_output_offset_y;
        if let Some((previous_y, previous_pending_block_margin, previous_overflow_bottom)) =
            out_of_flow_restore
        {
            self.y = previous_y;
            self.pending_block_margin =
                previous_pending_block_margin.map(|margin| (self.block_depth, margin));
            if let Some(previous_overflow_bottom) = previous_overflow_bottom {
                self.overflow_bottom = previous_overflow_bottom;
            }
        }
        self.x = context.previous_line_start_x;
        if let Some(parent) = self.blocks.last_mut() {
            if out_of_flow_restore.is_none() {
                parent.has_in_flow_content |= !collapsed_empty;
                parent.last_child_is_block = true;
            }
            if parent.tracks_horizontal_extent
                && context.tracks_horizontal_extent
                && !matches!(context.role, BlockRole::Fixed { .. })
            {
                let child_right = if context.clips_overflow_x {
                    context.border_right_x
                } else {
                    context.content_right.max(context.border_right_x)
                };
                parent.content_right = parent.content_right.max(child_right);
            }
        }
        if let Some(positioned_bottom) = out_of_flow_scroll_bottom {
            if self.active_block_scroll_port_count > 0 {
                for ancestor in self.blocks.iter_mut().rev() {
                    if ancestor.is_block_scroll_port {
                        ancestor.positioned_scroll_bottom = Some(
                            ancestor
                                .positioned_scroll_bottom
                                .map_or(positioned_bottom, |bottom| bottom.max(positioned_bottom)),
                        );
                    }
                    if ancestor.clips_overflow_y {
                        break;
                    }
                }
            }
        }
    }

    fn flush_pending_margin(&mut self) {
        if let Some((_, margin)) = self.pending_block_margin.take() {
            self.y += margin.resolve();
        }
    }
}

fn offset_rect(rect: &mut Rect, x: f32, y: f32) {
    rect.origin.x = offset_coordinate(rect.origin.x, x);
    rect.origin.y = offset_coordinate(rect.origin.y, y);
}

fn offset_text_fragments(fragments: &mut [TextFragment], x: f32, y: f32) {
    for fragment in fragments {
        offset_rect(&mut fragment.rect, x, y);
        if let Some(clip_rect) = &mut fragment.clip_rect {
            offset_rect(clip_rect, x, y);
        }
        fragment.baseline_y = offset_coordinate(fragment.baseline_y, y);
    }
}

fn offset_coordinate(coordinate: f32, offset: f32) -> f32 {
    let translated = coordinate + offset;
    if translated.is_finite() {
        translated
    } else {
        coordinate
    }
}

fn nearest_table(document: &Document, node: NodeId) -> Option<NodeId> {
    let mut ancestor = document.node(node).and_then(|node| node.parent());
    while let Some(node_id) = ancestor {
        let node = document.node(node_id)?;
        if matches!(node.kind(), NodeKind::Element(element) if element.tag_name.as_ref() == "table")
        {
            return Some(node_id);
        }
        ancestor = node.parent();
    }
    None
}

const MAX_TABLE_CELL_COLUMN_SPAN: usize = 1000;

fn table_cell_column_span(element: &acro_dom::ElementData) -> usize {
    let Some(value) = image_attribute(element, "colspan") else {
        return 1;
    };
    let bytes = value.as_bytes();
    let mut position = 0;
    while bytes.get(position).is_some_and(u8::is_ascii_whitespace) {
        position += 1;
    }
    if bytes.get(position) == Some(&b'-') {
        return 1;
    }
    if bytes.get(position) == Some(&b'+') {
        position += 1;
    }

    let digit_start = position;
    let mut span = 0_usize;
    while let Some(digit @ b'0'..=b'9') = bytes.get(position).copied() {
        span = span
            .saturating_mul(10)
            .saturating_add(usize::from(digit - b'0'))
            .min(MAX_TABLE_CELL_COLUMN_SPAN);
        position += 1;
    }
    if position == digit_start {
        return 1;
    }
    span.max(1)
}

fn build_table_grid(document: &Document, styles: &StyleTree, table: NodeId) -> TableGrid {
    let mut grid = TableGrid::default();
    let Some(table_node) = document.node(table) else {
        return grid;
    };
    let mut current = table_node.first_child();
    while let Some(node_id) = current {
        let Some(node) = document.node(node_id) else {
            break;
        };
        let is_hidden = styles.get(node_id).display == Display::None;
        match node.kind() {
            NodeKind::Element(element) if is_hidden || element.tag_name.as_ref() == "table" => {
                current = next_after_subtree(document, node_id, table);
            }
            NodeKind::Element(element) if element.tag_name.as_ref() == "tr" => {
                let cell_start = grid.cells.len();
                let mut column_start = 0_usize;
                for child in document.children(node_id) {
                    if styles.get(child).display == Display::None {
                        continue;
                    }
                    let Some(NodeKind::Element(cell)) =
                        document.node(child).map(|node| node.kind())
                    else {
                        continue;
                    };
                    if !matches!(cell.tag_name.as_ref(), "td" | "th") {
                        continue;
                    }
                    let column_span = table_cell_column_span(cell);
                    grid.cells.push(TableGridCell {
                        node: child,
                        column_start,
                        column_span,
                    });
                    column_start = column_start.saturating_add(column_span);
                }
                grid.column_count = grid.column_count.max(column_start);
                grid.rows.push(TableGridRow {
                    cell_start,
                    cell_end: grid.cells.len(),
                });
                current = next_after_subtree(document, node_id, table);
            }
            _ if node.first_child().is_some() => current = node.first_child(),
            _ => current = next_after_subtree(document, node_id, table),
        }
    }
    grid
}

fn next_after_subtree(document: &Document, descendant: NodeId, root: NodeId) -> Option<NodeId> {
    let mut current = descendant;
    loop {
        let node = document.node(current)?;
        if let Some(sibling) = node.next_sibling() {
            return Some(sibling);
        }
        let parent = node.parent()?;
        if parent == root {
            return None;
        }
        current = parent;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    use super::MarginStrut;
    use acro_dom::{Document, NodeKind, TextInputCaretMove};
    use acro_foundation::NodeId;
    use acro_geometry::{ClipAxes, CornerMask, CornerRadius, Point, Rect, Size};
    use acro_html::parse;
    use acro_style::{
        AlignSelf, Color, Display, FlexDirection, FlexWrap, JustifyContent, LengthPercentage,
        MediaViewport, Position, StyleInteractionState, TextAlign, TextAlignLast,
        TextDecorationLine, TextJustify, WhiteSpace, compute_styles,
        compute_styles_with_interaction_state, compute_styles_with_linked_stylesheets_for_viewport,
    };
    use acro_text::{
        FontFaceId, MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION, ShapedClusterMetric, ShapedGlyph,
        ShapedRun, ShapedText, TextDirection, TextRange, TextResourcesBuilder,
    };
    use unicode_bidi::BidiInfo;
    use unicode_segmentation::UnicodeSegmentation;

    use super::{
        ClipContextCursor, InlineMetrics, LayoutError, LayoutOutput, LineBreakContext,
        MAX_CLIP_CONTEXT_DEPTH, PaintItemKind, TextMeasurer, collect_cluster_metrics,
        collect_logical_visual_runs, constrain_replaced_intrinsic_size, is_collapsible_whitespace,
        layout_document, layout_document_with_images, layout_document_with_tab_refinement_limit,
        line_box_metrics, normalize_planner_whitespace, plan_layout_text_lines,
        plan_text_lines_without_soft_wrap, refresh_planned_tab_advances, same_inline_position,
    };
    use acro_image::ImageResourcesBuilder;

    #[test]
    fn inline_position_comparison_rejects_one_ulp_rounding_difference() {
        let coordinate = 24.0f32;
        let next_coordinate = f32::from_bits(coordinate.to_bits() + 1);

        assert_eq!(next_coordinate.to_bits(), coordinate.to_bits() + 1);
        assert!(same_inline_position(coordinate, coordinate));
        assert!(!same_inline_position(coordinate, next_coordinate));
        assert!(same_inline_position(0.0, -0.0));
    }

    fn node_with_id(document: &acro_dom::Document, id: &str) -> NodeId {
        document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
            })
            .unwrap_or_else(|| panic!("missing node id {id}"))
    }

    fn rendered_text_resources(markup: &str) -> Vec<(String, String)> {
        let document = parse(markup).unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(160.0, 80.0), &FixedMeasurer).unwrap();
        layout
            .copy_text_nodes
            .iter()
            .map(|copy| {
                (
                    layout.text_sources.source(copy.source).unwrap().to_owned(),
                    layout
                        .text_sources
                        .rendered_source(copy.source)
                        .unwrap()
                        .to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn user_select_none_flows_to_text_and_explicit_text_reenables_descendants() {
        let document = parse(
            "<style>#root { user-select:none } #enabled { user-select:text }</style><main id='root'>blocked<span id='enabled'>enabled</span>blocked again<input id='field' value='editable'></main>",
        )
        .unwrap();
        let input = node_with_id(&document, "field");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let text_node = |target: &str| {
            document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(text)) if &**text == target)
                })
                .unwrap()
        };
        let selection_flags = |target: &str| {
            let node = text_node(target);
            let copy_node = layout
                .copy_text_nodes
                .iter()
                .find(|copy_node| copy_node.node == node)
                .unwrap();
            let fragment = layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap();
            (copy_node.selection_enabled, fragment.selection_enabled)
        };

        assert_eq!(selection_flags("blocked"), (false, false));
        assert_eq!(selection_flags("enabled"), (true, true));
        assert_eq!(selection_flags("blocked again"), (false, false));
        let input_fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input && !fragment.selectable)
            .unwrap();
        assert!(input_fragment.selection_enabled);
        assert_eq!(layout.text_input_hit_fragment.unwrap().node, input);
    }

    #[test]
    fn relative_font_size_reaches_text_layout_metrics() {
        let document = parse(
            "<style>#parent { font-size: 20px; } #child { font-size: 150%; }</style><div id='parent'><span id='child'>relative</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let text_node = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(text)) if &**text == "relative")
            })
            .unwrap();

        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == text_node)
            .unwrap();

        assert_eq!(fragment.font_size, 30.0);
        assert_eq!(fragment.rect.size.width, 120.0);
    }

    #[test]
    fn rem_font_size_reaches_text_layout_metrics() {
        let document = parse(
            "<html style='font-size:20px'><body><span style='font-size:1.5rem'>rem</span></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let text_node = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(text)) if &**text == "rem")
            })
            .unwrap();

        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == text_node)
            .unwrap();

        assert_eq!(fragment.font_size, 30.0);
        assert_eq!(fragment.rect.size.width, 45.0);
    }

    #[test]
    fn absolute_font_size_keyword_reaches_text_layout_metrics() {
        let document = parse("<span style='font-size:x-large'>absolute</span>").unwrap();
        let styles = compute_styles(&document);
        let text_node = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(text)) if &**text == "absolute")
            })
            .unwrap();

        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == text_node)
            .unwrap();

        assert_eq!(fragment.font_size, 24.0);
        assert_eq!(fragment.rect.size.width, 96.0);
    }

    #[test]
    fn font_size_css_wide_values_reach_text_layout_metrics() {
        let document = parse(
            "<div style='font-size:24px'><span style='font-size:initial'>reset</span><span style='font-size:inherit'>inherited</span><span style='font-size:unset'>unset</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();

        for (text, expected_size, expected_width) in [
            ("reset", 16.0, 40.0),
            ("inherited", 24.0, 108.0),
            ("unset", 24.0, 60.0),
        ] {
            let text_node = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(value)) if &**value == text)
                })
                .unwrap();
            let fragment = layout
                .text
                .iter()
                .find(|fragment| fragment.node == text_node)
                .unwrap();

            assert_eq!(fragment.font_size, expected_size, "{text}");
            assert_eq!(fragment.rect.size.width, expected_width, "{text}");
        }
    }

    #[test]
    fn absolute_font_size_length_unit_reaches_text_layout_metrics() {
        let document = parse("<span style='font-size:12pt'>absolute</span>").unwrap();
        let styles = compute_styles(&document);
        let text_node = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(text)) if &**text == "absolute")
            })
            .unwrap();

        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == text_node)
            .unwrap();

        assert_eq!(fragment.font_size, 16.0);
        assert_eq!(fragment.rect.size.width, 64.0);
    }

    #[test]
    fn relative_font_size_keywords_reach_text_layout_metrics() {
        let document = parse(
            "<span style='font-size:larger'>big</span><span style='font-size:smaller'>small</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let expected = [("big", 19.2, 28.8), ("small", 128.0 / 9.0, 320.0 / 9.0)];

        for (text, expected_size, expected_width) in expected {
            let text_node = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(value)) if &**value == text)
                })
                .unwrap();
            let fragment = layout
                .text
                .iter()
                .find(|fragment| fragment.node == text_node)
                .unwrap();

            assert!((fragment.font_size - expected_size).abs() < 0.0001);
            assert!((fragment.rect.size.width - expected_width).abs() < 0.0001);
        }
    }

    fn circular_radii(
        [top_left, top_right, bottom_right, bottom_left]: [f32; 4],
    ) -> [CornerRadius; 4] {
        [top_left, top_right, bottom_right, bottom_left]
            .map(|radius| CornerRadius::new(radius, radius))
    }

    #[test]
    fn pre_normalizes_referenced_carriage_returns_without_collapsing_spaces() {
        let mut normalized = String::new();
        normalize_planner_whitespace("a\r  \nb", WhiteSpace::Pre, &mut normalized);
        assert_eq!(normalized, "a   \nb");
    }

    #[test]
    fn single_line_flex_positions_fixed_items_and_centers_cross_axis() {
        let document = parse(
            "<div id='row' style='display:flex;width:100px;height:40px;justify-content:space-between;align-items:center'><div id='first' style='width:20px;height:10px;background-color:red'></div><div id='second' style='width:30px;height:20px;background-color:blue'></div></div><div id='after' style='height:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row"), Rect::new(0.0, 0.0, 100.0, 40.0));
        assert_eq!(rect("first"), Rect::new(0.0, 15.0, 20.0, 10.0));
        assert_eq!(rect("second"), Rect::new(70.0, 10.0, 30.0, 20.0));
        assert_eq!(rect("after"), Rect::new(0.0, 40.0, 200.0, 5.0));
        assert!(layout.peak_flex_item_capacity_bytes >= 2 * std::mem::size_of::<super::FlexItem>());
        assert_eq!(layout.peak_flex_order_capacity_bytes, 0);
        assert_eq!(
            layout.memory_stats().peak_pass_scratch_capacity_bytes,
            layout
                .peak_table_grid_capacity_bytes
                .saturating_add(layout.peak_inline_box_context_capacity_bytes)
                .saturating_add(layout.peak_inline_image_alignment_capacity_bytes)
                .saturating_add(layout.peak_node_order_capacity_bytes)
                .saturating_add(layout.peak_flex_item_capacity_bytes)
                .saturating_add(layout.peak_flex_order_capacity_bytes)
                .saturating_add(layout.peak_clip_stack_capacity_bytes)
                .saturating_add(layout.peak_textarea_visual_row_capacity_bytes)
                .saturating_add(layout.peak_justify_opportunity_capacity_bytes)
                .saturating_add(layout.peak_text_transform_context_capacity_bytes)
        );
    }

    #[test]
    fn flex_order_changes_row_positions_and_keeps_copy_sources_in_source_order() {
        let document = parse(
            "<div id='row' style='display:flex;width:100px;height:20px;column-gap:4px'><div id='first' style='width:20px;height:10px;order:2'>A</div><div id='second' style='width:20px;height:10px;order:-1'>B</div><div id='third' style='width:20px;height:10px;order:0'>C</div><div id='fourth' style='width:20px;height:10px;order:0'>D</div></div><div id='reverse' style='display:flex;flex-direction:row-reverse;width:100px;height:20px;column-gap:4px'><div id='reverse-first' style='width:20px;height:10px;order:2'></div><div id='reverse-second' style='width:20px;height:10px;order:-1'></div><div id='reverse-third' style='width:20px;height:10px;order:0'></div><div id='reverse-fourth' style='width:20px;height:10px;order:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 100.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(x("second"), 0.0);
        assert_eq!(x("third"), 24.0);
        assert_eq!(x("fourth"), 48.0);
        assert_eq!(x("first"), 72.0);
        assert_eq!(x("reverse-second"), 80.0);
        assert_eq!(x("reverse-third"), 56.0);
        assert_eq!(x("reverse-fourth"), 32.0);
        assert_eq!(x("reverse-first"), 8.0);
        assert_eq!(
            layout
                .copy_text_nodes
                .iter()
                .map(|node| layout.text_sources.source(node.source).unwrap())
                .collect::<Vec<_>>(),
            ["A", "B", "C", "D"]
        );
    }

    #[test]
    fn inherited_flex_order_changes_visual_positions_without_reordering_copy_sources() {
        let document = parse(
            "<div id='row' style='display:flex;width:60px;height:20px;column-gap:2px;order:6'><div id='inherited' style='width:10px;height:10px;order:inherit'>A</div><div id='default' style='width:10px;height:10px'>B</div><div id='unset' style='width:10px;height:10px;order:unset'>C</div><div id='initial' style='width:10px;height:10px;order:initial'>D</div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(x("default"), 0.0);
        assert_eq!(x("unset"), 12.0);
        assert_eq!(x("initial"), 24.0);
        assert_eq!(x("inherited"), 36.0);
        assert_eq!(
            layout
                .copy_text_nodes
                .iter()
                .map(|node| layout.text_sources.source(node.source).unwrap())
                .collect::<Vec<_>>(),
            ["A", "B", "C", "D"]
        );
    }

    #[test]
    fn opacity_groups_follow_nested_and_flex_visual_order() {
        let document = parse(
            "<div id='outer' style='opacity:.5'><div id='before'></div><div id='inner' style='opacity:0'></div><div id='after'></div></div><div id='flex' style='display:flex;opacity:.8'><div id='late' style='width:10px;height:10px;order:2;opacity:.3'></div><div id='early' style='width:10px;height:10px;order:-1;opacity:.4'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 80.0), &FixedMeasurer).unwrap();
        let group_for = |id: &str| {
            let node = node_with_id(&document, id);
            layout
                .opacity_groups
                .iter()
                .enumerate()
                .find(|(_, group)| group.node == node)
                .unwrap_or_else(|| panic!("missing opacity group for {id}"))
        };

        let (outer_index, outer) = group_for("outer");
        let (_, inner) = group_for("inner");
        assert_eq!(inner.parent_group, Some(outer_index as u32));
        assert!(outer.start_order < inner.start_order);
        assert!(inner.end_order <= outer.end_order);
        assert_eq!(inner.opacity, 0.0);

        let (flex_index, flex) = group_for("flex");
        let (early_index, early) = group_for("early");
        let (_, late) = group_for("late");
        assert_eq!(early.parent_group, Some(flex_index as u32));
        assert_eq!(late.parent_group, Some(flex_index as u32));
        assert!(flex.start_order < early.start_order);
        assert!(early.end_order <= late.start_order);
        assert!(late.end_order <= flex.end_order);
        assert_eq!(layout.opacity_groups[early_index].opacity, 0.4);
    }

    #[test]
    fn opacity_groups_exclude_canvas_roots_inline_elements_and_full_opacity() {
        let document = parse(
            "<html style='opacity:.4'><body style='opacity:.2'><main id='full' style='opacity:1'><span id='inline' style='opacity:.5'></span></main></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 80.0), &FixedMeasurer).unwrap();

        assert!(layout.opacity_groups.is_empty());
    }

    #[test]
    fn flex_order_forms_wrapped_lines_in_sorted_order_and_preserves_fallback() {
        let document = parse(
            "<div id='wrapped' style='display:flex;flex-wrap:wrap;width:65px;column-gap:4px;row-gap:3px'><div id='first' style='width:30px;height:10px;order:2'></div><div id='second' style='width:30px;height:10px;order:-1'></div><div id='third' style='width:30px;height:10px;order:0'></div><div id='fourth' style='width:30px;height:10px;order:1'></div></div><div id='fallback' style='display:flex;flex-direction:column;width:80px'><div id='fallback-first' style='width:20px;height:10px;order:2'></div><div id='fallback-second' style='width:20px;height:10px;order:-1'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("second").origin, Point::new(0.0, 0.0));
        assert_eq!(rect("third").origin, Point::new(34.0, 0.0));
        assert_eq!(rect("fourth").origin, Point::new(0.0, 13.0));
        assert_eq!(rect("first").origin, Point::new(34.0, 13.0));
        assert!(rect("fallback-first").origin.y < rect("fallback-second").origin.y);
    }

    #[test]
    fn flex_row_reverse_preserves_justification_semantics_and_overflow_edges() {
        let document = parse(
            "<div id='normal' style='display:flex;width:100px;column-gap:10px'><div id='normal-first' style='width:20px;height:10px'></div><div id='normal-second' style='width:20px;height:10px'></div></div><div id='flex-start' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:flex-start'><div id='flex-start-first' style='width:20px;height:10px'></div><div id='flex-start-second' style='width:20px;height:10px'></div></div><div id='flex-end' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:flex-end'><div id='flex-end-first' style='width:20px;height:10px'></div><div id='flex-end-second' style='width:20px;height:10px'></div></div><div id='flow-start' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:start'><div id='flow-start-first' style='width:20px;height:10px'></div><div id='flow-start-second' style='width:20px;height:10px'></div></div><div id='flow-end' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:end'><div id='flow-end-first' style='width:20px;height:10px'></div><div id='flow-end-second' style='width:20px;height:10px'></div></div><div id='center' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:center'><div id='center-first' style='width:20px;height:10px'></div><div id='center-second' style='width:20px;height:10px'></div></div><div id='between' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:space-between'><div id='between-first' style='width:20px;height:10px'></div><div id='between-second' style='width:20px;height:10px'></div></div><div id='overflow' style='display:flex;flex-direction:row-reverse;width:40px;column-gap:10px;justify-content:flex-start'><div id='overflow-first' style='width:20px;height:10px;flex-shrink:0'></div><div id='overflow-second' style='width:20px;height:10px;flex-shrink:0'></div></div><div id='overflow-start' style='display:flex;flex-direction:row-reverse;width:40px;column-gap:10px;justify-content:start'><div id='overflow-start-first' style='width:20px;height:10px;flex-shrink:0'></div><div id='overflow-start-second' style='width:20px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 1000.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(x("normal-first"), 0.0);
        assert_eq!(x("normal-second"), 30.0);
        assert_eq!(x("flex-start-first"), 80.0);
        assert_eq!(x("flex-start-second"), 50.0);
        assert_eq!(x("flex-end-first"), 30.0);
        assert_eq!(x("flex-end-second"), 0.0);
        assert_eq!(x("flow-start-first"), 30.0);
        assert_eq!(x("flow-start-second"), 0.0);
        assert_eq!(x("flow-end-first"), 80.0);
        assert_eq!(x("flow-end-second"), 50.0);
        assert_eq!(x("center-first"), 55.0);
        assert_eq!(x("center-second"), 25.0);
        assert_eq!(x("between-first"), 80.0);
        assert_eq!(x("between-second"), 0.0);
        assert_eq!(x("overflow-first"), 20.0);
        assert_eq!(x("overflow-second"), -10.0);
        assert_eq!(x("overflow-start-first"), 30.0);
        assert_eq!(x("overflow-start-second"), 0.0);
    }

    #[test]
    fn flex_row_reverse_wraps_in_source_order_and_combines_with_wrap_reverse() {
        let document = parse(
            "<div id='row' style='display:flex;flex-flow:row-reverse wrap-reverse;width:70px;row-gap:5px'><div id='first' style='width:20px;height:10px'></div><div id='second' style='width:20px;height:10px'></div><div id='third' style='width:30px;height:10px'></div><div id='fourth' style='width:40px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row"), Rect::new(0.0, 0.0, 70.0, 25.0));
        assert_eq!(rect("first"), Rect::new(50.0, 15.0, 20.0, 10.0));
        assert_eq!(rect("second"), Rect::new(30.0, 15.0, 20.0, 10.0));
        assert_eq!(rect("third"), Rect::new(0.0, 15.0, 30.0, 10.0));
        assert_eq!(rect("fourth"), Rect::new(30.0, 0.0, 40.0, 10.0));
    }

    #[test]
    fn flex_row_reverse_mirrors_distributed_spacing_after_fixed_gaps() {
        let document = parse(
            "<div id='around' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:space-around'><div id='around-first' style='width:20px;height:10px'></div><div id='around-second' style='width:20px;height:10px'></div></div><div id='evenly' style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px;justify-content:space-evenly'><div id='evenly-first' style='width:20px;height:10px'></div><div id='evenly-second' style='width:20px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(x("around-first"), 67.5);
        assert_eq!(x("around-second"), 12.5);
        assert!((x("evenly-first") - 190.0 / 3.0).abs() < 0.001);
        assert!((x("evenly-second") - 50.0 / 3.0).abs() < 0.001);
    }

    #[test]
    fn column_flex_direction_keeps_the_existing_block_flow_fallback() {
        let document = parse(
            "<div id='column' style='display:flex;flex-direction:column;width:100px'><div id='first' style='width:20px;height:10px'></div><div id='second' style='width:30px;height:12px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 20.0, 10.0));
        assert_eq!(rect("second"), Rect::new(0.0, 10.0, 30.0, 12.0));
    }

    #[test]
    fn flex_direction_css_wide_values_reach_row_reverse_layout() {
        let document = parse(
            "<div id='parent' style='flex-direction:row-reverse'><div id='inherited-row' style='display:flex;flex-direction:inherit;width:100px;column-gap:10px'><div id='inherit-first' style='width:20px;height:10px'></div><div id='inherit-second' style='width:20px;height:10px'></div></div><div id='initial-row' style='display:flex;flex-direction:initial;width:100px;column-gap:10px'><div id='initial-first' style='width:20px;height:10px'></div><div id='initial-second' style='width:20px;height:10px'></div></div><div id='unset-row' style='display:flex;flex-direction:unset;width:100px;column-gap:10px'><div id='unset-first' style='width:20px;height:10px'></div><div id='unset-second' style='width:20px;height:10px'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 1000.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(
            styles
                .get(node_with_id(&document, "inherited-row"))
                .flex_direction,
            FlexDirection::RowReverse
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "initial-row"))
                .flex_direction,
            FlexDirection::Row
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "unset-row"))
                .flex_direction,
            FlexDirection::Row
        );
        assert_eq!(x("inherit-first"), 80.0);
        assert_eq!(x("inherit-second"), 50.0);
        assert_eq!(x("initial-first"), 0.0);
        assert_eq!(x("initial-second"), 30.0);
        assert_eq!(x("unset-first"), 0.0);
        assert_eq!(x("unset-second"), 30.0);
    }

    #[test]
    fn justify_content_inherit_preserves_flow_and_physical_alignment_in_row_reverse_layout() {
        let document = parse(
            "<div id='parent' style='justify-content:end'><div id='row' style='display:flex;flex-direction:row-reverse;justify-content:inherit;width:100px'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-shrink:0'></div></div></div><div id='physical-parent' style='justify-content:left'><div id='physical-row' style='display:flex;flex-direction:row-reverse;justify-content:inherit;width:100px'><div id='physical-first' style='width:20px;height:10px;flex-shrink:0'></div><div id='physical-second' style='width:20px;height:10px;flex-shrink:0'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 40.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(
            styles.get(node_with_id(&document, "row")).justify_content,
            JustifyContent::End
        );
        assert_eq!(x("first"), 80.0);
        assert_eq!(x("second"), 60.0);
        assert_eq!(
            styles
                .get(node_with_id(&document, "physical-row"))
                .justify_content,
            JustifyContent::Left
        );
        assert_eq!(x("physical-first"), 20.0);
        assert_eq!(x("physical-second"), 0.0);
    }

    #[test]
    fn justify_content_normal_uses_flex_start_behavior_in_rows() {
        let document = parse(
            "<div id='row' style='display:flex;justify-content:normal;width:100px'><div id='row-first' style='width:20px;height:10px;flex-shrink:0'></div><div id='row-second' style='width:20px;height:10px;flex-shrink:0'></div></div><div id='reverse' style='display:flex;flex-direction:row-reverse;justify-content:normal;width:100px'><div id='reverse-first' style='width:20px;height:10px;flex-shrink:0'></div><div id='reverse-second' style='width:20px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 60.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(x("row-first"), 0.0);
        assert_eq!(x("row-second"), 20.0);
        assert_eq!(x("reverse-first"), 80.0);
        assert_eq!(x("reverse-second"), 60.0);
    }

    #[test]
    fn flex_wrap_css_wide_values_reach_wrapped_and_nowrap_layout() {
        let document = parse(
            "<div id='parent' style='flex-wrap:wrap'><div id='inherited' style='display:flex;flex-wrap:inherit;width:40px'><div id='inherit-first' style='width:30px;height:10px'></div><div id='inherit-second' style='width:30px;height:10px'></div></div><div id='initial' style='display:flex;flex-wrap:initial;width:40px'><div id='initial-first' style='width:30px;height:10px'></div><div id='initial-second' style='width:30px;height:10px'></div></div><div id='unset' style='display:flex;flex-wrap:unset;width:40px'><div id='unset-first' style='width:30px;height:10px'></div><div id='unset-second' style='width:30px;height:10px'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 1000.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(
            styles.get(node_with_id(&document, "inherited")).flex_wrap,
            FlexWrap::Wrap
        );
        assert_eq!(
            styles.get(node_with_id(&document, "initial")).flex_wrap,
            FlexWrap::NoWrap
        );
        assert_eq!(
            styles.get(node_with_id(&document, "unset")).flex_wrap,
            FlexWrap::NoWrap
        );
        assert_eq!(rect("inherit-first"), Rect::new(0.0, 0.0, 30.0, 10.0));
        assert_eq!(rect("inherit-second"), Rect::new(0.0, 10.0, 30.0, 10.0));
        assert_eq!(rect("initial-first"), Rect::new(0.0, 20.0, 20.0, 10.0));
        assert_eq!(rect("initial-second"), Rect::new(20.0, 20.0, 20.0, 10.0));
        assert_eq!(rect("unset-first"), Rect::new(0.0, 30.0, 20.0, 10.0));
        assert_eq!(rect("unset-second"), Rect::new(20.0, 30.0, 20.0, 10.0));
    }

    #[test]
    fn flex_flow_inherit_reaches_row_reverse_wrapping_layout() {
        let document = parse(
            "<div id='parent' style='flex-flow:row-reverse wrap'><div id='row' style='display:flex;flex-flow:inherit;width:50px'><div id='first' style='width:30px;height:10px;flex-shrink:0'></div><div id='second' style='width:30px;height:10px;flex-shrink:0'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(
            styles.get(node_with_id(&document, "row")).flex_direction,
            FlexDirection::RowReverse
        );
        assert_eq!(
            styles.get(node_with_id(&document, "row")).flex_wrap,
            FlexWrap::Wrap
        );
        assert_eq!(rect("first"), Rect::new(20.0, 0.0, 30.0, 10.0));
        assert_eq!(rect("second"), Rect::new(20.0, 10.0, 30.0, 10.0));
    }

    #[test]
    fn flex_align_self_css_wide_values_reach_direct_item_alignment() {
        let document = parse(
            "<div id='row' style='display:flex;width:120px;height:100px;align-items:flex-start;align-self:flex-end'><div id='inherit' style='width:20px;height:20px;align-self:inherit'></div><div id='initial' style='width:20px;height:20px;align-self:initial'></div><div id='unset' style='width:20px;height:20px;align-self:unset'></div><div id='omitted' style='width:20px;height:20px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(160.0, 120.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(
            styles.get(node_with_id(&document, "inherit")).align_self,
            AlignSelf::FlexEnd
        );
        assert_eq!(
            styles.get(node_with_id(&document, "initial")).align_self,
            AlignSelf::Auto
        );
        assert_eq!(
            styles.get(node_with_id(&document, "unset")).align_self,
            AlignSelf::Auto
        );
        assert_eq!(
            styles.get(node_with_id(&document, "omitted")).align_self,
            AlignSelf::Auto
        );
        assert_eq!(rect("inherit"), Rect::new(0.0, 80.0, 20.0, 20.0));
        assert_eq!(rect("initial"), Rect::new(20.0, 0.0, 20.0, 20.0));
        assert_eq!(rect("unset"), Rect::new(40.0, 0.0, 20.0, 20.0));
        assert_eq!(rect("omitted"), Rect::new(60.0, 0.0, 20.0, 20.0));
    }

    #[test]
    fn flex_wrap_forms_rows_at_width_boundary_and_applies_gaps_and_item_alignment() {
        let document = parse(
            "<div id='row' style='display:flex;flex-wrap:wrap;width:110px;column-gap:10px;row-gap:5px;justify-content:space-evenly;align-content:center;align-items:center'><div id='first' style='width:40px;height:10px'></div><div id='hidden' style='display:none;width:1000px;height:1000px'></div><div id='second' style='width:60px;height:20px'></div><div id='third' style='width:50px;height:30px'></div><div id='fourth' style='width:40px;height:10px;align-self:flex-end'></div></div><div id='after' style='height:7px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row"), Rect::new(0.0, 0.0, 110.0, 55.0));
        assert_eq!(rect("first"), Rect::new(0.0, 5.0, 40.0, 10.0));
        assert_eq!(rect("second"), Rect::new(50.0, 0.0, 60.0, 20.0));
        assert!((rect("third").origin.x - 10.0 / 3.0).abs() < 0.001);
        assert_eq!(rect("third").origin.y, 25.0);
        assert!((rect("fourth").origin.x - 200.0 / 3.0).abs() < 0.001);
        assert_eq!(rect("fourth").origin.y, 45.0);
        assert_eq!(rect("after").origin.y, 55.0);
        assert!(
            !layout
                .boxes
                .iter()
                .any(|fragment| fragment.node == node_with_id(&document, "hidden"))
        );
    }

    #[test]
    fn flex_wrap_reverse_stacks_lines_at_the_cross_end_without_reordering_items() {
        let document = parse(
            "<div id='row' style='display:flex;flex-wrap:wrap-reverse;width:110px;column-gap:10px;row-gap:5px;justify-content:space-evenly;align-items:flex-start'><div id='first' style='width:40px;height:10px;align-self:flex-start'></div><div id='hidden' style='display:none;width:1000px;height:1000px'></div><div id='second' style='width:60px;height:20px'></div><div id='third' style='width:50px;height:30px'></div><div id='fourth' style='width:40px;height:10px;align-self:flex-end'></div></div><div id='after' style='height:7px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row"), Rect::new(0.0, 0.0, 110.0, 55.0));
        assert_eq!(rect("first"), Rect::new(0.0, 45.0, 40.0, 10.0));
        assert_eq!(rect("second"), Rect::new(50.0, 35.0, 60.0, 20.0));
        assert!((rect("third").origin.x - 10.0 / 3.0).abs() < 0.001);
        assert_eq!(rect("third").origin.y, 0.0);
        assert!((rect("fourth").origin.x - 200.0 / 3.0).abs() < 0.001);
        assert_eq!(rect("fourth").origin.y, 0.0);
        assert_eq!(rect("after").origin.y, 55.0);
        assert!(
            !layout
                .boxes
                .iter()
                .any(|fragment| fragment.node == node_with_id(&document, "hidden"))
        );
    }

    #[test]
    fn flex_wrap_reverse_keeps_start_end_flow_relative() {
        let document = parse(
            "<div id='row' style='display:flex;flex-wrap:wrap-reverse;width:70px;row-gap:5px;align-items:end'><div id='first' style='width:20px;height:10px;align-self:start'></div><div id='second' style='width:20px;height:10px'></div><div id='third' style='width:30px;height:20px'></div><div id='fourth' style='width:40px;height:30px'></div><div id='fifth' style='width:30px;height:10px;align-self:end'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row"), Rect::new(0.0, 0.0, 70.0, 55.0));
        assert_eq!(rect("first").origin.y, 35.0);
        assert_eq!(rect("second").origin.y, 45.0);
        assert_eq!(rect("third").origin.y, 35.0);
        assert_eq!(rect("fourth").origin.y, 0.0);
        assert_eq!(rect("fifth").origin.y, 20.0);
    }

    #[test]
    fn flex_wrap_keeps_an_oversized_item_on_its_own_line() {
        let document = parse(
            "<div id='row' style='display:flex;flex-wrap:wrap;width:50px;column-gap:5px;row-gap:3px'><div id='oversized' style='width:80px;height:12px'></div><div id='following' style='width:40px;height:8px'></div></div><div id='after' style='height:4px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row").size.height, 23.0);
        assert_eq!(rect("oversized"), Rect::new(0.0, 0.0, 80.0, 12.0));
        assert_eq!(rect("following"), Rect::new(0.0, 15.0, 40.0, 8.0));
        assert_eq!(rect("after").origin.y, 23.0);
    }

    #[test]
    fn flex_wrap_positions_replaced_items_on_separate_lines() {
        let document = parse(
            "<div id='row' style='display:flex;flex-wrap:wrap;width:50px;column-gap:5px;row-gap:4px'><img id='first' width='30' height='10' alt=''><img id='second' width='30' height='20' alt=''></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .images
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 30.0, 10.0));
        assert_eq!(rect("second"), Rect::new(0.0, 14.0, 30.0, 20.0));
        assert_eq!(
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "row"))
                .unwrap()
                .rect
                .size
                .height,
            34.0
        );
    }

    #[test]
    fn flex_wrap_supports_definite_height_and_falls_back_for_constrained_height() {
        let document = parse(
            "<div id='definite' style='display:flex;flex-wrap:wrap;width:50px;height:40px;align-content:flex-end'><div id='definite-first' style='width:40px;height:10px'></div><div id='definite-second' style='width:40px;height:10px'></div></div><div id='constrained' style='display:flex;flex-wrap:wrap;width:50px;min-height:40px'><div id='constrained-first' style='width:40px;height:10px'></div><div id='constrained-second' style='width:40px;height:10px'></div></div><div id='indefinite' style='display:flex;flex-wrap:wrap;width:50px;height:40px;align-content:flex-end'><div id='indefinite-first' style='width:40px'>fallback text</div><div id='indefinite-second' style='width:40px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 120.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("definite").size.height, 40.0);
        assert_eq!(rect("definite-first").origin.y, 20.0);
        assert_eq!(rect("definite-second").origin.y, 30.0);
        assert_eq!(rect("constrained").size.height, 40.0);
        assert_eq!(rect("constrained-first").origin.y, 40.0);
        assert_eq!(rect("constrained-second").origin.y, 50.0);
        assert_eq!(rect("indefinite").size.height, 40.0);
        assert_eq!(rect("indefinite-first").origin.y, 80.0);
        assert_eq!(rect("indefinite-second").origin.y, 112.0);
    }

    #[test]
    fn flex_wrap_align_content_distributes_lines_in_a_definite_height() {
        let cases = [
            ("flex-start", 0.0, 14.0),
            ("flex-end", 76.0, 90.0),
            ("center", 38.0, 52.0),
            ("space-between", 0.0, 90.0),
            ("space-around", 19.0, 71.0),
            ("stretch", 0.0, 52.0),
        ];

        for (alignment, first_y, second_y) in cases {
            let document = parse(&format!(
                "<div id='row' style='display:flex;flex-wrap:wrap;width:40px;height:100px;row-gap:4px;align-content:{alignment}'><div id='first' style='width:40px;height:10px'></div><div id='second' style='width:40px;height:10px'></div></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 120.0), &FixedMeasurer)
                    .unwrap();
            let rect = |id| {
                layout
                    .boxes
                    .iter()
                    .find(|fragment| fragment.node == node_with_id(&document, id))
                    .unwrap()
                    .rect
            };

            assert_eq!(rect("row").size.height, 100.0, "{alignment}");
            assert_eq!(rect("first").origin.y, first_y, "{alignment}");
            assert_eq!(rect("second").origin.y, second_y, "{alignment}");
        }

        for (alignment, expected_y) in [
            ("flex-start", 0.0),
            ("flex-end", 30.0),
            ("center", 15.0),
            ("space-between", 0.0),
            ("space-around", 15.0),
            ("stretch", 15.0),
        ] {
            let document = parse(&format!(
                "<div id='row' style='display:flex;flex-wrap:wrap;width:100px;height:40px;align-content:{alignment}'><div id='only' style='width:100px;height:10px;align-self:center'></div></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(120.0, 60.0), &FixedMeasurer)
                    .unwrap();
            let only = layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "only"))
                .unwrap();

            assert_eq!(only.rect.origin.y, expected_y, "{alignment}");
        }
    }

    #[test]
    fn flex_wrap_align_content_css_wide_values_inherit_and_reset_line_distribution() {
        for (declaration, expected_first_y, expected_second_y) in [
            ("inherit", 76.0, 90.0),
            ("initial", 0.0, 52.0),
            ("unset", 0.0, 52.0),
        ] {
            let document = parse(&format!(
                "<div id='parent' style='align-content:flex-end'><div id='row' style='display:flex;flex-wrap:wrap;width:40px;height:100px;row-gap:4px;align-content:{declaration}'><div id='first' style='width:40px;height:10px'></div><div id='second' style='width:40px;height:10px'></div></div></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 120.0), &FixedMeasurer)
                    .unwrap();
            let rect = |id| {
                layout
                    .boxes
                    .iter()
                    .find(|fragment| fragment.node == node_with_id(&document, id))
                    .unwrap()
                    .rect
            };

            assert_eq!(rect("row").size.height, 100.0, "{declaration}");
            assert_eq!(rect("first").origin.y, expected_first_y, "{declaration}");
            assert_eq!(rect("second").origin.y, expected_second_y, "{declaration}");
        }
    }

    #[test]
    fn flex_wrap_align_content_handles_wrap_reverse_overflow_and_stretch_items() {
        let reversed = parse(
            "<div id='row' style='display:flex;flex-wrap:wrap-reverse;width:40px;height:100px;row-gap:4px;align-content:space-between'><div id='first' style='width:40px;height:10px'></div><div id='second' style='width:40px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&reversed);
        let layout =
            layout_document(&reversed, &styles, Size::new(100.0, 120.0), &FixedMeasurer).unwrap();
        let y = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&reversed, id))
                .unwrap()
                .rect
                .origin
                .y
        };
        assert_eq!(y("first"), 90.0);
        assert_eq!(y("second"), 0.0);

        for (alignment, expected_first, expected_second) in [
            ("space-between", 0.0, 14.0),
            ("space-around", -4.5, 9.5),
            ("center", -4.5, 9.5),
            ("flex-end", -9.0, 5.0),
            ("stretch", 0.0, 14.0),
        ] {
            let document = parse(&format!(
                "<div id='row' style='display:flex;flex-wrap:wrap;width:40px;height:15px;row-gap:4px;align-content:{alignment}'><div id='first' style='width:40px;height:10px'></div><div id='second' style='width:40px;height:10px'></div></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 40.0), &FixedMeasurer)
                    .unwrap();
            let item_y = |id| {
                layout
                    .boxes
                    .iter()
                    .find(|fragment| fragment.node == node_with_id(&document, id))
                    .unwrap()
                    .rect
                    .origin
                    .y
            };
            assert_eq!(item_y("first"), expected_first, "{alignment}");
            assert_eq!(item_y("second"), expected_second, "{alignment}");
        }

        let stretch = parse(
            "<div id='row' style='display:flex;flex-wrap:wrap;width:60px;height:70px;align-content:stretch'><div id='fixed' style='width:30px;height:10px'></div><div id='stretched' style='width:30px'></div><div id='centered' style='width:60px;height:20px;align-self:center'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&stretch);
        let layout =
            layout_document(&stretch, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&stretch, id))
                .unwrap()
                .rect
        };
        assert_eq!(rect("fixed"), Rect::new(0.0, 0.0, 30.0, 10.0));
        assert_eq!(rect("stretched"), Rect::new(30.0, 0.0, 30.0, 30.0));
        assert_eq!(rect("centered"), Rect::new(0.0, 40.0, 60.0, 20.0));
    }

    #[test]
    fn flex_auto_height_uses_constrained_item_heights_and_places_following_content() {
        let document = parse(
            "<div id='row' style='display:flex;width:100px;height:auto;align-items:center;min-height:40px;padding:2px 0;border-style:solid;border-width:1px'><div id='first' style='box-sizing:border-box;width:30px;height:22px;min-height:18px;max-height:20px;padding:2px;border-style:solid;border-width:1px'></div><div id='second' style='width:30px;height:30px'></div></div><div id='after' style='height:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row"), Rect::new(0.0, 0.0, 102.0, 46.0));
        assert_eq!(rect("first"), Rect::new(1.0, 13.0, 30.0, 20.0));
        assert_eq!(rect("second"), Rect::new(31.0, 8.0, 30.0, 30.0));
        assert_eq!(rect("after"), Rect::new(0.0, 46.0, 200.0, 5.0));
    }

    #[test]
    fn flex_auto_height_uses_intrinsic_replaced_item_height() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:flex-intrinsic.jpg",
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<div id='row' style='display:flex;width:120px;align-items:center'><div id='first' style='width:20px;height:10px'></div><img id='image' src='memory:flex-intrinsic.jpg' width='32' alt=''></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row").size.height, 16.0);
        assert_eq!(rect("first"), Rect::new(0.0, 3.0, 20.0, 10.0));
        assert_eq!(rect("image"), Rect::new(20.0, 0.0, 32.0, 16.0));
        assert_eq!(layout.images[0].rect.size, Size::new(32.0, 16.0));
    }

    #[test]
    fn flex_auto_height_clamps_container_and_keeps_item_overflow_in_page_extent() {
        let document = parse(
            "<div id='row' style='display:flex;width:50px;max-height:20px;align-items:flex-start'><div id='item' style='width:10px;height:30px'></div></div><div id='after' style='height:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("row").size.height, 20.0);
        assert_eq!(rect("item").size.height, 30.0);
        assert_eq!(rect("after").origin.y, 20.0);
        assert_eq!(layout.content_size.height, 30.0);
    }

    #[test]
    fn flex_item_border_box_constraints_determine_main_axis_placement() {
        let document = parse(
            "<div style='display:flex;width:100px;height:30px;justify-content:space-between'><div id='first' style='box-sizing:border-box;width:50px;min-width:30px;max-width:40px;padding:2px;border:1px solid'></div><div id='second' style='width:10px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first").size.width, 40.0);
        assert_eq!(rect("second"), Rect::new(90.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn flex_item_percentages_resolve_against_container_content_width() {
        let document = parse(
            "<div style='display:flex;width:100px;height:30px;justify-content:space-between'><div id='first' style='width:50%;height:20px'><div id='inner' style='display:block;width:50%;height:5px'></div></div><div id='second' style='width:25%;max-width:25%;height:10px'></div><div id='third' style='width:10px;min-width:25%;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first").size.width, 50.0);
        assert_eq!(rect("inner").size.width, 25.0);
        assert_eq!(rect("second"), Rect::new(50.0, 0.0, 25.0, 10.0));
        assert_eq!(rect("third"), Rect::new(75.0, 0.0, 25.0, 10.0));
    }

    #[test]
    fn viewport_percentage_sizing_tracks_viewport_rebuilds() {
        let document = parse(
            "<div id='target' style='width:60vw;min-width:50vw;height:50vh;max-height:40vh'></div>",
        )
        .unwrap();
        let rect_for = |viewport: Size| {
            let styles = compute_styles_with_linked_stylesheets_for_viewport(
                &document,
                &[],
                MediaViewport::new(viewport.width, viewport.height),
            )
            .unwrap();
            let layout = layout_document(&document, &styles, viewport, &FixedMeasurer).unwrap();
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "target"))
                .unwrap()
                .rect
        };

        assert_eq!(
            rect_for(Size::new(200.0, 120.0)),
            Rect::new(0.0, 0.0, 120.0, 48.0)
        );
        assert_eq!(
            rect_for(Size::new(400.0, 240.0)),
            Rect::new(0.0, 0.0, 240.0, 96.0)
        );
    }

    #[test]
    fn viewport_calc_sizing_tracks_viewport_rebuilds() {
        let document = parse(
            "<div id='target' style='width:calc(50vw - 10px);min-width:calc(20vmin + 2px);max-width:calc(80vmax);height:calc(25vh + 5px);min-height:calc(10vh);max-height:calc(50vw + 20px)'></div>",
        )
        .unwrap();
        let rect_for = |viewport: Size| {
            let styles = compute_styles_with_linked_stylesheets_for_viewport(
                &document,
                &[],
                MediaViewport::new(viewport.width, viewport.height),
            )
            .unwrap();
            let layout = layout_document(&document, &styles, viewport, &FixedMeasurer).unwrap();
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "target"))
                .unwrap()
                .rect
        };

        assert_eq!(
            rect_for(Size::new(200.0, 120.0)),
            Rect::new(0.0, 0.0, 90.0, 35.0)
        );
        assert_eq!(
            rect_for(Size::new(400.0, 240.0)),
            Rect::new(0.0, 0.0, 190.0, 65.0)
        );
    }

    #[test]
    fn viewport_min_max_sizing_tracks_orientation_rebuilds() {
        let document = parse("<div id='target' style='width:10vmin;height:10vmax'></div>").unwrap();
        let rect_for = |viewport: Size| {
            let styles = compute_styles_with_linked_stylesheets_for_viewport(
                &document,
                &[],
                MediaViewport::new(viewport.width, viewport.height),
            )
            .unwrap();
            let layout = layout_document(&document, &styles, viewport, &FixedMeasurer).unwrap();
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "target"))
                .unwrap()
                .rect
        };

        assert_eq!(
            rect_for(Size::new(800.0, 600.0)),
            Rect::new(0.0, 0.0, 60.0, 80.0)
        );
        assert_eq!(
            rect_for(Size::new(500.0, 900.0)),
            Rect::new(0.0, 0.0, 50.0, 90.0)
        );
    }

    #[test]
    fn flex_align_items_supports_start_end_and_default_stretch() {
        for (align, expected_y) in [("flex-start", 0.0), ("center", 10.0), ("flex-end", 20.0)] {
            let source = format!(
                "<div style='display:flex;width:40px;height:30px;align-items:{align}'><div id='item' style='width:10px;height:10px'></div></div>"
            );
            let document = parse(&source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(80.0, 60.0), &FixedMeasurer).unwrap();
            let item = layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "item"))
                .unwrap();
            assert_eq!(item.rect.origin.y, expected_y, "{align}");
        }

        let document = parse(
            "<div style='display:flex;width:40px;height:30px'><div id='item' style='width:10px;background-color:red'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 60.0), &FixedMeasurer).unwrap();
        let item = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "item"))
            .unwrap();
        assert_eq!(item.rect.size.height, 30.0);
    }

    #[test]
    fn flex_align_self_overrides_container_alignment_and_auto_falls_back() {
        let document = parse(
            "<div style='display:flex;width:60px;height:40px;align-items:flex-end'><div id='start' style='width:10px;height:10px;align-self:start'></div><div id='center' style='width:10px;height:10px;align-self:center'></div><div id='end' style='width:10px;height:10px;align-self:flex-end'></div><div id='stretch' style='width:10px;align-self:stretch'></div><div id='auto' style='width:10px;height:10px;align-self:auto'></div><div id='initial' style='width:10px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("start"), Rect::new(0.0, 0.0, 10.0, 10.0));
        assert_eq!(rect("center"), Rect::new(10.0, 15.0, 10.0, 10.0));
        assert_eq!(rect("end"), Rect::new(20.0, 30.0, 10.0, 10.0));
        assert_eq!(rect("stretch"), Rect::new(30.0, 0.0, 10.0, 40.0));
        assert_eq!(rect("auto"), Rect::new(40.0, 30.0, 10.0, 10.0));
        assert_eq!(rect("initial"), Rect::new(50.0, 30.0, 10.0, 10.0));
    }

    #[test]
    fn flex_align_items_inherit_reaches_auto_aligned_nested_items() {
        let document = parse(
            "<div style='display:flex;width:100px;height:40px;align-items:flex-end'><div id='inherit' style='display:flex;width:20px;height:20px;align-items:inherit'><div id='inherited-item' style='width:10px;height:5px'></div></div><div id='initial' style='display:flex;width:20px;height:20px;align-items:initial'><div id='initial-item' style='width:10px;height:5px'></div></div><div id='unset' style='display:flex;width:20px;height:20px;align-items:unset'><div id='unset-item' style='width:10px;height:5px'></div></div><div id='omitted' style='display:flex;width:20px;height:20px'><div id='omitted-item' style='width:10px;height:5px'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("inherit"), Rect::new(0.0, 20.0, 20.0, 20.0));
        assert_eq!(rect("inherited-item"), Rect::new(0.0, 35.0, 10.0, 5.0));
        assert_eq!(rect("initial-item"), Rect::new(20.0, 20.0, 10.0, 5.0));
        assert_eq!(rect("unset-item"), Rect::new(40.0, 20.0, 10.0, 5.0));
        assert_eq!(rect("omitted-item"), Rect::new(60.0, 20.0, 10.0, 5.0));
    }

    #[test]
    fn single_line_flex_justification_handles_negative_free_space_and_centering() {
        for (justify, expected) in [
            ("flex-start", [0.0, 20.0]),
            ("center", [30.0, 50.0]),
            ("flex-end", [60.0, 80.0]),
            ("space-between", [0.0, 80.0]),
            ("space-around", [15.0, 65.0]),
            ("space-evenly", [20.0, 60.0]),
        ] {
            let source = format!(
                "<div style='display:flex;width:100px;height:30px;justify-content:{justify}'><div id='first' style='width:20px;height:10px'></div><div id='second' style='width:20px;height:10px'></div></div>"
            );
            let document = parse(&source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(120.0, 80.0), &FixedMeasurer)
                    .unwrap();
            let x = |id| {
                layout
                    .boxes
                    .iter()
                    .find(|fragment| fragment.node == node_with_id(&document, id))
                    .unwrap()
                    .rect
                    .origin
                    .x
            };
            assert_eq!([x("first"), x("second")], expected, "{justify}");
        }

        let document = parse(
            "<div style='display:flex;width:30px;height:20px;justify-content:center'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(25.0, 60.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };
        assert_eq!([x("first"), x("second")], [-5.0, 15.0]);
        assert_eq!(layout.content_size.width, 35.0);
    }

    #[test]
    fn justify_content_left_and_right_align_physical_edges_in_rows() {
        for (direction, justify, expected) in [
            ("row", "left", [0.0, 20.0]),
            ("row", "right", [60.0, 80.0]),
            ("row-reverse", "left", [20.0, 0.0]),
            ("row-reverse", "right", [80.0, 60.0]),
        ] {
            let source = format!(
                "<div style='display:flex;flex-direction:{direction};width:100px;height:20px;justify-content:{justify}'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-shrink:0'></div></div>"
            );
            let document = parse(&source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(120.0, 40.0), &FixedMeasurer)
                    .unwrap();
            let x = |id| {
                layout
                    .boxes
                    .iter()
                    .find(|fragment| fragment.node == node_with_id(&document, id))
                    .unwrap()
                    .rect
                    .origin
                    .x
            };

            assert_eq!(
                [x("first"), x("second")],
                expected,
                "{direction}, {justify}"
            );
        }
    }

    #[test]
    fn justify_content_overflow_alignment_follows_safe_and_unsafe_modes() {
        for (direction, justify, expected) in [
            ("row", "left", [0.0, 20.0]),
            ("row", "right", [-10.0, 10.0]),
            ("row", "safe left", [0.0, 20.0]),
            ("row", "safe right", [0.0, 20.0]),
            ("row", "unsafe left", [0.0, 20.0]),
            ("row", "unsafe right", [-10.0, 10.0]),
            ("row", "center", [-5.0, 15.0]),
            ("row", "safe center", [0.0, 20.0]),
            ("row", "unsafe center", [-5.0, 15.0]),
            ("row", "end", [-10.0, 10.0]),
            ("row", "safe end", [0.0, 20.0]),
            ("row", "unsafe end", [-10.0, 10.0]),
            ("row", "flex-end", [-10.0, 10.0]),
            ("row", "safe flex-end", [0.0, 20.0]),
            ("row", "unsafe flex-end", [-10.0, 10.0]),
            ("row-reverse", "center", [15.0, -5.0]),
            ("row-reverse", "left", [20.0, 0.0]),
            ("row-reverse", "right", [10.0, -10.0]),
            ("row-reverse", "safe left", [10.0, -10.0]),
            ("row-reverse", "safe right", [10.0, -10.0]),
            ("row-reverse", "unsafe left", [20.0, 0.0]),
            ("row-reverse", "unsafe right", [10.0, -10.0]),
            ("row-reverse", "safe center", [10.0, -10.0]),
            ("row-reverse", "unsafe center", [15.0, -5.0]),
            ("row-reverse", "start", [20.0, 0.0]),
            ("row-reverse", "safe start", [10.0, -10.0]),
            ("row-reverse", "unsafe start", [20.0, 0.0]),
            ("row-reverse", "end", [10.0, -10.0]),
            ("row-reverse", "safe end", [10.0, -10.0]),
            ("row-reverse", "unsafe end", [10.0, -10.0]),
            ("row-reverse", "flex-end", [20.0, 0.0]),
            ("row-reverse", "safe flex-end", [10.0, -10.0]),
            ("row-reverse", "unsafe flex-end", [20.0, 0.0]),
        ] {
            let source = format!(
                "<div style='display:flex;flex-direction:{direction};width:30px;height:20px;justify-content:{justify}'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-shrink:0'></div></div>"
            );
            let document = parse(&source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(40.0, 40.0), &FixedMeasurer).unwrap();
            let x = |id| {
                layout
                    .boxes
                    .iter()
                    .find(|fragment| fragment.node == node_with_id(&document, id))
                    .unwrap()
                    .rect
                    .origin
                    .x
            };

            assert_eq!(
                [x("first"), x("second")],
                expected,
                "{direction}, {justify}"
            );
        }
    }

    #[test]
    fn flex_grow_distributes_space_by_factor_and_reflows_item_contents() {
        let document = parse(
            "<div style='display:flex;width:160px;height:30px;justify-content:space-between'><div id='first' style='width:20px;height:20px;flex-grow:1'><div id='inner' style='width:100%;height:5px'></div></div><div id='second' style='width:20px;height:20px;flex-grow:2'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(180.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 60.0, 20.0));
        assert_eq!(rect("inner").size.width, 60.0);
        assert_eq!(rect("second"), Rect::new(60.0, 0.0, 100.0, 20.0));
    }

    #[test]
    fn flex_items_without_growth_keep_fractional_border_box_sizes() {
        let document = parse(
            "<div style='display:flex;width:100px;height:20px'><div id='first' style='width:10.1px;height:10px;padding:.2px;border:.1px solid'></div><div id='second' style='width:10.2px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 40.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        let first = rect("first");
        let second = rect("second");
        assert!((first.size.width - 10.7).abs() < 0.001);
        assert!((second.origin.x - 10.7).abs() < 0.001);
    }

    #[test]
    fn flex_grow_partial_fill_leaves_remainder_for_justify_after_fixed_gap() {
        let document = parse(
            "<div style='display:flex;width:200px;height:30px;column-gap:10px;justify-content:center'><div id='first' style='width:20px;height:10px;flex-grow:.25'></div><div id='second' style='width:20px;height:10px;flex-grow:.25'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(220.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        let first = rect("first");
        let second = rect("second");
        assert!((first.origin.x - 37.5).abs() < 0.001);
        assert!((first.size.width - 57.5).abs() < 0.001);
        assert!((second.origin.x - 105.0).abs() < 0.001);
        assert!((second.size.width - 57.5).abs() < 0.001);
    }

    #[test]
    fn flex_grow_with_zero_shrink_preserves_overflow_when_space_is_negative() {
        let document = parse(
            "<div style='display:flex;width:30px;height:20px;justify-content:center'><div id='first' style='width:20px;height:10px;flex-grow:1;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-grow:1;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 40.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(-5.0, 0.0, 20.0, 10.0));
        assert_eq!(rect("second"), Rect::new(15.0, 0.0, 20.0, 10.0));
    }

    #[test]
    fn flex_shrink_uses_scaled_inner_bases_and_reflows_item_contents() {
        let document = parse(
            "<div style='display:flex;width:100px;height:30px'><div id='first' style='width:40px;height:20px;padding:4px;border:1px solid'><div id='inner' style='width:100%;height:5px'></div></div><div id='second' style='width:80px;height:20px;flex-grow:1'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 40.0, 30.0));
        assert_eq!(rect("inner").size.width, 30.0);
        assert_eq!(rect("second"), Rect::new(40.0, 0.0, 60.0, 20.0));
    }

    #[test]
    fn flex_shrink_accounts_for_fixed_gaps() {
        let document = parse(
            "<div style='display:flex;width:90px;height:20px;column-gap:10px'><div id='first' style='width:60px;height:10px'></div><div id='second' style='width:60px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(110.0, 40.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 40.0, 10.0));
        assert_eq!(rect("second"), Rect::new(50.0, 0.0, 40.0, 10.0));
    }

    #[test]
    fn flex_shrink_factor_sum_below_one_leaves_residual_overflow() {
        let document = parse(
            "<div style='display:flex;width:60px;height:20px'><div id='first' style='width:40px;height:10px;flex-shrink:.25'></div><div id='second' style='width:40px;height:10px;flex-shrink:.25'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 35.0, 10.0));
        assert_eq!(rect("second"), Rect::new(35.0, 0.0, 35.0, 10.0));
    }

    #[test]
    fn flex_shrink_zero_preserves_overflow_and_leaves_sibling_shrinkable() {
        let overflow_document = parse(
            "<div style='display:flex;width:30px;height:20px'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let overflow_styles = compute_styles(&overflow_document);
        let overflow_layout = layout_document(
            &overflow_document,
            &overflow_styles,
            Size::new(50.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let overflow_rect = |id| {
            overflow_layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&overflow_document, id))
                .unwrap()
                .rect
        };
        assert_eq!(overflow_rect("first"), Rect::new(0.0, 0.0, 20.0, 10.0));
        assert_eq!(overflow_rect("second"), Rect::new(20.0, 0.0, 20.0, 10.0));

        let mixed_document = parse(
            "<div style='display:flex;width:60px;height:20px'><div id='fixed' style='width:50px;height:10px;flex-shrink:0'></div><div id='flexible' style='width:50px;height:10px'></div></div>",
        )
        .unwrap();
        let mixed_styles = compute_styles(&mixed_document);
        let mixed_layout = layout_document(
            &mixed_document,
            &mixed_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mixed_rect = |id| {
            mixed_layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&mixed_document, id))
                .unwrap()
                .rect
        };
        assert_eq!(mixed_rect("fixed").size.width, 50.0);
        assert_eq!(mixed_rect("flexible"), Rect::new(50.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn flex_shrink_preserves_explicit_image_height() {
        let document = parse(
            "<div style='display:flex;width:60px;height:20px'><img id='image' width='40' height='12' alt=''><div id='block' style='width:40px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &FixedMeasurer).unwrap();
        let image_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "image"))
            .unwrap()
            .rect;
        let image = layout
            .images
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "image"))
            .unwrap()
            .rect;
        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "block"))
            .unwrap()
            .rect;

        assert_eq!(image_box, Rect::new(0.0, 0.0, 30.0, 12.0));
        assert_eq!(image, Rect::new(0.0, 0.0, 30.0, 12.0));
        assert_eq!(block, Rect::new(30.0, 0.0, 30.0, 10.0));
    }

    #[test]
    fn flex_basis_overrides_width_before_growth_and_reflows_descendants() {
        let document = parse(
            "<div style='display:flex;width:120px;height:40px'><div id='first' style='width:20px;height:20px;box-sizing:border-box;padding:4px;border:1px solid;flex-basis:40px;flex-grow:1'><div id='inner' style='width:100%;height:5px'></div></div><div id='second' style='width:20px;height:20px;flex-grow:1'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(140.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 70.0, 20.0));
        assert_eq!(rect("inner").size.width, 60.0);
        assert_eq!(rect("second"), Rect::new(70.0, 0.0, 50.0, 20.0));
    }

    #[test]
    fn inherited_and_reset_flex_basis_values_reach_flex_sizing() {
        let document = parse(
            "<div id='container' style='display:flex;width:100px;height:20px;flex-basis:40px'><div id='inherit' style='width:10px;height:10px;flex-basis:inherit;flex-shrink:0'></div><div id='initial' style='width:10px;height:10px;flex-basis:initial;flex-shrink:0'></div><div id='unset' style='width:10px;height:10px;flex-basis:unset;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 40.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("inherit"), Rect::new(0.0, 0.0, 40.0, 10.0));
        assert_eq!(rect("initial"), Rect::new(40.0, 0.0, 10.0, 10.0));
        assert_eq!(rect("unset"), Rect::new(50.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn inherited_and_reset_flex_factors_reach_flex_sizing() {
        let document = parse(
            "<div id='grow' style='display:flex;width:50px;height:20px;flex-grow:2;flex-shrink:0'><div id='grow-inherit' style='width:10px;height:10px;flex-grow:inherit'></div><div id='grow-initial' style='width:10px;height:10px;flex-grow:initial'></div></div><div id='shrink' style='display:flex;width:15px;height:20px;flex-shrink:3'><div id='shrink-inherit' style='width:10px;height:10px;flex-shrink:inherit'></div><div id='shrink-unset' style='width:10px;height:10px;flex-shrink:unset'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(60.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("grow-inherit"), Rect::new(0.0, 0.0, 40.0, 10.0));
        assert_eq!(rect("grow-initial"), Rect::new(40.0, 0.0, 10.0, 10.0));
        assert_eq!(rect("shrink-inherit"), Rect::new(0.0, 20.0, 6.25, 10.0));
        assert_eq!(rect("shrink-unset"), Rect::new(6.25, 20.0, 8.75, 10.0));
    }

    #[test]
    fn inherited_and_reset_flex_shorthand_values_reach_flex_sizing() {
        let document = parse(
            "<div id='grow' style='display:flex;width:50px;height:20px;flex-grow:2;flex-shrink:0;flex-basis:10px'><div id='grow-inherit' style='width:10px;height:10px;flex:inherit'></div><div id='grow-unset' style='width:10px;height:10px;flex:unset'></div></div><div id='shrink' style='display:flex;width:15px;height:20px;flex-grow:0;flex-shrink:3;flex-basis:10px'><div id='shrink-inherit' style='width:10px;height:10px;flex:inherit'></div><div id='shrink-unset' style='width:10px;height:10px;flex:unset'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(60.0, 60.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("grow-inherit"), Rect::new(0.0, 0.0, 40.0, 10.0));
        assert_eq!(rect("grow-unset"), Rect::new(40.0, 0.0, 10.0, 10.0));
        assert_eq!(rect("shrink-inherit"), Rect::new(0.0, 20.0, 6.25, 10.0));
        assert_eq!(rect("shrink-unset"), Rect::new(6.25, 20.0, 8.75, 10.0));
    }

    #[test]
    fn percentage_flex_basis_resolves_before_flexing_and_box_sizing() {
        let document = parse(
            "<div id='fixed' style='display:flex;width:120px;height:20px;column-gap:10px'><div id='fixed-first' style='width:20px;height:10px;flex-basis:25%;flex-shrink:0'><div id='fixed-inner' style='width:100%;height:5px'></div></div><div id='fixed-second' style='width:20px;height:10px;flex:0 0 25%'></div></div><div id='grow' style='display:flex;width:100px;height:20px'><div id='grow-first' style='width:10px;height:10px;flex-basis:20%;flex-grow:1;flex-shrink:0'></div><div id='grow-second' style='width:10px;height:10px;flex-basis:20%;flex-grow:1;flex-shrink:0'></div></div><div id='shrink' style='display:flex;width:80px;height:20px;column-gap:10px'><div id='shrink-first' style='width:20px;height:10px;flex-basis:60%'></div><div id='shrink-second' style='width:20px;height:10px;flex-basis:40%'></div></div><div id='sizing' style='display:flex;width:120px;height:20px'><div id='border-box' style='width:20px;height:10px;box-sizing:border-box;padding:4px;border:1px solid;flex-basis:50%;flex-shrink:0'><div id='border-box-inner' style='width:100%;height:5px'></div></div><div id='content-box' style='width:20px;height:10px;flex-basis:50%;flex-shrink:0'></div></div><div id='image-row' style='display:flex;width:100px;height:20px'><img id='image' width='60' height='10' style='flex-basis:25%;flex-shrink:0' alt=''><div id='image-next' style='width:20px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(140.0, 140.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("fixed-first").size.width, 30.0);
        assert_eq!(rect("fixed-second"), Rect::new(40.0, 0.0, 30.0, 10.0));
        assert_eq!(rect("fixed-inner").size.width, 30.0);
        assert_eq!(rect("grow-first").size.width, 50.0);
        assert_eq!(rect("grow-second"), Rect::new(50.0, 20.0, 50.0, 10.0));
        assert_eq!(rect("shrink-first").size.width, 42.0);
        assert_eq!(rect("shrink-second"), Rect::new(52.0, 40.0, 28.0, 10.0));
        assert_eq!(rect("border-box").size.width, 60.0);
        assert_eq!(rect("border-box-inner").size.width, 50.0);
        assert_eq!(rect("content-box"), Rect::new(60.0, 60.0, 60.0, 10.0));
        assert_eq!(rect("image"), Rect::new(0.0, 80.0, 25.0, 10.0));
        assert_eq!(rect("image-next"), Rect::new(25.0, 80.0, 20.0, 10.0));
    }

    #[test]
    fn percentage_flex_basis_keeps_unsupported_sizing_on_block_flow() {
        let document = parse(
            "<div style='display:flex;width:80px;height:30px'><div id='auto-width' style='height:10px;flex-basis:50%'></div><div id='auto-next' style='width:10px;height:10px'></div></div><div style='display:flex;width:120px;height:30px'><div id='large-basis' style='width:10px;height:10px;flex-basis:3.4028235e38%;flex-shrink:0'></div><div id='large-next' style='width:10px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(140.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("auto-width").size.width, 80.0);
        assert_eq!(
            rect("auto-next").origin.y,
            rect("auto-width").origin.y + 10.0
        );
        assert_eq!(rect("large-basis").size.width, 10.0);
        assert_eq!(
            rect("large-next").origin.y,
            rect("large-basis").origin.y + 10.0
        );
    }

    #[test]
    fn flex_basis_controls_scaled_shrink_and_explicit_zero_growth() {
        let shrink_document = parse(
            "<div style='display:flex;width:90px;height:20px;column-gap:10px'><div id='large' style='width:20px;height:10px;flex-basis:60px'></div><div id='small' style='width:20px;height:10px;flex-basis:40px'></div></div>",
        )
        .unwrap();
        let shrink_styles = compute_styles(&shrink_document);
        let shrink_layout = layout_document(
            &shrink_document,
            &shrink_styles,
            Size::new(110.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let shrink_rect = |id| {
            shrink_layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&shrink_document, id))
                .unwrap()
                .rect
        };
        assert_eq!(shrink_rect("large"), Rect::new(0.0, 0.0, 48.0, 10.0));
        assert_eq!(shrink_rect("small"), Rect::new(58.0, 0.0, 32.0, 10.0));

        let grow_document = parse(
            "<div style='display:flex;width:80px;height:20px'><div id='first' style='width:20px;height:10px;flex-basis:0;flex-grow:1;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-basis:0px;flex-grow:1;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let grow_styles = compute_styles(&grow_document);
        let grow_layout = layout_document(
            &grow_document,
            &grow_styles,
            Size::new(100.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let grow_rect = |id| {
            grow_layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&grow_document, id))
                .unwrap()
                .rect
        };
        assert_eq!(grow_rect("first"), Rect::new(0.0, 0.0, 40.0, 10.0));
        assert_eq!(grow_rect("second"), Rect::new(40.0, 0.0, 40.0, 10.0));
    }

    #[test]
    fn flex_basis_preserves_explicit_image_height() {
        let document = parse(
            "<div style='display:flex;width:80px;height:20px'><img id='image' width='50' height='12' style='flex-basis:30px;flex-shrink:0' alt=''><div id='block' style='width:30px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 40.0), &FixedMeasurer).unwrap();
        let image_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "image"))
            .unwrap()
            .rect;
        let image = layout
            .images
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "image"))
            .unwrap()
            .rect;
        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "block"))
            .unwrap()
            .rect;

        assert_eq!(image_box, Rect::new(0.0, 0.0, 30.0, 12.0));
        assert_eq!(image, Rect::new(0.0, 0.0, 30.0, 12.0));
        assert_eq!(block, Rect::new(30.0, 0.0, 30.0, 10.0));
    }

    #[test]
    fn flex_shorthand_drives_zero_basis_growth_auto_basis_and_scaled_shrink() {
        let document = parse(
            "<div style='display:flex;width:120px;height:20px'><div id='grow-first' style='width:50px;height:10px;flex:1'></div><div id='grow-second' style='width:30px;height:10px;flex:1'></div></div><div style='display:flex;width:90px;height:20px;column-gap:10px'><div id='shrink-large' style='width:20px;height:10px;flex:0 1 60px'></div><div id='shrink-small' style='width:20px;height:10px;flex:0 1 40px'></div></div><div style='display:flex;width:80px;height:20px'><div id='auto-first' style='width:20px;height:10px;flex:auto'></div><div id='auto-second' style='width:20px;height:10px;flex:auto'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(140.0, 80.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("grow-first"), Rect::new(0.0, 0.0, 60.0, 10.0));
        assert_eq!(rect("grow-second"), Rect::new(60.0, 0.0, 60.0, 10.0));
        assert_eq!(rect("shrink-large"), Rect::new(0.0, 20.0, 48.0, 10.0));
        assert_eq!(rect("shrink-small"), Rect::new(58.0, 20.0, 32.0, 10.0));
        assert_eq!(rect("auto-first"), Rect::new(0.0, 40.0, 40.0, 10.0));
        assert_eq!(rect("auto-second"), Rect::new(40.0, 40.0, 40.0, 10.0));
    }

    #[test]
    fn flex_basis_with_wrapping_or_min_width_constraints_falls_back() {
        let document = parse(
            "<div style='display:flex;width:50px;flex-wrap:wrap'><div id='wrapped-first' style='width:20px;height:10px;flex-basis:30px'></div><div id='wrapped-next' style='width:20px;height:10px'></div></div><div style='display:flex;width:50px;flex-wrap:wrap'><div id='wrapped-percent-first' style='width:20px;height:10px;flex-basis:50%'></div><div id='wrapped-percent-next' style='width:20px;height:10px'></div></div><div style='display:flex;width:50px;flex-wrap:wrap'><div id='wrapped-shorthand-first' style='width:20px;height:10px;flex:1'></div><div id='wrapped-shorthand-next' style='width:20px;height:10px'></div></div><div style='display:flex;width:50px;height:30px'><div id='limited' style='width:20px;height:10px;flex-basis:30px;min-width:10px'></div><div id='limited-next' style='width:20px;height:10px'></div></div><div style='display:flex;width:50px;height:30px'><div id='limited-percent' style='width:20px;height:10px;flex-basis:50%;min-width:10px'></div><div id='limited-percent-next' style='width:20px;height:10px'></div></div><div style='display:flex;width:100px;height:30px'><img id='implicit' style='flex-basis:20px' src='missing.jpg' alt=''><div id='implicit-next' style='width:20px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(70.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(
            rect("wrapped-next").origin.y,
            rect("wrapped-first").origin.y + 10.0
        );
        assert_eq!(
            rect("wrapped-percent-next").origin.y,
            rect("wrapped-percent-first").origin.y + 10.0
        );
        assert_eq!(
            rect("wrapped-shorthand-next").origin.y,
            rect("wrapped-shorthand-first").origin.y + 10.0
        );
        assert_eq!(
            rect("limited-next").origin.y,
            rect("limited").origin.y + 10.0
        );
        assert_eq!(
            rect("limited-percent-next").origin.y,
            rect("limited-percent").origin.y + 10.0
        );
        let implicit = layout
            .images
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "implicit"))
            .unwrap()
            .rect;
        assert_eq!(implicit.size, Size::new(300.0, 150.0));
        assert_eq!(
            rect("implicit-next").origin.y,
            implicit.origin.y + implicit.size.height
        );
    }

    #[test]
    fn flex_shrink_falls_back_for_constraints_implicit_images_and_negative_content_size() {
        let document = parse(
            "<div style='display:flex;width:30px;height:30px'><div id='limited' style='width:20px;height:10px;max-width:30px'></div><div id='limited-next' style='width:20px;height:10px'></div></div><div style='display:flex;width:100px;height:30px'><img id='intrinsic' style='display:block' src='missing.jpg' alt='intrinsic'><div id='intrinsic-next' style='width:20px;height:10px'></div></div><div style='display:flex;width:10px;height:30px'><div id='floor-first' style='width:5px;height:10px;padding:5px'></div><div id='floor-second' style='width:5px;height:10px;padding:5px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 120.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(
            rect("limited-next").origin.y,
            rect("limited").origin.y + 10.0
        );
        assert_eq!(
            rect("intrinsic-next").origin.y,
            rect("intrinsic").origin.y + 150.0
        );
        assert_eq!(rect("floor-first").size.width, 15.0);
        assert_eq!(rect("floor-second").origin.x, 0.0);
        assert_eq!(
            rect("floor-second").origin.y,
            rect("floor-first").origin.y + 20.0
        );
    }

    #[test]
    fn flex_grow_resizes_fixed_dimension_replaced_items() {
        let document = parse(
            "<div style='display:flex;width:100px;height:20px'><img id='image' width='20' height='10' alt='' style='flex-grow:1'><div id='block' style='width:20px;height:10px;flex-grow:1'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 40.0), &FixedMeasurer).unwrap();
        let image_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "image"))
            .unwrap()
            .rect;
        let image = layout
            .images
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "image"))
            .unwrap()
            .rect;
        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "block"))
            .unwrap()
            .rect;

        assert_eq!(image_box, Rect::new(0.0, 0.0, 50.0, 10.0));
        assert_eq!(image, Rect::new(0.0, 0.0, 50.0, 10.0));
        assert_eq!(block, Rect::new(50.0, 0.0, 50.0, 10.0));
    }

    #[test]
    fn flex_grow_with_wrapping_or_main_size_constraints_uses_block_flow_fallback() {
        let document = parse(
            "<div style='display:flex;flex-wrap:wrap;width:100px'><div id='wrapped-first' style='width:20px;height:10px;flex-grow:1'></div><div id='wrapped-second' style='width:20px;height:10px'></div></div><div style='display:flex;width:100px;height:30px'><div id='limited' style='width:20px;height:10px;max-width:30px;flex-grow:1'></div><div id='limited-next' style='width:20px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("wrapped-first"), Rect::new(0.0, 0.0, 20.0, 10.0));
        assert_eq!(rect("wrapped-second"), Rect::new(0.0, 10.0, 20.0, 10.0));
        let limited = rect("limited");
        let limited_next = rect("limited-next");
        assert_eq!(limited.size.width, 20.0);
        assert_eq!(limited_next.origin.x, 0.0);
        assert_eq!(limited_next.origin.y, limited.origin.y + 10.0);
    }

    #[test]
    fn single_line_flex_column_gap_precedes_justify_content() {
        for (justify, expected) in [
            ("flex-start", [0.0, 30.0]),
            ("center", [25.0, 55.0]),
            ("flex-end", [50.0, 80.0]),
            ("space-between", [0.0, 80.0]),
            ("space-around", [12.5, 67.5]),
            ("space-evenly", [50.0 / 3.0, 190.0 / 3.0]),
        ] {
            let source = format!(
                "<div style='display:flex;width:100px;height:30px;column-gap:10px;justify-content:{justify}'><div id='first' style='width:20px;height:10px'></div><div id='second' style='width:20px;height:10px'></div></div>"
            );
            let document = parse(&source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(120.0, 80.0), &FixedMeasurer)
                    .unwrap();
            let x = |id| {
                layout
                    .boxes
                    .iter()
                    .find(|fragment| fragment.node == node_with_id(&document, id))
                    .unwrap()
                    .rect
                    .origin
                    .x
            };

            let actual = [x("first"), x("second")];
            if justify == "space-evenly" {
                for (actual, expected) in actual.into_iter().zip(expected) {
                    assert!((actual - expected).abs() < 0.001, "{justify}: {actual}");
                }
            } else {
                assert_eq!(actual, expected, "{justify}");
            }
        }
    }

    #[test]
    fn single_line_flex_space_around_centers_one_item_and_starts_overflow() {
        let document = parse(
            "<div id='single' style='display:flex;width:100px;height:20px;justify-content:space-around'><div id='single-item' style='width:20px;height:10px'></div></div><div id='overflow' style='display:flex;width:30px;height:20px;justify-content:space-around'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 80.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(x("single-item"), 40.0);
        assert_eq!([x("first"), x("second")], [0.0, 20.0]);
    }

    #[test]
    fn single_line_flex_space_evenly_centers_one_item_and_starts_overflow() {
        let document = parse(
            "<div id='empty' style='display:flex;width:100px;height:20px;justify-content:space-evenly'><div id='empty-item' style='display:none;width:20px;height:10px'></div></div><div id='single' style='display:flex;width:100px;height:20px;justify-content:space-evenly'><div id='single-item' style='width:20px;height:10px'></div></div><div id='overflow' style='display:flex;width:30px;height:20px;justify-content:space-evenly'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='second' style='width:20px;height:10px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 80.0), &FixedMeasurer).unwrap();
        let x = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .x
        };

        assert!(
            !layout
                .boxes
                .iter()
                .any(|fragment| fragment.node == node_with_id(&document, "empty-item"))
        );
        assert_eq!(x("single-item"), 40.0);
        assert_eq!([x("first"), x("second")], [0.0, 20.0]);
    }

    #[test]
    fn flex_gap_only_separates_adjacent_items_and_keeps_negative_space_at_start() {
        let document = parse(
            "<div id='single-row' style='display:flex;width:100px;height:20px;justify-content:center;column-gap:12px'><div id='single' style='width:10px;height:10px'></div></div><div id='overflow-row' style='display:flex;width:30px;gap:8px 12px'><div id='first' style='width:20px;height:10px;flex-shrink:0'></div><div id='hidden' style='display:none;width:20px;height:20px'></div><div id='second' style='width:20px;height:20px;flex-shrink:0'></div></div><div id='after' style='height:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 100.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("single"), Rect::new(45.0, 0.0, 10.0, 10.0));
        assert_eq!(rect("overflow-row").size.height, 20.0);
        assert_eq!(rect("first"), Rect::new(0.0, 20.0, 20.0, 10.0));
        assert_eq!(rect("second"), Rect::new(32.0, 20.0, 20.0, 20.0));
        assert_eq!(rect("after").origin.y, 40.0);
    }

    #[test]
    fn percentage_flex_gaps_use_container_content_dimensions() {
        let document = parse(
            "<div id='single' style='display:flex;width:100px;height:40px;gap:10%'><div id='single-first' style='width:20px;height:10px'></div><div id='single-second' style='width:20px;height:10px'></div></div><div id='auto' style='display:flex;flex-wrap:wrap;width:40px;column-gap:10%;row-gap:50%'><div id='auto-first' style='width:18px;height:10px'></div><div id='auto-second' style='width:18px;height:10px'></div><div id='auto-third' style='width:18px;height:10px'></div></div><div id='fixed' style='display:flex;flex-wrap:wrap;width:50px;height:50px;box-sizing:border-box;padding:5px;border:1px solid;column-gap:10%;row-gap:50%;align-content:flex-start'><div id='fixed-first' style='width:17px;height:10px'></div><div id='fixed-second' style='width:17px;height:10px'></div><div id='fixed-third' style='width:17px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 160.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("single-first").origin.x, 0.0);
        assert_eq!(rect("single-second").origin.x, 30.0);
        assert_eq!(rect("auto-second").origin.y, 40.0);
        assert_eq!(rect("auto-third").origin.y, 50.0);
        assert_eq!(rect("auto").size.height, 20.0);
        assert_eq!(rect("fixed-second").origin.y, 66.0);
        assert_eq!(rect("fixed-third").origin.y, 95.0);
    }

    #[test]
    fn font_relative_flex_gaps_reach_single_and_wrapped_layout() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><div id='single' style='display:flex;width:120px;height:20px;font-size:10px;gap:1em 2rem'><div id='single-first' style='width:20px;height:10px'></div><div id='single-second' style='width:20px;height:10px'></div></div><div id='wrapped' style='display:flex;flex-wrap:wrap;width:50px;font-size:10px;gap:2em 2rem'><a id='wrapped-first' href='https://example.test/1' style='display:block;width:20px;height:10px'></a><a id='wrapped-second' href='https://example.test/2' style='display:block;width:20px;height:10px'></a><div id='wrapped-third' style='width:20px;height:10px'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("single-first").origin.x, 0.0);
        assert_eq!(rect("single-second").origin.x, 60.0);
        assert_eq!(rect("wrapped-first").origin.y, 20.0);
        assert_eq!(rect("wrapped-second").origin.y, 50.0);
        assert_eq!(rect("wrapped-third").origin.y, 80.0);
        assert_eq!(rect("wrapped").size.height, 70.0);
    }

    #[test]
    fn relative_flex_gap_calculations_reach_single_and_wrapped_layout() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><div id='single' style='display:flex;width:120px;height:20px;font-size:10px;gap:calc(1em + 2px) calc(2rem + 4px)'><div id='single-first' style='width:20px;height:10px'></div><div id='single-second' style='width:20px;height:10px'></div></div><div id='wrapped' style='display:flex;flex-wrap:wrap;width:50px;font-size:10px;gap:calc(2em + 1px) calc(2rem + 4px)'><a id='wrapped-first' href='https://example.test/1' style='display:block;width:20px;height:10px'></a><a id='wrapped-second' href='https://example.test/2' style='display:block;width:20px;height:10px'></a><div id='wrapped-third' style='width:20px;height:10px'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("single-first").origin.x, 0.0);
        assert_eq!(rect("single-second").origin.x, 64.0);
        assert_eq!(rect("wrapped-first").origin.y, 20.0);
        assert_eq!(rect("wrapped-second").origin.y, 51.0);
        assert_eq!(rect("wrapped-third").origin.y, 82.0);
        assert_eq!(rect("wrapped").size.height, 72.0);
    }

    #[test]
    fn flex_replaced_items_share_row_and_unsupported_text_falls_back_to_block_flow() {
        let document = parse(
            "<div id='row' style='display:flex;width:80px;height:30px'><img id='first' width='20' height='10' alt=''><img id='second' width='30' height='20' alt=''></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 60.0), &FixedMeasurer).unwrap();
        let image_box = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };
        assert_eq!(image_box("first"), Rect::new(0.0, 0.0, 20.0, 10.0));
        assert_eq!(image_box("second"), Rect::new(20.0, 0.0, 30.0, 20.0));

        let document = parse(
            "<div style='display:flex;width:80px;height:40px'><div id='first' style='width:20px;height:10px'></div>text<div id='second' style='width:20px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let y = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
                .origin
                .y
        };
        assert_eq!([y("first"), y("second")], [0.0, 26.0]);
        assert_eq!(layout.peak_flex_item_capacity_bytes, 0);
    }

    #[test]
    fn flex_auto_height_falls_back_when_item_heights_are_indefinite() {
        let document = parse(
            "<div style='display:flex;width:80px'><div id='first' style='width:20px;height:auto'>a</div><div id='second' style='width:20px;height:auto'>b</div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let rect = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .rect
        };

        assert_eq!(rect("first"), Rect::new(0.0, 0.0, 20.0, 16.0));
        assert_eq!(rect("second"), Rect::new(0.0, 16.0, 20.0, 16.0));
        assert_eq!(layout.peak_flex_item_capacity_bytes, 0);
    }

    struct FixedMeasurer;
    struct SoftHyphenMeasurer;
    struct FullWidthMeasurer;
    struct KanaMeasurer;
    struct ZeroWidthFormatMeasurer;
    struct TabBoundaryMeasurer;
    #[derive(Clone, Copy)]
    enum TransformShapeMode {
        MidCodepoint,
        ExpandedLigature,
    }
    struct TransformRangeMeasurer {
        mode: TransformShapeMode,
        shaped_sources: RefCell<Vec<String>>,
        measured_sources: RefCell<Vec<String>>,
    }
    struct LigatureMeasurer {
        prefix_width: f32,
    }
    struct OverflowBaselineMeasurer {
        preceding_ascent: f32,
        preceding_descent: f32,
        input_ascent: f32,
    }

    #[test]
    fn intrinsic_replaced_size_obeys_each_min_max_constraint_case() {
        let cases = [
            ((0.0, None, 0.0, None), (32.0, 16.0)),
            ((0.0, Some(16.0), 0.0, None), (16.0, 8.0)),
            ((0.0, None, 0.0, Some(8.0)), (16.0, 8.0)),
            ((64.0, None, 0.0, None), (64.0, 32.0)),
            ((0.0, None, 32.0, None), (64.0, 32.0)),
            ((0.0, Some(16.0), 0.0, Some(4.0)), (8.0, 4.0)),
            ((64.0, None, 40.0, None), (80.0, 40.0)),
            ((0.0, Some(16.0), 20.0, None), (16.0, 20.0)),
            ((64.0, None, 0.0, Some(8.0)), (64.0, 8.0)),
        ];

        for ((min_width, max_width, min_height, max_height), expected) in cases {
            assert_eq!(
                constrain_replaced_intrinsic_size(
                    (32.0, 16.0),
                    min_width,
                    max_width,
                    min_height,
                    max_height,
                ),
                expected,
                "constraints {min_width}..{max_width:?} × {min_height}..{max_height:?}"
            );
        }
    }

    #[test]
    fn layout_keeps_copy_sources_in_dom_order_and_marks_hard_breaks() {
        let document = parse("<p>first</p><p>second<br><br>third</p>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let sources = layout
            .copy_text_nodes
            .iter()
            .map(|node| layout.text_sources.source(node.source).unwrap())
            .collect::<Vec<_>>();
        let breaks = layout
            .copy_text_nodes
            .iter()
            .map(|node| node.hard_breaks_before)
            .collect::<Vec<_>>();

        assert_eq!(sources, ["first", "second", "third"]);
        assert_eq!(breaks, [1, 1, 2]);
    }

    #[test]
    fn text_alignment_positions_wrapped_flow_content_and_inline_images() {
        let document = parse(include_str!("../../../tests/fixtures/text-alignment.html")).unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_x = |source: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Text(text)) if &**text == source)
                })
                .unwrap();
            output
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
                .rect
                .origin
                .x
        };
        let image_node = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.as_ref() == "img")
            })
            .unwrap();
        let image = output
            .images
            .iter()
            .find(|fragment| fragment.node == image_node)
            .unwrap();

        assert_eq!(text_x("ab"), 4.0);
        assert_eq!(image.rect.origin.x, 20.0);
        assert_eq!(text_x("cd"), 12.0);
        assert_eq!(text_x("xy"), 24.0);
        assert_eq!(text_x("st"), 0.0);
        assert_eq!(text_x("en"), 24.0);
    }

    #[test]
    fn text_align_last_affects_final_and_forced_break_lines_outside_justify() {
        let document = parse(
            "<div id='wrapped' style='width:32px;text-align:center;text-align-last:right'>aa bb cc</div><div id='forced' style='width:32px;text-align:left;text-align-last:right'>aa<br>bb cc</div><div id='newline' style='width:32px;white-space:pre-wrap;text-align:center;text-align-last:right'>aa\nbb cc</div><div id='nested' style='width:32px;text-align:left;text-align-last:right'>aa<div>bb</div>cc</div><div id='auto' style='width:32px;text-align:center;text-align-last:auto'>aa</div><div id='flex' style='display:flex;width:32px;text-align:center;text-align-last:right'>aa</div><div id='decorated' style='width:32px;text-align:left;text-align-last:right'>a<img id='aligned-image' width='8' height='8' style='padding:1px;border-style:solid;border-width:1px;background-color:#fedcba'></div><table style='width:32px'><tr><td id='cell' style='text-align:left;text-align-last:right'>aa</td></tr></table>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 200.0), &FixedMeasurer).unwrap();
        let text_x = |container: &str, value: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find(|fragment| {
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    let mut inside_container = false;
                    while let Some(node) = ancestor {
                        if node == container_node {
                            inside_container = true;
                            break;
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    if !inside_container {
                        return false;
                    }
                    let source = output.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    source.get(start..end) == Some(value)
                })
                .unwrap()
                .rect
                .origin
                .x
        };

        assert_eq!(text_x("wrapped", "aa"), 8.0);
        assert_eq!(text_x("wrapped", "bb"), 8.0);
        assert_eq!(text_x("wrapped", "cc"), 16.0);
        assert_eq!(text_x("forced", "aa"), 16.0);
        assert_eq!(text_x("forced", "bb"), 0.0);
        assert_eq!(text_x("forced", "cc"), 16.0);
        assert_eq!(text_x("newline", "aa"), 16.0);
        assert_eq!(text_x("newline", "bb"), 4.0);
        assert_eq!(text_x("newline", "cc"), 16.0);
        assert_eq!(text_x("nested", "aa"), 16.0);
        assert_eq!(text_x("nested", "bb"), 16.0);
        assert_eq!(text_x("nested", "cc"), 16.0);
        assert_eq!(text_x("auto", "aa"), 8.0);
        assert_eq!(text_x("flex", "aa"), 8.0);
        assert_eq!(
            styles.get(node_with_id(&document, "auto")).text_align_last,
            TextAlignLast::Auto
        );
        let image_node = node_with_id(&document, "aligned-image");
        let image = output
            .images
            .iter()
            .find(|fragment| fragment.node == image_node)
            .unwrap();
        let image_box = output
            .boxes
            .iter()
            .find(|fragment| fragment.node == image_node)
            .unwrap();
        assert_eq!(image_box.rect.origin.x, 20.0);
        assert_eq!(image.rect.origin.x, 22.0);
        let cell_node = node_with_id(&document, "cell");
        let cell_box = output
            .boxes
            .iter()
            .find(|fragment| fragment.node == cell_node)
            .unwrap();
        let cell_text = output
            .text
            .iter()
            .find(|fragment| {
                fragment.node == document.node(cell_node).unwrap().first_child().unwrap()
            })
            .unwrap();
        assert_eq!(cell_text.rect.origin.x, cell_box.rect.origin.x + 16.0);
    }

    #[test]
    fn text_justify_distributes_collapsed_spaces_only_on_eligible_soft_lines() {
        let document = parse(
            "<div id='wrapped' style='width:44px;text-align:justify'>aa bb cc</div><div id='forced' style='width:44px;text-align:justify;text-align-last:right'>aa bb<br>cc</div><div id='unexpandable' style='width:28px;text-align:justify;text-align-last:right'>aa bb cc</div><div id='exact' style='width:40px;text-align:justify'>aa bb cc</div><div id='word' style='width:24px;text-align:justify'>abcdef</div><div id='preserved' style='width:44px;text-align:justify;white-space:pre-wrap'>aa bb cc</div><div id='flex' style='display:flex;width:44px;text-align:justify;text-align-last:right'><div style='width:44px'>aa bb cc</div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 300.0), &FixedMeasurer).unwrap();
        let text_position = |container: &str, value: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    let mut inside_container = false;
                    while let Some(node) = ancestor {
                        if node == container_node {
                            inside_container = true;
                            break;
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    if !inside_container {
                        return None;
                    }
                    let source = output.text_sources.source(fragment.source)?;
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    (source.get(start..end) == Some(value))
                        .then_some((fragment.rect.origin.x, fragment.rect.origin.y))
                })
                .unwrap_or_else(|| panic!("missing {value:?} text in {container:?}"))
        };

        assert_eq!(text_position("wrapped", "aa").0, 0.0);
        assert_eq!(text_position("wrapped", "bb"), (28.0, 0.0));
        assert_eq!(text_position("wrapped", "cc"), (0.0, 16.0));
        assert_eq!(text_position("forced", "aa").0, 4.0);
        assert_eq!(text_position("forced", "bb").0, 28.0);
        assert_eq!(text_position("forced", "cc").0, 28.0);
        assert_eq!(text_position("unexpandable", "aa").0, 12.0);
        assert_eq!(text_position("exact", "bb").0, 24.0);
        assert_eq!(text_position("word", "abcdef").0, 0.0);
        assert_eq!(text_position("preserved", "bb").0, 24.0);
        assert_eq!(text_position("flex", "bb").0, 24.0);

        assert_eq!(
            styles.get(node_with_id(&document, "wrapped")).text_align,
            TextAlign::Justify
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "wrapped"))
                .text_align_last,
            TextAlignLast::Auto
        );
        assert!(output.peak_justify_opportunity_capacity_bytes >= std::mem::size_of::<f32>());
        assert_eq!(
            output
                .memory_stats()
                .peak_justify_opportunity_capacity_bytes,
            output.peak_justify_opportunity_capacity_bytes
        );
    }

    #[test]
    fn text_justify_none_disables_owned_spaces_and_keeps_last_line_alignment() {
        let document = parse(
            "<div id='disabled-soft' style='width:44px;text-align:justify;text-justify:none'>aa bb cc</div><div id='inter-word-soft' style='width:44px;text-align:justify;text-justify:inter-word'>aa bb cc</div><div id='disabled-final' style='width:80px;text-align:left;text-align-last:justify;text-justify:none'>aa bb cc</div><div id='disabled-forced' style='width:80px;text-align:left;text-align-last:justify;text-justify:none'>aa bb<br>cc</div><div id='mixed' style='width:68px;text-align:left;text-align-last:justify;text-justify:none'><span style='text-justify:none'>aa </span><span style='text-justify:auto'>bb cc</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 300.0), &FixedMeasurer).unwrap();
        let text_position = |container: &str, value: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            let source = output.text_sources.source(fragment.source)?;
                            let start = fragment.range.start as usize;
                            let end = start + fragment.range.len as usize;
                            if source.get(start..end) == Some(value) {
                                return Some((fragment.rect.origin.x, fragment.rect.origin.y));
                            }
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .unwrap_or_else(|| panic!("missing {value:?} text in {container:?}"))
        };

        assert_eq!(text_position("disabled-soft", "bb").0, 24.0);
        assert_eq!(text_position("inter-word-soft", "bb").0, 28.0);
        assert_eq!(text_position("disabled-final", "aa").0, 8.0);
        assert_eq!(text_position("disabled-forced", "aa").0, 20.0);
        assert_eq!(text_position("disabled-forced", "bb").0, 44.0);
        assert_eq!(text_position("mixed", "aa").0, 0.0);
        assert_eq!(text_position("mixed", "bb").0, 24.0);
        assert_eq!(text_position("mixed", "cc").0, 52.0);
    }

    #[test]
    fn text_justify_inter_character_uses_shaped_cluster_boundaries_and_preserves_ligatures() {
        let document = parse(
            "<div id='cjk' style='width:40px;text-align:left;text-align-last:justify;text-justify:inter-character'>日本語</div><div id='ligature' style='width:24px;text-align:left;text-align-last:justify;text-justify:distribute'>fi</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let cjk_layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let cjk = cjk_layout
            .text
            .iter()
            .find(|fragment| {
                let source = cjk_layout.text_sources.source(fragment.source).unwrap();
                &source[fragment.range.start as usize
                    ..(fragment.range.start + fragment.range.len) as usize]
                    == "日本語"
            })
            .unwrap();
        assert_eq!(cjk.rect.size.width, 40.0);
        assert_eq!(cjk.letter_spacing, 8.0);
        assert_eq!(
            styles.text_justify(node_with_id(&document, "cjk")),
            TextJustify::InterCharacter
        );

        let ligature_layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 100.0),
            &LigatureMeasurer { prefix_width: 5.0 },
        )
        .unwrap();
        let ligature = ligature_layout
            .text
            .iter()
            .find(|fragment| {
                let source = ligature_layout
                    .text_sources
                    .source(fragment.source)
                    .unwrap();
                &source[fragment.range.start as usize
                    ..(fragment.range.start + fragment.range.len) as usize]
                    == "fi"
            })
            .unwrap();
        assert_eq!(ligature.rect.origin.x, 7.0);
        assert_eq!(ligature.rect.size.width, 10.0);
        assert_eq!(ligature.letter_spacing, 0.0);
    }

    #[test]
    fn text_justify_inter_character_distributes_across_many_inline_fragments() {
        let document = parse(
            "<div style='width:80px;text-align:left;text-align-last:justify;text-justify:inter-character'><span>日本</span><span>日本</span><span>日本</span><span>日本</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let fragments = layout
            .text
            .iter()
            .filter(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                source.get(start..end) == Some("日本")
            })
            .collect::<Vec<_>>();

        assert_eq!(fragments.len(), 4);
        for (index, fragment) in fragments.into_iter().enumerate() {
            assert_eq!(fragment.rect.origin.x, index as f32 * 20.0);
            assert_eq!(fragment.rect.size.width, 20.0);
            assert_eq!(fragment.letter_spacing, 4.0);
        }
    }

    #[test]
    fn text_align_last_justify_expands_final_and_forced_lines_only() {
        let document = parse(
            "<div id='final' style='width:80px;text-align:left;text-align-last:justify'>aa bb cc</div><div id='forced' style='width:80px;text-align:left;text-align-last:justify'>aa bb<br>cc</div><div id='unexpandable' style='width:80px;text-align:left;text-align-last:justify'>abcdef</div><div id='soft' style='width:56px;text-align:left;text-align-last:justify'>aa bb cc</div><div id='automatic' style='width:80px;text-align:justify'>aa bb</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 300.0), &FixedMeasurer).unwrap();
        let text_position = |container: &str, value: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            let source = output.text_sources.source(fragment.source)?;
                            let start = fragment.range.start as usize;
                            let end = start + fragment.range.len as usize;
                            if source.get(start..end) == Some(value) {
                                return Some((fragment.rect.origin.x, fragment.rect.origin.y));
                            }
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .unwrap_or_else(|| panic!("missing {value:?} text in {container:?}"))
        };

        assert_eq!(text_position("final", "aa").0, 0.0);
        assert_eq!(text_position("final", "bb").0, 32.0);
        assert_eq!(text_position("final", "cc").0, 64.0);
        assert_eq!(text_position("forced", "bb").0, 64.0);
        assert_eq!(text_position("forced", "cc").0, 32.0);
        assert_eq!(text_position("unexpandable", "abcdef").0, 16.0);
        assert_eq!(text_position("soft", "bb").0, 24.0);
        assert_eq!(text_position("soft", "cc").0, 20.0);
        assert_eq!(text_position("automatic", "bb").0, 24.0);
    }

    #[test]
    fn text_align_justify_all_expands_soft_final_and_forced_lines() {
        let document = parse(
            "<div id='final' style='width:80px;text-align:justify-all'>aa bb cc</div><div id='forced' style='width:80px;text-align:justify-all'>aa bb<br>cc</div><div id='soft' style='width:44px;text-align:justify-all'>aa bb cc</div><div id='unexpandable' style='width:80px;text-align:justify-all'>abcdef</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 300.0), &FixedMeasurer).unwrap();
        let text_position = |container: &str, value: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            let source = output.text_sources.source(fragment.source)?;
                            let start = fragment.range.start as usize;
                            let end = start + fragment.range.len as usize;
                            if source.get(start..end) == Some(value) {
                                return Some((fragment.rect.origin.x, fragment.rect.origin.y));
                            }
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .unwrap_or_else(|| panic!("missing {value:?} text in {container:?}"))
        };

        assert_eq!(text_position("final", "aa").0, 0.0);
        assert_eq!(text_position("final", "bb").0, 32.0);
        assert_eq!(text_position("final", "cc").0, 64.0);
        assert_eq!(text_position("forced", "bb").0, 64.0);
        assert_eq!(text_position("forced", "cc").0, 32.0);
        assert_eq!(text_position("soft", "bb").0, 28.0);
        assert_eq!(text_position("soft", "cc").0, 14.0);
        assert_eq!(text_position("unexpandable", "abcdef").0, 16.0);

        let computed = styles.get(node_with_id(&document, "final"));
        assert_eq!(computed.text_align, TextAlign::Justify);
        assert_eq!(computed.text_align_last, TextAlignLast::Justify);
    }

    #[test]
    fn text_justify_leaves_bidirectional_lines_at_the_start_fallback() {
        let document = parse(
            "<div id='justify' style='width:70px;text-align:justify'>aa אבג cc</div><div id='left' style='width:70px;text-align:left'>aa אבג cc</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let positions = |container: &str| {
            let container_node = node_with_id(&document, container);
            let mut result = output
                .text
                .iter()
                .filter_map(|fragment| {
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            return Some((fragment.range.start, fragment.rect.origin.x));
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .collect::<Vec<_>>();
            result.sort_unstable_by_key(|(start, _)| *start);
            result
        };

        assert_eq!(positions("justify"), positions("left"));
    }

    #[test]
    fn text_indent_applies_to_the_first_formatted_line_only() {
        let document = parse(
            "<div id='positive' style='width:48px;text-indent:8px'>ab cd ef</div><div id='percentage' style='width:80px;text-indent:10%'>xy</div><div id='negative' style='width:48px;text-indent:-8px'>no</div><div id='forced' style='width:48px;text-indent:8px'>hi<br>bye</div><table style='width:60px'><tr><td style='text-indent:4px'>cell</td></tr></table>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 200.0), &FixedMeasurer).unwrap();
        let fragment_x = |node_id, text: &str| {
            output
                .text
                .iter()
                .find(|fragment| {
                    if fragment.node != node_id {
                        return false;
                    }
                    let source = output.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    source.get(start..end) == Some(text)
                })
                .unwrap_or_else(|| {
                    let fragments = output
                        .text
                        .iter()
                        .filter(|fragment| fragment.node == node_id)
                        .map(|fragment| {
                            let source = output.text_sources.source(fragment.source).unwrap();
                            let start = fragment.range.start as usize;
                            let end = start + fragment.range.len as usize;
                            (
                                source.get(start..end).unwrap_or("<invalid>"),
                                fragment.rect.origin.x,
                            )
                        })
                        .collect::<Vec<_>>();
                    panic!("missing text fragment {text:?} for node {node_id:?}: {fragments:?}");
                })
                .rect
                .origin
                .x
        };
        let text_node = |source: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Text(text)) if &**text == source)
                })
                .unwrap()
        };

        let positive_node = text_node("ab cd ef");
        assert_eq!(fragment_x(positive_node, "ab"), 8.0);
        assert_eq!(fragment_x(positive_node, "cd"), 32.0);
        assert_eq!(fragment_x(positive_node, "ef"), 0.0);
        assert_eq!(fragment_x(text_node("xy"), "xy"), 8.0);
        assert_eq!(fragment_x(text_node("no"), "no"), -8.0);
        assert_eq!(fragment_x(text_node("hi"), "hi"), 8.0);
        let forced_line = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == "bye")
            })
            .unwrap();
        assert_eq!(fragment_x(forced_line, "bye"), 0.0);
        assert_eq!(fragment_x(text_node("cell"), "cell"), 4.0);
    }

    #[test]
    fn text_indent_each_line_reindents_only_after_forced_breaks() {
        let document = parse(
            "<div id='soft' style='width:48px;text-indent:8px each-line'>ab cd ef</div><div id='forced' style='width:48px;text-indent:8px each-line'>pq<br>rs tu</div><div id='newline' style='width:48px;text-indent:8px each-line;white-space:pre-line'>vw\nxy</div><div id='percentage' style='width:80px;text-indent:10% each-line'>uv<br>wx</div><table style='width:60px'><tr><td id='cell' style='text-indent:4px each-line'>jk<br>lm</td></tr></table>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 200.0), &FixedMeasurer).unwrap();
        let fragment_x = |container: &str, expected_text: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let source = output.text_sources.source(fragment.source)?;
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    if source.get(start..end) != Some(expected_text) {
                        return None;
                    }
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            return Some(fragment.rect.origin.x);
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .unwrap_or_else(|| panic!("missing {expected_text:?} in {container}"))
        };

        assert_eq!(fragment_x("soft", "ab"), 8.0);
        assert_eq!(fragment_x("soft", "ef"), 0.0);
        assert_eq!(fragment_x("forced", "pq"), 8.0);
        assert_eq!(fragment_x("forced", "rs"), 8.0);
        assert_eq!(fragment_x("newline", "vw"), 8.0);
        assert_eq!(fragment_x("newline", "xy"), 8.0);
        assert_eq!(fragment_x("percentage", "uv"), 8.0);
        assert_eq!(fragment_x("percentage", "wx"), 8.0);
        assert_eq!(fragment_x("cell", "jk"), 4.0);
        assert_eq!(fragment_x("cell", "lm"), 4.0);
    }

    #[test]
    fn text_indent_soft_wraps_use_the_unindented_content_width() {
        let document = parse(
            "<div id='first' style='width:40px;text-indent:8px'>aa bb cc dd</div><div id='each-line' style='width:40px;text-indent:8px each-line'>xx<br>aa bb cc dd</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 200.0), &FixedMeasurer).unwrap();
        let fragment_position = |container: &str, expected_text: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let source = output.text_sources.source(fragment.source)?;
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    if source.get(start..end) != Some(expected_text) {
                        return None;
                    }
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            return Some(fragment.rect.origin);
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .unwrap_or_else(|| panic!("missing {expected_text:?} in {container}"))
        };

        let first_bb = fragment_position("first", "bb");
        let first_cc = fragment_position("first", "cc");
        assert_eq!(first_bb.y, first_cc.y);
        assert_eq!(first_bb.x, 0.0);

        let each_line_aa = fragment_position("each-line", "aa");
        let each_line_bb = fragment_position("each-line", "bb");
        let each_line_cc = fragment_position("each-line", "cc");
        assert_eq!(each_line_aa.x, 8.0);
        assert_eq!(each_line_bb.x, 0.0);
        assert_eq!(each_line_bb.y, each_line_cc.y);
    }

    #[test]
    fn text_indent_percentage_calculations_resolve_after_inheritance() {
        let document = parse(
            "<div id='direct' style='width:100px;font-size:10px;text-indent:calc(10% + 1em)'>aa</div><div id='parent' style='width:100px;font-size:10px;text-indent:calc(10% + 1em)'><div id='wide-child' style='width:200px;font-size:20px'>bb</div></div><table style='width:100px'><tbody><tr><td id='cell' style='width:100px;text-indent:calc(10% + 4px)'>cc</td></tr></tbody></table>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(300.0, 100.0), &FixedMeasurer).unwrap();
        let fragment_x = |container: &str, expected_text: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let source = output.text_sources.source(fragment.source)?;
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    if source.get(start..end) != Some(expected_text) {
                        return None;
                    }
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            return Some(fragment.rect.origin.x);
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .unwrap_or_else(|| panic!("missing {expected_text:?} in {container}"))
        };

        assert_eq!(fragment_x("direct", "aa"), 20.0);
        assert_eq!(fragment_x("wide-child", "bb"), 30.0);
        assert_eq!(fragment_x("cell", "cc"), 14.0);
    }

    #[test]
    fn text_indent_hanging_composes_with_each_line_and_forced_breaks() {
        let document = parse(
            "<div id='soft' style='width:40px;text-indent:8px hanging'>aa bb cc dd</div><div id='forced' style='width:40px;text-indent:hanging 8px'>xx<br>aa bb cc dd</div><div id='both' style='width:40px;text-indent:8px hanging each-line'>xx<br>aa bb cc dd</div><div id='inline' style='width:40px;text-indent:8px hanging'>aa bb <span>cc dd</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 200.0), &FixedMeasurer).unwrap();
        let fragment_position = |container: &str, expected_text: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find_map(|fragment| {
                    let source = output.text_sources.source(fragment.source)?;
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    if source.get(start..end) != Some(expected_text) {
                        return None;
                    }
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            return Some(fragment.rect.origin);
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .unwrap_or_else(|| panic!("missing {expected_text:?} in {container}"))
        };

        let soft_first = fragment_position("soft", "aa");
        let soft_last = fragment_position("soft", "dd");
        assert_eq!(soft_first.x, 0.0);
        assert_eq!(soft_last.x, 8.0);
        assert!(soft_last.y > soft_first.y);

        let forced_first = fragment_position("forced", "xx");
        let forced_after_break = fragment_position("forced", "aa");
        let forced_soft_wrap = fragment_position("forced", "cc");
        assert_eq!(forced_first.x, 0.0);
        assert_eq!(forced_after_break.x, 8.0);
        assert_eq!(forced_soft_wrap.x, 8.0);

        let both_after_break = fragment_position("both", "aa");
        let both_soft_wrap = fragment_position("both", "dd");
        assert_eq!(both_after_break.x, 0.0);
        assert_eq!(both_soft_wrap.x, 8.0);
        assert!(both_soft_wrap.y > both_after_break.y);

        let inline_soft_wrap = fragment_position("inline", "dd");
        assert_eq!(inline_soft_wrap.x, 8.0);
    }

    #[test]
    fn font_relative_text_indent_only_moves_the_first_wrapped_line() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><div id='target' style='width:48px;font-size:10px;text-indent:calc(1em + 1rem)'>ab cd ef</div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 200.0), &FixedMeasurer).unwrap();
        let text_node = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == "ab cd ef")
            })
            .unwrap();
        let fragment_x = |text: &str| {
            output
                .text
                .iter()
                .find(|fragment| {
                    if fragment.node != text_node {
                        return false;
                    }
                    let source = output.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    source.get(start..end) == Some(text)
                })
                .map(|fragment| fragment.rect.origin.x)
                .unwrap()
        };

        assert_eq!(fragment_x("ab"), 30.0);
        assert_eq!(fragment_x("cd"), 0.0);
    }

    #[test]
    fn collapsed_gap_merge_preserves_a_one_ulp_inline_edge() {
        let separated_document = parse(
            "<div style='font-size:2px'>a<span style='border-left:0.00000011920928955078125px solid red'> b</span></div>",
        )
        .unwrap();
        let separated_styles = compute_styles(&separated_document);
        let separated_layout = layout_document(
            &separated_document,
            &separated_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let fragment_geometry = |layout: &LayoutOutput, text: &str| {
            layout
                .text
                .iter()
                .find(|fragment| {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    source.get(start..end) == Some(text)
                })
                .map(|fragment| (fragment.rect.size.width, fragment.collapsed_spacing))
                .unwrap_or_else(|| panic!("missing {text:?} text fragment"))
        };
        assert_eq!(fragment_geometry(&separated_layout, "a"), (1.0, 0.0));

        let adjacent_document = parse("<div style='font-size:2px'>a b</div>").unwrap();
        let adjacent_styles = compute_styles(&adjacent_document);
        let adjacent_layout = layout_document(
            &adjacent_document,
            &adjacent_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(fragment_geometry(&adjacent_layout, "a").1, 1.0);
    }

    #[test]
    fn word_spacing_updates_collapsed_gaps_wrapping_and_inline_placements() {
        let document = parse(
            "<div id='normal'>aa bb</div><div id='positive' style='word-spacing:6px'>aa bb</div><div id='negative' style='word-spacing:-4px'>aa bb</div><div id='compressed' style='word-spacing:-4096px'>aa bb</div><div id='preserved-baseline' style='white-space:pre'>aa bb</div><div id='preserved' style='white-space:pre;word-spacing:6px'>aa bb</div><div id='wrapped' style='width:44px;word-spacing:6px'>aa bb</div><div id='preline' style='white-space:pre-line;word-spacing:6px'>aa\nbb</div><div id='inline' style='word-spacing:6px'>aa <span style='border-left:1px solid red'>bb</span></div><div id='boundary' style='word-spacing:6px'>aa <span style='word-spacing:-4px'>bb</span></div><div id='image' style='word-spacing:6px'>aa <img width='8' height='8'></div><div id='control' style='word-spacing:6px'>aa <input id='field' size='1'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 300.0), &FixedMeasurer).unwrap();
        let fragment_for = |container: &str, value: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .find(|fragment| {
                    let source = output.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    if source.get(start..end) != Some(value) {
                        return false;
                    }
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            return true;
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    false
                })
                .unwrap_or_else(|| panic!("missing {value:?} in {container:?}"))
        };
        let word_x = |container, value| fragment_for(container, value).rect.origin.x;
        let text_geometry = |container: &str| {
            let container_node = node_with_id(&document, container);
            output
                .text
                .iter()
                .filter_map(|fragment| {
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container_node {
                            return Some((fragment.rect.origin.x, fragment.rect.size));
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    None
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(word_x("normal", "bb"), 24.0);
        assert_eq!(word_x("positive", "bb"), 30.0);
        assert_eq!(word_x("negative", "bb"), 20.0);
        assert_eq!(word_x("compressed", "bb"), 16.0);
        assert_eq!(
            text_geometry("preserved"),
            text_geometry("preserved-baseline")
        );
        assert!(
            fragment_for("wrapped", "bb").rect.origin.y
                > fragment_for("wrapped", "aa").rect.origin.y
        );
        assert_eq!(word_x("preline", "bb"), 0.0);
        assert!(
            fragment_for("preline", "bb").rect.origin.y
                > fragment_for("preline", "aa").rect.origin.y
        );
        assert_eq!(word_x("inline", "bb"), 31.0);
        assert_eq!(word_x("boundary", "bb"), 30.0);
        assert_eq!(output.images[0].rect.origin.x, 30.0);
        assert_eq!(
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "field"))
                .unwrap()
                .rect
                .origin
                .x,
            30.0
        );
        assert_eq!(
            output
                .copy_text_nodes
                .iter()
                .filter_map(|copy_node| output.text_sources.source(copy_node.source))
                .find(|source| *source == "aa bb"),
            Some("aa bb")
        );
    }

    #[test]
    fn font_relative_word_spacing_reaches_wrapped_collapsed_gaps() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><div id='relative' style='width:64px;font-size:16px;word-spacing:calc(1em + .5rem)'>aa bb</div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let container = node_with_id(&document, "relative");
        let fragment_for = |value: &str| {
            output
                .text
                .iter()
                .find(|fragment| {
                    let source = output.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    if source.get(start..end) != Some(value) {
                        return false;
                    }
                    let mut ancestor = document.node(fragment.node).and_then(|node| node.parent());
                    while let Some(node) = ancestor {
                        if node == container {
                            return true;
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    false
                })
                .unwrap_or_else(|| panic!("missing {value:?} in relative word-spacing fixture"))
        };
        let first = fragment_for("aa");
        let second = fragment_for("bb");

        assert_eq!(first.rect.origin.x, 0.0);
        assert_eq!(second.rect.origin.x, 0.0);
        assert!(second.rect.origin.y > first.rect.origin.y);
    }

    #[test]
    fn nowrap_suppresses_soft_wraps_across_inline_descendants_and_keeps_br_breaks() {
        let document = parse(
            "<div id='normal'>aa bb cc</div><div style='white-space:nowrap'>xx <span>yy zz</span><span id='reset' style='white-space:normal'>aa bb cc</span><br>dd ee</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(24.0, 120.0), &FixedMeasurer).unwrap();
        let text_node = |content: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Text(text)) if &**text == content)
                })
                .unwrap_or_else(|| panic!("missing text node {content:?}"))
        };
        let y_positions = |node| {
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .map(|fragment| fragment.rect.origin.y)
                .collect::<Vec<_>>()
        };

        let normal_positions = y_positions(text_node("aa bb cc"));
        assert!(normal_positions.windows(2).any(|pair| pair[0] < pair[1]));

        let before_break_y = y_positions(text_node("xx "))[0];
        let nested_y = y_positions(text_node("yy zz"))[0];
        let reset = node_with_id(&document, "reset");
        let overridden_text_node = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    node.parent() == Some(reset)
                        && matches!(node.kind(), NodeKind::Text(text) if &**text == "aa bb cc")
                })
            })
            .expect("missing reset span text");
        let overridden_positions = y_positions(overridden_text_node);
        let after_break_y = y_positions(text_node("dd ee"))[0];
        assert_eq!(before_break_y, nested_y);
        assert!(
            overridden_positions
                .windows(2)
                .any(|pair| pair[0] < pair[1])
        );
        assert!(after_break_y > before_break_y);
    }

    #[test]
    fn pre_preserves_spaces_breaks_inline_content_and_overflow() {
        let document = parse(
            "<div id='pre' style='width:24px;white-space:pre;overflow-wrap:anywhere'> aa   bb  \n\ncc\n<span id='inline'> tail </span><br>dd</div><pre id='default' style='width:24px'>aa   bb</pre><div id='reset' style='width:24px;white-space:pre'><span style='white-space:normal'>aa bb cc</span></div><div id='spaces' style='white-space:pre'>   </div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 200.0), &FixedMeasurer).unwrap();
        let text_node = |content: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Text(text)) if &**text == content)
                })
                .unwrap_or_else(|| panic!("missing text node {content:?}"))
        };
        let fragments_for = |node| {
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .collect::<Vec<_>>()
        };
        let text_for = |fragment: &super::TextFragment| {
            let source = layout
                .text_sources
                .rendered_source(fragment.source)
                .unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            assert!(source.is_char_boundary(start));
            assert!(source.is_char_boundary(end));
            source[start..end].to_owned()
        };

        let preserved_node = text_node(" aa   bb  \n\ncc\n");
        let preserved_fragments = fragments_for(preserved_node);
        assert_eq!(
            preserved_fragments
                .iter()
                .map(|fragment| text_for(fragment))
                .collect::<Vec<_>>(),
            [" aa   bb  ".to_owned(), "cc".to_owned()]
        );
        assert_eq!(preserved_fragments[0].rect.size.width, 80.0);
        assert_eq!(
            preserved_fragments[1].rect.origin.y - preserved_fragments[0].rect.origin.y,
            32.0
        );
        let mut covered = vec![false; " aa   bb  \n\ncc\n".len()];
        for fragment in &preserved_fragments {
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            for byte in &mut covered[start..end] {
                assert!(!*byte, "overlapping pre source range");
                *byte = true;
            }
        }
        for (index, character) in " aa   bb  \n\ncc\n".char_indices() {
            let covered_character = (index..index + character.len_utf8()).all(|byte| covered[byte]);
            assert_eq!(covered_character, character != '\n');
        }

        let inline_fragment = fragments_for(text_node(" tail "))[0];
        assert_eq!(text_for(inline_fragment), " tail ");
        assert_eq!(inline_fragment.rect.size.width, 48.0);
        assert_eq!(
            inline_fragment.rect.origin.y,
            preserved_fragments[1].rect.origin.y + 16.0
        );
        let br_following_fragment = fragments_for(text_node("dd"))[0];
        assert_eq!(
            br_following_fragment.rect.origin.y,
            inline_fragment.rect.origin.y + 16.0
        );

        let default_pre = fragments_for(text_node("aa   bb"));
        assert_eq!(default_pre.len(), 1);
        assert_eq!(default_pre[0].rect.size.width, 56.0);

        let preserved_spaces = fragments_for(text_node("   "));
        assert_eq!(preserved_spaces.len(), 1);
        assert_eq!(preserved_spaces[0].rect.size.width, 24.0);

        let reset = fragments_for(text_node("aa bb cc"));
        assert!(
            reset
                .windows(2)
                .any(|pair| pair[0].rect.origin.y < pair[1].rect.origin.y)
        );
    }

    #[test]
    fn pre_wrap_preserves_space_sequences_and_forced_line_feeds_while_wrapping() {
        let document = parse(
            "<div id='wrap' style='width:24px;white-space:pre-wrap'>aa   bb\ncc  dd</div><div id='anywhere' style='width:24px;white-space:pre-wrap;overflow-wrap:anywhere'>abcdef</div><div id='midline' style='width:40px'>xx<span style='white-space:pre-wrap'>bb   cc</span></div><div id='spaces' style='white-space:pre-wrap'>   </div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 120.0), &FixedMeasurer).unwrap();
        let node = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == "aa   bb\ncc  dd")
            })
            .unwrap();
        let fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == node)
            .collect::<Vec<_>>();
        let fragment_text = |fragment: &super::TextFragment| {
            let source = layout.text_sources.source(fragment.source).unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            source[start..end].to_owned()
        };

        assert_eq!(
            fragments
                .iter()
                .map(|fragment| fragment_text(fragment))
                .collect::<Vec<_>>(),
            ["aa", "   ", "bb", "cc", "  ", "dd"]
        );
        assert_eq!(fragments[1].rect.size.width, 24.0);
        assert_eq!(
            fragments[2].rect.origin.y - fragments[0].rect.origin.y,
            16.0
        );
        assert_eq!(
            fragments[3].rect.origin.y - fragments[2].rect.origin.y,
            16.0
        );
        assert_eq!(
            fragments[5].rect.origin.y - fragments[3].rect.origin.y,
            16.0
        );

        let anywhere_node = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == "abcdef")
            })
            .unwrap();
        let anywhere_fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == anywhere_node)
            .collect::<Vec<_>>();
        assert_eq!(
            anywhere_fragments
                .iter()
                .map(|fragment| {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    source[start..start + fragment.range.len as usize].to_owned()
                })
                .collect::<Vec<_>>(),
            ["abc", "def"]
        );

        let midline_node = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == "bb   cc")
            })
            .unwrap();
        let midline_word = layout
            .text
            .iter()
            .find(|fragment| {
                if fragment.node != midline_node {
                    return false;
                }
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                &source[start..start + fragment.range.len as usize] == "bb"
            })
            .unwrap();
        let midline_spaces = layout
            .text
            .iter()
            .find(|fragment| {
                if fragment.node != midline_node {
                    return false;
                }
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                &source[start..start + fragment.range.len as usize] == "   "
            })
            .unwrap();
        let preceding_fragment = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                &source[start..start + fragment.range.len as usize] == "xx"
            })
            .unwrap();
        assert_eq!(midline_word.rect.origin.x, 16.0);
        assert_eq!(midline_word.rect.origin.y, preceding_fragment.rect.origin.y);
        assert_eq!(midline_spaces.rect.origin.x, 32.0);
        assert_eq!(
            midline_spaces.rect.origin.y,
            preceding_fragment.rect.origin.y
        );

        let spaces_element = node_with_id(&document, "spaces");
        let spaces_node = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    node.parent() == Some(spaces_element)
                        && matches!(node.kind(), NodeKind::Text(text) if &**text == "   ")
                })
            })
            .unwrap();
        let spaces_fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == spaces_node)
            .unwrap();
        assert_eq!(spaces_fragment.rect.size.width, 24.0);
    }

    #[test]
    fn break_spaces_wraps_preserved_spaces_individually_and_counts_trailing_width() {
        let document = parse(
            "<div id='break' style='width:16px;white-space:break-spaces'>a   b</div><div id='pre-wrap' style='width:16px;white-space:pre-wrap'>a   b</div><div id='trailing' style='width:16px;white-space:break-spaces'>   </div><div id='forced' style='width:16px;white-space:break-spaces'>a\n\nb<br>c</div><div id='unicode' style='width:16px;white-space:break-spaces'>a\u{2003}b</div><div id='nbsp' style='width:16px;white-space:break-spaces'>a&#160;b</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 120.0), &FixedMeasurer).unwrap();
        let fragments_for = |id: &str| {
            let element = node_with_id(&document, id);
            layout
                .text
                .iter()
                .filter(|fragment| document.node(fragment.node).unwrap().parent() == Some(element))
                .collect::<Vec<_>>()
        };
        let fragment_text = |fragment: &super::TextFragment| {
            let source = layout.text_sources.source(fragment.source).unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            source[start..end].to_owned()
        };
        let line_texts = |fragments: &[&super::TextFragment]| {
            let mut lines = Vec::<(f32, String)>::new();
            for fragment in fragments {
                let text = fragment_text(fragment);
                match lines.last_mut() {
                    Some((y, line)) if *y == fragment.rect.origin.y => line.push_str(&text),
                    _ => lines.push((fragment.rect.origin.y, text)),
                }
            }
            lines.into_iter().map(|(_, text)| text).collect::<Vec<_>>()
        };

        let break_fragments = fragments_for("break");
        assert_eq!(line_texts(&break_fragments), ["a ", "  ", "b"]);
        assert!(break_fragments[0].rect.origin.y < break_fragments[2].rect.origin.y);

        let pre_wrap_fragments = fragments_for("pre-wrap");
        assert_eq!(line_texts(&pre_wrap_fragments), ["a   ", "b"]);
        let hanging_spaces = pre_wrap_fragments
            .iter()
            .find(|fragment| fragment_text(fragment) == "   ")
            .unwrap();
        let preceding_word = pre_wrap_fragments
            .iter()
            .find(|fragment| fragment_text(fragment) == "a")
            .unwrap();
        assert_eq!(hanging_spaces.rect.origin.y, preceding_word.rect.origin.y);

        let trailing_fragments = fragments_for("trailing");
        assert_eq!(line_texts(&trailing_fragments), ["  ", " "]);
        assert_eq!(trailing_fragments.len(), 3);
        assert_eq!(
            trailing_fragments[0].rect.origin.y,
            trailing_fragments[1].rect.origin.y
        );
        assert!(trailing_fragments[1].rect.origin.y < trailing_fragments[2].rect.origin.y);
        assert!(
            trailing_fragments
                .iter()
                .all(|fragment| fragment.rect.size.width == 8.0)
        );

        let forced_fragments = fragments_for("forced");
        assert_eq!(line_texts(&forced_fragments), ["a", "b", "c"]);
        assert_eq!(
            forced_fragments[1].rect.origin.y - forced_fragments[0].rect.origin.y,
            32.0
        );
        assert_eq!(
            forced_fragments[2].rect.origin.y - forced_fragments[1].rect.origin.y,
            16.0
        );

        let unicode_fragments = fragments_for("unicode");
        assert_eq!(line_texts(&unicode_fragments), ["a\u{2003}", "b"]);

        let nbsp_fragments = fragments_for("nbsp");
        assert_eq!(line_texts(&nbsp_fragments), ["a\u{00a0}b"]);
    }

    #[test]
    fn pre_wrap_resets_tab_stops_after_a_soft_wrap() {
        let document =
            parse("<div style='width:40px;white-space:pre-wrap'>wwww bb\tz</div>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 80.0), &FixedMeasurer).unwrap();
        let tab = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                &source[fragment.range.start as usize
                    ..fragment.range.start as usize + fragment.range.len as usize]
                    == "\t"
            })
            .unwrap();
        let following_word = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                &source[fragment.range.start as usize
                    ..fragment.range.start as usize + fragment.range.len as usize]
                    == "z"
            })
            .unwrap();

        assert_eq!(tab.rect.origin.x, 16.0);
        assert_eq!(tab.rect.size.width, 48.0);
        assert_eq!(tab.rect.origin.y, 16.0);
        assert_eq!(following_word.rect.origin.y, 32.0);
    }

    #[test]
    fn pre_tabs_advance_to_eight_space_stops_from_the_block_edge() {
        let document =
            parse("<pre id='pre' style='width:200px'>a\tb\tc\nx<span>\ty</span></pre>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 80.0), &FixedMeasurer).unwrap();
        let text_nodes = document
            .node_ids()
            .filter(|&node| {
                matches!(
                    document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Text(_))
                )
            })
            .collect::<Vec<_>>();
        let text_for = |fragment: &super::TextFragment| {
            let source = layout.text_sources.source(fragment.source).unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            source[start..end].to_owned()
        };
        let positioned_text = |node| {
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .map(|fragment| {
                    (
                        text_for(fragment),
                        fragment.rect.origin.x,
                        fragment.rect.size.width,
                    )
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(text_nodes.len(), 2);
        assert_eq!(
            positioned_text(text_nodes[0]),
            [
                ("a".to_owned(), 0.0, 8.0),
                ("\t".to_owned(), 8.0, 56.0),
                ("b".to_owned(), 64.0, 8.0),
                ("\t".to_owned(), 72.0, 56.0),
                ("c".to_owned(), 128.0, 8.0),
                ("x".to_owned(), 0.0, 8.0),
            ]
        );
        assert_eq!(
            positioned_text(text_nodes[1]),
            [("\t".to_owned(), 8.0, 56.0), ("y".to_owned(), 64.0, 8.0),]
        );
    }

    #[test]
    fn pre_tabs_use_author_number_or_pixel_tab_intervals() {
        let document = parse(
            "<pre style='tab-size:4'>a\tb</pre><pre style='tab-size:0.5'>a\tb</pre><pre style='tab-size:24px'>a\tb</pre>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 80.0), &FixedMeasurer).unwrap();
        let positioned_text = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (
                    source[start..end].to_owned(),
                    fragment.rect.origin.x,
                    fragment.rect.size.width,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            positioned_text,
            [
                ("a".to_owned(), 0.0, 8.0),
                ("\t".to_owned(), 8.0, 24.0),
                ("b".to_owned(), 32.0, 8.0),
                ("a".to_owned(), 0.0, 8.0),
                ("\t".to_owned(), 8.0, 4.0),
                ("b".to_owned(), 12.0, 8.0),
                ("a".to_owned(), 0.0, 8.0),
                ("\t".to_owned(), 8.0, 16.0),
                ("b".to_owned(), 24.0, 8.0),
            ]
        );
    }

    #[test]
    fn zero_tab_size_keeps_the_tab_source_without_advancing() {
        let document = parse("<pre style='tab-size:0'>a\tb</pre>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &FixedMeasurer).unwrap();
        let positioned_text = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (
                    source[start..end].to_owned(),
                    fragment.rect.origin.x,
                    fragment.rect.size.width,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            positioned_text,
            [
                ("a".to_owned(), 0.0, 8.0),
                ("\t".to_owned(), 8.0, 0.0),
                ("b".to_owned(), 8.0, 8.0),
            ]
        );
    }

    #[test]
    fn inline_tab_size_override_and_inherited_value_use_the_block_space_width() {
        let document = parse(
            "<pre style='tab-size:4'><span style='tab-size:2'>a\tb</span><br><span>c\td</span></pre>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 80.0), &FixedMeasurer).unwrap();
        let positioned_text = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (
                    source[start..end].to_owned(),
                    fragment.rect.origin.x,
                    fragment.rect.size.width,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            positioned_text,
            [
                ("a".to_owned(), 0.0, 8.0),
                ("\t".to_owned(), 8.0, 8.0),
                ("b".to_owned(), 16.0, 8.0),
                ("c".to_owned(), 0.0, 8.0),
                ("\t".to_owned(), 8.0, 24.0),
                ("d".to_owned(), 32.0, 8.0),
            ]
        );
    }

    #[test]
    fn pre_wrap_recalculates_author_tab_size_after_a_soft_wrap() {
        let document =
            parse("<div style='width:40px;white-space:pre-wrap;tab-size:4'>wwww bb\tz</div>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 80.0), &FixedMeasurer).unwrap();
        let tab = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                &source[fragment.range.start as usize
                    ..fragment.range.start as usize + fragment.range.len as usize]
                    == "\t"
            })
            .unwrap();
        let following_word = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                &source[fragment.range.start as usize
                    ..fragment.range.start as usize + fragment.range.len as usize]
                    == "z"
            })
            .unwrap();

        assert_eq!(tab.rect.origin.x, 16.0);
        assert_eq!(tab.rect.size.width, 16.0);
        assert_eq!(tab.rect.origin.y, 16.0);
        assert_eq!(following_word.rect.origin.x, 32.0);
        assert_eq!(following_word.rect.origin.y, 16.0);
    }

    #[test]
    fn font_relative_tab_size_recalculates_after_soft_and_forced_breaks() {
        let soft_wrap = parse(
            "<div style='width:40px;white-space:pre-wrap;font-size:16px;tab-size:2em'>wwww bb\tz</div>",
        )
        .unwrap();
        let soft_wrap_styles = compute_styles(&soft_wrap);
        let soft_wrap_layout = layout_document(
            &soft_wrap,
            &soft_wrap_styles,
            Size::new(80.0, 80.0),
            &FixedMeasurer,
        )
        .unwrap();
        let soft_wrap_text = soft_wrap_layout
            .text
            .iter()
            .map(|fragment| {
                let source = soft_wrap_layout
                    .text_sources
                    .source(fragment.source)
                    .unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (
                    source[start..end].to_owned(),
                    fragment.rect.origin.x,
                    fragment.rect.origin.y,
                    fragment.rect.size.width,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            soft_wrap_text,
            [
                ("wwww".to_owned(), 0.0, 0.0, 32.0),
                (" ".to_owned(), 32.0, 0.0, 8.0),
                ("bb".to_owned(), 0.0, 16.0, 16.0),
                ("\t".to_owned(), 16.0, 16.0, 16.0),
                ("z".to_owned(), 32.0, 16.0, 8.0),
            ]
        );

        let forced_break =
            parse("<div style='white-space:pre;font-size:16px;tab-size:2em'>a\tb<br>c\td</div>")
                .unwrap();
        let forced_break_styles = compute_styles(&forced_break);
        let forced_break_layout = layout_document(
            &forced_break,
            &forced_break_styles,
            Size::new(120.0, 80.0),
            &FixedMeasurer,
        )
        .unwrap();
        let positioned_text = forced_break_layout
            .text
            .iter()
            .map(|fragment| {
                let source = forced_break_layout
                    .text_sources
                    .source(fragment.source)
                    .unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (
                    source[start..end].to_owned(),
                    fragment.rect.origin.x,
                    fragment.rect.origin.y,
                    fragment.rect.size.width,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            positioned_text,
            [
                ("a".to_owned(), 0.0, 0.0, 8.0),
                ("\t".to_owned(), 8.0, 0.0, 24.0),
                ("b".to_owned(), 32.0, 0.0, 8.0),
                ("c".to_owned(), 0.0, 16.0, 8.0),
                ("\t".to_owned(), 8.0, 16.0, 24.0),
                ("d".to_owned(), 32.0, 16.0, 8.0),
            ]
        );
    }

    #[test]
    fn tab_refinement_fallback_keeps_emission_on_forced_break_lines() {
        let document =
            parse("<div style='width:40px;white-space:pre-wrap;tab-size:4'>wwww bb\tz</div>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_tab_refinement_limit(
            &document,
            &styles,
            Size::new(80.0, 80.0),
            &FixedMeasurer,
            &acro_image::ImageResources::default(),
            0,
        )
        .unwrap();
        let text_for = |fragment: &super::TextFragment| {
            let source = layout.text_sources.source(fragment.source).unwrap();
            &source[fragment.range.start as usize
                ..fragment.range.start as usize + fragment.range.len as usize]
        };
        let tab = layout
            .text
            .iter()
            .find(|fragment| text_for(fragment) == "\t")
            .unwrap();
        let following_word = layout
            .text
            .iter()
            .find(|fragment| text_for(fragment) == "z")
            .unwrap();

        assert_eq!(tab.rect.origin.x, 56.0);
        assert_eq!(tab.rect.size.width, 8.0);
        assert_eq!(following_word.rect.origin.x, 64.0);
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.rect.origin.y == tab.rect.origin.y)
        );
    }

    #[test]
    fn pre_wrap_planner_recalculates_tab_advance_for_the_selected_line() {
        let text = "wwww bb\tz";
        let bidi = BidiInfo::new(text, None);
        let mut logical_runs = Vec::new();
        collect_logical_visual_runs(&bidi, &mut logical_runs);
        let mut cluster_metrics = Vec::new();
        let mut letter_spacing_metrics = Vec::new();
        let mut prepared_segments = Vec::new();
        let mut space_width = None;
        collect_cluster_metrics(
            text,
            &bidi,
            &logical_runs,
            WhiteSpace::PreWrap,
            0.0,
            Some((32.0, 16.0, 8.0)),
            16.0,
            400,
            false,
            0.0,
            false,
            0.0,
            &FixedMeasurer,
            &mut cluster_metrics,
            &mut letter_spacing_metrics,
            &mut prepared_segments,
            &mut space_width,
        )
        .unwrap();
        let tab_start = text.find('\t').unwrap();
        let tab_advance = |metrics: &[acro_text::ShapedClusterMetric]| {
            metrics
                .iter()
                .find(|metric| metric.range.start as usize == tab_start)
                .unwrap()
                .advance
        };
        assert_eq!(tab_advance(&cluster_metrics), 8.0);

        let mut line_plan = acro_text::TextLinePlanScratch::default();
        let lines = plan_layout_text_lines(
            text,
            &cluster_metrics,
            &[],
            None,
            None,
            None,
            40.0,
            None,
            None,
            acro_text::TextWrapMode::WrapPreservedWhitespace,
            acro_text::WordBreakMode::Normal,
            LineBreakContext::default(),
            &mut line_plan,
        )
        .unwrap();
        assert!(refresh_planned_tab_advances(
            text,
            lines,
            &mut cluster_metrics,
            0.0,
            (32.0, 16.0, 8.0),
        )
        .unwrap());
        assert_eq!(tab_advance(&cluster_metrics), 16.0);

        let lines = plan_layout_text_lines(
            text,
            &cluster_metrics,
            &[],
            None,
            None,
            None,
            40.0,
            None,
            None,
            acro_text::TextWrapMode::WrapPreservedWhitespace,
            acro_text::WordBreakMode::Normal,
            LineBreakContext::default(),
            &mut line_plan,
        )
        .unwrap();
        let tab_line = lines
            .iter()
            .find(|line| {
                let start = line.range.start as usize;
                start <= tab_start && tab_start < start + line.range.len as usize
            })
            .unwrap();
        let line_start = tab_line.range.start as usize;
        let line_end = line_start + tab_line.range.len as usize;
        let line_advance: f32 = cluster_metrics
            .iter()
            .filter(|metric| {
                let start = metric.range.start as usize;
                line_start <= start && start + metric.range.len as usize <= line_end
            })
            .map(|metric| metric.advance)
            .sum();
        assert!(line_advance <= 40.0);

        let lines = plan_text_lines_without_soft_wrap(
            text,
            &mut cluster_metrics,
            None,
            None,
            None,
            76.0,
            None,
            None,
            acro_text::WordBreakMode::Normal,
            LineBreakContext::default(),
            0.0,
            (32.0, 16.0, 8.0),
            &mut line_plan,
        )
        .unwrap();
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].overflows);
        assert_eq!(tab_advance(&cluster_metrics), 8.0);
    }

    #[test]
    fn large_finite_tab_size_keeps_layout_coordinates_finite() {
        let document = parse("<pre style='tab-size:3e38'>a\tb</pre>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &FixedMeasurer).unwrap();

        assert!(layout.content_size.width.is_finite());
        assert!(layout.text.iter().all(|fragment| {
            fragment.rect.origin.x.is_finite()
                && fragment.rect.size.width.is_finite()
                && (fragment.rect.origin.x + fragment.rect.size.width).is_finite()
        }));
    }

    #[test]
    fn pre_tabs_use_the_nearest_block_container_space_width() {
        let document = parse(
            "<pre style='font-size:20px'><div style='font-size:12px'><span style='font-size:8px'>a\tb</span></div><span style='font-size:10px'>c\td</span></pre>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 80.0), &FixedMeasurer).unwrap();
        let text_node_for = |expected| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == expected)
                })
                .unwrap()
        };
        let positioned_text = |text_node| {
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == text_node)
                .map(|fragment| {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    (
                        source[start..end].to_owned(),
                        fragment.rect.origin.x,
                        fragment.rect.size.width,
                    )
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(
            positioned_text(text_node_for("a\tb")),
            [
                ("a".to_owned(), 0.0, 4.0),
                ("\t".to_owned(), 4.0, 44.0),
                ("b".to_owned(), 48.0, 4.0),
            ]
        );
        assert_eq!(
            positioned_text(text_node_for("c\td")),
            [
                ("c".to_owned(), 0.0, 5.0),
                ("\t".to_owned(), 5.0, 75.0),
                ("d".to_owned(), 80.0, 5.0),
            ]
        );
    }

    #[test]
    fn pre_tabs_skip_a_nearby_stop_when_gap_is_under_half_a_ch() {
        let document =
            parse("<pre style='width:200px'><span style='font-size:32px'>aaaaaaaa\tb</span></pre>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 80.0),
            &TabBoundaryMeasurer,
        )
        .unwrap();
        let positioned_text = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (
                    source[start..end].to_owned(),
                    fragment.rect.origin.x,
                    fragment.rect.size.width,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            positioned_text,
            [
                ("aaaaaaaa".to_owned(), 0.0, 120.0),
                ("\t".to_owned(), 120.0, 72.0),
                ("b".to_owned(), 192.0, 15.0),
            ]
        );
    }

    #[test]
    fn pre_line_collapses_spaces_and_preserves_lf_and_br_breaks() {
        let document = parse(
            "<div id='collapsed' style='white-space:pre-line'>aa   bb</div><div style='white-space:pre-line'>a\n\nb\n<span>c</span><br>d</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(16.0, 200.0), &FixedMeasurer).unwrap();
        let text_node = |content: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Text(text)) if &**text == content)
                })
                .unwrap_or_else(|| panic!("missing text node {content:?}"))
        };
        let y_for_text = |content: &str| {
            let node = text_node(content);
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap_or_else(|| panic!("missing text fragment for {content:?}"))
                .rect
                .origin
                .y
        };

        let collapsed_node = text_node("aa   bb");
        let collapsed_fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == collapsed_node)
            .collect::<Vec<_>>();
        assert_eq!(
            collapsed_fragments
                .iter()
                .map(|fragment| {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    assert!(source.is_char_boundary(start));
                    assert!(source.is_char_boundary(end));
                    &source[start..end]
                })
                .collect::<Vec<_>>(),
            ["aa", "bb"]
        );
        assert!(y_for_text("aa   bb") < collapsed_fragments[1].rect.origin.y);

        let a_y = y_for_text("a\n\nb\n");
        let b_node = text_node("a\n\nb\n");
        let b_fragment = layout
            .text
            .iter()
            .find(|fragment| {
                fragment.node == b_node
                    && layout
                        .text_sources
                        .source(fragment.source)
                        .is_some_and(|source| {
                            let start = fragment.range.start as usize;
                            let end = start + fragment.range.len as usize;
                            &source[start..end] == "b"
                        })
            })
            .expect("missing text after consecutive LF breaks");
        let b_y = b_fragment.rect.origin.y;
        assert_eq!(b_y - a_y, 32.0);
        assert_eq!(y_for_text("c") - b_y, 16.0);
        assert_eq!(y_for_text("d") - y_for_text("c"), 16.0);

        assert_source_ranges_cover_non_whitespace(
            "aa   bb",
            &collapsed_fragments
                .iter()
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>(),
        );
        assert_source_ranges_cover_non_whitespace(
            "a\n\nb\n",
            &layout
                .text
                .iter()
                .filter(|fragment| fragment.node == b_node)
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn word_break_break_all_splits_letter_runs_and_inherits_through_inline_content() {
        let document = parse(
            "<div id='break-all' style='width:24px;word-break:break-all'>abcdefgh</div><div id='inherited' style='width:24px;word-break:BREAK-ALL'><span id='child'>abcdefgh</span></div><div id='normal' style='width:24px;word-break:normal'>abcdefgh</div><div id='nowrap' style='width:24px;white-space:nowrap;word-break:break-all'>abcdefgh</div><div id='punctuation' style='width:24px;word-break:break-all'>ab!cd</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 200.0), &FixedMeasurer).unwrap();
        let ranges_for = |element_id: &str, content: &str| {
            let parent = node_with_id(&document, element_id);
            let node = document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing word-break fixture text");
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>()
        };
        let letter_breaks = [
            TextRange { start: 0, len: 3 },
            TextRange { start: 3, len: 3 },
            TextRange { start: 6, len: 2 },
        ];

        assert_eq!(ranges_for("break-all", "abcdefgh"), letter_breaks);
        assert_eq!(ranges_for("child", "abcdefgh"), letter_breaks);
        assert_eq!(ranges_for("normal", "abcdefgh").len(), 1);
        assert_eq!(ranges_for("nowrap", "abcdefgh").len(), 1);
        assert_eq!(
            ranges_for("punctuation", "ab!cd"),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 2 }
            ]
        );
    }

    #[test]
    fn line_break_anywhere_adds_normal_soft_wrap_opportunities() {
        let document = parse(
            "<div id='auto' style='width:32px'>ab cd</div><div id='anywhere' style='width:32px;line-break:anywhere'>ab cd</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let placements_for =
            |element_id: &str| {
                let parent = node_with_id(&document, element_id);
                let text_node = document
                    .node_ids()
                    .find(|&node| {
                        document.node(node).is_some_and(|node| {
                            node.parent() == Some(parent)
                                && matches!(node.kind(), NodeKind::Text(text) if &**text == "ab cd")
                        })
                    })
                    .expect("missing line-break fixture text");
                let fragments = layout
                    .text
                    .iter()
                    .filter(|fragment| fragment.node == text_node)
                    .collect::<Vec<_>>();
                let first_y = fragments
                    .iter()
                    .map(|fragment| fragment.rect.origin.y)
                    .min_by(f32::total_cmp)
                    .expect("missing line-break fixture fragments");
                let mut placements = Vec::new();
                for fragment in fragments {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    placements.extend(source[start..end].char_indices().map(
                        |(offset, character)| {
                            (start + offset, character, fragment.rect.origin.y - first_y)
                        },
                    ));
                }
                placements.sort_by_key(|(offset, _, _)| *offset);
                placements
                    .into_iter()
                    .map(|(_, character, y)| (character, y))
                    .collect::<Vec<_>>()
            };

        assert_eq!(
            placements_for("auto"),
            [('a', 0.0), ('b', 0.0), ('c', 16.0), ('d', 16.0)]
        );
        assert_eq!(
            placements_for("anywhere"),
            [('a', 0.0), ('b', 0.0), ('c', 0.0), ('d', 16.0)]
        );
    }

    #[test]
    fn manual_soft_hyphen_renders_only_at_the_selected_break_and_keeps_copy_source() {
        let document = parse(
            "<div id='manual' style='width:24px;hyphens:manual'><a id='manual-link' href='/manual'>ab\u{00ad}cd</a></div><div id='none' style='width:24px;hyphens:none'>ab\u{00ad}cd</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 100.0),
            &SoftHyphenMeasurer,
        )
        .unwrap();
        let text_node_for = |element_id| {
            let child = document
                .node(node_with_id(&document, element_id))
                .unwrap()
                .first_child()
                .expect("missing soft-hyphen fixture child");
            if matches!(
                document.node(child).map(|node| node.kind()),
                Some(NodeKind::Element(_))
            ) {
                document
                    .node(child)
                    .unwrap()
                    .first_child()
                    .expect("missing soft-hyphen fixture text")
            } else {
                child
            }
        };
        let fragment_text = |fragment: &super::TextFragment| {
            let source = layout.text_sources.source(fragment.source).unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            source[start..end].to_owned()
        };
        let manual_node = text_node_for("manual");
        let manual_fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == manual_node)
            .collect::<Vec<_>>();
        let generated = manual_fragments
            .iter()
            .copied()
            .filter(|fragment| fragment_text(fragment) == "\u{2010}")
            .collect::<Vec<_>>();

        assert_eq!(generated.len(), 1);
        assert!(generated[0].selectable);
        assert!(!generated[0].selection_enabled);
        assert_eq!(generated[0].link_target.as_deref(), Some("/manual"));
        assert_eq!(
            generated[0].link_node,
            Some(node_with_id(&document, "manual-link"))
        );
        assert_eq!(generated[0].rect.size.width, 8.0);
        let original_manual_fragments = manual_fragments
            .iter()
            .filter(|fragment| fragment_text(fragment) != "\u{2010}")
            .collect::<Vec<_>>();
        assert!(
            original_manual_fragments
                .iter()
                .any(|fragment| fragment.rect.origin.y == 0.0)
        );
        assert!(
            original_manual_fragments
                .iter()
                .any(|fragment| fragment.rect.origin.y == 16.0)
        );
        let manual_copy_source = layout
            .copy_text_nodes
            .iter()
            .find(|copy| copy.node == manual_node)
            .and_then(|copy| layout.text_sources.source(copy.source))
            .unwrap();
        assert_eq!(manual_copy_source, "ab\u{00ad}cd");

        let none_node = text_node_for("none");
        let none_fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == none_node)
            .collect::<Vec<_>>();
        assert!(
            none_fragments
                .iter()
                .all(|fragment| fragment_text(fragment) != "\u{2010}")
        );
        assert!(
            none_fragments
                .iter()
                .all(|fragment| fragment.rect.origin.y == none_fragments[0].rect.origin.y)
        );
    }

    #[test]
    fn line_break_loose_adds_cjk_punctuation_wraps() {
        let document = parse(
            "<div id='auto' style='width:8px'>漢‐字</div><div id='loose' style='width:8px;line-break:loose'>漢‐字</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let placements_for =
            |element_id: &str| {
                let parent = node_with_id(&document, element_id);
                let text_node = document
                    .node_ids()
                    .find(|&node| {
                        document.node(node).is_some_and(|node| {
                            node.parent() == Some(parent)
                                && matches!(node.kind(), NodeKind::Text(text) if &**text == "漢‐字")
                        })
                    })
                    .expect("missing loose line-break fixture text");
                let fragments = layout
                    .text
                    .iter()
                    .filter(|fragment| fragment.node == text_node)
                    .collect::<Vec<_>>();
                let first_y = fragments
                    .iter()
                    .map(|fragment| fragment.rect.origin.y)
                    .min_by(f32::total_cmp)
                    .expect("missing loose line-break fixture fragments");
                let mut placements = Vec::new();
                for fragment in fragments {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    placements.extend(source[start..end].char_indices().map(
                        |(offset, character)| {
                            (start + offset, character, fragment.rect.origin.y - first_y)
                        },
                    ));
                }
                placements.sort_by_key(|(offset, _, _)| *offset);
                placements
                    .into_iter()
                    .map(|(_, character, y)| (character, y))
                    .collect::<Vec<_>>()
            };

        assert_eq!(
            placements_for("auto"),
            [('漢', 0.0), ('‐', 0.0), ('字', 16.0)]
        );
        assert_eq!(
            placements_for("loose"),
            [('漢', 0.0), ('‐', 16.0), ('字', 32.0)]
        );
    }

    #[test]
    fn line_break_cjk_hyphen_like_rules_follow_inherited_writing_system() {
        let document = parse(
            "<section lang='zh'><div id='zh' style='width:8px;line-break:normal'>漢〜字</div></section><div id='ja' lang='ja' style='width:8px;line-break:normal'>漢゠字</div><div id='latin' lang='zh-Latn' style='width:8px;line-break:normal'>漢〜字</div><div id='strict' lang='ja' style='width:8px;line-break:strict'>漢〜字</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 120.0), &FixedMeasurer).unwrap();
        let placements_for =
            |element_id: &str, content: &str| {
                let parent = node_with_id(&document, element_id);
                let text_node = document
                    .node_ids()
                    .find(|&node| {
                        document.node(node).is_some_and(|node| {
                            node.parent() == Some(parent)
                                && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                        })
                    })
                    .expect("missing language-conditioned line-break text");
                let fragments = layout
                    .text
                    .iter()
                    .filter(|fragment| fragment.node == text_node)
                    .collect::<Vec<_>>();
                let first_y = fragments
                    .iter()
                    .map(|fragment| fragment.rect.origin.y)
                    .min_by(f32::total_cmp)
                    .expect("missing language-conditioned line-break fragments");
                let mut placements = Vec::new();
                for fragment in fragments {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    placements.extend(source[start..end].char_indices().map(
                        |(offset, character)| {
                            (start + offset, character, fragment.rect.origin.y - first_y)
                        },
                    ));
                }
                placements.sort_by_key(|(offset, _, _)| *offset);
                placements
                    .into_iter()
                    .map(|(_, character, y)| (character, y))
                    .collect::<Vec<_>>()
            };

        assert_eq!(
            placements_for("zh", "漢〜字"),
            [('漢', 0.0), ('〜', 16.0), ('字', 32.0)]
        );
        assert_eq!(
            placements_for("ja", "漢゠字"),
            [('漢', 0.0), ('゠', 16.0), ('字', 32.0)]
        );
        assert_eq!(
            placements_for("latin", "漢〜字"),
            [('漢', 0.0), ('〜', 0.0), ('字', 16.0)]
        );
        assert_eq!(
            placements_for("strict", "漢〜字"),
            [('漢', 0.0), ('〜', 0.0), ('字', 16.0)]
        );
    }

    #[test]
    fn line_break_loose_centered_punctuation_uses_inherited_writing_system() {
        let centered_punctuation = ['・', '：', '；', '･', '‼', '⁇', '⁈', '⁉', '！', '？'];
        let mut markup = String::new();
        for (index, punctuation) in centered_punctuation.iter().enumerate() {
            markup.push_str(&format!(
                "<div id='ja-{index}' lang='ja' style='width:8px;line-break:loose'>漢{punctuation}字</div>"
            ));
        }
        markup.push_str("<div id='latin' lang='ja-Latn' style='width:8px;line-break:loose'>漢・字</div><div id='normal' lang='ja' style='width:8px;line-break:normal'>漢・字</div><div id='strict' lang='ja' style='width:8px;line-break:strict'>漢・字</div>");
        let document = parse(&markup).unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 160.0), &FixedMeasurer).unwrap();
        let placements_for = |element_id: &str, expected_text: &str| {
            let parent = node_with_id(&document, element_id);
            let text_node = document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == expected_text)
                    })
                })
                .expect("missing centered-punctuation text");
            let fragments = layout
                .text
                .iter()
                .filter(|fragment| fragment.node == text_node)
                .collect::<Vec<_>>();
            let first_y = fragments
                .iter()
                .map(|fragment| fragment.rect.origin.y)
                .min_by(f32::total_cmp)
                .expect("missing centered-punctuation fragments");
            let mut placements = Vec::new();
            for fragment in fragments {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                placements.extend(
                    source[start..end]
                        .char_indices()
                        .map(|(offset, character)| {
                            (start + offset, character, fragment.rect.origin.y - first_y)
                        }),
                );
            }
            placements.sort_by_key(|(offset, _, _)| *offset);
            placements
                .into_iter()
                .map(|(_, character, y)| (character, y))
                .collect::<Vec<_>>()
        };

        for (index, punctuation) in centered_punctuation.iter().enumerate() {
            let text = format!("漢{punctuation}字");
            assert_eq!(
                placements_for(&format!("ja-{index}"), &text),
                [('漢', 0.0), (*punctuation, 16.0), ('字', 32.0)],
                "CJK loose line breaking must wrap before {punctuation}"
            );
        }
        for element_id in ["latin", "normal", "strict"] {
            assert_eq!(
                placements_for(element_id, "漢・字"),
                [('漢', 0.0), ('・', 0.0), ('字', 16.0)],
                "{element_id} must retain the default punctuation boundary"
            );
        }
    }

    #[test]
    fn line_break_loose_allows_wrapping_after_east_asian_width_prefixes() {
        fn placements_for(
            document: &super::Document,
            layout: &super::LayoutOutput,
            element_id: &str,
        ) -> Vec<(char, f32)> {
            let parent = node_with_id(document, element_id);
            let text_node = document
                .node_ids()
                .find(|&node| {
                    let Some(candidate) = document.node(node) else {
                        return false;
                    };
                    candidate.parent() == Some(parent)
                        && matches!(candidate.kind(), NodeKind::Text(text) if &**text == "漢＄字")
                })
                .expect("missing East Asian prefix text");
            let fragments = layout
                .text
                .iter()
                .filter(|fragment| fragment.node == text_node)
                .collect::<Vec<_>>();
            let first_y = fragments
                .iter()
                .map(|fragment| fragment.rect.origin.y)
                .min_by(f32::total_cmp)
                .expect("missing East Asian prefix fragments");
            let mut placements = Vec::new();
            for fragment in fragments {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                placements.extend(
                    source[start..end]
                        .char_indices()
                        .map(|(offset, character)| {
                            (start + offset, character, fragment.rect.origin.y - first_y)
                        }),
                );
            }
            placements.sort_by_key(|(offset, _, _)| *offset);
            placements
                .into_iter()
                .map(|(_, character, y)| (character, y))
                .collect()
        }

        let document = parse(
            "<div id='auto' lang='ja' style='width:16px'>漢＄字</div><div id='loose' lang='ja' style='width:16px;line-break:loose'>漢＄字</div><div id='latin' lang='ja-Latn' style='width:16px;line-break:loose'>漢＄字</div><div id='normal' lang='ja' style='width:16px;line-break:normal'>漢＄字</div><div id='strict' lang='ja' style='width:16px;line-break:strict'>漢＄字</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 160.0), &FixedMeasurer).unwrap();

        assert_eq!(
            placements_for(&document, &layout, "auto"),
            [('漢', 0.0), ('＄', 16.0), ('字', 16.0)]
        );
        assert_eq!(
            placements_for(&document, &layout, "loose"),
            [('漢', 0.0), ('＄', 0.0), ('字', 16.0)]
        );
        for element_id in ["latin", "normal", "strict"] {
            assert_eq!(
                placements_for(&document, &layout, element_id),
                [('漢', 0.0), ('＄', 16.0), ('字', 16.0)],
                "{element_id} must retain the Unicode baseline"
            );
        }
    }

    #[test]
    fn line_break_loose_allows_wrapping_before_east_asian_width_suffixes() {
        fn placements_for(
            document: &super::Document,
            layout: &super::LayoutOutput,
            element_id: &str,
        ) -> Vec<(char, f32)> {
            let parent = node_with_id(document, element_id);
            let text_node = document
                .node_ids()
                .find(|&node| {
                    let Some(candidate) = document.node(node) else {
                        return false;
                    };
                    candidate.parent() == Some(parent)
                        && matches!(candidate.kind(), NodeKind::Text(text) if &**text == "漢％字")
                })
                .expect("missing East Asian suffix text");
            let fragments = layout
                .text
                .iter()
                .filter(|fragment| fragment.node == text_node)
                .collect::<Vec<_>>();
            let first_y = fragments
                .iter()
                .map(|fragment| fragment.rect.origin.y)
                .min_by(f32::total_cmp)
                .expect("missing East Asian suffix fragments");
            let mut placements = Vec::new();
            for fragment in fragments {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                placements.extend(
                    source[start..end]
                        .char_indices()
                        .map(|(offset, character)| {
                            (start + offset, character, fragment.rect.origin.y - first_y)
                        }),
                );
            }
            placements.sort_by_key(|(offset, _, _)| *offset);
            placements
                .into_iter()
                .map(|(_, character, y)| (character, y))
                .collect()
        }

        let document = parse(
            "<div id='auto' lang='ja' style='width:8px'>漢％字</div><div id='loose' lang='ja' style='width:8px;line-break:loose'>漢％字</div><div id='latin' lang='ja-Latn' style='width:8px;line-break:loose'>漢％字</div><div id='normal' lang='ja' style='width:8px;line-break:normal'>漢％字</div><div id='strict' lang='ja' style='width:8px;line-break:strict'>漢％字</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 160.0), &FixedMeasurer).unwrap();

        assert_eq!(
            placements_for(&document, &layout, "auto"),
            [('漢', 0.0), ('％', 0.0), ('字', 16.0)]
        );
        assert_eq!(
            placements_for(&document, &layout, "loose"),
            [('漢', 0.0), ('％', 16.0), ('字', 32.0)]
        );
        for element_id in ["latin", "normal", "strict"] {
            assert_eq!(
                placements_for(&document, &layout, element_id),
                [('漢', 0.0), ('％', 0.0), ('字', 16.0)],
                "{element_id} must retain the Unicode baseline"
            );
        }
    }

    #[test]
    fn line_break_anywhere_keeps_split_graphemes_together_across_inline_nodes() {
        let document = parse(
            "<div id='split' style='width:8px;line-break:anywhere'>a<span id='first-mark'>\u{301}</span><span id='second-mark'>\u{302}</span>b</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent_id: &str, content: &str| {
            let parent = node_with_id(&document, parent_id);
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing line-break grapheme fixture text")
        };
        let fragment_y = |node| {
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .expect("missing line-break grapheme fragment")
                .rect
                .origin
                .y
        };
        let split_base = text_node_for("split", "a");
        let split_first_mark = text_node_for("first-mark", "\u{301}");
        let split_second_mark = text_node_for("second-mark", "\u{302}");
        let split_final = text_node_for("split", "b");
        let split_base_y = fragment_y(split_base);
        let split_mark_y = fragment_y(split_first_mark);
        let split_second_mark_y = fragment_y(split_second_mark);
        let split_final_y = fragment_y(split_final);

        assert_eq!(split_mark_y, split_base_y);
        assert_eq!(split_second_mark_y, split_base_y);
        assert!(split_final_y > split_base_y);
    }

    #[test]
    fn line_break_anywhere_keeps_split_graphemes_together_under_preserved_whitespace() {
        let document = parse(
            "<div id='pre-line' style='width:8px;white-space:pre-line;line-break:anywhere'>a<span id='pre-line-first-mark'>\u{301}</span><span id='pre-line-second-mark'>\u{302}</span>b</div><div id='pre-wrap' style='width:8px;white-space:pre-wrap;line-break:anywhere'>a<span id='pre-wrap-first-mark'>\u{301}</span><span id='pre-wrap-second-mark'>\u{302}</span>b</div><div id='break-spaces' style='width:8px;white-space:break-spaces;line-break:anywhere'>a<span id='break-spaces-first-mark'>\u{301}</span><span id='break-spaces-second-mark'>\u{302}</span>b</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent_id: &str, content: &str| {
            let parent = node_with_id(&document, parent_id);
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing preserved-whitespace grapheme fixture text")
        };
        let fragment_y = |node| {
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .expect("missing preserved-whitespace grapheme fragment")
                .rect
                .origin
                .y
        };

        for id in ["pre-line", "pre-wrap", "break-spaces"] {
            let first_mark = text_node_for(&format!("{id}-first-mark"), "\u{301}");
            let second_mark = text_node_for(&format!("{id}-second-mark"), "\u{302}");
            let base = text_node_for(id, "a");
            let final_text = text_node_for(id, "b");
            let base_y = fragment_y(base);

            assert_eq!(fragment_y(first_mark), base_y, "{id}");
            assert_eq!(fragment_y(second_mark), base_y, "{id}");
            assert!(fragment_y(final_text) > base_y, "{id}");
        }
    }

    #[test]
    fn word_break_break_all_matches_joined_text_across_inline_text_resources() {
        let document = parse(
            "<div id='joined' style='width:16px;word-break:break-all'>abcdef</div><div id='split' style='width:16px;word-break:break-all'>a<span id='b'>b</span><span id='c'>c</span><span id='d'>d</span><span id='e'>e</span>f</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent_id: &str, content: &str| {
            let parent = node_with_id(&document, parent_id);
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing word-break fixture text")
        };
        let joined = [text_node_for("joined", "abcdef")];
        let split = [
            text_node_for("split", "a"),
            text_node_for("b", "b"),
            text_node_for("c", "c"),
            text_node_for("d", "d"),
            text_node_for("e", "e"),
            text_node_for("split", "f"),
        ];
        let block_origin_y = |element_id: &str| {
            let node = node_with_id(&document, element_id);
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .expect("missing word-break fixture block")
                .rect
                .origin
                .y
        };
        let placements = |nodes: &[NodeId], block_origin_y: f32| {
            nodes
                .iter()
                .flat_map(|node| {
                    layout
                        .text
                        .iter()
                        .filter(|fragment| fragment.node == *node)
                        .flat_map(|fragment| {
                            let source = layout.text_sources.source(fragment.source).unwrap();
                            let start = fragment.range.start as usize;
                            let end = start + fragment.range.len as usize;
                            source[start..end].chars().map(move |character| {
                                (character, fragment.rect.origin.y - block_origin_y)
                            })
                        })
                })
                .collect::<Vec<_>>()
        };

        let joined_placements = placements(&joined, block_origin_y("joined"));
        let split_placements = placements(&split, block_origin_y("split"));
        assert_eq!(
            joined_placements,
            [
                ('a', 0.0),
                ('b', 0.0),
                ('c', 16.0),
                ('d', 16.0),
                ('e', 32.0),
                ('f', 32.0),
            ]
        );
        assert_eq!(joined_placements, split_placements);
    }

    #[test]
    fn grapheme_boundary_fast_paths_preserve_control_breaks() {
        let mut probe = String::new();
        assert!(super::grapheme_continues_across_resource_boundary(
            "a", "\u{301}", &mut probe,
        ));
        assert!(!super::grapheme_continues_across_resource_boundary(
            "\n", "\u{301}", &mut probe,
        ));
        assert!(!super::grapheme_continues_across_resource_boundary(
            "a", "b", &mut probe,
        ));
        assert!(!super::grapheme_continues_across_resource_boundary(
            "a\u{301}\u{302}",
            "b",
            &mut probe,
        ));
        assert!(!super::grapheme_continues_across_resource_boundary(
            "\u{200B}", "\u{301}", &mut probe,
        ));
    }

    #[test]
    fn word_break_break_all_keeps_split_combining_graphemes_together() {
        let document = parse(
            "<div id='joined' style='width:8px;word-break:break-all'>a\u{301}\u{302}b</div><div id='split' style='width:8px;word-break:break-all'>a<span id='first_mark'>\u{301}</span><span id='second_mark'>\u{302}</span>b</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent_id: &str, content: &str| {
            let parent = node_with_id(&document, parent_id);
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing grapheme fixture text")
        };
        let joined = text_node_for("joined", "a\u{301}\u{302}b");
        let split_base = text_node_for("split", "a");
        let split_first_mark = text_node_for("first_mark", "\u{301}");
        let split_second_mark = text_node_for("second_mark", "\u{302}");
        let joined_mark_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == joined && fragment.range.start == 0)
            .expect("missing joined grapheme")
            .rect
            .origin
            .y;
        let split_base_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == split_base)
            .expect("missing split base")
            .rect
            .origin
            .y;
        let split_first_mark_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == split_first_mark)
            .expect("missing first split mark")
            .rect
            .origin
            .y;
        let split_second_mark_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == split_second_mark)
            .expect("missing second split mark")
            .rect
            .origin
            .y;

        assert_eq!(joined_mark_y, 0.0);
        assert_eq!(split_first_mark_y, split_base_y);
        assert_eq!(split_second_mark_y, split_base_y);
    }

    #[test]
    fn word_break_break_all_keeps_rtl_split_combining_graphemes_together() {
        let document = parse(
            "<div id='joined' style='width:8px;direction:rtl;word-break:break-all'>א\u{301}ב</div><div id='split' style='width:8px;direction:rtl;word-break:break-all'>א<span id='mark'>\u{301}</span>ב</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent_id: &str, content: &str| {
            let parent = node_with_id(&document, parent_id);
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing RTL grapheme fixture text")
        };
        let joined = text_node_for("joined", "א\u{301}ב");
        let split_base = text_node_for("split", "א");
        let split_mark = text_node_for("mark", "\u{301}");
        let joined_base_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == joined && fragment.range.start == 0)
            .expect("missing joined RTL grapheme")
            .rect
            .origin
            .y;
        let split_base_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == split_base)
            .expect("missing split RTL base")
            .rect
            .origin
            .y;
        let split_mark_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == split_mark)
            .expect("missing split RTL mark")
            .rect
            .origin
            .y;

        assert_eq!(joined_base_y, 0.0);
        assert_eq!(split_mark_y, split_base_y);
    }

    #[test]
    fn uppercase_grapheme_changes_remain_atomic_for_anywhere_and_break_all_wrapping() {
        for (original, rendered, rendered_len) in [("ﬀ", "FF", 2), ("α\u{0345}", "ΑΙ", 4)] {
            for wrapping in ["overflow-wrap:anywhere", "word-break:break-all"] {
                let markup = format!(
                    "<div style='width:8px;text-transform:uppercase;{wrapping}'>{original}</div>"
                );
                let document = parse(&markup).unwrap();
                let styles = compute_styles(&document);
                let layout =
                    layout_document(&document, &styles, Size::new(40.0, 40.0), &FixedMeasurer)
                        .unwrap();

                assert_eq!(layout.text.len(), 1, "{original}, {wrapping}");
                let fragment = &layout.text[0];
                assert_eq!(
                    fragment.range,
                    TextRange {
                        start: 0,
                        len: rendered_len
                    }
                );
                assert_eq!(layout.text_sources.source(fragment.source), Some(original));
                assert_eq!(
                    layout.text_sources.rendered_source(fragment.source),
                    Some(rendered)
                );
            }
        }
    }

    #[test]
    fn lowercase_layout_measures_the_unicode_rendering() {
        let document = parse("<div style='text-transform:lowercase'>İ</div>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.text.len(), 1);
        let fragment = &layout.text[0];
        assert_eq!(fragment.rect.size.width, 16.0);
        assert_eq!(layout.text_sources.source(fragment.source), Some("İ"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("i\u{307}")
        );
    }

    #[test]
    fn turkic_case_mapping_uses_inherited_language_for_uppercase_and_capitalize() {
        assert_eq!(
            rendered_text_resources(
                "<style>p{text-transform:uppercase}#capitalize{text-transform:capitalize}#lower,#lower-split,#lower-blocked,#lower-width,#lower-dot-lang,#lower-i-lang{text-transform:lowercase}#lower-width{text-transform:lowercase full-width}</style><main lang='tr'><p id='inherited'>istanbul</p><p id='capitalize'>istanbul</p><p id='lower'>Iİ</p><p id='lower-split'>I<span>\u{0323}</span><span>\u{0307}</span></p><p id='lower-blocked'>I\u{0301}\u{0307}</p><p id='lower-dot-lang'><span lang='en'>I</span><span>\u{0307}</span></p><p id='lower-i-lang'><span>I</span><span lang='en'>\u{0307}</span></p><p id='lower-width'>Iİ</p><p lang='en'>istanbul</p><p lang='az-Latn'>istanbul</p><p lang='az-Cyrl'>istanbul</p><p lang='tr-TR-Latn'>istanbul</p><p lang='tr-rozaj-ROZAJ'>istanbul</p><p lang='az-Cyrl' style='text-transform:lowercase'>Iİ</p><p style='text-transform:uppercase full-width'>i</p></main>",
            ),
            [
                ("istanbul".to_owned(), "İSTANBUL".to_owned()),
                ("istanbul".to_owned(), "İstanbul".to_owned()),
                ("Iİ".to_owned(), "ıi".to_owned()),
                ("I".to_owned(), "i".to_owned()),
                ("\u{0323}".to_owned(), "\u{0323}".to_owned()),
                ("\u{0307}".to_owned(), "".to_owned()),
                (
                    "I\u{0301}\u{0307}".to_owned(),
                    "ı\u{0301}\u{0307}".to_owned()
                ),
                ("I".to_owned(), "i".to_owned()),
                ("\u{0307}".to_owned(), "".to_owned()),
                ("I".to_owned(), "i".to_owned()),
                ("\u{0307}".to_owned(), "\u{0307}".to_owned()),
                ("Iİ".to_owned(), "ıｉ".to_owned()),
                ("istanbul".to_owned(), "ISTANBUL".to_owned()),
                ("istanbul".to_owned(), "İSTANBUL".to_owned()),
                ("istanbul".to_owned(), "ISTANBUL".to_owned()),
                ("istanbul".to_owned(), "ISTANBUL".to_owned()),
                ("istanbul".to_owned(), "ISTANBUL".to_owned()),
                ("Iİ".to_owned(), "ii\u{307}".to_owned()),
                ("i".to_owned(), "İ".to_owned()),
            ]
        );
    }

    #[test]
    fn turkic_lowercase_context_crosses_inline_nodes_and_preserves_source_copy_and_ranges() {
        let document =
            parse("<main lang='tr' style='text-transform:lowercase'>I<span>\u{0323}</span><span>\u{0307}</span></main>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &FixedMeasurer).unwrap();
        let copied = layout
            .copy_text_nodes
            .iter()
            .map(|copy| layout.text_sources.source(copy.source).unwrap())
            .collect::<String>();
        assert_eq!(copied, "I\u{0323}\u{0307}");

        let rendered = layout
            .copy_text_nodes
            .iter()
            .map(|copy| layout.text_sources.rendered_source(copy.source).unwrap())
            .collect::<String>();
        assert_eq!(rendered, "i\u{0323}");

        let first = layout.copy_text_nodes[0].source;
        let last = layout.copy_text_nodes[2].source;
        assert_eq!(
            layout
                .text_sources
                .rendered_range_for_source(first, TextRange { start: 0, len: 1 }),
            Some(TextRange { start: 0, len: 1 })
        );
        assert_eq!(
            layout
                .text_sources
                .rendered_range_for_source(last, TextRange { start: 0, len: 2 }),
            Some(TextRange { start: 0, len: 0 })
        );
    }

    #[test]
    fn turkic_after_i_context_stops_at_a_dot_above_in_an_adjacent_text_node() {
        let resources = rendered_text_resources(
            "<main lang='tr' style='text-transform:lowercase'>I<span>\u{0307}</span><span>\u{0307}</span></main>",
        );
        let rendered = resources
            .iter()
            .map(|(_, rendered)| rendered.as_str())
            .collect::<String>();

        assert_eq!(rendered, "i\u{0307}");
    }

    #[test]
    fn turkic_lowercase_context_budget_fallback_is_complete_and_diagnostic() {
        let pair_count = acro_text::MAX_TEXT_TRANSFORM_CONTEXT_BYTES_PER_COLLECTION
            / std::mem::size_of::<super::TurkicLowercaseContextOffset>()
            + 1;
        let source = "I\u{0307}".repeat(pair_count);
        let markup = format!("<main lang='tr' style='text-transform:lowercase'>{source}</main>");
        let document = parse(&markup).unwrap();
        let styles = compute_styles(&document);
        let map = super::build_final_sigma_context_map(&document, &styles, Size::new(100.0, 40.0))
            .unwrap();

        assert!(map.turkic_lowercase_budget_fallback);
        assert!(map.turkic_lowercase_offsets.is_empty());
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 40.0), &FixedMeasurer).unwrap();
        assert_eq!(layout.text_sources.transform_budget_fallback_count(), 1);
        assert_eq!(
            layout
                .text_sources
                .rendered_source(layout.copy_text_nodes[0].source)
                .unwrap()
                .chars()
                .take(2)
                .collect::<String>(),
            "i\u{0307}"
        );
    }

    #[test]
    fn lowercase_final_sigma_context_crosses_inline_dom_text_resources() {
        let split_document =
            parse("<div style='text-transform:lowercase'>ΟΣ<span>\u{301}Α</span></div>").unwrap();
        let split_styles = compute_styles(&split_document);
        let split_layout = layout_document(
            &split_document,
            &split_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(split_layout.copy_text_nodes.len(), 2);
        assert_eq!(
            split_layout
                .text_sources
                .rendered_source(split_layout.copy_text_nodes[0].source),
            Some("οσ")
        );
        assert_eq!(
            split_layout
                .text_sources
                .rendered_source(split_layout.copy_text_nodes[1].source),
            Some("\u{301}α")
        );

        let preceding_node_document =
            parse("<div style='text-transform:lowercase'><span>Ο</span>Σ</div>").unwrap();
        let preceding_node_styles = compute_styles(&preceding_node_document);
        let preceding_node_layout = layout_document(
            &preceding_node_document,
            &preceding_node_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(preceding_node_layout.copy_text_nodes.len(), 2);
        assert_eq!(
            preceding_node_layout
                .text_sources
                .rendered_source(preceding_node_layout.copy_text_nodes[0].source),
            Some("ο")
        );
        assert_eq!(
            preceding_node_layout
                .text_sources
                .rendered_source(preceding_node_layout.copy_text_nodes[1].source),
            Some("ς")
        );

        let preceding_joined_document =
            parse("<div style='text-transform:lowercase'>ΟΣ</div>").unwrap();
        let preceding_joined_styles = compute_styles(&preceding_joined_document);
        let preceding_joined_layout = layout_document(
            &preceding_joined_document,
            &preceding_joined_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(preceding_joined_layout.text.len(), 1);
        assert_eq!(
            preceding_joined_layout
                .text_sources
                .rendered_source(preceding_joined_layout.text[0].source),
            Some("ος")
        );

        let joined_document =
            parse("<div style='text-transform:lowercase'>ΟΣ\u{301}Α</div>").unwrap();
        let joined_styles = compute_styles(&joined_document);
        let joined_layout = layout_document(
            &joined_document,
            &joined_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(joined_layout.text.len(), 1);
        assert_eq!(
            joined_layout
                .text_sources
                .rendered_source(joined_layout.text[0].source),
            Some("οσ\u{301}α")
        );
    }

    #[test]
    fn capitalize_word_context_crosses_inline_text_resources_and_preserves_copy() {
        let document = parse(
            "<div style='text-transform:capitalize'>ß<span>eta </span><span style='text-transform:none'>b</span><span>c</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 40.0), &FixedMeasurer).unwrap();
        let rendered = layout
            .copy_text_nodes
            .iter()
            .map(|copy| layout.text_sources.rendered_source(copy.source).unwrap())
            .collect::<String>();
        let copied = layout
            .copy_text_nodes
            .iter()
            .map(|copy| layout.text_sources.source(copy.source).unwrap())
            .collect::<String>();

        assert_eq!(rendered, "Sseta bc");
        assert_eq!(copied, "ßeta bc");
    }

    #[test]
    fn capitalize_uses_unicode_word_boundaries_across_text_nodes() {
        let resources = rendered_text_resources(
            "<div style='text-transform:capitalize'>can<span>'t</span> 123<span>abc</span> e<span>\u{301}lan</span></div>",
        );
        let rendered = resources
            .iter()
            .map(|(_, rendered)| rendered.as_str())
            .collect::<String>();

        assert_eq!(rendered, "Can't 123abc E\u{301}lan");
    }

    #[test]
    fn capitalize_skips_lowercase_alphabetic_marks_before_the_first_letter() {
        let resources =
            rendered_text_resources("<div style='text-transform:capitalize'>\u{345}alpha</div>");

        assert_eq!(
            resources,
            [("\u{345}alpha".to_owned(), "\u{345}Alpha".to_owned())]
        );
    }

    #[test]
    fn capitalize_leaves_a_word_unchanged_when_its_first_letter_is_not_lowercase() {
        let resources = rendered_text_resources(
            "<div style='text-transform:capitalize'>McDONalds aLREADY already</div>",
        );
        let rendered = resources
            .iter()
            .map(|(_, rendered)| rendered.as_str())
            .collect::<String>();

        assert_eq!(rendered, "McDONalds ALREADY Already");
    }

    #[test]
    fn capitalize_composes_with_full_size_kana_after_titlecasing() {
        let resources = rendered_text_resources(
            "<div style='text-transform:capitalize full-size-kana'>aｧ</div>",
        );

        assert_eq!(resources, [("aｧ".to_owned(), "Aｱ".to_owned())]);
    }

    #[test]
    fn capitalize_marker_budget_falls_back_for_the_whole_context_map() {
        let word_count = MAX_TEXT_CAPITALIZATION_BYTES_PER_COLLECTION
            / std::mem::size_of::<super::CapitalizePoint>()
            + 1;
        let words = "a ".repeat(word_count);
        let document = parse(&format!(
            "<div style='text-transform:capitalize'>{words}</div>"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let map =
            super::build_capitalize_mark_map(&document, &styles, Size::new(160.0, 40.0)).unwrap();

        assert!(map.budget_fallback);
        assert!(map.by_node.is_empty());
    }

    #[test]
    fn capitalize_ignores_hidden_and_out_of_flow_text_for_inline_word_boundaries() {
        let resources = rendered_text_resources(
            "<div style='text-transform:capitalize;position:relative'>w<span style='display:none'>hidden</span>ord <div style='position:absolute'>out</div>side</div>",
        );
        let visible = resources
            .iter()
            .filter(|(source, _)| source != "hidden")
            .map(|(_, rendered)| rendered.as_str())
            .collect::<String>();

        assert!(visible.contains("Word"));
        assert!(visible.contains("Out"));
        assert!(
            visible.contains("Side"),
            "rendered text: {visible:?}, resources: {resources:?}"
        );
    }

    #[test]
    fn lowercase_final_sigma_context_uses_source_text_and_respects_flow_boundaries() {
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'><span style='text-transform:none'>Ο</span>Σ</div>"
            ),
            [("Ο", "Ο"), ("Σ", "ς")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'><span>Ο\u{345}</span>Σ</div>"
            ),
            [("Ο\u{345}", "ο\u{345}"), ("Σ", "ς")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'><span>\u{345}</span>Σ</div>"
            ),
            [("\u{345}", "\u{345}"), ("Σ", "σ")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'>ΟΣ<span style='text-transform:none'>Α</span></div>"
            ),
            [("ΟΣ", "οσ"), ("Α", "Α")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'>ΟΣ<span>\u{301}</span>Α</div>"
            ),
            [("ΟΣ", "οσ"), ("\u{301}", "\u{301}"), ("Α", "α")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'>ΟΣ<span>\u{345}</span></div>"
            ),
            [("ΟΣ", "ος"), ("\u{345}", "\u{345}")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'>ΟΣ<span>\u{345}</span>Α</div>"
            ),
            [("ΟΣ", "οσ"), ("\u{345}", "\u{345}"), ("Α", "α")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'>Ο<span style='display:none'>Α</span>Σ</div>"
            ),
            [("Ο", "ο"), ("Σ", "ς")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'>ΟΣ<span style='visibility:hidden'>Α</span></div>"
            ),
            [("ΟΣ", "οσ")].map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='text-transform:lowercase'>Ο<span style='position:absolute'>Α</span>Σ</div>"
            ),
            [("Ο", "ο"), ("Α", "α"), ("Σ", "ς")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources("<div style='text-transform:lowercase'>ΟΣ<div>Α</div></div>"),
            [("ΟΣ", "ος"), ("Α", "α")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources(
                "<div style='display:flex;text-transform:lowercase'><span>Ο</span><span>Σ</span></div>"
            ),
            [("Ο", "ο"), ("Σ", "σ")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources("<div style='display:flex;text-transform:lowercase'>ΟΣ</div>"),
            [("ΟΣ", "ος")].map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
        assert_eq!(
            rendered_text_resources("<div style='text-transform:lowercase'>Ο<br>Σ</div>"),
            [("Ο", "ο"), ("Σ", "σ")]
                .map(|(source, rendered)| (source.to_owned(), rendered.to_owned()))
        );
    }

    #[test]
    fn lowercase_final_sigma_context_treats_pre_line_segment_breaks_as_context_boundaries() {
        for (split_markup, joined_markup, expected) in [
            (
                "<div style='text-transform:lowercase;white-space:pre-line'>Ο\n<span>Σ</span></div>",
                "<div style='text-transform:lowercase;white-space:pre-line'>Ο\nΣ</div>",
                "ο\nσ",
            ),
            (
                "<div style='text-transform:lowercase;white-space:pre-line'>Ο<span>Σ</span>\nΑ</div>",
                "<div style='text-transform:lowercase;white-space:pre-line'>ΟΣ\nΑ</div>",
                "ος\nα",
            ),
        ] {
            let split = rendered_text_resources(split_markup);
            let joined = rendered_text_resources(joined_markup);
            let split_rendered = split
                .iter()
                .map(|(_, rendered)| rendered.as_str())
                .collect::<String>();
            let joined_rendered = joined
                .iter()
                .map(|(_, rendered)| rendered.as_str())
                .collect::<String>();

            assert_eq!(split_rendered, expected);
            assert_eq!(joined_rendered, expected);
        }
    }

    #[test]
    fn lowercase_final_sigma_context_stops_at_replaced_inline_elements() {
        let expected_without_preceding_cased = [
            ("Ο".to_owned(), "ο".to_owned()),
            ("Σ".to_owned(), "σ".to_owned()),
        ];
        let expected_without_following_cased = [
            ("ΟΣ".to_owned(), "ος".to_owned()),
            ("Α".to_owned(), "α".to_owned()),
        ];

        for element in ["img", "input"] {
            let separator = format!("<{element}>");
            assert_eq!(
                rendered_text_resources(&format!(
                    "<div style='text-transform:lowercase'>Ο{separator}Σ</div>"
                )),
                expected_without_preceding_cased,
                "{element} separates preceding sigma context"
            );
            assert_eq!(
                rendered_text_resources(&format!(
                    "<div style='text-transform:lowercase'>ΟΣ{separator}Α</div>"
                )),
                expected_without_following_cased,
                "{element} separates following sigma context"
            );
        }
    }

    #[test]
    fn final_sigma_context_storage_is_skipped_without_lowercase_text() {
        let plain_document = parse("<div>text</div>").unwrap();
        let plain_styles = compute_styles(&plain_document);
        let plain_layout = layout_document(
            &plain_document,
            &plain_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(plain_layout.peak_text_transform_context_capacity_bytes, 0);

        let lowercase_document = parse("<div style='text-transform:lowercase'>text</div>").unwrap();
        let lowercase_styles = compute_styles(&lowercase_document);
        let lowercase_layout = layout_document(
            &lowercase_document,
            &lowercase_styles,
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert!(lowercase_layout.peak_text_transform_context_capacity_bytes > 0);
    }

    #[test]
    fn malformed_transformed_shaper_range_falls_back_to_original_text() {
        let document = parse("<div style='text-transform:lowercase'>İ</div>").unwrap();
        let styles = compute_styles(&document);
        let measurer = TransformRangeMeasurer::new(TransformShapeMode::MidCodepoint);
        let layout = layout_document(&document, &styles, Size::new(80.0, 40.0), &measurer)
            .expect("malformed transformed ranges use the original source fallback");

        let fragment = &layout.text[0];
        assert_eq!(fragment.range, TextRange { start: 0, len: 2 });
        assert_eq!(layout.text_sources.source(fragment.source), Some("İ"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("İ")
        );
        assert!(
            measurer
                .shaped_sources
                .borrow()
                .contains(&"i\u{307}".into())
        );
        assert!(measurer.measured_sources.borrow().contains(&"İ".into()));
    }

    #[test]
    fn ligature_shaped_range_maps_to_the_complete_expanded_source_grapheme() {
        let document = parse("<div style='text-transform:uppercase'>ß</div>").unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(80.0, 40.0),
            &TransformRangeMeasurer::new(TransformShapeMode::ExpandedLigature),
        )
        .unwrap();

        let fragment = &layout.text[0];
        assert_eq!(fragment.range, TextRange { start: 0, len: 2 });
        assert_eq!(layout.text_sources.source(fragment.source), Some("ß"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("SS")
        );
        assert_eq!(
            layout
                .text_sources
                .source_range_for_rendered(fragment.source, TextRange { start: 0, len: 2 }),
            Some(TextRange { start: 0, len: 2 })
        );
    }

    #[test]
    fn empty_and_unmappable_transformed_ranges_request_source_fallback() {
        let mut resources = TextResourcesBuilder::default();
        let (source, _) = resources.push_lowercase_shared(Arc::from("İ")).unwrap();

        for range in [
            TextRange { start: 0, len: 0 },
            TextRange { start: 2, len: 1 },
            TextRange { start: 3, len: 1 },
        ] {
            let mut metrics = vec![ShapedClusterMetric {
                range,
                advance: 1.0,
            }];
            assert!(
                !super::merge_case_expansion_clusters(source, &resources, &mut metrics,).unwrap()
            );
        }
    }

    #[test]
    fn full_size_kana_layout_measures_rendered_text_and_keeps_source_ranges() {
        let document = parse("<div style='text-transform:full-size-kana'>𛄲</div>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 40.0), &KanaMeasurer).unwrap();

        assert_eq!(layout.text.len(), 1);
        let fragment = &layout.text[0];
        assert_eq!(fragment.rect.size.width, 16.0);
        assert_eq!(fragment.range, TextRange { start: 0, len: 3 });
        assert_eq!(layout.text_sources.source(fragment.source), Some("𛄲"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("こ")
        );
        assert_eq!(
            layout
                .text_sources
                .source_range_for_rendered(fragment.source, fragment.range),
            Some(TextRange { start: 0, len: 4 })
        );
    }

    #[test]
    fn combined_full_width_and_full_size_kana_layout_uses_spec_order_and_wide_spaces() {
        let document = parse(
            "<div style='width:32px;text-transform:full-size-kana full-width;white-space:pre-wrap'>ｧ A</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(80.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(layout.text[0].rect.size.width, 32.0);
        assert!(layout.text[1].rect.origin.y > layout.text[0].rect.origin.y);
        assert_eq!(
            layout.text_sources.rendered_source(layout.text[0].source),
            Some("ア\u{3000}Ａ")
        );
        assert_eq!(
            layout
                .text_sources
                .source_range_for_rendered(layout.text[0].source, TextRange { start: 3, len: 3 }),
            Some(TextRange { start: 3, len: 1 })
        );

        let collapsed =
            parse("<div style='text-transform:full-width full-size-kana'>x <span>ｧ</span></div>")
                .unwrap();
        let collapsed_styles = compute_styles(&collapsed);
        let collapsed_layout = layout_document(
            &collapsed,
            &collapsed_styles,
            Size::new(100.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let fragments = &collapsed_layout.text;
        assert_eq!(fragments.len(), 2);
        assert_eq!(
            fragments[1].rect.origin.x - fragments[0].rect.origin.x,
            32.0
        );
        assert_eq!(
            collapsed_layout
                .text_sources
                .rendered_source(fragments[1].source),
            Some("ア")
        );
    }

    #[test]
    fn uppercase_full_width_layout_maps_expansions_and_spaces_in_spec_order() {
        let preserved = parse(
            "<div style='width:48px;text-transform:full-width uppercase;white-space:pre-wrap'>ß A</div>",
        )
        .unwrap();
        let preserved_styles = compute_styles(&preserved);
        let preserved_layout = layout_document(
            &preserved,
            &preserved_styles,
            Size::new(80.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(preserved_layout.text.len(), 2);
        assert_eq!(preserved_layout.text[0].rect.size.width, 48.0);
        assert!(preserved_layout.text[1].rect.origin.y > preserved_layout.text[0].rect.origin.y);
        let preserved_source = preserved_layout.text[0].source;
        assert_eq!(
            preserved_layout.text_sources.source(preserved_source),
            Some("ß A")
        );
        assert_eq!(
            preserved_layout
                .text_sources
                .rendered_source(preserved_source),
            Some("ＳＳ\u{3000}Ａ")
        );
        assert_eq!(
            preserved_layout
                .text_sources
                .source_range_for_rendered(preserved_source, TextRange { start: 6, len: 3 }),
            Some(TextRange { start: 2, len: 1 })
        );

        let collapsed =
            parse("<div style='width:64px;text-transform:uppercase full-width'>ß A</div>").unwrap();
        let collapsed_styles = compute_styles(&collapsed);
        let collapsed_layout = layout_document(
            &collapsed,
            &collapsed_styles,
            Size::new(80.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(collapsed_layout.text.len(), 2);
        assert_eq!(
            collapsed_layout.text[1].rect.origin.y,
            collapsed_layout.text[0].rect.origin.y
        );
        assert_eq!(collapsed_layout.text[0].collapsed_spacing, 16.0);
        assert_eq!(
            collapsed_layout
                .text_sources
                .rendered_source(collapsed_layout.text[0].source),
            Some("ＳＳ Ａ")
        );
    }

    #[test]
    fn lowercase_full_width_layout_maps_expansions_and_spaces_in_spec_order() {
        let preserved = parse(
            "<div style='width:48px;text-transform:full-width lowercase;white-space:pre-wrap'>İ A</div>",
        )
        .unwrap();
        let preserved_styles = compute_styles(&preserved);
        let preserved_layout = layout_document(
            &preserved,
            &preserved_styles,
            Size::new(80.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(preserved_layout.text.len(), 2);
        assert_eq!(preserved_layout.text[0].rect.size.width, 48.0);
        assert!(preserved_layout.text[1].rect.origin.y > preserved_layout.text[0].rect.origin.y);
        let preserved_source = preserved_layout.text[0].source;
        assert_eq!(
            preserved_layout
                .text_sources
                .rendered_source(preserved_source),
            Some("ｉ\u{307}\u{3000}ａ")
        );
        assert_eq!(
            preserved_layout
                .text_sources
                .source_range_for_rendered(preserved_source, TextRange { start: 0, len: 5 }),
            Some(TextRange { start: 0, len: 2 })
        );

        let collapsed =
            parse("<div style='width:64px;text-transform:lowercase full-width'>İ A</div>").unwrap();
        let collapsed_styles = compute_styles(&collapsed);
        let collapsed_layout = layout_document(
            &collapsed,
            &collapsed_styles,
            Size::new(80.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(collapsed_layout.text.len(), 2);
        assert!(collapsed_layout.text[1].rect.origin.y == collapsed_layout.text[0].rect.origin.y);
        assert_eq!(collapsed_layout.text[0].collapsed_spacing, 16.0);
        assert_eq!(
            collapsed_layout
                .text_sources
                .rendered_source(collapsed_layout.text[0].source),
            Some("ｉ\u{307} ａ")
        );
    }

    #[test]
    fn lowercase_full_size_kana_layout_uses_case_then_kana_rendering() {
        let document = parse(
            "<div style='width:16px;text-transform:full-size-kana lowercase;overflow-wrap:anywhere'>Aぁ</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(
            layout.text_sources.source(layout.text[0].source),
            Some("Aぁ")
        );
        assert_eq!(
            layout.text_sources.rendered_source(layout.text[0].source),
            Some("aあ")
        );
    }

    #[test]
    fn case_width_kana_layout_applies_all_phases_in_spec_order() {
        let document =
            parse("<div style='text-transform:full-size-kana uppercase full-width'>aｧ</div>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        let text = layout.text.first().unwrap();
        assert_eq!(layout.text_sources.source(text.source), Some("aｧ"));
        assert_eq!(
            layout.text_sources.rendered_source(text.source),
            Some("Ａア")
        );
        assert_eq!(
            layout
                .text_sources
                .source_range_for_rendered(text.source, TextRange { start: 3, len: 3 }),
            Some(TextRange { start: 1, len: 3 })
        );
    }

    #[test]
    fn full_width_unicode_layout_measures_rendered_text_and_keeps_source_ranges() {
        let document = parse(
            "<div style='width:16px;text-transform:full-width;overflow-wrap:anywhere'>¢!~</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(layout.text.len(), 3);
        let fragment = &layout.text[0];
        assert_eq!(fragment.range, TextRange { start: 0, len: 3 });
        assert_eq!(layout.text[1].range, TextRange { start: 3, len: 3 });
        assert_eq!(layout.text[2].range, TextRange { start: 6, len: 3 });
        assert_eq!(fragment.rect.size.width, 16.0);
        assert_eq!(layout.text_sources.source(fragment.source), Some("¢!~"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("￠！～")
        );
        assert_ne!(layout.text[0].rect.origin.y, layout.text[1].rect.origin.y);
        assert_eq!(
            layout
                .text_sources
                .source_range_for_rendered(fragment.source, layout.text[1].range),
            Some(TextRange { start: 2, len: 1 })
        );
    }

    #[test]
    fn full_width_maps_spaces_only_when_white_space_preserves_them() {
        for (white_space, expected, rendered_space_len) in [
            ("pre", "Ａ　Ｂ", 3),
            ("pre-wrap", "Ａ　Ｂ", 3),
            ("break-spaces", "Ａ　Ｂ", 3),
            ("normal", "Ａ Ｂ", 1),
            ("nowrap", "Ａ Ｂ", 1),
            ("pre-line", "Ａ Ｂ", 1),
        ] {
            let markup = format!(
                "<div style='text-transform:full-width;white-space:{white_space}'>A B</div>"
            );
            let document = parse(&markup).unwrap();
            let styles = compute_styles(&document);
            let layout = layout_document(
                &document,
                &styles,
                Size::new(160.0, 40.0),
                &FullWidthMeasurer,
            )
            .unwrap();
            let fragment = layout.text.first().unwrap();

            assert_eq!(layout.text_sources.source(fragment.source), Some("A B"));
            assert_eq!(
                layout.text_sources.rendered_source(fragment.source),
                Some(expected),
                "white-space: {white_space}"
            );
            assert_eq!(
                layout
                    .text_sources
                    .rendered_range_for_source(fragment.source, TextRange { start: 1, len: 1 }),
                Some(TextRange {
                    start: 3,
                    len: rendered_space_len
                }),
                "white-space: {white_space}"
            );
            assert_eq!(
                layout.text_sources.source_range_for_rendered(
                    fragment.source,
                    TextRange {
                        start: 3,
                        len: rendered_space_len
                    }
                ),
                Some(TextRange { start: 1, len: 1 }),
                "white-space: {white_space}"
            );
        }
    }

    #[test]
    fn full_width_transforms_only_the_surviving_collapsed_space() {
        let document = parse(
            "<div id='normal'>x<span style='text-transform:full-width'> </span>x</div><div id='nowrap' style='white-space:nowrap'>x<span style='text-transform:full-width'> </span>x</div><div id='preline' style='white-space:pre-line'>x<span style='text-transform:full-width'> </span>x</div><div id='multi'>x<span style='text-transform:full-width'>   </span>x</div><div id='cross-node'>x<span style='text-transform:full-width'> </span><span>  </span>x</div><div id='inherited' style='text-transform:full-width'>x x</div><div id='spacing' style='word-spacing:6px'>x<span style='text-transform:full-width'> </span>x</div><div id='spacing-baseline' style='word-spacing:6px'>x x</div><div id='wrap' style='width:24px'>x<span style='text-transform:full-width'> </span>x</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 120.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let fragments_for = |container_id: &str| {
            let container = node_with_id(&document, container_id);
            layout
                .text
                .iter()
                .filter(|fragment| {
                    let mut ancestor = Some(fragment.node);
                    while let Some(node) = ancestor {
                        if node == container {
                            return true;
                        }
                        ancestor = document.node(node).and_then(|node| node.parent());
                    }
                    false
                })
                .collect::<Vec<_>>()
        };
        let second_word_delta = |container_id: &str| {
            let fragments = fragments_for(container_id);
            assert_eq!(fragments.len(), 2, "{container_id}");
            fragments[1].rect.origin.x - fragments[0].rect.origin.x
        };

        for container_id in ["normal", "nowrap", "preline", "multi", "cross-node"] {
            assert_eq!(second_word_delta(container_id), 24.0, "{container_id}");
        }
        assert_eq!(second_word_delta("inherited"), 32.0);
        assert_eq!(second_word_delta("spacing"), 24.0);
        assert_eq!(second_word_delta("spacing-baseline"), 22.0);

        let wrapped = fragments_for("wrap");
        assert_eq!(wrapped.len(), 2);
        assert!(wrapped[1].rect.origin.y > wrapped[0].rect.origin.y);
    }

    #[test]
    fn full_width_mixed_bidi_collapsed_gap_follows_visual_word_order() {
        let document =
            parse("<a href='/target' style='text-transform:full-width'>a אב א a</a>").unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let rendered_words = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout
                    .text_sources
                    .rendered_source(fragment.source)
                    .unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end]
            })
            .collect::<Vec<_>>();

        assert_eq!(rendered_words, ["ａ", "א", "אב", "ａ"]);
        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.direction)
                .collect::<Vec<_>>(),
            [
                TextDirection::LeftToRight,
                TextDirection::RightToLeft,
                TextDirection::RightToLeft,
                TextDirection::LeftToRight,
            ]
        );
        let gaps = layout
            .text
            .iter()
            .map(|fragment| {
                (
                    fragment.leading_collapsed_spacing,
                    fragment.collapsed_spacing,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(gaps, [(0.0, 16.0), (0.0, 0.0), (16.0, 16.0), (0.0, 0.0)]);
    }

    #[test]
    fn full_width_preserved_space_wraps_at_its_transformed_width() {
        let document = parse(
            "<div style='width:32px;text-transform:full-width;white-space:pre-wrap'>A B</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(80.0, 80.0),
            &FullWidthMeasurer,
        )
        .unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(layout.text[0].rect.size.width, 32.0);
        assert!(layout.text[1].rect.origin.y > layout.text[0].rect.origin.y);
        assert_eq!(
            layout.text_sources.rendered_source(layout.text[0].source),
            Some("Ａ\u{3000}Ｂ")
        );
        assert_eq!(
            layout
                .text_sources
                .source_range_for_rendered(layout.text[0].source, TextRange { start: 3, len: 3 }),
            Some(TextRange { start: 1, len: 1 })
        );
    }

    #[test]
    fn full_width_text_transform_does_not_change_input_placeholder() {
        let document =
            parse("<input id='field' placeholder='hint' style='text-transform:full-width'>")
                .unwrap();
        let input = node_with_id(&document, "field");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 40.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .expect("focused placeholder renders");

        assert_eq!(layout.text_sources.source(fragment.source), Some("hint"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("hint")
        );
    }

    #[test]
    fn letter_spacing_reaches_shaped_paint_and_fallback_line_planning() {
        let document = parse(
            "<span style='letter-spacing:2px'>AB</span><span style='letter-spacing:normal'>AB</span><span>AB</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 80.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();

        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.rect.size.width)
                .collect::<Vec<_>>(),
            [18.0, 16.0, 16.0]
        );
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.shaped_text.is_some())
        );
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.letter_spacing == 0.0)
        );
        let tracked = &layout.text[0];
        let shaped = layout
            .text_sources
            .shaped_text(tracked.shaped_text.unwrap())
            .unwrap();
        assert_eq!(shaped.advance, 18.0);
        assert_eq!(shaped.runs[0].glyphs[0].x_advance, 10.0);

        let document = parse(
            "<span style='letter-spacing:2px'>AB</span><span style='letter-spacing:2px'>A&#8203;B</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 80.0),
            &ZeroWidthFormatMeasurer,
        )
        .unwrap();
        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.rect.size.width)
                .collect::<Vec<_>>(),
            [18.0, 18.0]
        );
        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.range.len)
                .collect::<Vec<_>>(),
            [2, 5]
        );

        let document =
            parse("<div style='width:17px;overflow-wrap:anywhere;letter-spacing:2px'>AB</div>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        assert_eq!(layout.text.len(), 2);
        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.rect.size.width)
                .collect::<Vec<_>>(),
            [8.0, 8.0]
        );
        assert!(layout.text[1].rect.origin.y > layout.text[0].rect.origin.y);
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.letter_spacing == 0.0)
        );
    }

    #[test]
    fn font_relative_letter_spacing_changes_shaped_advances_and_wrapping() {
        let document = parse(
            "<html style='font-size:20px'><body><div id='relative' style='font-size:12px;width:30px;overflow-wrap:anywhere;letter-spacing:calc(.5em + .25rem)'>ABCD</div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node = node_with_id(&document, "relative");
        assert_eq!(styles.get(node).letter_spacing, 11.0);

        let layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node != node)
            .collect::<Vec<_>>();
        assert_eq!(fragments.len(), 2);
        assert_eq!(
            fragments
                .iter()
                .map(|fragment| (fragment.range.start, fragment.range.len))
                .collect::<Vec<_>>(),
            [(0, 2), (2, 2)]
        );
        assert_eq!(
            fragments
                .iter()
                .map(|fragment| fragment.rect.size.width)
                .collect::<Vec<_>>(),
            [27.0, 27.0]
        );
        assert!(
            fragments
                .iter()
                .all(|fragment| fragment.shaped_text.is_some())
        );
    }

    #[test]
    fn letter_spacing_crosses_matching_direction_inline_text_boundaries() {
        let document = parse(
            "<div id='mixed' style='letter-spacing:1px'>A<span style='letter-spacing:3px'>B</span>C</div><div id='equal' style='letter-spacing:2px'>D<span>E</span>F</div><div id='negative' style='letter-spacing:-20px'>G<span>H</span></div><div id='direction' style='letter-spacing:2px'>I<span>אב</span></div><div id='rtl' style='direction:rtl;letter-spacing:2px'>אב<span id='rtl-child'>גד</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let fragment_for = |content: &str| {
            let node = document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Text(text)) if &**text == content)
                })
                .unwrap_or_else(|| panic!("missing text node {content:?}"));
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap_or_else(|| panic!("missing fragment for {content:?}"))
        };

        let (a, b, c) = (fragment_for("A"), fragment_for("B"), fragment_for("C"));
        assert_eq!((a.rect.size.width, a.trailing_spacing), (8.0, 2.0));
        assert_eq!((b.rect.size.width, b.trailing_spacing), (8.0, 2.0));
        assert_eq!(c.trailing_spacing, 0.0);
        assert_eq!(b.rect.origin.x - a.rect.origin.x, 10.0);
        assert_eq!(c.rect.origin.x - b.rect.origin.x, 10.0);

        let (d, e, f) = (fragment_for("D"), fragment_for("E"), fragment_for("F"));
        assert_eq!(d.trailing_spacing, 2.0);
        assert_eq!(e.trailing_spacing, 2.0);
        assert_eq!(f.trailing_spacing, 0.0);
        assert_eq!(e.rect.origin.x - d.rect.origin.x, 10.0);
        assert_eq!(f.rect.origin.x - e.rect.origin.x, 10.0);

        let (g, h) = (fragment_for("G"), fragment_for("H"));
        assert_eq!(g.trailing_spacing, -8.0);
        assert_eq!(h.rect.origin.x, g.rect.origin.x);

        let (i, j) = (fragment_for("I"), fragment_for("אב"));
        assert_eq!(i.trailing_spacing, 0.0);
        assert_eq!(j.trailing_spacing, 0.0);

        let rtl_fragment_for = |content: &str, parent_id: &str| {
            let parent = node_with_id(&document, parent_id);
            let node = document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .unwrap_or_else(|| panic!("missing {content:?} in {parent_id}"));
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap_or_else(|| panic!("missing fragment for {content:?}"))
        };
        let (rtl_a, rtl_b) = (
            rtl_fragment_for("אב", "rtl"),
            rtl_fragment_for("גד", "rtl-child"),
        );
        assert_eq!((rtl_a.rect.size.width, rtl_b.rect.size.width), (18.0, 18.0));
        assert_eq!(rtl_a.trailing_spacing, 0.0);
        assert_eq!(rtl_b.trailing_spacing, 0.0);
        assert_eq!(
            rtl_b.rect.origin.x,
            rtl_a.rect.origin.x + rtl_a.rect.size.width
        );
    }

    #[test]
    fn letter_spacing_inline_boundaries_respect_whitespace_wrap_and_negative_floor() {
        let document = parse(
            "<div id='space' style='letter-spacing:2px'>A <span id='space-child'>B</span></div><div id='wrap' style='width:17px'>A<span id='wrap-child' style='letter-spacing:4px'>B</span></div><div id='negative' style='letter-spacing:-20px'>A<span id='negative-child'>B</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let fragment_for = |content: &str, parent_id: &str| {
            let parent = node_with_id(&document, parent_id);
            let node = document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .unwrap_or_else(|| panic!("missing {content:?} in {parent_id}"));
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap_or_else(|| panic!("missing fragment for {content:?}"))
        };

        let (space_a, space_b) = (
            fragment_for("A ", "space"),
            fragment_for("B", "space-child"),
        );
        assert_eq!(space_a.trailing_spacing, 0.0);
        assert_eq!(space_b.trailing_spacing, 0.0);
        assert_eq!(space_b.rect.origin.x - space_a.rect.origin.x, 16.0);

        let (wrap_a, wrap_b) = (fragment_for("A", "wrap"), fragment_for("B", "wrap-child"));
        assert!(wrap_b.rect.origin.y > wrap_a.rect.origin.y);
        assert_eq!(wrap_a.trailing_spacing, 0.0);
        assert_eq!(wrap_b.trailing_spacing, 0.0);

        let (negative_a, negative_b) = (
            fragment_for("A", "negative"),
            fragment_for("B", "negative-child"),
        );
        assert_eq!(negative_a.trailing_spacing, -8.0);
        assert_eq!(negative_b.trailing_spacing, 0.0);
        assert_eq!(negative_a.rect.size.width, 8.0);
        assert_eq!(negative_b.rect.origin.x, negative_a.rect.origin.x);
    }

    #[test]
    fn word_break_keep_all_keeps_cjk_together_when_another_break_fits() {
        let document = parse(
            "<div id='normal' style='width:40px;word-break:normal'>ABC 日本語</div><div id='keep-all' style='width:40px;word-break:KEEP-ALL'>ABC 日本語</div><div id='inherited' style='width:40px;word-break:keep-all'><span id='child'>ABC 日本語</span></div><div id='nowrap' style='width:16px;white-space:nowrap;word-break:keep-all'>日本語</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 200.0), &FixedMeasurer).unwrap();
        let ranges_for = |element_id: &str, content: &str| {
            let parent = node_with_id(&document, element_id);
            let node = document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing word-break fixture text");
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            ranges_for("normal", "ABC 日本語"),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 4, len: 3 },
                TextRange { start: 7, len: 6 }
            ]
        );
        let keep_all_ranges = [
            TextRange { start: 0, len: 3 },
            TextRange { start: 4, len: 9 },
        ];
        assert_eq!(ranges_for("keep-all", "ABC 日本語"), keep_all_ranges);
        assert_eq!(ranges_for("child", "ABC 日本語"), keep_all_ranges);
        assert_eq!(
            ranges_for("nowrap", "日本語"),
            [TextRange { start: 0, len: 9 }]
        );

        let normal_node = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    node.parent() == Some(node_with_id(&document, "normal"))
                        && matches!(node.kind(), NodeKind::Text(text) if &**text == "ABC 日本語")
                })
            })
            .expect("missing normal word-break fixture text");
        let normal_fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == normal_node)
            .collect::<Vec<_>>();
        assert_eq!(
            normal_fragments[0].rect.origin.y,
            normal_fragments[1].rect.origin.y
        );
        assert!(normal_fragments[2].rect.origin.y > normal_fragments[1].rect.origin.y);

        let keep_all_node = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    node.parent() == Some(node_with_id(&document, "keep-all"))
                        && matches!(node.kind(), NodeKind::Text(text) if &**text == "ABC 日本語")
                })
            })
            .expect("missing keep-all fixture text");
        let keep_all_fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == keep_all_node)
            .collect::<Vec<_>>();
        assert!(keep_all_fragments[1].rect.origin.y > keep_all_fragments[0].rect.origin.y);
    }

    #[test]
    fn word_break_keep_all_moves_cross_node_cjk_word_as_one_unit() {
        let document = parse(
            "<div id='joined' style='width:40px;word-break:keep-all'>ABC 日本語 </div><div id='split' style='width:40px;word-break:keep-all'>ABC 日<span id='split-child'>本</span><span id='split-final'>語</span> </div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent_id: &str, content: &str| {
            let parent = node_with_id(&document, parent_id);
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing word-break fixture text")
        };
        let joined = text_node_for("joined", "ABC 日本語 ");
        let split_prefix = text_node_for("split", "ABC 日");
        let split = [
            split_prefix,
            text_node_for("split-child", "本"),
            text_node_for("split-final", "語"),
        ];
        let joined_fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == joined)
            .collect::<Vec<_>>();
        let joined_prefix_y = joined_fragments
            .iter()
            .find(|fragment| fragment.range.start == 0)
            .expect("missing joined prefix")
            .rect
            .origin
            .y;
        let joined_cjk_ys = joined_fragments
            .iter()
            .filter(|fragment| (4..13).contains(&fragment.range.start))
            .map(|fragment| fragment.rect.origin.y)
            .collect::<Vec<_>>();
        let split_prefix_y = layout
            .text
            .iter()
            .find(|fragment| fragment.node == split_prefix && fragment.range.start == 0)
            .expect("missing split prefix")
            .rect
            .origin
            .y;
        let split_cjk_ys = layout
            .text
            .iter()
            .filter(|fragment| {
                (fragment.node == split_prefix && fragment.range.start >= 4)
                    || split[1..].contains(&fragment.node)
            })
            .map(|fragment| fragment.rect.origin.y)
            .collect::<Vec<_>>();

        assert_eq!(joined_cjk_ys.len(), 1);
        assert!(joined_cjk_ys[0] > joined_prefix_y);
        assert!(split_cjk_ys.iter().all(|&y| y > split_prefix_y));
        assert!(split_cjk_ys.windows(2).all(|ys| ys[0] == ys[1]));
    }

    #[test]
    fn keep_all_lookahead_falls_back_when_text_exceeds_its_byte_budget() {
        let long_word = "語".repeat(super::MAX_KEEP_ALL_LOOKAHEAD_BYTES / "語".len() + 1);
        assert_eq!(
            super::leading_keep_all_prefix_len(&long_word, super::MAX_KEEP_ALL_LOOKAHEAD_BYTES),
            None
        );
        assert_eq!(
            super::leading_keep_all_prefix_len("日語 本", super::MAX_KEEP_ALL_LOOKAHEAD_BYTES),
            Some("日語".len())
        );
    }

    #[test]
    fn keep_all_lookahead_bounds_inline_ancestor_walk() {
        let mut markup = String::from("<div>");
        for _ in 0..super::MAX_KEEP_ALL_LOOKAHEAD_NODES {
            markup.push_str("<span>");
        }
        markup.push('日');
        for _ in 0..super::MAX_KEEP_ALL_LOOKAHEAD_NODES {
            markup.push_str("</span>");
        }
        markup.push_str("<span>本</span></div>");
        let document = parse(&markup).unwrap();
        let styles = compute_styles(&document);
        let text_node = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                Some(NodeKind::Text(text)) if &**text == "日")
            })
            .expect("missing deeply nested text");

        assert!(
            super::next_inline_flow_node(&document, &styles, Size::new(80.0, 40.0), text_node,)
                .is_none()
        );
    }

    #[test]
    fn word_break_keep_all_lookahead_preserves_emergency_and_style_boundaries() {
        let document = parse(
            "<div id='anywhere' style='width:40px;word-break:keep-all;overflow-wrap:anywhere'>ABC 日<span id='anywhere-child'>本</span>語</div><div id='mismatch' style='width:40px;word-break:keep-all'>ABC 日<span id='mismatch-child' style='word-break:normal'>本</span>語</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent_id: &str, content: &str| {
            let parent = node_with_id(&document, parent_id);
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == content)
                    })
                })
                .expect("missing word-break fixture text")
        };
        let line_y_for_prefix_and_cjk = |prefix_id: &str, prefix: &str| {
            let node = text_node_for(prefix_id, prefix);
            let fragments = layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .collect::<Vec<_>>();
            let prefix_y = fragments
                .iter()
                .find(|fragment| fragment.range.start == 0)
                .expect("missing prefix fragment")
                .rect
                .origin
                .y;
            let cjk_y = fragments
                .iter()
                .find(|fragment| fragment.range.start >= 4)
                .expect("missing first CJK fragment")
                .rect
                .origin
                .y;
            (prefix_y, cjk_y)
        };

        let (anywhere_prefix_y, anywhere_cjk_y) = line_y_for_prefix_and_cjk("anywhere", "ABC 日");
        let (mismatch_prefix_y, mismatch_cjk_y) = line_y_for_prefix_and_cjk("mismatch", "ABC 日");
        assert_eq!(anywhere_prefix_y, anywhere_cjk_y);
        assert_eq!(mismatch_prefix_y, mismatch_cjk_y);
    }

    #[test]
    fn overflow_wrap_anywhere_breaks_long_tokens_but_respects_no_wrap() {
        let document = parse(
            "<div id='anywhere' style='width:24px;overflow-wrap:anywhere'>abcdefgh</div><div id='break-word' style='width:24px;overflow-wrap:break-word'>abcdefgh</div><div id='word-wrap' style='width:24px;word-wrap:anywhere'>abcdefgh</div><div id='normal' style='width:24px;overflow-wrap:normal'>abcdefgh</div><div id='nowrap' style='width:24px;white-space:nowrap;overflow-wrap:anywhere'>abcdefgh</div><div id='inline' style='width:24px'><span id='inline-anywhere' style='overflow-wrap:anywhere'>abcdefgh</span></div><div id='decorated' style='width:48px'><span id='decorated-anywhere' style='overflow-wrap:anywhere;padding-right:32px'>abcdefgh</span></div><div id='unicode' style='width:24px;overflow-wrap:anywhere'>Aé👨‍👩‍👧‍👦Z</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 200.0), &FixedMeasurer).unwrap();
        let text_node_for = |parent: NodeId| {
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        node.parent() == Some(parent)
                            && matches!(node.kind(), NodeKind::Text(text) if &**text == "abcdefgh")
                    })
                })
                .expect("missing text input for overflow-wrap fixture")
        };
        let ranges_for = |parent: &str| {
            let node = text_node_for(node_with_id(&document, parent));
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>()
        };
        let y_positions_for = |parent: &str| {
            let node = text_node_for(node_with_id(&document, parent));
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .map(|fragment| fragment.rect.origin.y)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            ranges_for("anywhere"),
            [
                TextRange { start: 0, len: 3 },
                TextRange { start: 3, len: 3 },
                TextRange { start: 6, len: 2 },
            ]
        );
        assert_eq!(ranges_for("break-word"), ranges_for("anywhere"));
        assert_eq!(ranges_for("word-wrap"), ranges_for("anywhere"));
        assert_eq!(ranges_for("normal").len(), 1);
        assert_eq!(ranges_for("nowrap").len(), 1);
        assert_eq!(ranges_for("inline-anywhere").len(), 3);
        assert!(
            y_positions_for("anywhere")
                .windows(2)
                .all(|pair| pair[0] < pair[1])
        );
        assert_eq!(
            ranges_for("decorated-anywhere"),
            [
                TextRange { start: 0, len: 6 },
                TextRange { start: 6, len: 2 },
            ]
        );
        assert!(
            y_positions_for("decorated-anywhere")
                .windows(2)
                .all(|pair| pair[0] < pair[1])
        );

        let unicode_text = "Aé👨‍👩‍👧‍👦Z";
        let unicode_node = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    node.parent() == Some(node_with_id(&document, "unicode"))
                        && matches!(node.kind(), NodeKind::Text(text) if &**text == unicode_text)
                })
            })
            .expect("missing multibyte overflow-wrap fixture text");
        let unicode_ranges = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == unicode_node)
            .map(|fragment| fragment.range)
            .collect::<Vec<_>>();
        let grapheme_boundaries = unicode_text
            .grapheme_indices(true)
            .map(|(start, _)| start)
            .chain(std::iter::once(unicode_text.len()))
            .collect::<Vec<_>>();
        assert!(unicode_ranges.len() > 1);
        assert!(unicode_ranges.iter().all(|range| {
            let start = range.start as usize;
            let end = start + range.len as usize;
            grapheme_boundaries.contains(&start) && grapheme_boundaries.contains(&end)
        }));
    }

    #[test]
    fn pre_line_only_lf_is_in_flow_block_content() {
        let document = parse(
            "<div style='margin-bottom:16px'>a</div><div style='white-space:pre-line;margin-top:8px;margin-bottom:8px'>\n</div><div>b</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 200.0), &FixedMeasurer).unwrap();
        let text_y = |content: &str| {
            let node = document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Text(text)) if &**text == content)
                })
                .unwrap();
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
                .rect
                .origin
                .y
        };

        assert_eq!(text_y("b") - text_y("a"), 56.0);
    }

    #[test]
    fn relative_block_offsets_move_output_without_changing_normal_flow_or_page_extent() {
        let document = parse(include_str!(
            "../../../tests/fixtures/relative-position.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(15.0, 100.0), &FixedMeasurer).unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let box_for = |target: &str| {
            let node = node_for(target);
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };

        assert_eq!(box_for("outer").rect.origin.x, 10.0);
        assert_eq!(box_for("outer").rect.origin.y, 5.0);
        assert_eq!(box_for("inner").rect.origin.x, 15.0);
        assert_eq!(box_for("inner").rect.origin.y, 8.0);
        assert_eq!(box_for("after").rect.origin.y, 20.0);
        assert_eq!(box_for("down").rect.origin.y, 60.0);
        assert_eq!(box_for("right-bottom").rect.origin.x, -4.0);
        assert_eq!(box_for("right-bottom").rect.origin.y, 33.0);
        assert_eq!(output.content_size.width, 50.0);
        assert_eq!(output.content_size.height, 65.0);

        let text_node = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == "ab")
            })
            .unwrap();
        let text = output
            .text
            .iter()
            .find(|fragment| fragment.node == text_node)
            .unwrap();
        assert_eq!(text.rect.origin.x, 15.0);
        assert_eq!(text.rect.origin.y, 8.0);
    }

    #[test]
    fn absolute_blocks_use_positioned_padding_edges_without_advancing_parent_flow() {
        let document = parse(include_str!(
            "../../../tests/fixtures/absolute-position.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let box_for = |target: &str| {
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, target))
                .unwrap()
        };

        assert_eq!(box_for("direct").rect, Rect::new(16.0, 35.0, 20.0, 12.0));
        assert_eq!(box_for("nested").rect, Rect::new(43.0, 37.0, 10.0, 6.0));
        assert_eq!(
            box_for("outer").rect.origin,
            acro_geometry::Point::new(10.0, 5.0)
        );
        assert_eq!(box_for("outer").rect.size.height, 39.0);
        assert_eq!(box_for("inner").rect.size.height, 12.0);
        assert_eq!(box_for("after").rect.origin.y, 22.0);
        assert_eq!(box_for("outside").rect.origin.y, 39.0);

        let direct_node = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == "move")
            })
            .unwrap();
        let text = output
            .text
            .iter()
            .find(|fragment| fragment.node == direct_node)
            .unwrap();
        assert_eq!(text.rect.origin, acro_geometry::Point::new(16.0, 35.0));
        assert!(output.content_size.height >= text.rect.origin.y + text.rect.size.height);

        let paint_rank = |target: &str| {
            let node = node_with_id(&document, target);
            output
                .paint_order
                .iter()
                .position(|item| {
                    item.kind == super::PaintItemKind::Box
                        && output.boxes[item.fragment_index].node == node
                })
                .unwrap()
        };
        assert!(paint_rank("direct") > paint_rank("inner"));
    }

    #[test]
    fn fixed_blocks_anchor_to_the_viewport_without_advancing_flow_or_page_extent() {
        let document = parse(include_str!("../../../tests/fixtures/fixed-position.html")).unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 90.0), &FixedMeasurer).unwrap();
        let box_for = |target: &str| {
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, target))
                .unwrap()
        };

        assert_eq!(box_for("fixed-first").rect, Rect::new(5.0, 7.0, 20.0, 10.0));
        assert_eq!(
            box_for("fixed-link").rect,
            Rect::new(66.0, 72.0, 30.0, 12.0)
        );
        assert_eq!(box_for("fixed-long").rect, Rect::new(0.0, 0.0, 10.0, 300.0));
        assert_eq!(box_for("flow-before").rect.origin.x, 9.0);
        assert_eq!(box_for("flow-before").rect.origin.y, 11.0);
        assert_eq!(
            box_for("absolute-page").rect.origin,
            Point::new(14.0, 118.0)
        );
        assert!(output.viewport_fixed_start_order.is_some());

        let document_without_fixed = parse(
            "<style>body { position:relative;left:9px;top:11px;margin:0 } #before{height:20px} #page{position:absolute;left:5px;top:107px;width:20px;height:10px} #after{height:15px}</style><body><div id='before'></div><div id='page'></div><div id='after'></div></body>",
        )
        .unwrap();
        let styles_without_fixed = compute_styles(&document_without_fixed);
        let output_without_fixed = layout_document(
            &document_without_fixed,
            &styles_without_fixed,
            Size::new(100.0, 90.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(output.content_size, output_without_fixed.content_size);
        let flow_after_without_fixed = output_without_fixed
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document_without_fixed, "after"))
            .unwrap();
        assert_eq!(box_for("flow-after").rect, flow_after_without_fixed.rect);

        let paint_rank = |target: &str| {
            let node = node_with_id(&document, target);
            output
                .paint_order
                .iter()
                .position(|item| {
                    item.kind == super::PaintItemKind::Box
                        && output.boxes[item.fragment_index].node == node
                })
                .unwrap()
        };
        assert!(paint_rank("fixed-link") > paint_rank("absolute-page"));
        assert!(paint_rank("fixed-long") > paint_rank("fixed-link"));
    }

    #[test]
    fn fixed_percentage_insets_use_viewport_axis_bases_and_fall_back_when_unresolvable() {
        let document = parse(
            "<style>body{margin:0}#before{height:20px}#after{height:15px}</style><body><div id='before'></div><div id='left' style='position:fixed;left:10%;top:25%;width:20px;height:10px'></div><div id='end' style='position:fixed;right:10%;bottom:20%;width:20px;height:10px'></div><div id='logical' style='position:fixed;inset-block:10% 20%;inset-inline:30% 40%;width:20px;height:10px'></div><div id='overflow' style='position:fixed;left:3.4028235e38%;top:10px;width:20px;height:10px'></div><div id='overflow-negative' style='position:fixed;left:-3.4028235e38%;top:10px;width:20px;height:10px'></div><div id='after'></div></body>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let small =
            layout_document(&document, &styles, Size::new(1000.0, 80.0), &FixedMeasurer).unwrap();
        let large =
            layout_document(&document, &styles, Size::new(2000.0, 120.0), &FixedMeasurer).unwrap();
        let rect_for = |output: &super::LayoutOutput, target: &str| {
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, target))
                .unwrap()
                .rect
        };

        assert_eq!(rect_for(&small, "left"), Rect::new(100.0, 20.0, 20.0, 10.0));
        assert_eq!(rect_for(&small, "end"), Rect::new(880.0, 54.0, 20.0, 10.0));
        assert_eq!(
            rect_for(&small, "logical"),
            Rect::new(300.0, 8.0, 20.0, 10.0)
        );
        assert_eq!(rect_for(&large, "left"), Rect::new(200.0, 30.0, 20.0, 10.0));
        assert_eq!(rect_for(&large, "end"), Rect::new(1780.0, 86.0, 20.0, 10.0));
        assert_eq!(
            rect_for(&large, "logical"),
            Rect::new(600.0, 12.0, 20.0, 10.0)
        );
        assert_eq!(
            rect_for(&small, "after").origin.y,
            rect_for(&large, "after").origin.y
        );
        assert_eq!(rect_for(&small, "after").origin.y, 40.0);

        let overflow_node = node_with_id(&document, "overflow");
        let overflow_negative_node = node_with_id(&document, "overflow-negative");
        assert_eq!(styles.get(overflow_node).position, Position::Fixed);
        assert_eq!(styles.get(overflow_negative_node).position, Position::Fixed);
        assert!(small.viewport_fixed_start_order.is_some());
        for node in [overflow_node, overflow_negative_node] {
            let flow_order = small
                .paint_order
                .iter()
                .find(|item| {
                    item.kind == super::PaintItemKind::Box
                        && small.boxes[item.fragment_index].node == node
                })
                .unwrap()
                .node_order;
            assert!(flow_order < small.viewport_fixed_start_order.unwrap());
        }

        let without_fixed = parse(
            "<style>body{margin:0}#before{height:20px}#overflow,#overflow-negative{width:20px;height:10px}#after{height:15px}</style><body><div id='before'></div><div id='overflow'></div><div id='overflow-negative'></div><div id='after'></div></body>",
        )
        .unwrap();
        let without_fixed_styles = compute_styles(&without_fixed);
        let baseline = layout_document(
            &without_fixed,
            &without_fixed_styles,
            Size::new(1000.0, 80.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert_eq!(small.content_size, baseline.content_size);
    }

    #[test]
    fn absolute_right_and_bottom_use_padding_box_extents_and_restore_parent_flow() {
        let document = parse(
            "<div id='parent' style='position:relative;left:4px;top:6px;box-sizing:border-box;width:100px;height:80px;border:2px solid;padding:5px'><div id='right' style='position:absolute;right:10px;top:3px;width:20px;height:10px'></div><div id='bottom' style='position:absolute;left:7px;bottom:8px;width:20px;height:12px'></div><div id='mixed' style='position:absolute;right:5px;bottom:4px;width:10px;height:8px'></div><div id='overconstrained' style='position:absolute;left:5px;right:30px;top:9px;bottom:50px;width:20px;height:10px'></div></div><div id='after' style='width:10px;height:5px'></div><div id='viewport' style='position:absolute;right:5px;bottom:7px;width:10px;height:6px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 90.0), &FixedMeasurer).unwrap();
        let box_for = |target: &str| {
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, target))
                .unwrap()
        };

        assert_eq!(box_for("parent").rect, Rect::new(4.0, 6.0, 100.0, 80.0));
        assert_eq!(box_for("right").rect, Rect::new(72.0, 11.0, 20.0, 10.0));
        assert_eq!(box_for("bottom").rect, Rect::new(13.0, 64.0, 20.0, 12.0));
        assert_eq!(box_for("mixed").rect, Rect::new(87.0, 72.0, 10.0, 8.0));
        assert_eq!(
            box_for("overconstrained").rect,
            Rect::new(11.0, 17.0, 20.0, 10.0)
        );
        assert_eq!(box_for("after").rect.origin.y, 80.0);
        assert_eq!(box_for("viewport").rect, Rect::new(85.0, 77.0, 10.0, 6.0));
    }

    #[test]
    fn absolute_right_and_bottom_extents_contribute_to_block_scroll_ranges() {
        let document = parse(
            "<div id='scroll' style='position:relative;width:20px;height:16px;overflow:auto'><div id='floating' style='position:absolute;right:-5px;bottom:-10px;width:40px;height:25px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let scroll = node_with_id(&document, "scroll");
        let floating = node_with_id(&document, "floating");
        let floating_box = output
            .boxes
            .iter()
            .find(|fragment| fragment.node == floating)
            .unwrap();
        let port = output
            .block_scroll_ports
            .iter()
            .find(|port| port.node == scroll)
            .unwrap();

        assert_eq!(floating_box.rect, Rect::new(-15.0, 1.0, 40.0, 25.0));
        assert_eq!(port.max_scroll_x, 5.0);
        assert_eq!(port.max_scroll_y, 10.0);
    }

    #[test]
    fn absolute_descendants_extend_scroll_ranges_without_extending_scrollport_boxes() {
        let document = parse(
            "<div id='scroll' style='position:relative;width:20px;height:16px;overflow:auto'><div id='floating' style='position:absolute;left:1px;top:30px;width:40px;height:25px'></div><div style='height:8px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let scroll = node_with_id(&document, "scroll");
        let floating = node_with_id(&document, "floating");
        let scroll_box = output
            .boxes
            .iter()
            .find(|fragment| fragment.node == scroll)
            .unwrap();
        let floating_box = output
            .boxes
            .iter()
            .find(|fragment| fragment.node == floating)
            .unwrap();
        let port = output
            .block_scroll_ports
            .iter()
            .find(|port| port.node == scroll)
            .unwrap();

        assert_eq!(scroll_box.rect.size.height, 16.0);
        assert_eq!(floating_box.rect, Rect::new(1.0, 30.0, 40.0, 25.0));
        assert_eq!(port.content_width, 41.0);
        assert_eq!(port.max_scroll_x, 21.0);
        assert_eq!(port.max_scroll_y, 39.0);
    }

    #[test]
    fn trailing_absolute_child_keeps_visual_order_scratch_at_the_baseline() {
        let absolute = parse(
            "<div style='position:relative'><div id='child' style='position:absolute;left:1px;top:1px;width:8px;height:8px'></div></div>",
        )
        .unwrap();
        let normal = parse("<div style='position:relative'><div id='child'></div></div>").unwrap();
        let absolute_styles = compute_styles(&absolute);
        let normal_styles = compute_styles(&normal);
        let absolute_output = layout_document(
            &absolute,
            &absolute_styles,
            Size::new(100.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let normal_output = layout_document(
            &normal,
            &normal_styles,
            Size::new(100.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();

        assert_eq!(
            absolute_styles
                .get(node_with_id(&absolute, "child"))
                .position,
            Position::Absolute
        );
        assert_eq!(
            absolute_output.peak_node_order_capacity_bytes,
            normal_output.peak_node_order_capacity_bytes
        );
    }

    #[test]
    fn absolute_flex_children_do_not_consume_flex_item_space() {
        let document = parse(
            "<div id='row' style='display:flex;position:relative;width:100px;height:20px'><div id='floating' style='position:absolute;left:30px;top:0;width:10px;height:10px'></div><div id='first' style='width:20px;height:10px'></div><div id='second' style='width:20px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let box_for = |target: &str| {
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, target))
                .unwrap()
        };

        assert_eq!(box_for("row").rect.size, Size::new(100.0, 20.0));
        assert_eq!(box_for("floating").rect, Rect::new(30.0, 0.0, 10.0, 10.0));
        assert_eq!(box_for("first").rect.origin.x, 0.0);
        assert_eq!(box_for("second").rect.origin.x, 20.0);
    }

    #[test]
    fn relative_block_image_and_alt_text_share_translated_coordinates() {
        let document = parse(
            "<style>img { display: block; position: relative; left: 7px; top: 4px; width: 10px; height: 5px; }</style><img id='picture' alt='alt'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(15.0, 100.0), &FixedMeasurer).unwrap();
        let picture_node = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "picture"))
            })
            .unwrap();
        let picture = output
            .images
            .iter()
            .find(|fragment| fragment.node == picture_node)
            .unwrap();
        assert_eq!(picture.rect.origin.x, 7.0);
        assert_eq!(picture.rect.origin.y, 4.0);
        let alt_text = output
            .text
            .iter()
            .find(|fragment| fragment.node == picture_node)
            .unwrap();
        assert_eq!(alt_text.rect.origin.x, picture.rect.origin.x);
        assert_eq!(alt_text.rect.origin.y, picture.rect.origin.y);
    }

    #[test]
    fn html_table_rows_share_columns_and_use_the_tallest_cell_height() {
        let document = parse(include_str!("../../../tests/fixtures/table-layout.html")).unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(160.0, 200.0), &FixedMeasurer).unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let box_for = |target: &str| {
            let node = node_for(target);
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };

        assert_eq!(styles.get(node_for("data")).display, Display::Block);
        assert_eq!(
            styles.get(node_for("head-one")).text_align,
            TextAlign::Center
        );
        assert_eq!(styles.get(node_for("head-one")).font_weight, 700);
        assert_eq!(styles.get(node_for("hidden-head")).display, Display::None);
        assert!(
            !output
                .boxes
                .iter()
                .any(|fragment| fragment.node == node_for("hidden-head"))
        );
        assert_eq!(box_for("data").rect.size.width, 100.0);
        assert_eq!(box_for("head-one").rect.origin.x, 0.0);
        assert_eq!(box_for("head-two").rect.origin.x, 50.0);
        assert_eq!(box_for("head-one").rect.size.width, 50.0);
        assert_eq!(box_for("head-two").rect.size.width, 50.0);
        assert_eq!(box_for("first-one").rect.origin.y, 20.0);
        assert_eq!(box_for("first-two").rect.origin.y, 20.0);
        assert_eq!(box_for("first-one").rect.size.height, 20.0);
        assert_eq!(box_for("first-two").rect.size.height, 20.0);
        assert_eq!(box_for("long").rect.origin.y, 40.0);
        assert!(box_for("long").rect.size.height > 20.0);
        assert_eq!(
            box_for("long").rect.size.height,
            box_for("nested-cell").rect.size.height
        );
        assert_eq!(box_for("nested").rect.origin.x, 52.0);
        assert_eq!(box_for("nested-inner").rect.origin.x, 52.0);
        assert_eq!(box_for("single-cell").rect.origin.x, 0.0);
        assert_eq!(box_for("single-cell").rect.size.width, 50.0);
        assert_eq!(
            box_for("after-table").rect.origin.y,
            box_for("data").rect.origin.y + box_for("data").rect.size.height
        );

        let centered_header_text = output
            .text
            .iter()
            .find(|fragment| {
                fragment.node
                    == document
                        .node(node_for("head-one"))
                        .unwrap()
                        .first_child()
                        .unwrap()
            })
            .unwrap();
        assert!(centered_header_text.rect.origin.x > 2.0);
    }

    #[test]
    fn html_table_colspans_use_bounded_sparse_grid_placements() {
        let huge_span = "9".repeat(4096);
        let source = format!(
            "{}<style>#huge-table {{ width: 1000px; }}</style><table id='huge-table'><tr><td id='huge' colspan='{huge_span}'>huge</td></tr><tr><td id='huge-next-one'>one</td><td id='huge-next-two'>two</td></tr></table>",
            include_str!("../../../tests/fixtures/table-spans.html")
        );
        let document = parse(&source).unwrap();
        let styles = compute_styles(&document);
        let output =
            layout_document(&document, &styles, Size::new(120.0, 200.0), &FixedMeasurer).unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let box_for = |target: &str| {
            let node = node_for(target);
            output
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };

        assert_eq!(box_for("wide").rect.origin.x, 0.0);
        assert_eq!(box_for("wide").rect.size.width, 60.0);
        assert_eq!(box_for("third").rect.origin.x, 60.0);
        assert_eq!(box_for("third").rect.size.width, 30.0);
        assert_eq!(box_for("nested-span-left").rect.origin.x, 60.0);
        assert_eq!(box_for("nested-span-right").rect.origin.x, 120.0);
        assert_eq!(box_for("few").rect.size.width, 30.0);
        assert_eq!(box_for("leading").rect.size.width, 60.0);
        assert_eq!(box_for("middle").rect.origin.x, 60.0);
        assert_eq!(box_for("last").rect.origin.x, 90.0);
        assert_eq!(box_for("wrapped").rect.size.width, 60.0);
        assert!(box_for("wrapped").rect.size.height > 20.0);
        assert!(
            !output
                .boxes
                .iter()
                .any(|fragment| fragment.node == node_for("hidden"))
        );
        assert_eq!(box_for("visible").rect.size.width, 30.0);
        assert_eq!(box_for("zero").rect.size.width, 30.0);
        assert_eq!(box_for("negative").rect.origin.x, 30.0);
        assert_eq!(box_for("malformed").rect.origin.x, 60.0);
        assert_eq!(box_for("plus").rect.size.width, 60.0);

        assert_eq!(box_for("huge").rect.size.width, 1000.0);
        assert_eq!(box_for("huge-next-one").rect.size.width, 1.0);
        assert_eq!(box_for("huge-next-two").rect.origin.x, 1.0);
        assert!(output.peak_table_grid_capacity_bytes < 2048);
        assert_eq!(
            box_for("after-spans").rect.origin.y,
            box_for("plus").rect.origin.y + box_for("plus").rect.size.height
        );
    }

    #[test]
    fn table_cell_borders_reduce_content_area_and_increase_row_height() {
        let document = parse(
            "<table style='width:120px'><tr><td style='border-style:solid;border-width:1px 2px 3px 4px'>cell</td><td>other</td></tr></table>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let cell_node = document
            .node_ids()
            .find(|id| matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if &*element.tag_name == "td"))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let cell = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == cell_node)
            .unwrap();

        assert_eq!(cell.rect.size.width, 60.0);
        assert_eq!(cell.rect.size.height, 20.0);
        assert_eq!(layout.text[0].rect.origin.x, cell.rect.origin.x + 4.0);
        assert_eq!(layout.text[0].rect.origin.y, cell.rect.origin.y + 1.0);
    }

    impl TextMeasurer for FixedMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
        }
    }

    impl TextMeasurer for SoftHyphenMeasurer {
        fn measure(&self, text: &str, _font_size: f32) -> Size {
            let width = text
                .chars()
                .filter(|character| *character != '\u{00ad}')
                .count() as f32
                * 8.0;
            Size::new(width, 16.0)
        }
    }

    impl TextMeasurer for FullWidthMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            let width = text
                .chars()
                .map(|character| {
                    if character.is_ascii() {
                        font_size * 0.5
                    } else {
                        font_size
                    }
                })
                .sum();
            Size::new(width, font_size)
        }
    }

    impl TextMeasurer for KanaMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            let width = text
                .chars()
                .map(|character| {
                    if character == '𛄲' {
                        font_size * 0.5
                    } else {
                        font_size
                    }
                })
                .sum();
            Size::new(width, font_size)
        }
    }

    impl TextMeasurer for ZeroWidthFormatMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            let visible_count = text
                .chars()
                .filter(|character| *character != '\u{200b}')
                .count();
            Size::new(visible_count as f32 * font_size * 0.5, font_size)
        }
    }

    impl TextMeasurer for TabBoundaryMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            let width = text
                .chars()
                .map(|character| match character {
                    ' ' => font_size * 0.5,
                    '0' => font_size * 0.75,
                    _ => font_size * 0.46875,
                })
                .sum();
            Size::new(width, font_size)
        }
    }

    impl TransformRangeMeasurer {
        fn new(mode: TransformShapeMode) -> Self {
            Self {
                mode,
                shaped_sources: RefCell::new(Vec::new()),
                measured_sources: RefCell::new(Vec::new()),
            }
        }
    }

    impl TextMeasurer for TransformRangeMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            self.measured_sources.borrow_mut().push(text.to_owned());
            Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
        }

        fn shape_styled(
            &self,
            text: &str,
            font_size: f32,
            _font_weight: u16,
            _italic: bool,
            direction: TextDirection,
        ) -> Option<Arc<ShapedText>> {
            self.shaped_sources.borrow_mut().push(text.to_owned());
            let (expected, cluster) = match self.mode {
                TransformShapeMode::MidCodepoint => ("i\u{307}", TextRange { start: 2, len: 1 }),
                TransformShapeMode::ExpandedLigature => ("SS", TextRange { start: 0, len: 2 }),
            };
            if text != expected {
                return None;
            }
            let source_range = TextRange {
                start: 0,
                len: u32::try_from(text.len()).ok()?,
            };
            Some(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1)?,
                    direction,
                    source_range,
                    glyphs: vec![ShapedGlyph {
                        glyph_id: 1,
                        cluster,
                        x_advance: 8.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    }],
                }],
                advance: 8.0,
                line_height: font_size,
                ascent: font_size * 0.75,
                descent: font_size * 0.25,
                primary_ascent: font_size * 0.75,
                primary_descent: font_size * 0.25,
            }))
        }
    }

    impl TextMeasurer for LigatureMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
        }

        fn shape_styled(
            &self,
            text: &str,
            font_size: f32,
            _font_weight: u16,
            _italic: bool,
            direction: TextDirection,
        ) -> Option<Arc<ShapedText>> {
            if text != "fi" && text != "fix" {
                return None;
            }
            let source_range = TextRange {
                start: 0,
                len: u32::try_from(text.len()).ok()?,
            };
            let ligature_range = TextRange { start: 0, len: 2 };
            let mut glyphs = vec![ShapedGlyph {
                glyph_id: 1,
                cluster: ligature_range,
                x_advance: 10.0,
                x_offset: 0.0,
                y_offset: 0.0,
            }];
            if text == "fix" {
                glyphs.push(ShapedGlyph {
                    glyph_id: 2,
                    cluster: TextRange { start: 2, len: 1 },
                    x_advance: 6.0,
                    x_offset: 0.0,
                    y_offset: 0.0,
                });
            }
            Some(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1)?,
                    direction,
                    source_range,
                    glyphs,
                }],
                advance: if text == "fix" { 16.0 } else { 10.0 },
                line_height: font_size,
                ascent: font_size * 0.75,
                descent: font_size * 0.25,
                primary_ascent: font_size * 0.75,
                primary_descent: font_size * 0.25,
            }))
        }

        fn measure_styled(
            &self,
            text: &str,
            font_size: f32,
            _font_weight: u16,
            _italic: bool,
        ) -> Size {
            Size::new(
                if text == "f" {
                    self.prefix_width
                } else {
                    self.measure(text, font_size).width
                },
                font_size,
            )
        }
    }

    impl TextMeasurer for OverflowBaselineMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * 8.0, font_size)
        }

        fn shape_styled(
            &self,
            text: &str,
            _font_size: f32,
            _font_weight: u16,
            _italic: bool,
            direction: TextDirection,
        ) -> Option<Arc<ShapedText>> {
            let (ascent, descent, line_height) = if text == "a" {
                (
                    self.preceding_ascent,
                    self.preceding_descent,
                    self.preceding_ascent + self.preceding_descent,
                )
            } else {
                (self.input_ascent, 0.0, 16.0)
            };
            let range = TextRange {
                start: 0,
                len: u32::try_from(text.len()).ok()?,
            };
            Some(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1)?,
                    direction,
                    source_range: range,
                    glyphs: vec![ShapedGlyph {
                        glyph_id: 1,
                        cluster: range,
                        x_advance: 8.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    }],
                }],
                advance: 8.0,
                line_height,
                ascent,
                descent,
                primary_ascent: ascent,
                primary_descent: descent,
            }))
        }
    }

    #[derive(Default)]
    struct CountingMeasurer {
        calls: Cell<usize>,
    }

    #[derive(Default)]
    struct StyledMeasurer {
        styles: RefCell<Vec<(u16, bool)>>,
    }

    #[derive(Default)]
    struct ShapingMeasurer {
        directions: RefCell<Vec<(String, TextDirection)>>,
    }

    impl TextMeasurer for ShapingMeasurer {
        fn measure(&self, text: &str, _font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * 8.0, 16.0)
        }

        fn shape_styled(
            &self,
            text: &str,
            font_size: f32,
            _font_weight: u16,
            _italic: bool,
            direction: TextDirection,
        ) -> Option<Arc<ShapedText>> {
            let has_fallback_metrics = text.contains("fallback");
            let has_invalid_metrics = text.contains("invalid");
            self.directions
                .borrow_mut()
                .push((text.to_owned(), direction));
            let mut clusters: Vec<(usize, usize)> = Vec::new();
            for (start, character) in text.char_indices() {
                let end = start + character.len_utf8();
                if matches!(character, '\u{0300}'..='\u{036f}') {
                    if let Some((_, previous_end)) = clusters.last_mut() {
                        *previous_end = end;
                        continue;
                    }
                }
                clusters.push((start, end));
            }
            let glyphs = clusters
                .iter()
                .enumerate()
                .map(|(index, (start, end))| ShapedGlyph {
                    glyph_id: index as u32 + 1,
                    cluster: TextRange {
                        start: *start as u32,
                        len: (end - start) as u32,
                    },
                    x_advance: 8.0,
                    x_offset: 0.0,
                    y_offset: 0.0,
                })
                .collect::<Vec<_>>();
            let advance = glyphs.iter().map(|glyph| glyph.x_advance).sum();
            Some(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(if has_fallback_metrics { 2 } else { 1 }).unwrap(),
                    direction,
                    source_range: TextRange {
                        start: 0,
                        len: text.len() as u32,
                    },
                    glyphs,
                }],
                advance,
                line_height: font_size,
                ascent: if has_invalid_metrics {
                    f32::NAN
                } else {
                    font_size * if has_fallback_metrics { 1.25 } else { 0.75 }
                },
                descent: font_size * if has_fallback_metrics { 0.375 } else { 0.25 },
                primary_ascent: font_size * 0.75,
                primary_descent: font_size * 0.25,
            }))
        }
    }

    impl TextMeasurer for StyledMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * font_size, font_size)
        }

        fn measure_styled(
            &self,
            text: &str,
            font_size: f32,
            font_weight: u16,
            italic: bool,
        ) -> Size {
            self.styles.borrow_mut().push((font_weight, italic));
            Size::new(
                text.chars().count() as f32 * font_size * f32::from(font_weight) / 400.0,
                font_size,
            )
        }
    }

    impl TextMeasurer for CountingMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            self.calls.set(self.calls.get() + 1);
            Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
        }
    }

    fn layout_shaped_output(text: &str, width: f32) -> super::LayoutOutput {
        let document = parse(&format!("<span>{text}</span>")).unwrap();
        let styles = compute_styles(&document);
        layout_document(
            &document,
            &styles,
            Size::new(width, 400.0),
            &ShapingMeasurer::default(),
        )
        .unwrap()
    }

    fn layout_shaped_segments(
        text: &str,
        width: f32,
    ) -> Vec<(String, TextDirection, TextRange, f32, f32)> {
        let document = parse(&format!("<span>{text}</span>")).unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(width, 400.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                let shaped = layout
                    .text_sources
                    .shaped_text(fragment.shaped_text.unwrap())
                    .unwrap();
                assert_eq!(shaped.runs.len(), 1);
                let run = &shaped.runs[0];
                assert_eq!(
                    run.source_range,
                    TextRange {
                        start: 0,
                        len: fragment.range.len,
                    }
                );
                for glyph in &run.glyphs {
                    let cluster_start = glyph.cluster.start as usize;
                    let cluster_end = cluster_start + glyph.cluster.len as usize;
                    assert!(source[start..end].is_char_boundary(cluster_start));
                    assert!(source[start..end].is_char_boundary(cluster_end));
                }
                (
                    source[start..end].to_owned(),
                    shaped.runs[0].direction,
                    fragment.range,
                    fragment.rect.origin.x,
                    fragment.rect.origin.y,
                )
            })
            .collect()
    }

    fn assert_source_ranges_cover_non_whitespace(text: &str, ranges: &[TextRange]) {
        let mut covered = vec![false; text.len()];
        for range in ranges {
            let start = range.start as usize;
            let end = start + range.len as usize;
            assert!(text.is_char_boundary(start));
            assert!(text.is_char_boundary(end));
            for byte in &mut covered[start..end] {
                assert!(!*byte, "overlapping source range in {text}");
                *byte = true;
            }
        }
        for (index, character) in text.char_indices() {
            let covered_character = (index..index + character.len_utf8()).all(|byte| covered[byte]);
            assert_eq!(
                covered_character,
                !is_collapsible_whitespace(character),
                "source: {text}"
            );
        }
    }

    fn logical_lines(layout: &super::LayoutOutput) -> Vec<String> {
        let mut lines: Vec<(f32, Vec<(usize, String)>)> = Vec::new();
        for fragment in &layout.text {
            let source = layout.text_sources.source(fragment.source).unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            let text = source[start..end].to_owned();
            let line_y = fragment.rect.origin.y;
            if let Some((_, fragments)) = lines.iter_mut().find(|(y, _)| *y == line_y) {
                fragments.push((start, text));
            } else {
                lines.push((line_y, vec![(start, text)]));
            }
        }
        lines.sort_unstable_by(|left, right| left.0.total_cmp(&right.0));
        lines
            .into_iter()
            .map(|(_, mut fragments)| {
                fragments.sort_unstable_by_key(|(start, _)| *start);
                fragments
                    .into_iter()
                    .map(|(_, text)| text)
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn wraps_words_without_recursive_tree_walk() {
        let document = parse("<p>one two three</p>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(50.0, 100.0), &FixedMeasurer).unwrap();
        assert_eq!(layout.text.len(), 3);
        assert!(layout.text[2].rect.origin.y > layout.text[0].rect.origin.y);
    }

    #[test]
    fn unicode_planner_wraps_cjk_and_rewraps_after_resize() {
        let source = "日本語日本語";
        let narrow = layout_shaped_output(source, 16.0);
        let wide = layout_shaped_output(source, 200.0);

        assert_eq!(logical_lines(&narrow), ["日本", "語日", "本語"]);
        assert_eq!(logical_lines(&wide), [source]);
        assert_source_ranges_cover_non_whitespace(
            source,
            &narrow
                .text
                .iter()
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn unicode_planner_uses_remaining_width_after_an_inline_sibling() {
        let document = parse("<span>a</span><span>日本語</span>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(24.0, 80.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["a日本", "語"]);
    }

    #[test]
    fn unicode_planner_replans_at_full_width_when_the_first_word_does_not_fit() {
        let document = parse("<span>aaa </span><span>日本</span>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(24.0, 80.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["aaa", "日本"]);
    }

    #[test]
    fn unicode_planner_keeps_opening_and_closing_punctuation_on_valid_lines() {
        let source = "「日本、語。」";
        let layout = layout_shaped_output(source, 16.0);
        let lines = logical_lines(&layout);

        assert!(lines.len() > 1);
        assert!(lines.iter().all(|line| !line.ends_with('「')));
        assert!(
            lines
                .iter()
                .skip(1)
                .all(|line| !line.starts_with(['、', '。', '」']))
        );
        assert_source_ranges_cover_non_whitespace(
            source,
            &layout
                .text
                .iter()
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn non_breaking_space_is_text_not_collapsed_layout_whitespace() {
        let source = "a\u{a0}b";
        let document = parse("<span>a&nbsp;b</span>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(16.0, 80.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.text.len(), 1);
        assert_eq!(logical_lines(&layout), [source]);
        assert_source_ranges_cover_non_whitespace(
            source,
            &layout
                .text
                .iter()
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn unicode_planner_keeps_combining_and_emoji_zwj_clusters_whole() {
        for (source, width, expected) in [
            ("e\u{301} x", 8.0, vec!["e\u{301}", "x"]),
            ("👩\u{200d}💻 x", 8.0, vec!["👩\u{200d}💻", "x"]),
        ] {
            let layout = layout_shaped_output(source, width);
            assert_eq!(logical_lines(&layout), expected, "source: {source}");
            assert_source_ranges_cover_non_whitespace(
                source,
                &layout
                    .text
                    .iter()
                    .map(|fragment| fragment.range)
                    .collect::<Vec<_>>(),
            );
        }
    }

    #[test]
    fn unicode_planner_wraps_urls_and_progresses_for_unbreakable_tokens_at_zero_width() {
        let url = "https://example.com/a-very-long-token";
        let url_layout = layout_shaped_output(url, 40.0);
        assert!(logical_lines(&url_layout).len() > 1);
        assert_source_ranges_cover_non_whitespace(
            url,
            &url_layout
                .text
                .iter()
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>(),
        );

        let identifier = "longlatinidentifierwithoutbreaks";
        let overflowing = layout_shaped_output(identifier, 0.0);
        assert_eq!(logical_lines(&overflowing), [identifier]);
        assert!(overflowing.content_size.height.is_finite());

        let cjk = layout_shaped_output("日本語", 0.0);
        assert_eq!(logical_lines(&cjk), ["日", "本", "語"]);
        assert!(cjk.content_size.height.is_finite());
    }

    #[test]
    fn unicode_planner_reorders_bidi_runs_per_selected_line() {
        let layout = layout_shaped_output("אבג abc דהו xyz", 64.0);
        let fragments = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                let shaped = layout
                    .text_sources
                    .shaped_text(fragment.shaped_text.unwrap())
                    .unwrap();
                (
                    source[start..end].to_owned(),
                    fragment.rect.origin.y,
                    shaped.runs[0].direction,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            fragments
                .iter()
                .map(|(text, _, _)| text.as_str())
                .collect::<Vec<_>>(),
            ["abc", "אבג", "xyz", "דהו"]
        );
        assert_eq!(fragments[0].1, fragments[1].1);
        assert!(fragments[2].1 > fragments[1].1);
        assert_eq!(fragments[0].2, TextDirection::LeftToRight);
        assert_eq!(fragments[1].2, TextDirection::RightToLeft);
        assert_eq!(fragments[2].2, TextDirection::LeftToRight);
        assert_eq!(fragments[3].2, TextDirection::RightToLeft);
    }

    #[test]
    fn unicode_planner_preserves_fallback_identity_and_link_ranges_across_lines() {
        let fallback = layout_shaped_output("fallback text", 64.0);
        let fallback_fragment = fallback
            .text
            .iter()
            .find(|fragment| {
                let source = fallback.text_sources.source(fragment.source).unwrap();
                &source[fragment.range.start as usize
                    ..(fragment.range.start + fragment.range.len) as usize]
                    == "fallback"
            })
            .unwrap();
        let shaped = fallback
            .text_sources
            .shaped_text(fallback_fragment.shaped_text.unwrap())
            .unwrap();
        assert_eq!(shaped.runs[0].font_face.get(), 2);

        let document = parse("<a href='/target'>one two three</a>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(50.0, 200.0), &FixedMeasurer).unwrap();
        let linked = layout
            .text
            .iter()
            .filter(|fragment| fragment.link_target.as_deref() == Some("/target"))
            .collect::<Vec<_>>();

        assert_eq!(linked.len(), 3);
        assert!(
            linked
                .windows(2)
                .all(|pair| { pair[1].rect.origin.y > pair[0].rect.origin.y })
        );
        assert_source_ranges_cover_non_whitespace(
            "one two three",
            &linked
                .iter()
                .map(|fragment| fragment.range)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn mixed_bidi_words_are_emitted_in_visual_order_with_their_run_direction() {
        let document = parse("<span>אבג abc דהו</span>").unwrap();
        let styles = compute_styles(&document);
        let measurer = ShapingMeasurer::default();
        let layout =
            layout_document(&document, &styles, Size::new(400.0, 80.0), &measurer).unwrap();
        let fragments = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                let shaped = layout
                    .text_sources
                    .shaped_text(fragment.shaped_text.unwrap())
                    .unwrap();
                (&source[start..end], shaped.runs[0].direction)
            })
            .collect::<Vec<_>>();

        assert_eq!(
            fragments,
            [
                ("דהו", TextDirection::RightToLeft),
                ("abc", TextDirection::LeftToRight),
                ("אבג", TextDirection::RightToLeft),
            ]
        );
        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.rect.origin.x)
                .collect::<Vec<_>>(),
            [0.0, 32.0, 64.0]
        );
    }

    #[test]
    fn mixed_direction_runs_inside_one_token_keep_their_source_ranges() {
        let fragments = layout_shaped_segments("abcאבג", 400.0);

        assert_eq!(
            fragments
                .iter()
                .map(|(text, direction, _, x, _)| (text.as_str(), *direction, *x))
                .collect::<Vec<_>>(),
            [
                ("abc", TextDirection::LeftToRight, 0.0),
                ("אבג", TextDirection::RightToLeft, 24.0),
            ]
        );
        assert_eq!(fragments[0].2, TextRange { start: 0, len: 3 });
        assert_eq!(fragments[1].2, TextRange { start: 3, len: 6 });
    }

    #[test]
    fn mixed_bidi_runs_cover_combining_punctuation_emoji_and_rtl_url_tokens() {
        let cases = [
            (
                "אבגabc",
                vec![
                    ("abc", TextDirection::LeftToRight),
                    ("אבג", TextDirection::RightToLeft),
                ],
            ),
            (
                "אבג123",
                vec![
                    ("123", TextDirection::LeftToRight),
                    ("אבג", TextDirection::RightToLeft),
                ],
            ),
            (
                "abc(אבג)",
                vec![
                    ("abc(", TextDirection::LeftToRight),
                    ("אבג", TextDirection::RightToLeft),
                    (")", TextDirection::LeftToRight),
                ],
            ),
            (
                "abc\u{0301}אבג",
                vec![
                    ("abc\u{0301}", TextDirection::LeftToRight),
                    ("אבג", TextDirection::RightToLeft),
                ],
            ),
            (
                "abc😀אבג",
                vec![
                    ("abc😀", TextDirection::LeftToRight),
                    ("אבג", TextDirection::RightToLeft),
                ],
            ),
        ];

        for (source, expected) in cases {
            let fragments = layout_shaped_segments(source, 1_000.0);
            assert_eq!(
                fragments
                    .iter()
                    .map(|(text, direction, _, _, _)| (text.as_str(), *direction))
                    .collect::<Vec<_>>(),
                expected,
                "source: {source}"
            );
            for (text, _, range, _, _) in &fragments {
                let start = range.start as usize;
                let end = start + range.len as usize;
                assert_eq!(&source[start..end], text);
            }
            assert_source_ranges_cover_non_whitespace(
                source,
                &fragments
                    .iter()
                    .map(|fragment| fragment.2)
                    .collect::<Vec<_>>(),
            );
        }

        let url = "אבג https://example.com/path?id=42";
        let fragments = layout_shaped_segments(url, 1_000.0);
        assert!(fragments.iter().any(|(text, direction, _, _, _)| {
            text.contains("https") && *direction == TextDirection::LeftToRight
        }));
        assert!(fragments.iter().any(|(text, direction, _, _, _)| {
            text.contains("אבג") && *direction == TextDirection::RightToLeft
        }));
        assert_source_ranges_cover_non_whitespace(
            url,
            &fragments
                .iter()
                .map(|fragment| fragment.2)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn large_mixed_directional_token_preserves_every_source_range() {
        let source = "abcאבג".repeat(256);
        let fragments = layout_shaped_segments(&source, 100_000.0);

        assert!(fragments.len() > 256);
        assert_source_ranges_cover_non_whitespace(
            &source,
            &fragments
                .iter()
                .map(|fragment| fragment.2)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn directional_segments_of_one_word_stay_together_when_wrapping() {
        let fragments = layout_shaped_segments("x abcאבג", 50.0);
        let mixed_word = fragments
            .iter()
            .filter(|(text, _, _, _, _)| text == "abc" || text == "אבג")
            .collect::<Vec<_>>();

        assert_eq!(mixed_word.len(), 2);
        assert_eq!(mixed_word[0].4, mixed_word[1].4);
        assert!(mixed_word[0].4 > 0.0);
    }

    #[test]
    fn large_mixed_bidi_text_emits_every_visual_word_once() {
        const WORD_COUNT: usize = 1_024;
        let mut source = String::with_capacity(WORD_COUNT * 8);
        source.push_str("<span>");
        for index in 0..WORD_COUNT {
            if index % 2 == 0 {
                source.push_str("אבג ");
            } else {
                source.push_str("word ");
            }
        }
        source.push_str("</span>");
        let document = parse(&source).unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(4_096.0, 20_000.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();

        assert_eq!(layout.text.len(), WORD_COUNT);
        let mut words = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end]
            })
            .collect::<Vec<_>>();
        words.sort_unstable();
        assert_eq!(
            words.iter().filter(|word| **word == "אבג").count(),
            WORD_COUNT / 2
        );
        assert_eq!(
            words.iter().filter(|word| **word == "word").count(),
            WORD_COUNT / 2
        );
    }

    #[test]
    fn wrapping_keeps_combining_cluster_inside_its_shaped_word_resource() {
        let document = parse("<span>one Cafe\u{301} two</span>").unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(60.0, 80.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let words = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (
                    &source[start..end],
                    fragment.rect.origin.y,
                    fragment.shaped_text.unwrap(),
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(
            words.iter().map(|(word, _, _)| *word).collect::<Vec<_>>(),
            ["one", "Cafe\u{301}", "two"]
        );
        assert_eq!(
            words.iter().map(|(_, y, _)| *y).collect::<Vec<_>>(),
            [0.0, 16.0, 32.0]
        );
        let shaped = layout.text_sources.shaped_text(words[1].2).unwrap();
        assert_eq!(
            shaped.runs[0].glyphs.last().unwrap().cluster,
            TextRange { start: 3, len: 3 }
        );
    }

    #[test]
    fn preserves_blank_lines_from_consecutive_breaks() {
        let document = parse("<div>a<br><br>b</div>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(layout.text[0].rect.origin.y, 0.0);
        assert_eq!(layout.text[1].rect.origin.y, 32.0);
    }

    #[test]
    fn line_height_controls_line_spacing_and_centers_glyph_bounds() {
        let document = parse("<p style='line-height: 30px'>one<br>two</p>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();

        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.rect.origin.y)
                .collect::<Vec<_>>(),
            [15.0, 45.0]
        );
        assert_eq!(layout.content_size.height, 76.0);
    }

    #[test]
    fn relative_line_height_reaches_text_line_spacing() {
        let document = parse("<p style='font-size:20px;line-height:150%'>one<br>two</p>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(layout.text[0].font_size, 20.0);
        assert_eq!(
            layout.text[1].rect.origin.y - layout.text[0].rect.origin.y,
            30.0
        );
    }

    #[test]
    fn root_relative_line_height_reaches_text_line_spacing() {
        let document =
            parse("<html style='font-size:20px'><body><p style='line-height:1.5rem'>one<br>two</p></body></html>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(
            layout.text[1].rect.origin.y - layout.text[0].rect.origin.y,
            30.0
        );
    }

    #[test]
    fn relative_line_height_calculation_reaches_text_line_spacing() {
        let document = parse(
            "<html style='font-size:20px'><body><p style='line-height:calc(1rem + 5px)'>one<br>two</p></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(
            layout.text[1].rect.origin.y - layout.text[0].rect.origin.y,
            25.0
        );
    }

    #[test]
    fn line_height_css_wide_values_reach_text_line_spacing() {
        let document = parse(
            "<div style='font-size:20px;line-height:150%'><p style='line-height:inherit'>first<br>second</p><p style='line-height:unset'>third<br>fourth</p><p style='line-height:initial'>fifth<br>sixth</p></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 320.0), &FixedMeasurer).unwrap();
        let y_for = |text: &str| {
            let node = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(value)) if &**value == text)
                })
                .unwrap();
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
                .rect
                .origin
                .y
        };

        assert_eq!(y_for("second") - y_for("first"), 30.0);
        assert_eq!(y_for("fourth") - y_for("third"), 30.0);
        assert_eq!(y_for("sixth") - y_for("fifth"), 20.0);
    }

    #[test]
    fn display_initial_and_unset_reach_inline_layout() {
        let document = parse(
            "<div id='initial' style='display:initial'>first</div><div id='unset' style='display:unset'>second</div><span>third</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 120.0), &FixedMeasurer).unwrap();
        let y_for = |value: &str| {
            let node = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Text(text)) if &**text == value)
                })
                .unwrap();
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
                .rect
                .origin
                .y
        };

        assert_eq!(
            styles.get(node_with_id(&document, "initial")).display,
            Display::Inline
        );
        assert_eq!(
            styles.get(node_with_id(&document, "unset")).display,
            Display::Inline
        );
        assert_eq!(y_for("first"), y_for("second"));
        assert_eq!(y_for("second"), y_for("third"));
    }

    #[test]
    fn inline_descendants_share_the_line_flow_and_wrap_at_container_width() {
        let document = parse("<p style='line-height: 30px'>aa <span>bb</span> cc</p>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 120.0), &FixedMeasurer).unwrap();

        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.rect.origin.y)
                .collect::<Vec<_>>(),
            [15.0, 15.0, 45.0]
        );
        assert_eq!(layout.content_size.height, 76.0);
    }

    #[test]
    fn measures_inter_word_space_once() {
        let document = parse("<span>one two</span>").unwrap();
        let styles = compute_styles(&document);
        let measurer = CountingMeasurer::default();

        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &measurer).unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(measurer.calls.get(), 3);
    }

    #[test]
    fn bold_and_italic_styles_reach_text_measurement_and_fragments() {
        let document = parse("<strong>bold</strong><em>slant</em>").unwrap();
        let styles = compute_styles(&document);
        let measurer = StyledMeasurer::default();
        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &measurer).unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(layout.text[0].font_weight, 700);
        assert!(!layout.text[0].italic);
        assert_eq!(layout.text[1].font_weight, 400);
        assert!(layout.text[1].italic);
        assert!(layout.text[0].rect.size.width > layout.text[1].rect.size.width);
        assert!(measurer.styles.borrow().contains(&(700, false)));
        assert!(measurer.styles.borrow().contains(&(400, true)));
    }

    #[test]
    fn relative_font_weight_keywords_reach_text_measurement_and_fragments() {
        let document = parse(
            "<div style='font-weight:500'><span style='font-weight:bolder'>heavy</span><span style='font-weight:lighter'>light</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let measurer = StyledMeasurer::default();
        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &measurer).unwrap();

        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.font_weight)
                .collect::<Vec<_>>(),
            [700, 100]
        );
        assert!(measurer.styles.borrow().contains(&(700, false)));
        assert!(measurer.styles.borrow().contains(&(100, false)));
        assert!(layout.text[0].rect.size.width > layout.text[1].rect.size.width);
    }

    #[test]
    fn font_weight_inherit_reaches_text_measurement_and_fragments() {
        let document = parse(
            "<div style='font-weight:700'><span style='font-weight:100;font-weight:inherit'>heavy</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let measurer = StyledMeasurer::default();
        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &measurer).unwrap();

        assert_eq!(layout.text.len(), 1);
        assert_eq!(layout.text[0].font_weight, 700);
        assert!(measurer.styles.borrow().contains(&(700, false)));
    }

    #[test]
    fn font_weight_css_wide_initial_and_unset_reach_text_measurement_and_fragments() {
        let document = parse(
            "<div style='font-weight:700'><span style='font-weight:initial'>normal</span><span style='font-weight:unset'>inherited</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let measurer = StyledMeasurer::default();
        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &measurer).unwrap();

        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.font_weight)
                .collect::<Vec<_>>(),
            [400, 700]
        );
        assert!(measurer.styles.borrow().contains(&(400, false)));
        assert!(measurer.styles.borrow().contains(&(700, false)));
    }

    #[test]
    fn font_style_css_wide_values_reach_text_measurement_and_fragments() {
        let document = parse(
            "<div style='font-style:italic'><span style='font-style:initial'>plain</span> <span style='font-style:inherit'>inherited</span> <span style='font-style:unset'>unset</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let measurer = StyledMeasurer::default();
        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &measurer).unwrap();

        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.italic)
                .collect::<Vec<_>>(),
            [false, true, true]
        );
        assert!(measurer.styles.borrow().contains(&(400, false)));
        assert!(measurer.styles.borrow().contains(&(400, true)));
    }

    #[test]
    fn same_line_font_metrics_survive_mixed_sizes_and_styles() {
        let document = parse(
            "<span style='font-size: 12px'>sma\u{301}ll</span> <strong>bold</strong> <em>slant</em> <span>אבג</span> <span style='font-size: 24px'>large</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(800.0, 600.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();

        assert_eq!(layout.text.len(), 5);
        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| (fragment.font_weight, fragment.italic))
                .collect::<Vec<_>>(),
            [
                (400, false),
                (700, false),
                (400, true),
                (400, false),
                (400, false),
            ]
        );
        assert_eq!(
            layout
                .text
                .iter()
                .map(|fragment| fragment.font_size)
                .collect::<Vec<_>>(),
            [12.0, 16.0, 16.0, 16.0, 24.0]
        );
        let metrics = layout
            .text
            .iter()
            .map(|fragment| {
                let shaped = layout
                    .text_sources
                    .shaped_text(fragment.shaped_text.unwrap())
                    .unwrap();
                InlineMetrics::normal_text(shaped)
            })
            .collect::<Vec<_>>();
        let line = line_box_metrics(&metrics).unwrap();
        assert_eq!(line.ascent, 18.0);
        assert_eq!(line.descent, 6.0);
        let baseline_y = layout.text[0].baseline_y;
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.baseline_y == baseline_y)
        );
        for fragment in &layout.text {
            let shaped = layout
                .text_sources
                .shaped_text(fragment.shaped_text.unwrap())
                .unwrap();
            assert_eq!(fragment.rect.origin.y + shaped.ascent, baseline_y);
        }
        assert!(metrics.iter().all(|item| {
            line.fragment_top(*item).unwrap() + item.layout_ascent().unwrap() == line.ascent
        }));
        assert!(layout.text.iter().any(|fragment| {
            layout
                .text_sources
                .shaped_text(fragment.shaped_text.unwrap())
                .unwrap()
                .runs
                .iter()
                .any(|run| run.direction == TextDirection::RightToLeft)
        }));
        let combining = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end] == "sma\u{301}ll"
            })
            .unwrap();
        let combining_shape = layout
            .text_sources
            .shaped_text(combining.shaped_text.unwrap())
            .unwrap();
        assert!(
            combining_shape.runs[0]
                .glyphs
                .iter()
                .any(|glyph| glyph.cluster.len == 3)
        );
        for fragment in &layout.text {
            let shaped = layout
                .text_sources
                .shaped_text(fragment.shaped_text.unwrap())
                .unwrap();
            assert_eq!(shaped.ascent, fragment.font_size * 0.75);
            assert_eq!(shaped.descent, fragment.font_size * 0.25);
            assert_eq!(shaped.line_height, fragment.font_size);
        }
    }

    #[test]
    fn layout_uses_aggregate_fallback_extents_and_primary_metrics_for_explicit_line_height() {
        let document = parse(
            "<span style='line-height: 24px'>fallback</span> <span style='font-size: 24px; line-height: 8px'>large</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(800.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();

        assert_eq!(layout.text.len(), 2);
        let fallback = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                &source[start..start + fragment.range.len as usize] == "fallback"
            })
            .unwrap();
        let fallback_shape = layout
            .text_sources
            .shaped_text(fallback.shaped_text.unwrap())
            .unwrap();
        assert_eq!(fallback_shape.ascent, 20.0);
        assert_eq!(fallback_shape.primary_ascent, 12.0);
        assert_eq!(
            fallback.baseline_y,
            fallback.rect.origin.y + fallback_shape.primary_ascent
        );
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.baseline_y == fallback.baseline_y)
        );

        let normal_document =
            parse("<span>fallback</span> <span style='font-size: 24px'>large</span>").unwrap();
        let normal_styles = compute_styles(&normal_document);
        let normal_layout = layout_document(
            &normal_document,
            &normal_styles,
            Size::new(800.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let normal_fallback = normal_layout
            .text
            .iter()
            .find(|fragment| {
                let source = normal_layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                &source[start..start + fragment.range.len as usize] == "fallback"
            })
            .unwrap();
        let normal_shape = normal_layout
            .text_sources
            .shaped_text(normal_fallback.shaped_text.unwrap())
            .unwrap();
        assert_eq!(normal_shape.ascent, 20.0);
        assert_eq!(
            normal_fallback.baseline_y,
            normal_fallback.rect.origin.y + normal_shape.ascent
        );
        assert!(
            normal_layout
                .text
                .iter()
                .all(|fragment| fragment.baseline_y == normal_fallback.baseline_y)
        );
    }

    #[test]
    fn invalid_shaping_metrics_use_finite_layout_fallbacks() {
        let document = parse("<span>invalid</span>").unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();

        let fragment = &layout.text[0];
        assert!(fragment.baseline_y.is_finite());
        assert!(fragment.rect.origin.y.is_finite());
        assert_eq!(fragment.baseline_y - fragment.rect.origin.y, 12.0);
    }

    #[test]
    fn inline_images_use_dimensions_or_default_object_size() {
        let document =
            parse("<p><img width=' 80 ' height='36'> <img width='invalid' height='-1'></p>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(440.0, 540.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.images.len(), 2);
        assert_eq!(layout.images[0].rect.size, Size::new(80.0, 36.0));
        assert_eq!(layout.images[1].rect.size, Size::new(300.0, 150.0));
        assert!(layout.images[1].rect.origin.x > layout.images[0].rect.origin.x);
    }

    #[test]
    fn inline_images_wrap_and_contribute_their_height_to_the_line() {
        let document = parse("<span>a <img width='80' height='36'> b</span>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(90.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.images.len(), 1);
        assert_eq!(
            layout.images[0].rect.origin,
            acro_geometry::Point::new(0.0, 16.0)
        );
        let after = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end] == "b"
            })
            .unwrap();
        assert_eq!(after.rect.origin.y, 52.0);
    }

    #[test]
    fn inline_image_and_mixed_size_text_use_one_baseline() {
        let document = parse(
            "<span><span style='font-size: 12px'>small</span><img width='20' height='36'><span style='font-size: 24px'>large</span></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(800.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();

        assert_eq!(layout.text.len(), 2);
        assert_eq!(layout.images.len(), 1);
        let baseline_y = layout.images[0].rect.origin.y + layout.images[0].rect.size.height;
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.baseline_y == baseline_y)
        );
        for fragment in &layout.text {
            let shaped = layout
                .text_sources
                .shaped_text(fragment.shaped_text.unwrap())
                .unwrap();
            assert_eq!(fragment.rect.origin.y + shaped.ascent, baseline_y);
        }
        assert!(layout.content_size.height >= 42.0);
    }

    #[test]
    fn inline_text_inputs_render_clean_and_dirty_values_inside_bounded_boxes() {
        let mut document = parse(
            "<input id='clean' size='4' value='clean'><input id='dirty' size='4' value='default'><input id='styled' size='4' value='wide' style='width:50px;height:24px;padding:3px;border-style:solid;border-width:2px'><input id='default-size' value='x'><input id='capped-size' size='999999' value='x'><input id='auto-cursor' value='x' style='cursor:auto'><input id='reset-default' type='reset'><input id='reset-value' type='reset' value='Clear'><input id='reset-auto-cursor' type='reset' style='cursor:auto'><input id='button-default' type='button'><input id='button-value' type='button' value='Run'><input id='button-auto-cursor' type='button' style='cursor:auto'>",
        )
        .unwrap();
        let dirty = node_with_id(&document, "dirty");
        assert!(document.set_text_input_value(dirty, "live").unwrap());
        assert!(matches!(
            document.text_input_render_value_cow(
                node_with_id(&document, "clean"),
                super::MAX_TEXT_INPUT_RENDER_BYTES
            ),
            Some(std::borrow::Cow::Borrowed("clean"))
        ));
        assert!(matches!(
            document.text_input_render_value_cow(dirty, super::MAX_TEXT_INPUT_RENDER_BYTES),
            Some(std::borrow::Cow::Borrowed("live"))
        ));
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(400.0, 100.0), &FixedMeasurer).unwrap();
        let box_for = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
        };
        let value_for = |id| {
            layout
                .text
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
        };

        assert_eq!(box_for("clean").rect.size, Size::new(38.0, 22.0));
        assert_eq!(box_for("dirty").rect.size, Size::new(38.0, 22.0));
        assert_eq!(box_for("reset-default").rect.size, Size::new(46.0, 22.0));
        assert_eq!(box_for("button-default").rect.size, Size::new(14.0, 22.0));
        assert_eq!(box_for("button-value").rect.size, Size::new(30.0, 22.0));
        assert_eq!(
            layout
                .text_sources
                .source(value_for("reset-default").source),
            Some("Reset")
        );
        assert_eq!(
            layout.text_sources.source(value_for("reset-value").source),
            Some("Clear")
        );
        assert_eq!(
            layout.text_sources.source(value_for("button-value").source),
            Some("Run")
        );
        assert_eq!(box_for("styled").rect.size, Size::new(60.0, 34.0));
        assert_eq!(box_for("default-size").rect.size, Size::new(166.0, 22.0));
        assert_eq!(box_for("capped-size").rect.size, Size::new(2054.0, 22.0));
        assert_eq!(box_for("auto-cursor").cursor, super::Cursor::Text);
        assert_eq!(box_for("reset-auto-cursor").cursor, super::Cursor::Pointer);
        assert_eq!(box_for("button-auto-cursor").cursor, super::Cursor::Pointer);
        assert_eq!(
            layout.text_sources.source(value_for("clean").source),
            Some("clean")
        );
        assert_eq!(
            layout.text_sources.source(value_for("dirty").source),
            Some("live")
        );
        for id in [
            "clean",
            "dirty",
            "styled",
            "default-size",
            "capped-size",
            "button-value",
        ] {
            let fragment = value_for(id);
            assert!(!fragment.selectable);
            assert!(fragment.clip_rect.is_some());
            assert!(fragment.baseline_y >= fragment.rect.origin.y);
        }
        assert!(layout.copy_text_nodes.iter().all(|node| {
            !matches!(
                layout.text_sources.source(node.source),
                Some("clean" | "live" | "wide" | "x")
            )
        }));

        let focused_styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(node_with_id(&document, "button-value")),
                ..StyleInteractionState::default()
            },
        );
        let focused_layout = layout_document(
            &document,
            &focused_styles,
            Size::new(400.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert!(focused_layout.text_input_caret.is_none());
    }

    #[test]
    fn inline_textareas_render_live_multiline_values_inside_row_and_column_bounds() {
        let mut document = parse(
            "<textarea id='clean' cols='4' rows='3'>one\ntwo\nthree\nfour</textarea><textarea id='dirty' cols='4' rows='2'>default</textarea>",
        )
        .unwrap();
        let clean = node_with_id(&document, "clean");
        let dirty = node_with_id(&document, "dirty");
        assert!(
            document
                .set_textarea_value(dirty, "live\nvalue\nlast")
                .unwrap()
        );
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(400.0, 200.0), &FixedMeasurer).unwrap();
        let box_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let lines_for = |node| {
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == node)
                .collect::<Vec<_>>()
        };

        let clean_box = box_for(clean);
        let dirty_box = box_for(dirty);
        assert_eq!(clean_box.rect.size.width, 38.0);
        assert_eq!(dirty_box.rect.size.width, 38.0);
        assert!(clean_box.rect.size.height > dirty_box.rect.size.height);
        let clean_lines = lines_for(clean);
        let dirty_lines = lines_for(dirty);
        assert_eq!(
            clean_lines.len(),
            3,
            "rows clip additional default-value lines"
        );
        assert_eq!(dirty_lines.len(), 2, "rows bound live-value rendering");
        let line_text = |fragments: &[&super::TextFragment]| {
            fragments
                .iter()
                .map(|fragment| {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    &source[start..end]
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(line_text(&clean_lines), ["one", "two", "thre"]);
        assert_eq!(line_text(&dirty_lines), ["live", "valu"]);
        let ranges_for = |fragments: &[&super::TextFragment]| {
            fragments
                .iter()
                .map(|fragment| (fragment.range.start, fragment.range.len))
                .collect::<Vec<_>>()
        };
        assert_eq!(ranges_for(&clean_lines), [(0, 3), (4, 3), (8, 4)]);
        assert_eq!(ranges_for(&dirty_lines), [(0, 4), (5, 4)]);
        assert!(
            clean_lines
                .iter()
                .chain(&dirty_lines)
                .all(|fragment| fragment.rect.size.width <= 32.0)
        );
        assert!(
            clean_lines
                .iter()
                .chain(&dirty_lines)
                .all(|fragment| { !fragment.selectable && fragment.clip_rect.is_some() })
        );
        assert!(dirty_box.rect.size.height >= 38.0);
    }

    #[test]
    fn large_normalized_textarea_defaults_keep_render_sources_bounded() {
        let value = "x&#13;".repeat(2_500);
        let document = parse(&format!(
            "<textarea id='field' cols='4' rows='2'>{value}</textarea>"
        ))
        .unwrap();
        let textarea = node_with_id(&document, "field");
        let layout = layout_document(
            &document,
            &compute_styles(&document),
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let fragments = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == textarea)
            .collect::<Vec<_>>();

        assert_eq!(fragments.len(), 2);
        let source = layout.text_sources.source(fragments[0].source).unwrap();
        assert!(source.len() <= super::MAX_TEXT_INPUT_RENDER_BYTES);
        assert!(source.starts_with("x\nx\n"));
    }

    #[test]
    fn large_dom_text_layout_shares_the_complete_document_source() {
        let value = "ordinary page text ".repeat(3_500);
        let document = parse(&format!("<p id='large'>{value}</p>")).unwrap();
        let parent = node_with_id(&document, "large");
        let text_node = document.node(parent).unwrap().first_child().unwrap();
        let NodeKind::Text(source_owner) = document.node(text_node).unwrap().kind() else {
            panic!("expected a text node");
        };
        let source_owner = Arc::clone(source_owner);
        let original_source_owners = Arc::strong_count(&source_owner);
        let layout = layout_document(
            &document,
            &compute_styles(&document),
            Size::new(320.0, 20_000.0),
            &FixedMeasurer,
        )
        .unwrap();

        assert_eq!(Arc::strong_count(&source_owner), original_source_owners + 1);
        assert!(
            layout
                .text
                .iter()
                .any(|fragment| fragment.node == text_node)
        );
        let source = layout
            .copy_text_nodes
            .iter()
            .find(|copy_node| copy_node.node == text_node)
            .and_then(|copy_node| layout.text_sources.source(copy_node.source))
            .unwrap();
        assert_eq!(source, value);
        assert_eq!(
            layout.text_sources.memory_stats().shared_source_bytes,
            value.len()
        );
    }

    #[test]
    fn large_normalized_text_input_defaults_keep_render_sources_bounded() {
        let value = "x&#13;&#10;".repeat(5_000);
        let document = parse(&format!("<input id='field' size='4' value='{value}'>")).unwrap();
        let input = node_with_id(&document, "field");
        let Some(std::borrow::Cow::Owned(rendered)) =
            document.text_input_render_value_cow(input, super::MAX_TEXT_INPUT_RENDER_BYTES)
        else {
            panic!("line breaks within the render prefix should be normalized");
        };

        assert_eq!(rendered.len(), super::MAX_TEXT_INPUT_RENDER_BYTES);
        assert!(rendered.capacity() <= super::MAX_TEXT_INPUT_RENDER_BYTES + 4);
        assert!(rendered.chars().all(|character| character == 'x'));
        assert_eq!(document.text_input_value(input).unwrap().len(), 5_000);

        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .unwrap();
        let source = layout.text_sources.source(fragment.source).unwrap();
        assert_eq!(source, "xxxxxxxx");
        assert!(source.len() <= super::MAX_TEXT_INPUT_RENDER_BYTES);
    }

    #[test]
    fn text_input_render_prefix_preserves_grapheme_boundaries() {
        let value = format!(
            "{}\r\ne\u{301}",
            "a".repeat(super::MAX_TEXT_INPUT_RENDER_BYTES - 2)
        );
        let document = parse(&format!("<input id='field' value='{value}'>")).unwrap();
        let input = node_with_id(&document, "field");
        let Some(std::borrow::Cow::Owned(rendered)) =
            document.text_input_render_value_cow(input, super::MAX_TEXT_INPUT_RENDER_BYTES)
        else {
            panic!("the over-limit grapheme should produce a bounded owned prefix");
        };

        assert_eq!(rendered.len(), super::MAX_TEXT_INPUT_RENDER_BYTES - 2);
        assert!(rendered.ends_with('a'));
        assert_eq!(
            document.text_input_value(input).unwrap(),
            format!(
                "{}e\u{301}",
                "a".repeat(super::MAX_TEXT_INPUT_RENDER_BYTES - 2)
            )
        );

        let boundary_value = format!(
            "{}\r\n\u{301}",
            "a".repeat(super::MAX_TEXT_INPUT_RENDER_BYTES)
        );
        let boundary_document =
            parse(&format!("<input id='field' value='{boundary_value}'>")).unwrap();
        let boundary_input = node_with_id(&boundary_document, "field");
        let Some(std::borrow::Cow::Owned(boundary_rendered)) = boundary_document
            .text_input_render_value_cow(boundary_input, super::MAX_TEXT_INPUT_RENDER_BYTES)
        else {
            panic!("a removed line break before a combining mark needs a normalized prefix");
        };
        assert_eq!(
            boundary_rendered.len(),
            super::MAX_TEXT_INPUT_RENDER_BYTES - 1
        );
        assert!(boundary_rendered.chars().all(|character| character == 'a'));
    }

    #[test]
    fn textarea_scrollable_rows_exclude_a_partial_bottom_row() {
        assert_eq!(super::textarea_scrollable_line_count(45.0, 20.0), 2);
        assert_eq!(super::textarea_scrollable_line_count(31.0, 20.0), 1);

        let line_height = 13.3;
        assert_eq!(
            super::textarea_scrollable_line_count(line_height * 3.0, line_height),
            3
        );
        assert_eq!(super::textarea_scrollable_line_count(0.0, 20.0), 1);
    }

    #[test]
    fn textarea_scroll_shows_the_last_full_row_after_partial_bottom_row() {
        let mut document = parse(
            "<textarea id='field' style='width:100px;height:45px;line-height:20px'>one\ntwo\nthree\nfour</textarea>",
        )
        .unwrap();
        let textarea = node_with_id(&document, "field");
        assert_eq!(
            document.scroll_textarea_visual_lines_by(textarea, 2.0, 2),
            Ok(true)
        );
        assert_eq!(document.set_text_input_caret_offset(textarea, 18), Ok(true));
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(textarea),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let hit = layout.text_input_hit_fragment.as_ref().unwrap();

        assert_eq!(
            hit.visible_line_count, 3,
            "the partial row can still render"
        );
        assert_eq!(hit.total_visual_line_count, 4);
        assert_eq!(hit.visible_visual_line_start, 2);
        assert!(
            layout
                .text
                .iter()
                .any(|fragment| { fragment.node == textarea && fragment.range.start == 14 })
        );
    }

    #[test]
    fn focused_textarea_scrolls_a_bounded_window_to_keep_caret_visible() {
        let mut document =
            parse("<textarea id='field' rows='2' cols='2'>abcdefghijkl</textarea>").unwrap();
        let textarea = node_with_id(&document, "field");
        assert_eq!(document.set_text_input_caret_offset(textarea, 12), Ok(true));
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(textarea),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let hit = layout.text_input_hit_fragment.as_ref().unwrap();
        let lines = hit.lines.as_deref().unwrap();
        let caret = layout.text_input_caret.unwrap();
        let visible_text = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == textarea)
            .collect::<Vec<_>>();

        assert_eq!(hit.visible_visual_line_start, 4);
        assert_eq!(hit.first_visual_line_index, 3);
        assert_eq!(hit.visible_line_count, 2);
        assert_eq!(hit.total_visual_line_count, 6);
        assert_eq!(lines.len(), 3, "the caret map retains one row of overscan");
        assert_eq!(
            lines
                .iter()
                .map(|line| line.range.start)
                .collect::<Vec<_>>(),
            [6, 8, 10]
        );
        assert_eq!(
            visible_text
                .iter()
                .map(|fragment| fragment.range.start)
                .collect::<Vec<_>>(),
            [8, 10]
        );
        assert_eq!(caret.rect.origin.y, lines[2].rect.origin.y);
        assert!(caret.rect.origin.y >= caret.clip_rect.origin.y);
        assert!(
            caret.rect.origin.y + caret.rect.size.height
                <= caret.clip_rect.origin.y + caret.clip_rect.size.height
        );
        assert!(
            layout
                .memory_stats()
                .peak_textarea_visual_row_capacity_bytes
                <= (super::MAX_TEXT_INPUT_RENDER_BYTES + 1)
                    * std::mem::size_of::<super::TextareaVisualRow>()
        );
    }

    #[test]
    fn unfocused_textarea_scroll_metadata_covers_the_render_prefix() {
        let source = format!(
            "<textarea id='field' rows='2' cols='2' style='width:200px;height:80px'>{}</textarea>",
            "a".repeat(super::MAX_TEXT_INPUT_RENDER_BYTES)
        );
        let document = parse(&source).unwrap();
        let textarea = node_with_id(&document, "field");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();

        assert!(layout.text_input_hit_fragment.is_none());
        let region = layout
            .textarea_scroll_hit_regions
            .iter()
            .find(|region| region.node == textarea)
            .unwrap();
        assert!(!region.total_visual_line_count_is_exact);
        assert!(
            layout
                .text
                .iter()
                .filter(|fragment| fragment.node == textarea)
                .count()
                <= region.visible_line_count
        );
        assert!(region.total_visual_line_count <= region.visible_line_count);
        let rendered_value = document
            .textarea_render_value_cow(textarea, super::MAX_TEXT_INPUT_RENDER_BYTES)
            .unwrap();
        let exact_visual_line_count = super::textarea_visual_line_count(
            &rendered_value,
            region.content_width,
            styles.get(textarea),
            &FixedMeasurer,
        )
        .unwrap();
        assert!(exact_visual_line_count > region.visible_line_count);
        assert!(
            layout
                .memory_stats()
                .peak_textarea_visual_row_capacity_bytes
                <= (super::MAX_TEXT_INPUT_RENDER_BYTES + 1)
                    * std::mem::size_of::<super::TextareaVisualRow>()
        );
    }

    #[test]
    fn unfocused_textareas_retain_compact_sorted_scroll_regions() {
        let document = parse(
            "<textarea id='second' rows='1' cols='10'>one\ntwo\nthree</textarea><textarea id='first' rows='1' cols='10'>four\nfive\nsix</textarea>",
        )
        .unwrap();
        let second = node_with_id(&document, "second");
        let first = node_with_id(&document, "first");
        let mut expected_nodes = [second, first];
        expected_nodes.sort_unstable();
        let layout = layout_document(
            &document,
            &compute_styles(&document),
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();

        assert!(layout.text_input_hit_fragment.is_none());
        assert_eq!(
            layout
                .textarea_scroll_hit_regions
                .iter()
                .map(|region| region.node)
                .collect::<Vec<_>>(),
            expected_nodes
        );
        assert!(layout.textarea_scroll_hit_regions.iter().all(|region| {
            region.visible_line_count == 1
                && region.total_visual_line_count > region.visible_line_count
                && region.content_rect.origin.x.is_finite()
                && region.content_rect.origin.y.is_finite()
                && region.content_rect.size.width == region.content_width
                && region.content_rect.size.height.is_finite()
                && region.content_rect.size.height > 0.0
                && region.line_height.is_finite()
                && region.line_height > 0.0
        }));

        let stats = layout.memory_stats();
        assert_eq!(stats.textarea_scroll_hit_region_count, 2);
        assert_eq!(
            stats.textarea_scroll_hit_region_capacity_bytes,
            layout
                .textarea_scroll_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<super::TextareaScrollHitRegion>())
        );
        assert!(stats.retained_bytes() >= stats.textarea_scroll_hit_region_capacity_bytes);
    }

    #[test]
    fn textarea_scrollport_tracks_final_inline_baseline_aligned_box() {
        let document = parse(
            "<span style='font-size:32px'>tall</span><textarea id='field' rows='1' cols='6' style='width:120px;height:30px'>one\ntwo\nthree</textarea>",
        )
        .unwrap();
        let textarea = node_with_id(&document, "field");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(300.0, 120.0), &FixedMeasurer).unwrap();
        let region = layout
            .textarea_scroll_hit_regions
            .iter()
            .find(|region| region.node == textarea)
            .unwrap();
        let box_fragment = &layout.boxes[region.box_index];
        let [border_top, _, _, border_left] = styles.get(textarea).border.used_widths();

        assert_eq!(box_fragment.node, textarea);
        assert_eq!(
            region.content_rect.origin.x,
            box_fragment.rect.origin.x + border_left + styles.get(textarea).padding_left
        );
        assert_eq!(
            region.content_rect.origin.y,
            box_fragment.rect.origin.y + border_top + styles.get(textarea).padding_top
        );
        assert!(region.content_rect.origin.y > 0.0);
    }

    #[test]
    fn textarea_scroll_window_is_retained_and_clamped_after_value_shrinks() {
        let mut document =
            parse("<textarea id='field' rows='2' cols='2'>a\nb\nc\nd\ne</textarea>").unwrap();
        let textarea = node_with_id(&document, "field");
        assert_eq!(
            document.set_textarea_visual_caret_with_scroll_and_selection(
                textarea,
                8,
                false,
                12.0,
                Some(3),
            ),
            Ok(true)
        );
        assert_eq!(document.textarea_scroll_top_visual_line(textarea), Some(3));

        let layout = layout_document(
            &document,
            &compute_styles(&document),
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let hit = layout.text_input_hit_fragment;
        assert!(hit.is_none(), "unfocused controls do not retain a hit map");
        let visible_text = layout
            .text
            .iter()
            .filter(|fragment| fragment.node == textarea)
            .map(|fragment| fragment.range.start)
            .collect::<Vec<_>>();
        assert_eq!(visible_text, [6, 8]);

        assert!(document.set_textarea_value(textarea, "a\nb\nc").unwrap());
        assert_eq!(document.textarea_scroll_top_visual_line(textarea), Some(3));
        let shortened = layout_document(
            &document,
            &compute_styles(&document),
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let visible_text = shortened
            .text
            .iter()
            .filter(|fragment| fragment.node == textarea)
            .map(|fragment| fragment.range.start)
            .collect::<Vec<_>>();
        assert_eq!(visible_text, [2, 4]);
    }

    #[test]
    fn pre_line_wraps_inline_text_inputs_after_preceding_text() {
        let document = parse(
            "<div style='width:24px;white-space:pre-line'><span>aa</span><input id='field' size='1' value='x'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(24.0, 100.0), &FixedMeasurer).unwrap();
        let text = layout
            .text
            .iter()
            .find(|fragment| layout.text_sources.source(fragment.source) == Some("aa"))
            .unwrap();
        let input = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "field"))
            .unwrap();

        assert!(input.rect.origin.y > text.rect.origin.y);
    }

    #[test]
    fn text_input_shaping_stops_at_the_bounded_render_prefix() {
        let value = "x".repeat(10_000);
        let document = parse(&format!(
            "<input id='field' size='256' value='{value}' style='width:100000px'>"
        ))
        .unwrap();
        let input = node_with_id(&document, "field");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let measurer = ShapingMeasurer::default();
        let layout =
            layout_document(&document, &styles, Size::new(120_000.0, 100.0), &measurer).unwrap();
        let fragment = &layout.text[0];

        assert_eq!(fragment.range.len, 4096);
        assert_eq!(
            layout.text_sources.source(fragment.source).unwrap().len(),
            fragment.range.len as usize
        );
        assert!(
            measurer
                .directions
                .borrow()
                .iter()
                .all(|(shaped, _)| shaped.len() <= 4096)
        );
        let caret = layout.text_input_caret.unwrap();
        assert_eq!(caret.node, input);
        assert_eq!(caret.rect.origin.x, layout.text[0].rect.origin.x);
        let hit = layout.text_input_hit_fragment.unwrap();
        assert_eq!(hit.node, input);
        assert_eq!(hit.source, Some(fragment.source));
        assert_eq!(hit.range.len, 4096);
    }

    #[test]
    fn focused_textarea_does_not_draw_a_caret_outside_rendered_prefix() {
        let value = "x".repeat(super::MAX_TEXT_INPUT_RENDER_BYTES + 128);
        let mut document = parse(&format!("<textarea id='field'>{value}</textarea>")).unwrap();
        let textarea = node_with_id(&document, "field");
        assert_eq!(
            document.set_text_input_caret_offset(textarea, value.len()),
            Ok(true)
        );
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(textarea),
                ..StyleInteractionState::default()
            },
        );

        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();

        assert!(layout.text_input_caret.is_none());
        let hit = layout.text_input_hit_fragment.unwrap();
        assert_eq!(hit.node, textarea);
        assert!(hit.caret_rect.is_none());
        let source = layout
            .text
            .iter()
            .find(|fragment| fragment.node == textarea)
            .and_then(|fragment| layout.text_sources.source(fragment.source))
            .unwrap();
        assert_eq!(source.len(), super::MAX_TEXT_INPUT_RENDER_BYTES);
    }

    #[test]
    fn focused_text_input_caret_tracks_shaped_grapheme_and_content_clip() {
        let mut document = parse("<input id='field' value='e\u{301}x'>").unwrap();
        let input = node_with_id(&document, "field");
        assert!(
            document
                .move_text_input_caret(input, TextInputCaretMove::End)
                .unwrap()
        );
        assert!(
            document
                .move_text_input_caret(input, TextInputCaretMove::Left)
                .unwrap()
        );
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let caret = layout.text_input_caret.unwrap();
        let hit = layout.text_input_hit_fragment.unwrap();
        let text = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .unwrap();

        assert_eq!(styles.focus_target(), Some(input));
        assert_eq!(caret.node, input);
        assert_eq!(caret.rect.origin.x, text.rect.origin.x + 8.0);
        assert_eq!(caret.rect.size.height, text.rect.size.height);
        assert_eq!(caret.clip_rect, text.clip_rect.unwrap());
        assert_eq!(hit.node, input);
        assert_eq!(
            hit.rect,
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == input)
                .unwrap()
                .rect
        );
        assert_eq!(hit.text_origin_x, text.rect.origin.x);
        assert_eq!(hit.source, Some(text.source));
        assert_eq!(hit.range, text.range);
        assert_eq!(hit.shaped_text, text.shaped_text);
        assert_eq!(
            layout.paint_order.last().unwrap().kind,
            super::PaintItemKind::TextInputCaret
        );

        let blurred = layout_document(
            &document,
            &compute_styles(&document),
            Size::new(200.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        assert!(blurred.text_input_caret.is_none());

        let empty = parse("<input id='empty' value=''>").unwrap();
        let empty_input = node_with_id(&empty, "empty");
        let empty_styles = compute_styles_with_interaction_state(
            &empty,
            StyleInteractionState {
                focus_target: Some(empty_input),
                ..StyleInteractionState::default()
            },
        );
        let empty_layout = layout_document(
            &empty,
            &empty_styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let empty_caret = empty_layout.text_input_caret.unwrap();
        let empty_hit = empty_layout.text_input_hit_fragment.unwrap();
        assert!(
            empty_layout
                .text
                .iter()
                .all(|fragment| fragment.node != empty_input)
        );
        assert_eq!(empty_caret.rect.origin.x, empty_caret.clip_rect.origin.x);
        assert_eq!(empty_hit.node, empty_input);
        assert_eq!(empty_hit.source, None);
        assert_eq!(empty_hit.range.len, 0);
        assert_eq!(empty_hit.text_origin_x, empty_caret.rect.origin.x);
        assert!(empty_caret.rect.size.height > 0.0);
    }

    #[test]
    fn focused_empty_text_input_renders_bounded_placeholder_without_hit_offsets() {
        let placeholder = "hint".repeat(super::MAX_TEXT_INPUT_RENDER_BYTES / 4 + 32);
        let document = parse(&format!(
            "<input id='field' placeholder='{placeholder}' style='width:100000px'>"
        ))
        .unwrap();
        let input = node_with_id(&document, "field");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );

        let layout = layout_document(
            &document,
            &styles,
            Size::new(120_000.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();

        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .unwrap();
        assert_eq!(
            fragment.range.len,
            super::MAX_TEXT_INPUT_RENDER_BYTES as u32
        );
        assert_eq!(
            layout.text_sources.source(fragment.source).unwrap().len(),
            super::MAX_TEXT_INPUT_RENDER_BYTES
        );
        assert_eq!(document.text_input_value_cow(input).as_deref(), Some(""));

        let caret = layout.text_input_caret.unwrap();
        assert_eq!(caret.rect.origin.x, fragment.rect.origin.x);
        let hit = layout.text_input_hit_fragment.unwrap();
        assert_eq!(hit.node, input);
        assert_eq!(hit.source, None);
        assert_eq!(hit.range.start, 0);
        assert_eq!(hit.range.len, 0);
    }

    #[test]
    fn textarea_placeholder_preserves_control_geometry_and_empty_caret() {
        let baseline = parse(
            "<style>textarea { color:#112233; caret-color:#445566; }</style><textarea id='field' rows='2' cols='12' style='width:120px;height:48px'></textarea>",
        )
        .unwrap();
        let hinted = parse(
            "<style>textarea { color:#112233; caret-color:#445566; } textarea::placeholder { color:#abcdef; }</style><textarea id='field' rows='2' cols='12' placeholder='Type here' style='width:120px;height:48px'></textarea>",
        )
        .unwrap();
        let baseline_textarea = node_with_id(&baseline, "field");
        let hinted_textarea = node_with_id(&hinted, "field");
        let focus = |node| StyleInteractionState {
            focus_target: Some(node),
            ..StyleInteractionState::default()
        };
        let baseline_styles =
            compute_styles_with_interaction_state(&baseline, focus(baseline_textarea));
        let hinted_styles = compute_styles_with_interaction_state(&hinted, focus(hinted_textarea));
        let baseline_layout = layout_document(
            &baseline,
            &baseline_styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let hinted_layout = layout_document(
            &hinted,
            &hinted_styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();

        let baseline_box = baseline_layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == baseline_textarea)
            .unwrap();
        let hinted_box = hinted_layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == hinted_textarea)
            .unwrap();
        assert_eq!(baseline_box.rect, hinted_box.rect);
        assert_eq!(
            baseline_layout.text_input_caret,
            hinted_layout.text_input_caret
        );
        let baseline_hit = baseline_layout.text_input_hit_fragment.unwrap();
        let hinted_hit = hinted_layout.text_input_hit_fragment.unwrap();
        assert_eq!(baseline_hit.rect, hinted_hit.rect);
        assert_eq!(hinted_hit.source, None);
        assert_eq!(hinted_hit.range.start, 0);
        assert_eq!(hinted_hit.range.len, 0);
        assert_eq!(
            baseline_layout.textarea_scroll_hit_regions[0].content_rect,
            hinted_layout.textarea_scroll_hit_regions[0].content_rect
        );
        assert_eq!(
            baseline.textarea_value_cow(baseline_textarea).as_deref(),
            Some("")
        );
        assert_eq!(
            hinted.textarea_value_cow(hinted_textarea).as_deref(),
            Some("")
        );
    }

    #[test]
    fn placeholder_color_and_decoration_change_only_placeholder_paint() {
        let baseline = parse(
            "<style>input { color:#112233; caret-color:#445566; }</style><input id='field' placeholder='hint'><input id='filled' value='actual' placeholder='hint'>",
        )
        .unwrap();
        let styled = parse(
            "<style>input { color:#112233; caret-color:#445566; } input::placeholder { color:#abcdef; text-decoration-line:underline; text-decoration-style:double; text-decoration-color:red; background-color:#fedcba; font-size:80px; }</style><input id='field' placeholder='hint'><input id='filled' value='actual' placeholder='hint'>",
        )
        .unwrap();
        let baseline_input = node_with_id(&baseline, "field");
        let styled_input = node_with_id(&styled, "field");
        let focus = |input| StyleInteractionState {
            focus_target: Some(input),
            ..StyleInteractionState::default()
        };
        let baseline_styles =
            compute_styles_with_interaction_state(&baseline, focus(baseline_input));
        let styled_styles = compute_styles_with_interaction_state(&styled, focus(styled_input));
        let baseline_layout = layout_document(
            &baseline,
            &baseline_styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let styled_layout = layout_document(
            &styled,
            &styled_styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();

        assert_eq!(
            baseline_styles.get(baseline_input),
            styled_styles.get(styled_input)
        );
        assert_eq!(baseline_styles.placeholder_color(baseline_input), None);
        assert_eq!(
            styled_styles.placeholder_color(styled_input),
            Some(Color::rgb(0xab, 0xcd, 0xef))
        );
        assert_eq!(
            styled_styles.placeholder_text_decoration(styled_input),
            Some((
                TextDecorationLine::Underline,
                acro_style::TextDecorationStyle::Double,
                Color::rgb(255, 0, 0),
            ))
        );
        let baseline_text = baseline_layout
            .text
            .iter()
            .find(|fragment| fragment.node == baseline_input)
            .unwrap();
        let styled_text = styled_layout
            .text
            .iter()
            .find(|fragment| fragment.node == styled_input)
            .unwrap();
        assert_eq!(baseline_text.color, Color::rgb(0x11, 0x22, 0x33));
        assert_eq!(styled_text.color, Color::rgb(0xab, 0xcd, 0xef));
        assert_eq!(baseline_text.text_decoration_line, TextDecorationLine::None);
        assert_eq!(
            styled_text.text_decoration_line,
            TextDecorationLine::Underline
        );
        assert_eq!(
            styled_text.text_decoration_style,
            acro_style::TextDecorationStyle::Double
        );
        assert_eq!(styled_text.text_decoration_color, Color::rgb(255, 0, 0));
        assert_eq!(baseline_text.rect, styled_text.rect);
        assert_eq!(baseline_text.range, styled_text.range);
        assert_eq!(baseline_text.clip_rect, styled_text.clip_rect);

        let baseline_caret = baseline_layout.text_input_caret.unwrap();
        let styled_caret = styled_layout.text_input_caret.unwrap();
        assert_eq!(baseline_caret.color, Color::rgb(0x44, 0x55, 0x66));
        assert_eq!(styled_caret.color, baseline_caret.color);
        assert_eq!(styled_caret.rect, baseline_caret.rect);
        let baseline_hit = baseline_layout.text_input_hit_fragment.unwrap();
        let styled_hit = styled_layout.text_input_hit_fragment.unwrap();
        assert_eq!(styled_hit.rect, baseline_hit.rect);
        assert_eq!(styled_hit.source, None);
        assert_eq!(styled_hit.range.len, 0);
        let filled = node_with_id(&styled, "filled");
        let filled_text = styled_layout
            .text
            .iter()
            .find(|fragment| fragment.node == filled)
            .unwrap();
        assert_eq!(filled_text.text_decoration_line, TextDecorationLine::None);
        assert_eq!(filled_text.color, Color::rgb(0x11, 0x22, 0x33));
        assert!(
            styled_layout
                .copy_text_nodes
                .iter()
                .all(|copy_node| copy_node.node != styled_input)
        );
    }

    #[test]
    fn focused_text_input_selection_uses_grapheme_offsets_and_paints_before_text() {
        let mut document = parse("<input id='field' value='e\u{301}x'>").unwrap();
        let input = node_with_id(&document, "field");
        assert_eq!(document.text_input_caret_offset(input), Some(0));
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Right, true,),
            Ok(true)
        );
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let selection = layout.text_input_selection.unwrap();
        let text_index = layout
            .paint_order
            .iter()
            .position(|item| item.kind == super::PaintItemKind::Text)
            .unwrap();
        let selection_index = layout
            .paint_order
            .iter()
            .position(|item| item.kind == super::PaintItemKind::TextInputSelection)
            .unwrap();
        let caret_index = layout
            .paint_order
            .iter()
            .position(|item| item.kind == super::PaintItemKind::TextInputCaret)
            .unwrap();

        assert_eq!(selection.node, input);
        assert!(selection.rect.size.width > 0.0);
        assert!(selection.rect.origin.x >= selection.clip_rect.origin.x);
        assert!(
            selection.rect.origin.x + selection.rect.size.width
                <= selection.clip_rect.origin.x + selection.clip_rect.size.width
        );
        assert!(selection_index < text_index && text_index < caret_index);
    }

    #[test]
    fn focused_textarea_caret_and_selection_follow_hard_line_rows() {
        let mut document =
            parse("<textarea id='field' rows='3' cols='4'>ab\ncd\n</textarea>").unwrap();
        let textarea = node_with_id(&document, "field");
        for _ in 0..4 {
            assert_eq!(
                document.move_text_input_caret_with_selection(
                    textarea,
                    TextInputCaretMove::Right,
                    true,
                ),
                Ok(true)
            );
        }
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(textarea),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let hit = layout.text_input_hit_fragment.as_ref().unwrap();
        let lines = hit.lines.as_deref().unwrap();
        let caret = layout.text_input_caret.unwrap();
        let selection = layout.text_input_selection.as_ref().unwrap();

        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines
                .iter()
                .map(|line| (line.range.start, line.range.len))
                .collect::<Vec<_>>(),
            [(0, 2), (3, 2), (6, 0)]
        );
        assert_eq!(caret.rect.origin.y, lines[1].rect.origin.y);
        assert_eq!(caret.rect.origin.x, lines[1].text_origin_x + 8.0);
        assert_eq!(selection.additional_rects.len(), 1);
        assert_eq!(selection.rect.origin.y, lines[0].rect.origin.y);
        assert_eq!(
            selection.additional_rects[0].origin.y,
            lines[1].rect.origin.y
        );
        assert_eq!(selection.rect.size.width, 17.0);

        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::End),
            Ok(true)
        );
        let end_layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let end_caret = end_layout.text_input_caret.unwrap();
        assert_eq!(end_caret.rect.origin.y, lines[1].rect.origin.y);
        assert_eq!(end_caret.rect.origin.x, lines[1].text_origin_x + 16.0);
    }

    #[test]
    fn focused_textarea_soft_wrap_boundary_places_caret_on_following_row() {
        let mut document = parse("<textarea id='field' rows='2' cols='2'>abcd</textarea>").unwrap();
        let textarea = node_with_id(&document, "field");
        for _ in 0..2 {
            assert_eq!(
                document.move_text_input_caret(textarea, TextInputCaretMove::Right),
                Ok(true)
            );
        }
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(textarea),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let hit = layout.text_input_hit_fragment.as_ref().unwrap();
        let lines = hit.lines.as_deref().unwrap();
        let caret = layout.text_input_caret.unwrap();

        assert_eq!(
            lines
                .iter()
                .map(|line| (line.range.start, line.range.len))
                .collect::<Vec<_>>(),
            [(0, 2), (2, 2)]
        );
        assert_eq!(caret.rect.origin.y, lines[1].rect.origin.y);
    }

    #[test]
    fn focused_text_input_caret_stays_visible_inside_a_shaped_cluster() {
        let mut document = parse("<input id='field' value='fi'>").unwrap();
        let input = node_with_id(&document, "field");
        assert!(
            document
                .move_text_input_caret(input, TextInputCaretMove::End)
                .unwrap()
        );
        assert!(
            document
                .move_text_input_caret(input, TextInputCaretMove::Left)
                .unwrap()
        );
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &LigatureMeasurer { prefix_width: 5.0 },
        )
        .unwrap();
        let caret = layout.text_input_caret.unwrap();
        let text = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .unwrap();

        assert_eq!(caret.rect.origin.x, text.rect.origin.x + 5.0);
    }

    #[test]
    fn focused_text_input_caret_stays_before_text_after_a_shaped_cluster() {
        let mut document = parse("<input id='field' value='fix'>").unwrap();
        let input = node_with_id(&document, "field");
        assert!(
            document
                .move_text_input_caret(input, TextInputCaretMove::End)
                .unwrap()
        );
        for _ in 0..2 {
            assert!(
                document
                    .move_text_input_caret(input, TextInputCaretMove::Left)
                    .unwrap()
            );
        }
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &LigatureMeasurer { prefix_width: 15.0 },
        )
        .unwrap();
        let caret = layout.text_input_caret.unwrap();
        let text = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .unwrap();

        assert_eq!(caret.rect.origin.x, text.rect.origin.x + 10.0);
    }

    #[test]
    fn text_input_layout_rejects_non_finite_outer_geometry() {
        let document =
            parse("<input style='width:3e38px;padding-left:3e38px' value='value'>").unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            layout_document(&document, &styles, Size::new(800.0, 100.0), &FixedMeasurer),
            Err(LayoutError::InvalidTextMetrics)
        );
    }

    #[test]
    fn text_input_layout_rejects_non_finite_baselines() {
        let document = parse(
            "<span style='font-size:2e38px'>a</span><input value='x' style='font-size:16px;line-height:16px;height:16px'>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            layout_document(
                &document,
                &styles,
                Size::new(800.0, 100.0),
                &OverflowBaselineMeasurer {
                    preceding_ascent: 2.0e38,
                    preceding_descent: 0.0,
                    input_ascent: 3.0e38,
                },
            ),
            Err(LayoutError::InvalidTextMetrics)
        );
    }

    #[test]
    fn text_input_layout_rejects_non_finite_bottom_aligned_baselines() {
        let document = parse(
            "<span style='font-size:2e38px'>a</span><input value='x' style='font-size:16px;line-height:16px;height:16px;vertical-align:bottom'>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            layout_document(
                &document,
                &styles,
                Size::new(800.0, 100.0),
                &OverflowBaselineMeasurer {
                    preceding_ascent: 1.5e38,
                    preceding_descent: 0.5e38,
                    input_ascent: 1.8e38,
                },
            ),
            Err(LayoutError::InvalidTextMetrics)
        );
    }

    #[test]
    fn inline_images_apply_box_edges_and_baseline_top_bottom_alignment() {
        let document = parse(
            "x<img id='boxed' width='8' height='8' style='vertical-align:baseline;margin:1px;padding:2px;border-style:solid;border-width:1px;color:red'><img id='top' width='8' height='8' style='vertical-align:top'><img id='bottom' width='8' height='8' style='vertical-align:bottom'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let image_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.border.used_widths() == [1.0, 1.0, 1.0, 1.0])
            .unwrap();

        assert_eq!(layout.images.len(), 3);
        assert_eq!(image_box.rect.size, Size::new(14.0, 14.0));
        assert_eq!(image_box.rect.origin.x, 9.0);
        assert_eq!(layout.images[0].rect.size, Size::new(8.0, 8.0));
        assert_eq!(layout.images[0].rect.origin.x, 12.0);
        assert_eq!(layout.images[0].rect.origin.y, 3.0);
        assert_eq!(layout.images[1].rect.origin.y, 0.0);
        assert_eq!(layout.images[2].rect.origin.y, 10.0);
        assert!(layout.peak_inline_image_alignment_capacity_bytes > 0);
    }

    #[test]
    fn decorated_inline_image_fit_counts_each_left_edge_once() {
        let document = parse(
            "x<img width='8' height='8' style='padding-left:4px;border-style:solid;border-width:0 0 0 2px'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(24.0, 100.0), &FixedMeasurer).unwrap();

        let text = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end] == "x"
            })
            .unwrap();
        let image = &layout.images[0];
        let image_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.border.used_widths() == [0.0, 0.0, 0.0, 2.0])
            .unwrap();

        assert_eq!(text.rect.origin.x, 0.0);
        assert_eq!(image_box.rect.origin.x, 8.0);
        assert_eq!(image_box.rect.size.width, 14.0);
        assert_eq!(image.rect.origin.x, 14.0);
        assert_eq!(image.rect.origin.x + image.rect.size.width, 22.0);
        assert_eq!(
            image.rect.origin.y + image.rect.size.height,
            text.baseline_y
        );
    }

    #[test]
    fn inline_image_box_tracks_centered_line_alignment() {
        let document_for = |alignment: &str| {
            parse(&format!(
                "<style>div {{ text-align:{alignment}; }}</style><div>a <img width='8' height='8' style='padding:2px;border-style:solid;border-width:1px;background-color:#fedcba'> b</div>"
            ))
            .unwrap()
        };
        let left_document = document_for("left");
        let centered_document = document_for("center");
        let left_styles = compute_styles(&left_document);
        let centered_styles = compute_styles(&centered_document);
        let left = layout_document(
            &left_document,
            &left_styles,
            Size::new(100.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let centered = layout_document(
            &centered_document,
            &centered_styles,
            Size::new(100.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let left_box = left
            .boxes
            .iter()
            .find(|fragment| fragment.background == acro_style::Color::rgb(254, 220, 186))
            .unwrap();
        let centered_box = centered
            .boxes
            .iter()
            .find(|fragment| fragment.background == acro_style::Color::rgb(254, 220, 186))
            .unwrap();

        assert!(centered_box.rect.origin.x > left_box.rect.origin.x);
        assert_eq!(
            centered_box.rect.origin.x - left_box.rect.origin.x,
            centered.images[0].rect.origin.x - left.images[0].rect.origin.x
        );
    }

    #[test]
    fn author_css_applies_block_width_height_margin_padding_and_background() {
        let document = parse(
            "<style>.box { width: 60px; height: 40px; margin: 4px 5px 6px 7px; padding: 6px 8px; background-color: #e8f0ff; }</style><div class='box'>one two three</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let box_node = document
            .node_ids()
            .find(|id| matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if &*element.tag_name == "div"))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 150.0), &FixedMeasurer).unwrap();

        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == box_node)
            .unwrap();
        assert_eq!(block.rect.origin, acro_geometry::Point::new(7.0, 4.0));
        assert_eq!(block.rect.size, Size::new(76.0, 52.0));
        assert_eq!(block.background, acro_style::Color::rgb(232, 240, 255));

        let text = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (&source[start..end], fragment.rect.origin)
            })
            .collect::<Vec<_>>();
        assert_eq!(text[0].1, acro_geometry::Point::new(15.0, 10.0));
        assert_eq!(text[2].0, "three");
        assert_eq!(text[2].1, acro_geometry::Point::new(15.0, 26.0));
    }

    #[test]
    fn absolute_length_calc_sums_reach_block_geometry() {
        let document = parse(
            "<div id='calc' style='width:calc(1in + 24px);height:calc(12pt + 8px);margin-left:calc(1pc - 4px);padding-top:calc(1pt + 1px)'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node = node_with_id(&document, "calc");
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node)
            .unwrap();

        assert_eq!(block.rect.origin.x, 12.0);
        assert_eq!(block.rect.size.width, 120.0);
        assert!((block.rect.size.height - (24.0 + 96.0 / 72.0 + 1.0)).abs() < 0.0001);
    }

    #[test]
    fn border_box_sizes_include_padding_and_borders_for_blocks() {
        let document = parse(
            "<div id='fixed' style='box-sizing:border-box;width:60px;height:40px;margin:4px 5px 6px 7px;padding:6px 8px;border-style:solid;border-width:1px 2px 3px 4px'>fixed</div><div id='percent' style='box-sizing:border-box;width:50%;padding:5px;border-style:solid;border-width:1px'>half</div><div id='constrained' style='box-sizing:border-box;width:90px;min-width:50px;max-width:70px;padding:5px;border-style:solid;border-width:1px'>clamped</div><div id='smaller-than-edges' style='box-sizing:border-box;width:8px;padding:5px;border-style:solid;border-width:1px'></div><div id='auto' style='box-sizing:border-box;width:auto;padding:5px;border-style:solid;border-width:1px'>automatic</div><div id='height-constrained' style='box-sizing:border-box;height:90px;min-height:50px;max-height:70px;padding:6px;border-style:solid;border-width:1px 0 3px'>height clamped</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 150.0), &FixedMeasurer).unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let rect_for = |target| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_for(target))
                .unwrap()
                .rect
        };

        let fixed = rect_for("fixed");
        assert_eq!(fixed.origin, acro_geometry::Point::new(7.0, 4.0));
        assert_eq!(fixed.size, Size::new(60.0, 40.0));
        assert_eq!(
            layout.text[0].rect.origin,
            acro_geometry::Point::new(19.0, 11.0)
        );
        assert_eq!(rect_for("percent").size.width, 100.0);
        assert_eq!(rect_for("constrained").size.width, 70.0);
        assert_eq!(rect_for("smaller-than-edges").size.width, 12.0);
        assert_eq!(rect_for("auto").size.width, 200.0);
        assert_eq!(rect_for("height-constrained").size.height, 70.0);
    }

    #[test]
    fn background_clip_stores_only_nonzero_content_padding_and_uses_box_edges() {
        let document = parse(
            "<div id='border' style='width:40px;height:20px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;background-color:#010203'>border</div><div id='padding' style='width:40px;height:20px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;background-color:#040506;background-clip:padding-box'>padding</div><div id='content' style='width:40px;height:20px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;background-color:#070809;background-clip:content-box'>content</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment_for = |target| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, target))
                .unwrap()
        };

        assert_eq!(
            fragment_for("border").background_clip,
            acro_style::BackgroundClip::BorderBox
        );
        assert_eq!(fragment_for("border").background_clip_padding, None);
        assert_eq!(
            fragment_for("padding").background_clip,
            acro_style::BackgroundClip::PaddingBox
        );
        assert_eq!(fragment_for("padding").background_clip_padding, None);
        assert_eq!(
            fragment_for("content").background_clip,
            acro_style::BackgroundClip::ContentBox
        );
        let content_padding = fragment_for("content").background_clip_padding.unwrap();
        assert_eq!(content_padding.get(), 1);
        assert_eq!(layout.background_clip_paddings, [[5.0, 6.0, 7.0, 8.0]]);

        let stats = layout.memory_stats();
        assert_eq!(stats.background_clip_padding_count, 1);
        assert_eq!(
            stats.background_clip_padding_capacity_bytes,
            layout.background_clip_paddings.capacity() * std::mem::size_of::<[f32; 4]>()
        );
        assert!(stats.retained_bytes() >= stats.background_clip_padding_capacity_bytes);
    }

    #[test]
    fn wrapped_inline_content_clips_only_its_padded_fragment_edges() {
        let document = parse(
            "<div style='width:32px'><span id='inline' style='background-color:#123456;background-clip:content-box;padding:2px 3px;border-style:solid;border-width:1px 2px 3px 4px'>aa bb cc</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let node = node_with_id(&document, "inline");
        let fragments = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.node == node)
            .collect::<Vec<_>>();
        let insets = fragments
            .iter()
            .map(|fragment| {
                let index = fragment.background_clip_padding.unwrap().get() as usize - 1;
                layout.background_clip_paddings[index]
            })
            .collect::<Vec<_>>();

        assert_eq!(fragments.len(), 3);
        assert_eq!(
            insets,
            [
                [2.0, 0.0, 2.0, 3.0],
                [2.0, 0.0, 2.0, 0.0],
                [2.0, 3.0, 2.0, 0.0]
            ]
        );
    }

    #[test]
    fn border_box_sizing_applies_to_replaced_image_dimensions() {
        let document = parse(
            "<img id='picture' alt='' style='display:block;box-sizing:border-box;width:60px;height:40px;padding:6px 8px;border-style:solid;border-width:1px 2px 3px 4px'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let picture = document
            .node_ids()
            .find(|id| matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "picture")))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 150.0), &FixedMeasurer).unwrap();
        let image_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == picture)
            .unwrap();
        let image = layout
            .images
            .iter()
            .find(|fragment| fragment.node == picture)
            .unwrap();

        assert_eq!(image_box.rect.size, Size::new(60.0, 40.0));
        assert_eq!(image.rect.size, Size::new(38.0, 24.0));
    }

    #[test]
    fn solid_borders_contribute_to_block_box_and_content_geometry() {
        let document = parse(
            "<div style='width:60px;height:40px;margin:4px 5px 6px 7px;padding:6px 8px;border-style:solid;border-width:1px 2px 3px 4px;border-color:#123456'>content</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let div_node = document
            .node_ids()
            .find(|id| matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if &*element.tag_name == "div"))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 150.0), &FixedMeasurer).unwrap();
        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == div_node)
            .unwrap();

        assert_eq!(block.rect.origin, acro_geometry::Point::new(7.0, 4.0));
        assert_eq!(block.rect.size, Size::new(82.0, 56.0));
        assert_eq!(block.border.used_widths(), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(block.border.colors, [acro_style::Color::rgb(18, 52, 86); 4]);
        assert_eq!(
            layout.text[0].rect.origin,
            acro_geometry::Point::new(19.0, 11.0)
        );
    }

    #[test]
    fn font_relative_border_widths_reach_block_box_geometry() {
        let document = parse(
            "<html style='font-size:20px'><body><div id='relative' style='width:60px;height:40px;font-size:10px;border-style:solid;border-width:1em 2rem 3em 4rem'>content</div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let relative = node_with_id(&document, "relative");
        let layout =
            layout_document(&document, &styles, Size::new(240.0, 160.0), &FixedMeasurer).unwrap();
        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == relative)
            .unwrap();

        assert_eq!(block.rect.size, Size::new(180.0, 80.0));
        assert_eq!(block.border.used_widths(), [10.0, 40.0, 30.0, 80.0]);
    }

    #[test]
    fn per_side_border_styles_only_add_solid_sides_to_box_geometry() {
        let document = parse(
            "<div style='width:60px;height:40px;margin:4px 5px 6px 7px;padding:6px 8px;border-style:solid hidden none solid;border-width:1px 2px 3px 4px'>content</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let div_node = document
            .node_ids()
            .find(|id| matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if &*element.tag_name == "div"))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 150.0), &FixedMeasurer).unwrap();
        let block = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == div_node)
            .unwrap();

        assert_eq!(block.rect.origin, acro_geometry::Point::new(7.0, 4.0));
        assert_eq!(block.rect.size, Size::new(80.0, 53.0));
        assert_eq!(block.border.used_widths(), [1.0, 0.0, 0.0, 4.0]);
        assert_eq!(
            layout.text[0].rect.origin,
            acro_geometry::Point::new(19.0, 11.0)
        );
    }

    #[test]
    fn inline_boxes_fragment_across_lines_with_start_and_end_edges() {
        let document = parse(
            "<span id='decorated' style='margin-left:3px;padding:2px 4px;border-style:solid;border-width:1px 2px 1px 1px;background-color:#fedcba'>ab cd</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let span_node = document
            .node_ids()
            .find(|id| matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "decorated")))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();
        let span_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.node == span_node)
            .collect::<Vec<_>>();

        assert_eq!(span_boxes.len(), 2);
        assert_eq!(span_boxes[0].rect.origin.x, 3.0);
        assert_eq!(span_boxes[0].rect.size.width, 21.0);
        assert_eq!(span_boxes[0].border.used_widths(), [1.0, 0.0, 1.0, 1.0]);
        assert_eq!(span_boxes[1].rect.origin.x, 0.0);
        assert_eq!(span_boxes[1].rect.size.width, 22.0);
        assert_eq!(span_boxes[1].border.used_widths(), [1.0, 2.0, 1.0, 0.0]);
        assert_eq!(layout.text[0].rect.origin.x, 8.0);
        assert_eq!(layout.text[1].rect.origin.x, 0.0);
        assert!(layout.peak_inline_box_context_capacity_bytes > 0);
    }

    #[test]
    fn outline_does_not_change_inline_text_or_box_geometry() {
        let render = |outline: &str| {
            let document = parse(&format!(
                "<div id='parent' style='width:24px'><span id='target' style='background-color:#eeeeee;{outline}'>ab cd</span></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(24.0, 100.0), &FixedMeasurer)
                    .unwrap();
            let target = node_with_id(&document, "target");
            let parent = node_with_id(&document, "parent");
            let target_boxes = layout
                .boxes
                .iter()
                .filter(|fragment| fragment.node == target)
                .map(|fragment| fragment.rect)
                .collect::<Vec<_>>();
            let parent_box = layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == parent)
                .unwrap()
                .rect;
            let text_rects = layout
                .text
                .iter()
                .map(|fragment| fragment.rect)
                .collect::<Vec<_>>();
            let target_outlines = layout
                .boxes
                .iter()
                .filter(|fragment| fragment.node == target)
                .map(|fragment| fragment.outline.is_painted())
                .collect::<Vec<_>>();
            (
                layout,
                target_boxes,
                parent_box,
                text_rects,
                target_outlines,
            )
        };

        let (plain, plain_boxes, plain_parent, plain_text, _) = render("");
        let (outlined, outlined_boxes, outlined_parent, outlined_text, outlined_states) =
            render("outline:2px solid red;outline-offset:3px;");

        assert_eq!(logical_lines(&plain), logical_lines(&outlined));
        assert_eq!(plain_boxes, outlined_boxes);
        assert_eq!(plain_parent, outlined_parent);
        assert_eq!(plain_text, outlined_text);
        assert_eq!(outlined_boxes.len(), 2);
        assert_eq!(outlined_states, [true, true]);

        let document = parse(
            "<div id='parent' style='width:24px'><span id='target' style='outline:2px solid red'>ab cd</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(24.0, 100.0), &FixedMeasurer).unwrap();
        let target = node_with_id(&document, "target");
        let outline_only_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.node == target)
            .collect::<Vec<_>>();
        assert_eq!(outline_only_boxes.len(), 2);
        assert!(
            outline_only_boxes
                .iter()
                .all(|fragment| fragment.outline.is_painted())
        );
        assert_eq!(
            plain_text,
            layout
                .text
                .iter()
                .map(|fragment| fragment.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn inline_closing_edge_does_not_wrap_content_that_already_fits() {
        let document =
            parse("<span style='padding-right:8px;background-color:#fedcba'>aa bb</span>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(80.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["aabb"]);
        assert_eq!(layout.text.len(), 2);
        assert_eq!(layout.text[0].rect.origin.y, layout.text[1].rect.origin.y);
        assert!(layout.text[1].rect.origin.x > layout.text[0].rect.origin.x);
        let decorated_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.background == acro_style::Color::rgb(254, 220, 186))
            .collect::<Vec<_>>();
        assert_eq!(decorated_boxes.len(), 1);
        assert!(decorated_boxes[0].rect.origin.x + decorated_boxes[0].rect.size.width <= 80.0);
    }

    #[test]
    fn inline_closing_edge_replans_the_last_text_line() {
        let document = parse(
            "<span id='padded' style='padding-right:12px;background-color:#fedcba'>aa bb</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let span_node = document
            .node_ids()
            .find(|&id| matches!(document.node(id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "padded")))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();
        let span_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.node == span_node)
            .collect::<Vec<_>>();

        assert_eq!(logical_lines(&layout), ["aa", "bb"]);
        assert_eq!(span_boxes.len(), 2);
        assert_eq!(span_boxes[0].rect.size.width, 16.0);
        assert_eq!(span_boxes[1].rect.size.width, 28.0);
        assert!(span_boxes[1].rect.origin.x + span_boxes[1].rect.size.width <= 40.0);
    }

    #[test]
    fn nested_inline_closing_edges_are_reserved_once_on_the_final_fragment() {
        let document = parse(
            "<span id='outer' style='padding-right:8px;background-color:#fedcba'><em id='inner' style='padding-right:8px;background-color:#abcdef'>aa bb</em></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&id| matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target)))
                .unwrap()
        };
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();
        let fragments_for = |node| {
            layout
                .boxes
                .iter()
                .filter(|fragment| fragment.node == node)
                .collect::<Vec<_>>()
        };
        let outer = fragments_for(node_for("outer"));
        let inner = fragments_for(node_for("inner"));

        assert_eq!(logical_lines(&layout), ["aa", "bb"]);
        assert_eq!(outer.len(), 2);
        assert_eq!(inner.len(), 2);
        assert_eq!(inner[1].rect.size.width, 24.0);
        assert_eq!(outer[1].rect.size.width, 32.0);
        assert!(outer[1].rect.origin.x + outer[1].rect.size.width <= 40.0);
    }

    #[test]
    fn inline_closing_edge_preserves_bidi_shaped_text_ranges() {
        let source = "אבג Cafe\u{301}";
        let document = parse(&format!(
            "<span style='padding-right:16px;background-color:#fedcba'>{source}</span>"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(64.0, 100.0),
            &ShapingMeasurer::default(),
        )
        .unwrap();
        let fragments = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                let shaped = layout
                    .text_sources
                    .shaped_text(fragment.shaped_text.unwrap())
                    .unwrap();
                (
                    source[start..end].to_owned(),
                    fragment.range,
                    shaped.runs[0].direction,
                    shaped,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(logical_lines(&layout), ["אבג", "Cafe\u{301}"]);
        assert_source_ranges_cover_non_whitespace(
            source,
            &fragments
                .iter()
                .map(|(_, range, _, _)| *range)
                .collect::<Vec<_>>(),
        );
        assert!(fragments.iter().any(|(text, _, direction, _)| {
            text == "אבג" && *direction == TextDirection::RightToLeft
        }));
        let shaped_word = fragments
            .iter()
            .find(|(text, _, _direction, _)| text == "Cafe\u{301}")
            .unwrap();
        assert_eq!(shaped_word.2, TextDirection::LeftToRight);
        assert_eq!(
            shaped_word.3.runs[0].glyphs.last().unwrap().cluster,
            TextRange { start: 3, len: 3 }
        );
        assert!(fragments.iter().any(|(text, _, direction, _)| {
            text == "Cafe\u{301}" && *direction == TextDirection::LeftToRight
        }));
    }

    #[test]
    fn inline_closing_edge_lookahead_checks_siblings_not_yet_on_the_event_stack() {
        let document = parse(
            "<span style='padding-right:12px;background-color:#fedcba'>aa bb<!--first--> <!--second-->c</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(48.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["aabb", "c"]);
        assert_eq!(layout.text[0].rect.origin.y, layout.text[1].rect.origin.y);
        assert!(layout.text[2].rect.origin.y > layout.text[1].rect.origin.y);
        assert!(layout.content_size.width <= 48.0);
    }

    #[test]
    fn inline_closing_edge_lookahead_skips_trailing_collapsible_whitespace() {
        let document = parse(
            "<span style='padding-right:12px;background-color:#fedcba'>aa <em>bb</em> </span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["aa", "bb"]);
        assert!(layout.content_size.width <= 40.0);
    }

    #[test]
    fn inline_closing_edge_lookahead_skips_whitespace_only_nested_subtrees() {
        let document = parse(
            "<span style='padding-right:12px;background-color:#fedcba'>aa bb<em> </em><strong>\n </strong><i></i><b style='display:none'>hidden</b></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["aa", "bb"]);
        assert!(layout.content_size.width <= 40.0);
    }

    #[test]
    fn inline_closing_edge_lookahead_keeps_visible_nested_subtrees() {
        let document = parse(
            "<span style='padding-right:12px;background-color:#fedcba'>aa <em>bb</em></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["aa", "bb"]);
        assert!(layout.content_size.width <= 40.0);
    }

    #[test]
    fn inline_image_near_a_closing_edge_moves_to_the_next_line() {
        let document = parse(
            "<span style='padding-right:10px;background-color:#fedcba'>x<img width='8' height='8'> </span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(24.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.images.len(), 1);
        assert!(layout.images[0].rect.origin.y > layout.text[0].rect.origin.y);
        assert!(layout.images[0].rect.origin.x + layout.images[0].rect.size.width + 10.0 <= 24.0);
        assert!(layout.content_size.width <= 24.0);
    }

    #[test]
    fn inline_closing_edge_keeps_zero_width_unbreakable_progress() {
        let document = parse("<span style='padding-right:8px'>longtoken</span>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(0.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(logical_lines(&layout), ["longtoken"]);
        assert!(layout.content_size.width.is_finite());
        assert!(layout.content_size.height.is_finite());
    }

    #[test]
    fn inline_box_start_edge_moves_before_an_unfittable_first_word() {
        let document = parse(
            "x<span id='padded' style='padding-left:30px;background-color:#fedcba'>ab cd</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let span_node = document
            .node_ids()
            .find(|id| matches!(document.node(*id).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "padded")))
            .unwrap();
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();
        let span_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.node == span_node)
            .collect::<Vec<_>>();

        assert_eq!(span_boxes.len(), 2);
        assert_eq!(
            layout.text[0].rect.origin,
            acro_geometry::Point::new(0.0, 0.0)
        );
        assert_eq!(
            layout.text[1].rect.origin,
            acro_geometry::Point::new(30.0, 16.0)
        );
        assert_eq!(
            span_boxes[0].rect.origin,
            acro_geometry::Point::new(0.0, 16.0)
        );
        assert_eq!(span_boxes[0].rect.size.width, 46.0);
        assert_eq!(
            span_boxes[1].rect.origin,
            acro_geometry::Point::new(0.0, 32.0)
        );
        assert_eq!(span_boxes[1].rect.size.width, 16.0);
    }

    #[test]
    fn block_min_max_sizes_bound_boxes_and_keep_visible_overflow_in_page_extent() {
        let document = parse(include_str!("../../../tests/fixtures/block-minmax.html")).unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let box_for = |id: &str| {
            let node = document
                .node_ids()
                .find(|&node_id| {
                    matches!(document.node(node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
                })
                .unwrap();
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let minimum = box_for("minimum");
        let height_priority = box_for("height-priority");
        let limited = box_for("limited");
        let overflow_child = box_for("overflow-child");
        let following = box_for("following");
        let fixed_height = box_for("fixed-height");
        let fixed_child = box_for("fixed-child");
        let after_fixed = box_for("after-fixed");

        assert_eq!(minimum.rect.size, Size::new(120.0, 30.0));
        assert_eq!(height_priority.rect.size.height, 50.0);
        assert_eq!(limited.rect.size, Size::new(40.0, 8.0));
        assert_eq!(overflow_child.rect.size, Size::new(20.0, 20.0));
        assert_eq!(overflow_child.rect.origin.y, limited.rect.origin.y);
        assert_eq!(following.rect.origin.y, limited.rect.origin.y + 8.0);
        assert_eq!(fixed_height.rect.size.height, 8.0);
        assert_eq!(fixed_child.rect.size.height, 20.0);
        assert_eq!(after_fixed.rect.origin.y, fixed_height.rect.origin.y + 8.0);
        assert_eq!(layout.content_size.height, fixed_child.rect.origin.y + 20.0);
        assert_eq!(layout.content_size.width, 120.0);
    }

    #[test]
    fn overflow_hidden_clips_to_the_padding_box_and_excludes_overflow_from_page_extent() {
        let document = parse(
            "<div id='clip' style='width:20px;height:16px;padding:2px;border-style:solid;border-width:1px;overflow:hidden'><div id='child' style='width:100px;height:60px'></div></div><div id='after' style='height:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let clip_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "clip"))
            .unwrap();
        let child_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "child"))
            .unwrap();
        let context = layout.clip_contexts.first().unwrap();
        let border = clip_box.border.used_widths();

        assert_eq!(
            context.shape.rect,
            Rect::new(
                clip_box.rect.origin.x + border[3],
                clip_box.rect.origin.y + border[0],
                clip_box.rect.size.width - border[1] - border[3],
                clip_box.rect.size.height - border[0] - border[2],
            )
        );
        assert!(context.end_order > context.start_order);
        assert!(
            child_box.rect.origin.y + child_box.rect.size.height
                > context.shape.rect.origin.y + context.shape.rect.size.height
        );
        assert!(layout.content_size.height < child_box.rect.origin.y + child_box.rect.size.height);
        assert_eq!(layout.memory_stats().clip_context_count, 1);
        assert!(layout.peak_clip_stack_capacity_bytes > 0);
        assert_eq!(
            layout.memory_stats().peak_clip_stack_capacity_bytes,
            layout.peak_clip_stack_capacity_bytes
        );
    }

    #[test]
    fn overflow_auto_and_scroll_clip_to_the_padding_box_and_bound_page_extent() {
        for overflow in ["auto", "scroll"] {
            let document = parse(&format!(
                "<div id='scroll' style='width:20px;height:16px;padding:2px;border-style:solid;border-width:1px;border-radius:8px;overflow:{overflow}'><div id='child' style='width:100px;height:60px'></div></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer)
                    .unwrap();
            let scroll_box = layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "scroll"))
                .unwrap();
            let child_box = layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "child"))
                .unwrap();
            let context = layout.clip_contexts.first().unwrap();
            let border = scroll_box.border.used_widths();

            assert_eq!(context.axes, ClipAxes::BOTH, "overflow:{overflow}");
            assert!(context.rounded, "overflow:{overflow}");
            assert_eq!(
                context.shape.rect,
                Rect::new(
                    scroll_box.rect.origin.x + border[3],
                    scroll_box.rect.origin.y + border[0],
                    scroll_box.rect.size.width - border[1] - border[3],
                    scroll_box.rect.size.height - border[0] - border[2],
                ),
                "overflow:{overflow}"
            );
            assert!(
                child_box.rect.origin.y + child_box.rect.size.height
                    > context.shape.rect.origin.y + context.shape.rect.size.height,
                "overflow:{overflow}"
            );
            assert!(
                layout.content_size.height < child_box.rect.origin.y + child_box.rect.size.height,
                "overflow:{overflow}"
            );
        }
    }

    #[test]
    fn block_scroll_ports_report_finite_flow_ranges_for_auto_and_scroll() {
        let document = parse(
            "<div id='auto-overflow' style='height:16px;overflow-y:auto'><div style='height:60px'></div></div><div id='scroll-empty' style='height:16px;overflow-y:scroll'></div><div id='auto-fit' style='height:16px;overflow-y:auto'><div style='height:8px'></div></div><div id='auto-auto-height' style='overflow-y:auto'><div style='height:60px'></div></div><div id='outer' style='height:40px;overflow-y:auto'><div id='inner' style='height:16px;overflow-y:auto'><div style='height:60px'></div></div></div><div id='flex' style='display:flex;height:16px;overflow-y:scroll'><div style='height:60px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();

        let port_for = |id: &str| {
            let node = node_with_id(&document, id);
            layout
                .block_scroll_ports
                .iter()
                .find(|port| port.node == node)
                .unwrap_or_else(|| panic!("missing block scrollport {id}"))
        };
        let auto_overflow = port_for("auto-overflow");
        assert_eq!(auto_overflow.content_height, 60.0);
        assert_eq!(auto_overflow.used_content_height, 16.0);
        assert_eq!(auto_overflow.max_scroll_y, 44.0);
        assert!(auto_overflow.viewport_rect.size.height > 0.0);

        let scroll_empty = port_for("scroll-empty");
        assert_eq!(scroll_empty.max_scroll_y, 0.0);
        assert_eq!(scroll_empty.content_height, 0.0);
        assert_eq!(scroll_empty.used_content_height, 16.0);

        let auto_fit = port_for("auto-fit");
        assert_eq!(auto_fit.max_scroll_y, 0.0);
        assert_eq!(auto_fit.content_height, 8.0);
        assert_eq!(auto_fit.used_content_height, 16.0);

        let auto_auto_height = port_for("auto-auto-height");
        assert_eq!(auto_auto_height.max_scroll_y, 0.0);
        assert_eq!(auto_auto_height.content_height, 60.0);
        assert_eq!(auto_auto_height.used_content_height, 60.0);

        let outer = port_for("outer");
        let inner = port_for("inner");
        assert!(outer.start_order < inner.start_order);
        assert_eq!(outer.max_scroll_y, 0.0);
        assert_eq!(inner.max_scroll_y, 44.0);

        let flex = node_with_id(&document, "flex");
        assert!(
            !layout
                .block_scroll_ports
                .iter()
                .any(|port| port.node == flex)
        );
        for port in &layout.block_scroll_ports {
            assert!(port.max_scroll_y.is_finite());
            assert!(port.max_scroll_x.is_finite());
            assert!(port.content_width.is_finite());
            assert!(port.used_content_width.is_finite());
            assert!(port.viewport_rect.origin.x.is_finite());
            assert!(port.viewport_rect.origin.y.is_finite());
            assert!(port.viewport_rect.size.width.is_finite());
            assert!(port.viewport_rect.size.height.is_finite());
            let context = &layout.clip_contexts[port.clip_context_id];
            assert_eq!(context.source_box_index, port.source_box_index);
            assert_eq!(context.start_order, port.start_order);
            assert_eq!(context.end_order, port.end_order);
            assert_eq!(context.shape.rect, port.viewport_rect);
        }
        let stats = layout.memory_stats();
        assert_eq!(stats.block_scroll_port_count, 6);
        assert_eq!(
            stats.block_scroll_port_capacity_bytes,
            layout
                .block_scroll_ports
                .capacity()
                .saturating_mul(std::mem::size_of::<super::BlockScrollPort>())
        );
        assert!(stats.retained_bytes() >= stats.block_scroll_port_capacity_bytes);
    }

    #[test]
    fn block_scroll_ports_report_horizontal_ranges_from_normal_flow_geometry() {
        let document = parse(
            "<div id='word' style='width:20px;height:16px;overflow-x:auto;white-space:nowrap'>unbreakable</div><div id='child' style='width:20px;height:16px;overflow-x:scroll'><div style='width:80px;height:8px'></div></div><div id='fit' style='width:40px;height:16px;overflow-x:auto'>ok</div><div id='clip-owner' style='width:20px;height:16px;overflow-x:auto'><div style='width:20px;overflow-x:hidden'><div style='width:80px;height:8px'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let port_for = |id: &str| {
            let node = node_with_id(&document, id);
            layout
                .block_scroll_ports
                .iter()
                .find(|port| port.node == node)
                .unwrap_or_else(|| panic!("missing horizontal block scrollport {id}"))
        };

        let word = port_for("word");
        assert_eq!(word.used_content_width, 20.0);
        assert_eq!(word.content_width, 88.0);
        assert_eq!(word.max_scroll_x, 68.0);

        let child = port_for("child");
        assert_eq!(child.used_content_width, 20.0);
        assert_eq!(child.content_width, 80.0);
        assert_eq!(child.max_scroll_x, 60.0);

        let fit = port_for("fit");
        assert_eq!(fit.used_content_width, 40.0);
        assert_eq!(fit.max_scroll_x, 0.0);

        let clipped = port_for("clip-owner");
        assert_eq!(clipped.used_content_width, 20.0);
        assert_eq!(clipped.max_scroll_x, 0.0);
    }

    #[test]
    fn block_scroll_ports_reject_unrepresentable_horizontal_ranges() {
        let document = parse(
            "<div style='width:1px;height:16px;margin-left:2e38px;overflow-x:auto'><div id='wide' style='width:2e38px;height:8px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let wide = node_with_id(&document, "wide");
        assert_eq!(
            styles.get(wide).width,
            Some(LengthPercentage::Length(2.0e38))
        );

        assert!(matches!(
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer),
            Err(super::LayoutError::InvalidTextMetrics)
        ));
    }

    #[test]
    fn single_axis_overflow_clip_preserves_the_visible_axis_and_square_clip_edge() {
        let document = parse(
            "<div id='clip' style='width:20px;height:16px;overflow-x:clip;overflow-y:visible;border-radius:8px'><div id='child' style='width:100px;height:60px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 20.0), &FixedMeasurer).unwrap();
        let child = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "child"))
            .unwrap();
        let child_order = layout
            .paint_order
            .iter()
            .find(|item| {
                item.kind == PaintItemKind::Box
                    && layout.boxes[item.fragment_index].node == child.node
            })
            .unwrap()
            .node_order;
        let state = ClipContextCursor::new(&layout.clip_contexts).clip_for_order(child_order);
        let clip = state.clip.unwrap();
        let visible_child = clip.intersect_rect(child.rect).unwrap();

        assert_eq!(clip.axes, ClipAxes::X);
        assert!(!layout.clip_contexts[0].rounded);
        assert_eq!(
            visible_child.size.width,
            layout.clip_contexts[0].shape.rect.size.width
        );
        assert_eq!(visible_child.size.height, child.rect.size.height);
        assert!(layout.content_size.height >= child.rect.origin.y + child.rect.size.height);
        let near_square_corner = Point::new(
            layout.clip_contexts[0].shape.rect.origin.x + 0.1,
            layout.clip_contexts[0].shape.rect.origin.y + 0.1,
        );
        assert!(layout.clip_contexts[0].contains(near_square_corner));
        assert!(!layout.clip_contexts[0].shape.contains(near_square_corner));
    }

    #[test]
    fn single_axis_y_clip_keeps_horizontal_overflow_in_page_extent() {
        let document = parse(
            "<div id='clip' style='width:20px;height:16px;overflow-x:visible;overflow-y:clip'><div id='child' style='width:100px;height:60px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(20.0, 20.0), &FixedMeasurer).unwrap();
        let context = layout.clip_contexts.first().unwrap();
        let child = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "child"))
            .unwrap();
        let child_order = layout
            .paint_order
            .iter()
            .find(|item| {
                item.kind == PaintItemKind::Box
                    && layout.boxes[item.fragment_index].node == child.node
            })
            .unwrap()
            .node_order;
        let clip = ClipContextCursor::new(&layout.clip_contexts)
            .clip_for_order(child_order)
            .clip
            .unwrap();
        let visible_child = clip.intersect_rect(child.rect).unwrap();

        assert_eq!(clip.axes, ClipAxes::Y);
        assert_eq!(visible_child.size.width, child.rect.size.width);
        assert_eq!(visible_child.size.height, context.shape.rect.size.height);
        assert!(layout.content_size.width >= child.rect.origin.x + child.rect.size.width);
        assert!(
            layout.content_size.height
                <= context.shape.rect.origin.y + context.shape.rect.size.height
        );
    }

    #[test]
    fn propagated_root_and_body_overflow_do_not_clip_their_source_boxes() {
        for html in [
            "<html id='root' style='height:20px;overflow:hidden'><body><div id='child' style='height:80px'></div></body></html>",
            "<html><body id='body' style='height:20px;overflow:hidden'><div id='child' style='height:80px'></div></body></html>",
        ] {
            let document = parse(html).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer)
                    .unwrap();
            let child = layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, "child"))
                .unwrap();
            assert!(layout.clip_contexts.is_empty());
            assert!(layout.content_size.height >= child.rect.origin.y + child.rect.size.height);
        }
    }

    #[test]
    fn border_radius_reaches_overflow_clip_boxes_but_not_replaced_images() {
        let document = parse(
            "<div id='visible' style='width:20px;height:12px;background-color:red;border-radius:8px 4px 6px 2px'></div><div id='clip' style='width:20px;height:12px;overflow:hidden;border-radius:8px 4px 6px 2px;background-color:blue'></div><img id='image' style='width:20px;height:12px;border-radius:8px;border-style:solid;border-width:1px'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let radius_for = |target| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, target))
                .unwrap_or_else(|| panic!("missing box fragment for {target}"))
                .border_radii
        };

        assert_eq!(radius_for("visible"), circular_radii([8.0, 4.0, 6.0, 2.0]));
        assert_eq!(radius_for("clip"), circular_radii([8.0, 4.0, 6.0, 2.0]));
        assert_eq!(radius_for("image"), circular_radii([0.0; 4]));

        let clip_context = layout.clip_contexts.first().unwrap();
        assert_eq!(clip_context.shape.top_left.x, 8.0);
        assert_eq!(clip_context.shape.top_left.y, 8.0);
        assert_eq!(clip_context.shape.top_right.x, 4.0);
        assert_eq!(clip_context.shape.bottom_right.x, 6.0);
        assert_eq!(clip_context.shape.bottom_left.x, 2.0);
    }

    #[test]
    fn elliptical_percentage_radii_use_the_final_border_box_axes() {
        let document = parse(
            "<div id='clip' style='box-sizing:border-box;width:100px;height:40px;border-style:solid;border-width:2px;overflow:hidden;border-radius:50% 25% / 25% 50%'><span>content</span></div><div id='single' style='width:100px;height:40px;border-radius:50%'></div><div id='longhand' style='width:100px;height:40px;border-top-left-radius:25% 50%;border-bottom-right-radius:25%'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let node = node_with_id(&document, "clip");
        let (box_index, fragment) = layout
            .boxes
            .iter()
            .enumerate()
            .find(|(_, fragment)| fragment.node == node)
            .unwrap();
        let expected = [
            CornerRadius::new(50.0, 10.0),
            CornerRadius::new(25.0, 20.0),
            CornerRadius::new(50.0, 10.0),
            CornerRadius::new(25.0, 20.0),
        ];

        assert_eq!(fragment.rect.size, Size::new(100.0, 40.0));
        assert_eq!(fragment.border_radii, expected);
        let clip = layout
            .clip_contexts
            .iter()
            .find(|context| context.source_box_index == u32::try_from(box_index).unwrap())
            .unwrap();
        assert_eq!(clip.shape.top_left, CornerRadius::new(48.0, 8.0));
        assert_eq!(clip.shape.top_right, CornerRadius::new(23.0, 18.0));
        assert_eq!(clip.shape.bottom_right, CornerRadius::new(48.0, 8.0));
        assert_eq!(clip.shape.bottom_left, CornerRadius::new(23.0, 18.0));

        let radii_for = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
                .border_radii
        };
        assert_eq!(radii_for("single"), [CornerRadius::new(50.0, 20.0); 4]);
        assert_eq!(
            radii_for("longhand"),
            [
                CornerRadius::new(25.0, 20.0),
                CornerRadius::default(),
                CornerRadius::new(25.0, 10.0),
                CornerRadius::default(),
            ]
        );
    }

    #[test]
    fn font_relative_border_radii_reach_layout_and_rounded_hit_geometry() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><div id='clip' style='width:320px;height:240px;font-size:10px;overflow:hidden;border-radius:1em 2rem / 3rem 4em'><div style='height:300px'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let target = node_with_id(&document, "clip");
        let layout =
            layout_document(&document, &styles, Size::new(400.0, 300.0), &FixedMeasurer).unwrap();
        let (box_index, fragment) = layout
            .boxes
            .iter()
            .enumerate()
            .find(|(_, fragment)| fragment.node == target)
            .unwrap();
        let clip = layout
            .clip_contexts
            .iter()
            .find(|context| context.source_box_index == u32::try_from(box_index).unwrap())
            .unwrap();

        assert_eq!(fragment.rect.size, Size::new(320.0, 240.0));
        assert_eq!(
            fragment.border_radii,
            [
                CornerRadius::new(10.0, 60.0),
                CornerRadius::new(40.0, 40.0),
                CornerRadius::new(10.0, 60.0),
                CornerRadius::new(40.0, 40.0),
            ]
        );
        assert_eq!(clip.shape.top_left, CornerRadius::new(10.0, 60.0));
        assert!(!clip.contains(Point::new(
            fragment.rect.origin.x + 0.1,
            fragment.rect.origin.y + 0.1,
        )));
        assert!(clip.contains(Point::new(
            fragment.rect.origin.x + 8.0,
            fragment.rect.origin.y + 50.0,
        )));
    }

    #[test]
    fn relative_border_radius_calculations_reach_layout_and_rounded_hit_geometry() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><div id='clip' style='width:120px;height:80px;border-radius:calc(1em + 2px) calc(2rem + 4px) / calc(1rem + 5px) calc(1em + 6px);font-size:10px;overflow:hidden'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let target = node_with_id(&document, "clip");
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 160.0), &FixedMeasurer).unwrap();
        let (box_index, fragment) = layout
            .boxes
            .iter()
            .enumerate()
            .find(|(_, fragment)| fragment.node == target)
            .unwrap();
        let clip = layout
            .clip_contexts
            .iter()
            .find(|context| context.source_box_index == u32::try_from(box_index).unwrap())
            .unwrap();

        assert_eq!(fragment.rect.size, Size::new(120.0, 80.0));
        assert_eq!(
            fragment.border_radii,
            [
                CornerRadius::new(12.0, 25.0),
                CornerRadius::new(44.0, 16.0),
                CornerRadius::new(12.0, 25.0),
                CornerRadius::new(44.0, 16.0),
            ]
        );
        assert_eq!(clip.shape.top_left, CornerRadius::new(12.0, 25.0));
        assert!(!clip.contains(Point::new(
            fragment.rect.origin.x + 0.1,
            fragment.rect.origin.y + 0.1,
        )));
        assert!(clip.contains(Point::new(
            fragment.rect.origin.x + 10.0,
            fragment.rect.origin.y + 20.0,
        )));
    }

    #[test]
    fn nested_rounded_overflow_clips_keep_their_parent_chain_and_padding_radii() {
        let document = parse(
            "<div id='outer' style='width:80px;height:60px;padding:4px;border-style:solid;border-width:2px;overflow:hidden;border-radius:18px'><div id='inner' style='width:40px;height:30px;padding:2px;border-style:solid;border-width:1px;overflow:clip;border-radius:9px'><span>content</span></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let outer_index = layout
            .clip_contexts
            .iter()
            .position(|context| context.depth == 1)
            .unwrap();
        let inner_index = layout
            .clip_contexts
            .iter()
            .position(|context| context.depth == 2)
            .unwrap();
        let outer = layout.clip_contexts[outer_index];
        let inner = layout.clip_contexts[inner_index];

        assert_eq!(outer.parent_clip, None);
        assert_eq!(inner.parent_clip, Some(outer_index));
        assert_eq!(outer.shape.top_left.x, 16.0);
        assert_eq!(outer.shape.top_left.y, 16.0);
        assert_eq!(inner.shape.top_left.x, 8.0);
        assert_eq!(inner.shape.top_left.y, 8.0);
    }

    #[test]
    fn rounded_overflow_clip_depth_fails_at_its_explicit_bound() {
        let mut html = String::new();
        for _ in 0..=MAX_CLIP_CONTEXT_DEPTH {
            html.push_str(
                "<div style='width:100px;height:100px;overflow:hidden;border-radius:4px'>",
            );
        }
        html.push_str("content");
        for _ in 0..=MAX_CLIP_CONTEXT_DEPTH {
            html.push_str("</div>");
        }
        let document = parse(&html).unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer)
                .unwrap_err(),
            LayoutError::ClipContextDepthExceeded
        );
    }

    #[test]
    fn wrapped_inline_radius_only_curves_the_outer_start_and_end_corners() {
        let document = parse(
            "<div style='width:40px'><span id='wrapped' style='background-color:red;border-radius:6px'>alpha beta gamma</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let node = node_with_id(&document, "wrapped");
        let fragments: Vec<_> = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.node == node)
            .collect();

        assert_eq!(fragments.len(), 3);
        assert_eq!(
            fragments[0].border_radius_corners,
            CornerMask::new(true, false, false, true)
        );
        assert_eq!(fragments[1].border_radius_corners, CornerMask::NONE);
        assert_eq!(
            fragments[2].border_radius_corners,
            CornerMask::new(false, true, true, false)
        );
        assert!(
            fragments
                .iter()
                .all(|fragment| fragment.border_radii == circular_radii([6.0; 4]))
        );
    }

    #[test]
    fn overflow_hidden_clips_single_line_flex_contents() {
        let document = parse(
            "<div id='clip' style='display:flex;width:20px;height:16px;overflow:hidden'><div id='child' style='width:100px;height:60px;flex-shrink:0'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let clip = layout.clip_contexts.first().unwrap();
        let child = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id(&document, "child"))
            .unwrap();

        assert_eq!(clip.shape.rect.size, Size::new(20.0, 16.0));
        assert!(child.rect.size.width > clip.shape.rect.size.width);
        assert!(child.rect.size.height > clip.shape.rect.size.height);
        assert!(layout.content_size.height <= 16.0);
    }

    #[test]
    fn table_overflow_hidden_is_outside_the_supported_clip_subset() {
        let document =
            parse("<table style='overflow:hidden'><tr><td>cell content</td></tr></table>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();

        assert!(layout.clip_contexts.is_empty());
    }

    #[test]
    fn overflow_clip_clips_without_establishing_margin_collapse_boundaries() {
        let document = parse(
            "<div id='clip' style='overflow:clip'><div id='child' style='height:10px;margin-top:20px;margin-bottom:30px'></div></div><div id='after' style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let box_for = |id| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node_with_id(&document, id))
                .unwrap()
        };
        let clip = box_for("clip");
        let child = box_for("child");
        let after = box_for("after");

        assert_eq!(layout.clip_contexts.len(), 1);
        assert_eq!(clip.rect.size.height, 10.0);
        assert_eq!(child.rect.origin.y, 20.0);
        assert_eq!(after.rect.origin.y, 60.0);
        assert_eq!(layout.content_size.height, 70.0);
    }

    #[test]
    fn block_percentage_width_min_max_and_explicit_auto_use_containing_content_width() {
        let document = parse(
            "<div id='parent' style='width:200px;padding:10px;border-style:solid;border-width:2px'><div id='bounded' style='width:50%;min-width:60%;max-width:70%;height:10px;padding:5px;border-style:solid;border-width:1px'></div><div id='auto' style='width:120px;width:auto;height:4px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(400.0, 120.0), &FixedMeasurer).unwrap();
        let box_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let parent = box_for("parent");
        let bounded = box_for("bounded");
        let auto = box_for("auto");

        assert_eq!(parent.rect.size.width, 224.0);
        assert_eq!(bounded.rect.origin.x, 12.0);
        assert_eq!(bounded.rect.size.width, 132.0);
        assert_eq!(auto.rect.origin.x, 12.0);
        assert_eq!(auto.rect.size.width, 200.0);
    }

    #[test]
    fn replaced_percentage_constraints_and_explicit_auto_respect_intrinsic_sizing() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:percent-width.jpg",
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<div style='width:200px'><img id='percent' src='memory:percent-width.jpg' width='8' height='8' style='width:25%;min-width:30%;max-width:40%;height:auto'><img id='auto' src='memory:percent-width.jpg' width='8' height='8' style='width:auto;height:auto'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(400.0, 120.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let image_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            layout
                .images
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };

        assert_eq!(image_for("percent").rect.size, Size::new(60.0, 30.0));
        assert_eq!(image_for("auto").rect.size, Size::new(32.0, 16.0));
    }

    #[test]
    fn nonzero_min_height_allows_top_but_separates_bottom_margin_edges() {
        let document = parse(include_str!(
            "../../../tests/fixtures/minheight-margin.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let box_for = |id: &str| {
            let node = document
                .node_ids()
                .find(|&node_id| {
                    matches!(document.node(node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
                })
                .unwrap();
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let top_parent = box_for("top-parent");
        let top_child = box_for("top-child");
        let bottom_parent = box_for("bottom-parent");
        let bottom_child = box_for("bottom-child");
        let following = box_for("following");

        assert_eq!(top_parent.rect.origin.y, 20.0);
        assert_eq!(top_child.rect.origin.y, top_parent.rect.origin.y);
        assert_eq!(top_parent.rect.size.height, 10.0);
        assert_eq!(bottom_parent.rect.size.height, 25.0);
        assert_eq!(
            bottom_child.rect.origin.y + bottom_child.rect.size.height,
            bottom_parent.rect.origin.y + 5.0
        );
        assert_eq!(
            following.rect.origin.y,
            bottom_parent.rect.origin.y + bottom_parent.rect.size.height
        );
    }

    #[test]
    fn adjacent_block_margins_collapse_and_inline_content_separates_them() {
        let measurer = FixedMeasurer;
        for (bottom, top, expected_gap) in [
            (20, 30, 30.0),
            (20, -5, 15.0),
            (-5, 20, 15.0),
            (-10, -20, -20.0),
        ] {
            let source = format!(
                "<div style='height:10px;margin-bottom:{bottom}px'></div><div style='height:10px;margin-top:{top}px'></div>"
            );
            let document = parse(&source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
            let div_boxes = layout
                .boxes
                .iter()
                .filter(|fragment| {
                    matches!(document.node(fragment.node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if &*element.tag_name == "div")
                })
                .collect::<Vec<_>>();
            assert_eq!(div_boxes.len(), 2);
            assert_eq!(div_boxes[0].rect.origin.y, 0.0);
            let actual_gap = div_boxes[1].rect.origin.y
                - (div_boxes[0].rect.origin.y + div_boxes[0].rect.size.height);
            assert_eq!(actual_gap, expected_gap);
            assert_eq!(div_boxes[1].rect.origin.y, 10.0 + expected_gap);
        }

        let document = parse(
            "<div style='height:10px;margin-bottom:20px'></div><span>middle</span><div style='height:10px;margin-top:30px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 2);
        assert_eq!(div_boxes[1].rect.origin.y, 76.0);

        let document = parse(
            "<div style='height:10px;margin-bottom:20px'></div>\n  <div style='height:10px;margin-top:30px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 2);
        assert_eq!(div_boxes[1].rect.origin.y, 40.0);

        let document = parse(
            "<div style='height:10px;margin-bottom:20px'></div><span></span><div style='height:10px;margin-top:30px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 2);
        assert_eq!(div_boxes[1].rect.origin.y, 40.0);
    }

    #[test]
    fn parent_child_top_margins_collapse_only_when_adjoining() {
        let measurer = FixedMeasurer;

        let document = parse(
            "<div style='margin-top:20px'><div style='height:10px;margin-top:30px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 2);
        assert_eq!(div_boxes[0].rect.origin.y, 30.0);
        assert_eq!(div_boxes[1].rect.origin.y, 30.0);
        assert_eq!(div_boxes[0].rect.size.height, 10.0);

        let document = parse(
            "<div style='margin-top:20px;padding-top:4px'><div style='height:10px;margin-top:30px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 2);
        assert_eq!(div_boxes[0].rect.origin.y, 20.0);
        assert_eq!(div_boxes[1].rect.origin.y, 54.0);

        let document = parse(
            "<div style='margin-top:20px'><span>before</span><div style='height:10px;margin-top:30px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let parent = layout
            .boxes
            .iter()
            .find(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
                    && fragment.rect.origin.y == 20.0
            })
            .unwrap();
        let child = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .max_by(|first, second| first.rect.origin.y.total_cmp(&second.rect.origin.y))
            .unwrap();
        assert_eq!(child.rect.origin.y, parent.rect.origin.y + 46.0);

        let document = parse(
            "<div style='margin-top:20px;border-style:solid;border-width:2px 0 0'><div style='height:10px;margin-top:30px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes[0].rect.origin.y, 20.0);
        assert_eq!(div_boxes[1].rect.origin.y, 52.0);
    }

    #[test]
    fn overflow_hidden_establishes_margin_collapse_boundaries() {
        let measurer = FixedMeasurer;
        let document = parse(
            "<div style='overflow:hidden'><div style='height:10px;margin-top:20px;margin-bottom:30px'></div></div><div style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();

        assert_eq!(div_boxes.len(), 3);
        assert_eq!(div_boxes[0].rect.size.height, 60.0);
        assert_eq!(div_boxes[1].rect.origin.y, 20.0);
        assert_eq!(div_boxes[2].rect.origin.y, 65.0);
    }

    #[test]
    fn overflow_auto_and_scroll_establish_margin_collapse_boundaries() {
        let measurer = FixedMeasurer;
        for overflow in ["auto", "scroll"] {
            let document = parse(&format!(
                "<div style='overflow:{overflow}'><div style='height:10px;margin-top:20px;margin-bottom:30px'></div></div><div style='height:10px;margin-top:5px'></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
            let div_boxes = layout
                .boxes
                .iter()
                .filter(|fragment| {
                    matches!(document.node(fragment.node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if &*element.tag_name == "div")
                })
                .collect::<Vec<_>>();

            assert_eq!(div_boxes.len(), 3, "overflow:{overflow}");
            assert_eq!(div_boxes[0].rect.size.height, 60.0, "overflow:{overflow}");
            assert_eq!(div_boxes[1].rect.origin.y, 20.0, "overflow:{overflow}");
            assert_eq!(div_boxes[2].rect.origin.y, 65.0, "overflow:{overflow}");
        }
    }

    #[test]
    fn parent_bottom_margin_collapses_with_its_last_block_child() {
        let measurer = FixedMeasurer;
        let document = parse(
            "<div style='margin-bottom:20px'><div style='height:10px;margin-bottom:30px'></div></div><div style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 3);
        assert_eq!(div_boxes[0].rect.size.height, 10.0);
        assert_eq!(div_boxes[2].rect.origin.y, 40.0);

        let document = parse(
            "<div style='margin-bottom:20px;padding-bottom:4px'><div style='height:10px;margin-bottom:30px'></div></div><div style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 3);
        assert_eq!(div_boxes[0].rect.size.height, 44.0);
        assert_eq!(div_boxes[2].rect.origin.y, 64.0);

        let document = parse(
            "<div style='height:10px;margin-bottom:20px;border-style:solid;border-width:0 0 3px'></div><div style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes[0].rect.size.height, 13.0);
        assert_eq!(div_boxes[1].rect.origin.y, 33.0);
    }

    #[test]
    fn empty_block_margins_collapse_through_nested_margin_chains() {
        let measurer = FixedMeasurer;
        let document = parse(
            "<div style='height:10px;margin-bottom:20px'></div><div style='margin-top:-10px;margin-bottom:-15px'></div><div style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 3);
        assert_eq!(div_boxes[1].rect.origin.y, 20.0);
        assert_eq!(div_boxes[2].rect.origin.y, 15.0);

        let document = parse(
            "<div style='margin-top:20px;margin-bottom:5px'><div style='margin-top:-10px;margin-bottom:-15px'></div></div><div style='height:10px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes.len(), 3);
        assert_eq!(div_boxes[0].rect.origin.y, 5.0);
        assert_eq!(div_boxes[1].rect.origin.y, 5.0);
        assert_eq!(div_boxes[2].rect.origin.y, 5.0);

        let document = parse(
            "<div style='margin-top:20px;margin-bottom:30px;border-style:solid;border-width:2px 0 4px'></div><div style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &measurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();
        assert_eq!(div_boxes[0].rect.origin.y, 20.0);
        assert_eq!(div_boxes[0].rect.size.height, 6.0);
        assert_eq!(div_boxes[1].rect.origin.y, 56.0);
    }

    #[test]
    fn margin_struts_preserve_extrema_across_a_chain() {
        let margins = [20.0, -10.0, -15.0, 5.0];
        let collapsed = margins
            .into_iter()
            .fold(MarginStrut::default(), |strut, margin| {
                strut.merge(MarginStrut::from_margin(margin))
            });

        assert_eq!(
            collapsed,
            MarginStrut {
                positive: 20.0,
                negative: -15.0
            }
        );
        assert_eq!(collapsed.resolve(), 5.0);
    }

    #[test]
    fn root_element_margins_do_not_collapse_with_children() {
        let document = parse(
            "<html style='margin-top:20px'><body style='margin-top:30px'><div style='height:10px'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let box_for = |tag_name: &str| {
            layout
                .boxes
                .iter()
                .find(|fragment| {
                    matches!(document.node(fragment.node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if &*element.tag_name == tag_name)
                })
                .unwrap()
        };

        assert_eq!(box_for("html").rect.origin.y, 20.0);
        assert_eq!(box_for("body").rect.origin.y, 50.0);
        assert_eq!(box_for("div").rect.origin.y, 50.0);
    }

    #[test]
    fn rem_spacing_reaches_root_and_descendant_box_geometry() {
        let document = parse(
            "<html id='root' style='font-size:2rem;margin-top:1rem;padding:1rem'><body id='body' style='margin:0;margin-top:1rem'><div id='child' style='width:40px;height:10px;margin-left:1rem;padding:2rem'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 300.0), &FixedMeasurer).unwrap();
        let box_for = |id: &str| {
            layout
                .boxes
                .iter()
                .find(|fragment| {
                    matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| {
                        attribute.name.eq_ignore_ascii_case("id") && &*attribute.value == id
                    }))
                })
                .unwrap()
        };

        assert_eq!(box_for("root").rect.origin.y, 32.0);
        assert_eq!(box_for("body").rect.origin.y, 96.0);
        assert_eq!(box_for("child").rect.origin.x, 64.0);
        assert_eq!(box_for("child").rect.size, Size::new(168.0, 138.0));
    }

    #[test]
    fn em_spacing_reaches_root_and_descendant_box_geometry() {
        let document = parse(
            "<html id='root' style='font-size:2rem;margin-top:1em;padding:1em'><body id='body' style='margin:0;margin-top:1em'><div id='child' style='font-size:1.5em;width:40px;height:10px;margin-left:1em;padding:1em'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 300.0), &FixedMeasurer).unwrap();
        let box_for = |id: &str| {
            layout
                .boxes
                .iter()
                .find(|fragment| {
                    matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| {
                        attribute.name.eq_ignore_ascii_case("id") && &*attribute.value == id
                    }))
                })
                .unwrap()
        };

        assert_eq!(box_for("root").rect.origin.y, 32.0);
        assert_eq!(box_for("body").rect.origin.y, 96.0);
        assert_eq!(box_for("child").rect.origin.x, 80.0);
        assert_eq!(box_for("child").rect.size, Size::new(136.0, 106.0));
    }

    #[test]
    fn author_css_can_make_an_image_block_level_and_override_its_dimensions() {
        let document = parse(
            "<style>img { display: block; width: 40px; height: 20px; margin: 3px 0; }</style><span>before</span><img width='80' height='36'><span>after</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();

        assert_eq!(layout.images.len(), 1);
        assert_eq!(layout.images[0].rect.size, Size::new(40.0, 20.0));
        let before = &layout.text[0];
        let after = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end] == "after"
            })
            .unwrap();
        assert!(after.rect.origin.y > layout.images[0].rect.origin.y);
        assert!(after.rect.origin.y > before.rect.origin.y);
    }

    #[test]
    fn block_images_share_parent_and_sibling_margin_collapse() {
        let document = parse(
            "<style>img { display:block; width:10px; height:10px; margin-top:30px; margin-bottom:20px; }</style><div style='margin-top:20px'><img></div><div style='height:10px;margin-top:5px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let div_boxes = layout
            .boxes
            .iter()
            .filter(|fragment| {
                matches!(document.node(fragment.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .collect::<Vec<_>>();

        assert_eq!(div_boxes.len(), 2);
        assert_eq!(div_boxes[0].rect.origin.y, 30.0);
        assert_eq!(div_boxes[0].rect.size.height, 10.0);
        assert_eq!(layout.images[0].rect.origin.y, 30.0);
        assert_eq!(div_boxes[1].rect.origin.y, 60.0);
    }

    #[test]
    fn images_use_intrinsic_dimensions_and_preserve_aspect_ratio() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:intrinsic.jpg",
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            )
            .unwrap();
        builder
            .push_encoded(
                "memory:explicit.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<img src='memory:intrinsic.jpg'><img src='memory:intrinsic.jpg' width='64'><img src='memory:explicit.png' width='80' height='36'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(400.0, 200.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();

        assert_eq!(layout.images.len(), 3);
        assert_eq!(layout.images[0].rect.size, Size::new(32.0, 16.0));
        assert_eq!(layout.images[1].rect.size, Size::new(64.0, 32.0));
        assert_eq!(layout.images[2].rect.size, Size::new(80.0, 36.0));
        assert!(
            layout
                .images
                .iter()
                .all(|image| image.object_size == image.rect.size)
        );
        assert!(layout.images.iter().all(|image| image.resource.is_some()));
    }

    #[test]
    fn object_fit_contain_centers_decoded_image_without_changing_element_box() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:contained.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<img id='picture' src='memory:contained.png' style='width:80px;height:36px;object-fit:contain'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();

        assert_eq!(layout.images.len(), 1);
        assert_eq!(layout.images[0].rect.size, Size::new(80.0, 36.0));
        assert_eq!(layout.images[0].object_size, Size::new(72.0, 36.0));
    }

    #[test]
    fn object_fit_cover_uses_cover_constraint_without_changing_element_box() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:covered.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<img id='picture' src='memory:covered.png' style='width:80px;height:36px;object-fit:cover'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();

        assert_eq!(layout.images.len(), 1);
        assert_eq!(layout.images[0].rect.size, Size::new(80.0, 36.0));
        assert_eq!(layout.images[0].object_size, Size::new(80.0, 40.0));
    }

    #[test]
    fn object_fit_none_uses_intrinsic_object_size_without_changing_element_boxes() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:unscaled.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<img src='memory:unscaled.png' style='width:80px;height:36px;object-fit:none'><img src='memory:unscaled.png' style='width:16px;height:24px;object-fit:none'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();

        assert_eq!(layout.images.len(), 2);
        assert_eq!(layout.images[0].rect.size, Size::new(80.0, 36.0));
        assert_eq!(layout.images[1].rect.size, Size::new(16.0, 24.0));
        assert!(
            layout
                .images
                .iter()
                .all(|image| image.object_size == Size::new(32.0, 16.0))
        );
    }

    #[test]
    fn object_fit_scale_down_chooses_the_smaller_size_without_changing_element_boxes() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:scaled-down.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<img src='memory:scaled-down.png' style='width:80px;height:36px;object-fit:scale-down'><img src='memory:scaled-down.png' style='width:16px;height:8px;object-fit:scale-down'><img src='memory:scaled-down.png' style='width:32px;height:16px;object-fit:scale-down'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();

        assert_eq!(layout.images.len(), 3);
        assert_eq!(layout.images[0].rect.size, Size::new(80.0, 36.0));
        assert_eq!(layout.images[0].object_size, Size::new(32.0, 16.0));
        assert_eq!(layout.images[1].rect.size, Size::new(16.0, 8.0));
        assert_eq!(layout.images[1].object_size, Size::new(16.0, 8.0));
        assert_eq!(layout.images[2].rect.size, Size::new(32.0, 16.0));
        assert_eq!(layout.images[2].object_size, Size::new(32.0, 16.0));
        assert!(layout.images.iter().all(|image| image.resource.is_some()));
    }

    #[test]
    fn image_min_max_constraints_preserve_intrinsic_ratio_when_both_dimensions_are_auto() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:constrained.jpg",
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(include_str!("../../../tests/fixtures/image-minmax.html")).unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(400.0, 200.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();

        assert_eq!(layout.images[0].rect.size, Size::new(16.0, 8.0));
        assert_eq!(layout.images[1].rect.size, Size::new(64.0, 32.0));
        assert_eq!(layout.images[2].rect.size, Size::new(16.0, 8.0));
        assert_eq!(layout.images[3].rect.size, Size::new(64.0, 16.0));
    }

    #[test]
    fn failed_image_keeps_placeholder_geometry_and_emits_alt_text() {
        let document = parse(
            "<img id='picture' src='memory:missing' alt='unavailable image' style='object-fit:scale-down'>",
        )
        .unwrap();
        let image = node_with_id(&document, "picture");
        let NodeKind::Element(element) = document.node(image).unwrap().kind() else {
            panic!("expected an image element");
        };
        let alt_owner = Arc::clone(
            &element
                .attributes
                .iter()
                .find(|attribute| attribute.name.as_ref() == "alt")
                .unwrap()
                .value,
        );
        let original_alt_owners = Arc::strong_count(&alt_owner);
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(400.0, 200.0),
            &FixedMeasurer,
            &ImageResourcesBuilder::default().finish(),
        )
        .unwrap();

        assert_eq!(layout.images.len(), 1);
        assert_eq!(layout.images[0].rect.size, Size::new(300.0, 150.0));
        assert_eq!(layout.images[0].object_size, layout.images[0].rect.size);
        assert_eq!(layout.images[0].resource, None);
        let alt_text = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end] == "unavailable image"
            })
            .unwrap();
        assert!(!alt_text.baseline_follows_line);
        assert_eq!(alt_text.rect.origin.y, layout.images[0].rect.origin.y);
        assert_eq!(alt_text.baseline_y, alt_text.rect.origin.y + 12.0);
        assert!(layout.copy_text_nodes.iter().any(|copy_node| {
            copy_node.node == alt_text.node && copy_node.source == alt_text.source
        }));
        assert_eq!(Arc::strong_count(&alt_owner), original_alt_owners + 1);
        assert_eq!(
            layout.text_sources.memory_stats().shared_source_bytes,
            "unavailable image".len()
        );
    }

    #[test]
    fn details_layout_hides_closed_content_and_emits_one_live_marker() {
        let mut document = parse(
            "<details id='closed'><summary id='closed-summary'>Closed</summary><p id='closed-content'>Hidden content</p><summary id='later-summary'>Later</summary></details><details id='open' open><summary id='open-summary'>Open</summary><p id='open-content'>Visible content</p><summary id='open-later-summary'>Later</summary></details>",
        )
        .unwrap();
        let closed = node_with_id(&document, "closed");
        let closed_summary = node_with_id(&document, "closed-summary");
        let closed_content_text = document
            .children(node_with_id(&document, "closed-content"))
            .next()
            .unwrap();
        let open_summary = node_with_id(&document, "open-summary");
        let open_content_text = document
            .children(node_with_id(&document, "open-content"))
            .next()
            .unwrap();
        let open_later_summary = node_with_id(&document, "open-later-summary");
        let rendered_text = |layout: &LayoutOutput| {
            layout
                .text
                .iter()
                .map(|fragment| {
                    let source = layout.text_sources.source(fragment.source).unwrap();
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    (fragment.node, source[start..end].to_owned())
                })
                .collect::<Vec<_>>()
        };
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 240.0), &FixedMeasurer).unwrap();
        let text = rendered_text(&layout);

        assert!(
            text.iter()
                .any(|(node, value)| *node == closed_summary && value == "▶")
        );
        assert!(
            text.iter()
                .any(|(node, value)| *node == open_summary && value == "▼")
        );
        assert!(!text.iter().any(|(node, _)| *node == closed_content_text));
        assert!(text.iter().any(|(node, _)| *node == open_content_text));
        assert!(
            !text
                .iter()
                .any(|(node, value)| *node == open_later_summary && value == "▼")
        );

        assert_eq!(document.toggle_details_open(closed), Ok(true));
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 240.0), &FixedMeasurer).unwrap();
        let text = rendered_text(&layout);
        assert!(
            text.iter()
                .any(|(node, value)| *node == closed_summary && value == "▼")
        );
        assert!(text.iter().any(|(node, _)| *node == closed_content_text));
    }

    #[test]
    fn uppercase_details_and_summary_tags_keep_block_styles_and_emit_marker() {
        let mut document = Document::new();
        let details = document.create_element("DETAILS", vec![]).unwrap();
        let summary = document.create_element("SuMmArY", vec![]).unwrap();
        let text_node = document.create_text("Disclosure").unwrap();
        document.append_child(document.root(), details).unwrap();
        document.append_child(details, summary).unwrap();
        document.append_child(summary, text_node).unwrap();

        let styles = compute_styles(&document);
        assert_eq!(styles.get(details).display, Display::Block);
        assert_eq!(styles.get(summary).display, Display::Block);

        let layout =
            layout_document(&document, &styles, Size::new(320.0, 240.0), &FixedMeasurer).unwrap();
        assert!(layout.text.iter().any(|fragment| {
            if fragment.node != summary {
                return false;
            }
            let source = layout.text_sources.source(fragment.source).unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            &source[start..end] == "▶"
        }));
    }

    #[test]
    fn unordered_and_ordered_lists_emit_scoped_markers_and_indented_text() {
        let document = parse(include_str!("../../../tests/fixtures/lists.html")).unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(160.0, 600.0), &FixedMeasurer).unwrap();
        let text = layout
            .text
            .iter()
            .map(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                (source.get(start..end).unwrap(), fragment.rect.origin)
            })
            .collect::<Vec<_>>();

        let markers = text
            .iter()
            .filter(|(value, _)| matches!(*value, "•" | "1." | "2."))
            .collect::<Vec<_>>();
        assert_eq!(
            markers.iter().map(|(value, _)| *value).collect::<Vec<_>>(),
            ["•", "•", "•", "1.", "2."]
        );
        assert_eq!(markers[0].1.x, 24.0);
        assert_eq!(markers[2].1.x, 72.0);
        assert_eq!(markers[3].1.x, 24.0);

        let unordered_first = text
            .iter()
            .find(|(value, _)| *value == "Unordered")
            .unwrap()
            .1;
        let unordered_second = text.iter().find(|(value, _)| *value == "first").unwrap().1;
        assert_eq!(unordered_first.x, 48.0);
        assert_eq!(unordered_second.x, 48.0);
        assert!(unordered_second.y > unordered_first.y);
    }

    #[test]
    fn ordered_list_ordinals_ignore_non_items_and_restart_in_nested_lists() {
        let document = parse(
            "<ol><span>not an item</span><li>outer first<ul><li>unordered one<li>unordered two</ul><ol><li>nested first<li>nested second</ol><li>outer second</ol>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 600.0), &FixedMeasurer).unwrap();
        let markers = layout
            .text
            .iter()
            .filter_map(|fragment| {
                let source = layout.text_sources.source(fragment.source)?;
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                let value = source.get(start..end)?;
                matches!(value, "•" | "1." | "2.").then_some(value)
            })
            .collect::<Vec<_>>();

        assert_eq!(markers, ["1.", "•", "•", "1.", "2.", "2."]);
    }

    #[test]
    fn large_ordered_list_numbers_thousands_of_items_in_traversal_order() {
        const ITEM_COUNT: usize = 4_096;
        let mut source = String::with_capacity(ITEM_COUNT * 24);
        source.push_str("<ol>");
        for index in 0..ITEM_COUNT {
            source.push_str("<li>item");
            source.push_str(&index.to_string());
        }
        source.push_str("</ol>");

        let document = parse(&source).unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(320.0, 100_000.0),
            &FixedMeasurer,
        )
        .unwrap();
        let markers = layout
            .text
            .iter()
            .filter_map(|fragment| {
                let source = layout.text_sources.source(fragment.source)?;
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                let value = source.get(start..end)?;
                value
                    .strip_suffix('.')
                    .and_then(|digits| digits.parse::<usize>().ok())
            })
            .collect::<Vec<_>>();

        assert_eq!(markers.len(), ITEM_COUNT);
        assert!(markers.iter().copied().eq(1..=ITEM_COUNT));
    }

    #[test]
    fn link_targets_are_shared_across_wrapped_fragments_and_stop_at_anchor_end() {
        let document = parse("<a href=\"/target\">linked words</a> outside").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(64.0, 200.0), &FixedMeasurer).unwrap();
        let linked = layout
            .text
            .iter()
            .filter(|fragment| fragment.link_target.is_some())
            .collect::<Vec<_>>();
        let outside = layout
            .text
            .iter()
            .find(|fragment| {
                let source = layout.text_sources.source(fragment.source).unwrap();
                let start = fragment.range.start as usize;
                let end = start + fragment.range.len as usize;
                &source[start..end] == "outside"
            })
            .unwrap();

        assert_eq!(linked.len(), 2);
        assert!(linked.iter().all(|fragment| {
            fragment.text_decoration_line == TextDecorationLine::Underline
                && fragment.link_target.as_deref() == Some("/target")
        }));
        assert!(Arc::ptr_eq(
            linked[0].link_target.as_ref().unwrap(),
            linked[1].link_target.as_ref().unwrap()
        ));
        assert_eq!(outside.text_decoration_line, TextDecorationLine::None);
        assert!(outside.link_target.is_none());
    }

    #[test]
    fn linked_inline_and_block_images_keep_the_anchor_target() {
        for source in [
            "<a href='/image'><img src='/missing' width='20' height='12'></a>",
            "<style>img { display: block }</style><a href='/image'><img src='/missing' width='20' height='12'></a>",
        ] {
            let document = parse(source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer)
                    .unwrap();

            assert_eq!(layout.images.len(), 1);
            assert_eq!(layout.images[0].link_target.as_deref(), Some("/image"));
            let link_node = layout.images[0].link_node.unwrap();
            assert_ne!(link_node, layout.images[0].node);
            assert!(matches!(
                document.node(link_node).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.tag_name.as_ref() == "a"
            ));
        }
    }

    #[test]
    fn deeply_nested_inline_tree_uses_iterative_traversals() {
        const DEPTH: usize = 20_000;
        let mut source = String::with_capacity(DEPTH * 13 + 4);
        for _ in 0..DEPTH {
            source.push_str("<span>");
        }
        source.push_str("text");
        for _ in 0..DEPTH {
            source.push_str("</span>");
        }

        let document = parse(&source).unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(800.0, 600.0), &FixedMeasurer).unwrap();

        assert_eq!(document.len(), DEPTH + 5);
        assert_eq!(styles.len(), document.len());
        assert_eq!(layout.text.len(), 1);
        assert_eq!(layout.text[0].range.len, 4);
    }

    #[test]
    fn line_metrics_align_mixed_font_sizes_on_one_alphabetic_baseline() {
        let items = [
            InlineMetrics {
                ascent: 9.0,
                descent: 3.0,
                line_height: 12.0,
            },
            InlineMetrics {
                ascent: 12.0,
                descent: 4.0,
                line_height: 16.0,
            },
            InlineMetrics {
                ascent: 18.0,
                descent: 6.0,
                line_height: 24.0,
            },
        ];
        let line = line_box_metrics(&items).unwrap();

        assert_eq!(line.ascent, 18.0);
        assert_eq!(line.descent, 6.0);
        assert_eq!(line.height(), 24.0);
        let fragment_tops = items.map(|item| line.fragment_top(item).unwrap());
        assert_eq!(fragment_tops, [9.0, 6.0, 0.0]);
        for (item, top) in items.into_iter().zip(fragment_tops) {
            assert_eq!(top + item.layout_ascent().unwrap(), line.ascent);
        }
    }

    #[test]
    fn line_metrics_distribute_explicit_line_height_as_half_leading() {
        let items = [
            InlineMetrics {
                ascent: 9.0,
                descent: 3.0,
                line_height: 18.0,
            },
            InlineMetrics {
                ascent: 18.0,
                descent: 6.0,
                line_height: 32.0,
            },
        ];
        let line = line_box_metrics(&items).unwrap();

        assert_eq!(line.ascent, 22.0);
        assert_eq!(line.descent, 10.0);
        assert_eq!(line.height(), 32.0);
        assert_eq!(line.fragment_top(items[0]), Some(10.0));
        assert_eq!(line.fragment_top(items[1]), Some(0.0));
    }

    #[test]
    fn replaced_inline_image_uses_its_bottom_edge_as_its_baseline() {
        let text = InlineMetrics {
            ascent: 12.0,
            descent: 4.0,
            line_height: 16.0,
        };
        let image = InlineMetrics::replaced_inline(32.0);
        let line = line_box_metrics(&[text, image]).unwrap();

        assert_eq!(line.ascent, 32.0);
        assert_eq!(line.descent, 4.0);
        assert_eq!(line.height(), 36.0);
        assert_eq!(line.fragment_top(image), Some(0.0));
        assert_eq!(line.fragment_top(text), Some(20.0));
        assert_eq!(line.ascent - image.ascent, 0.0);
    }

    #[test]
    fn line_metrics_preserve_aggregated_fallback_font_extents_and_reject_invalid_values() {
        let shaped = ShapedText {
            runs: Vec::new(),
            advance: 0.0,
            line_height: 18.0,
            ascent: 14.0,
            descent: 5.0,
            primary_ascent: 11.0,
            primary_descent: 3.0,
        };
        let normal = InlineMetrics::normal_text(&shaped);
        let specified = InlineMetrics::specified_text(&shaped, 30.0);
        let normal_line = line_box_metrics(&[normal]).unwrap();
        let specified_line = line_box_metrics(&[specified]).unwrap();

        assert_eq!(normal_line.ascent, 14.0);
        assert_eq!(normal_line.descent, 5.0);
        assert_eq!(normal_line.height(), 19.0);
        assert_eq!(specified_line.ascent, 19.0);
        assert_eq!(specified_line.descent, 11.0);
        assert_eq!(specified_line.height(), 30.0);
        assert!(
            line_box_metrics(&[InlineMetrics {
                ascent: f32::NAN,
                descent: 2.0,
                line_height: 16.0,
            }])
            .is_none()
        );
    }
}
