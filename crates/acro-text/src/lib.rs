#![forbid(unsafe_code)]
//! Backend-neutral, retained text resources.

use core::num::NonZeroU32;
use std::sync::Arc;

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

/// Whether a Unicode line-break position is permitted or required.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBreakKind {
    Allowed,
    Mandatory,
}

/// A line-break opportunity at a UTF-8 byte boundary in the source string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineBreakOpportunity {
    pub byte_offset: usize,
    pub kind: LineBreakKind,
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

/// One positioned glyph in a font-shaped run. Advances and offsets use CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    pub glyph_id: u32,
    pub cluster: TextRange,
    pub x_advance: f32,
    pub y_advance: f32,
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
    /// CSS-pixel distance from the baseline to the natural line-box top.
    pub ascent: f32,
    /// CSS-pixel distance from the baseline to the natural line-box bottom.
    pub descent: f32,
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
    sources: Arc<[String]>,
    shaped_text: Arc<[Arc<ShapedText>]>,
}

impl TextResources {
    #[must_use]
    pub fn source(&self, id: TextResourceId) -> Option<&str> {
        self.sources.get(id.index()).map(String::as_str)
    }

    #[must_use]
    pub fn shaped_text(&self, id: ShapedTextId) -> Option<&ShapedText> {
        self.shaped_text.get(id.index()).map(AsRef::as_ref)
    }

    #[must_use]
    pub fn stats(&self) -> TextResourceStats {
        TextResourceStats {
            resource_count: self.sources.len(),
            source_bytes: self.sources.iter().map(String::len).sum(),
            source_capacity_bytes: self.sources.iter().map(String::capacity).sum(),
            shaped_text_count: self.shaped_text.len(),
            shaped_glyph_count: self
                .shaped_text
                .iter()
                .flat_map(|text| &text.runs)
                .map(|run| run.glyphs.len())
                .sum(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextResourceStats {
    pub resource_count: usize,
    pub source_bytes: usize,
    pub source_capacity_bytes: usize,
    pub shaped_text_count: usize,
    pub shaped_glyph_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextResourceError;

#[derive(Debug, Default)]
pub struct TextResourcesBuilder {
    sources: Vec<String>,
    shaped_text: Vec<Arc<ShapedText>>,
}

impl TextResourcesBuilder {
    pub fn push(&mut self, source: &str) -> Result<TextResourceId, TextResourceError> {
        let id = TextResourceId::from_index(self.sources.len()).ok_or(TextResourceError)?;
        self.sources.push(source.to_owned());
        Ok(id)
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FontFaceId, LineBreakKind, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange,
        TextResourcesBuilder, line_break_opportunities,
    };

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
    }

    #[test]
    fn shaped_runs_remain_resolvable_after_the_builder_is_dropped() {
        let mut builder = TextResourcesBuilder::default();
        let source = builder.push("office").unwrap();
        let shaped_id = builder
            .push_shaped(std::sync::Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange { start: 0, len: 6 },
                    glyphs: vec![ShapedGlyph {
                        glyph_id: 42,
                        cluster: TextRange { start: 1, len: 3 },
                        x_advance: 12.0,
                        y_advance: 0.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    }],
                }],
                advance: 30.0,
                line_height: 16.0,
                ascent: 11.0,
                descent: 3.0,
            }))
            .unwrap();
        let resources = builder.finish();

        assert_eq!(resources.source(source), Some("office"));
        let shaped = resources.shaped_text(shaped_id).unwrap();
        assert_eq!(shaped.advance, 30.0);
        assert_eq!(shaped.ascent, 11.0);
        assert_eq!(shaped.descent, 3.0);
        assert_eq!(
            shaped.runs[0].glyphs[0].cluster,
            TextRange { start: 1, len: 3 }
        );
        assert_eq!(resources.stats().shaped_text_count, 1);
        assert_eq!(resources.stats().shaped_glyph_count, 1);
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
}
