use ab_glyph::{Font, FontArc, FontVec, PxScale, ScaleFont};
use acro_geometry::Size;
use acro_layout::TextMeasurer;

#[derive(Clone)]
pub struct SystemFont {
    regular: FontArc,
    bold: FontArc,
    italic: FontArc,
    bold_italic: FontArc,
}

#[derive(Debug)]
pub enum FontError {
    NoSansSerifFace,
    InvalidFontData,
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSansSerifFace => f.write_str("no system sans-serif font was found"),
            Self::InvalidFontData => f.write_str("the selected system font is invalid"),
        }
    }
}

impl std::error::Error for FontError {}

impl SystemFont {
    pub fn load_default() -> Result<Self, FontError> {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        Ok(Self {
            regular: load_face(&database, fontdb::Weight::NORMAL, fontdb::Style::Normal)?,
            bold: load_face(&database, fontdb::Weight::BOLD, fontdb::Style::Normal)?,
            italic: load_face(&database, fontdb::Weight::NORMAL, fontdb::Style::Italic)?,
            bold_italic: load_face(&database, fontdb::Weight::BOLD, fontdb::Style::Italic)?,
        })
    }

    pub(super) fn font_for(&self, font_weight: u16, italic: bool) -> &FontArc {
        match (font_weight >= 600, italic) {
            (false, false) => &self.regular,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            (true, true) => &self.bold_italic,
        }
    }
}

fn load_face(
    database: &fontdb::Database,
    weight: fontdb::Weight,
    style: fontdb::Style,
) -> Result<FontArc, FontError> {
    let id = database
        .query(&fontdb::Query {
            families: &[fontdb::Family::SansSerif],
            weight,
            stretch: fontdb::Stretch::Normal,
            style,
        })
        .ok_or(FontError::NoSansSerifFace)?;
    database
        .with_face_data(id, |data, index| {
            FontVec::try_from_vec_and_index(data.to_vec(), index).map(FontArc::new)
        })
        .and_then(Result::ok)
        .ok_or(FontError::InvalidFontData)
}

impl TextMeasurer for SystemFont {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        self.measure_styled(text, font_size, 400, false)
    }

    fn measure_styled(&self, text: &str, font_size: f32, font_weight: u16, italic: bool) -> Size {
        let size = if font_size.is_finite() {
            font_size.max(0.0)
        } else {
            0.0
        };
        let font = self.font_for(font_weight, italic);
        let scaled = font.as_scaled(PxScale::from(size));
        let mut width: f32 = 0.0;
        let mut previous = None;
        for character in text.chars() {
            let glyph = font.glyph_id(character);
            if let Some(previous) = previous {
                width += scaled.kern(previous, glyph);
            }
            width += scaled.h_advance(glyph);
            previous = Some(glyph);
        }
        Size::new(
            width.max(0.0),
            (scaled.ascent() - scaled.descent() + scaled.line_gap()).max(size),
        )
    }
}

#[cfg(test)]
mod tests {
    use ab_glyph::Font;
    use acro_layout::TextMeasurer;

    use super::SystemFont;

    #[test]
    fn system_font_measures_and_shapes_fixture_ascii_with_positive_metrics() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let measured = font.measure("Acrolium fixture", 16.0);
        assert!(measured.width > 0.0);
        assert!(measured.height >= 16.0);
    }

    #[test]
    fn system_font_contains_fixture_and_list_marker_glyphs() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        assert_ne!(font.font_for(400, false).glyph_id('©').0, 0);
        assert_ne!(font.font_for(400, false).glyph_id('€').0, 0);
        assert_ne!(font.font_for(400, false).glyph_id('•').0, 0);
    }
}
