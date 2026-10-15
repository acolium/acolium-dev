#![forbid(unsafe_code)]
//! End-to-end CPU document pipeline.

use acro_dom::Document;
use acro_geometry::Size;
use acro_html::ParseError;
use acro_layout::{LayoutError, LayoutOutput, TextMeasurer, layout_document};
use acro_paint::{DisplayList, build_display_list};
use acro_style::{StyleTree, compute_styles};

#[derive(Debug)]
pub struct RenderOutput {
    pub document: Document,
    pub styles: StyleTree,
    pub layout: LayoutOutput,
    pub display_list: DisplayList,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    Html(ParseError),
    Layout(LayoutError),
}

impl From<ParseError> for RenderError {
    fn from(error: ParseError) -> Self {
        Self::Html(error)
    }
}

impl From<LayoutError> for RenderError {
    fn from(error: LayoutError) -> Self {
        Self::Layout(error)
    }
}

pub fn render_html(
    source: &str,
    viewport: Size,
    measurer: &dyn TextMeasurer,
) -> Result<RenderOutput, RenderError> {
    let document = acro_html::parse(source)?;
    let styles = compute_styles(&document);
    let layout = layout_document(&document, &styles, viewport, measurer)?;
    let display_list = build_display_list(&layout);
    Ok(RenderOutput {
        document,
        styles,
        layout,
        display_list,
    })
}

#[cfg(test)]
mod tests {
    use acro_geometry::Size;
    use acro_layout::TextMeasurer;
    use acro_paint::DisplayCommand;

    use super::render_html;

    struct FixedMeasurer;

    impl TextMeasurer for FixedMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(
                text.chars().count() as f32 * font_size * 0.5,
                font_size * 1.2,
            )
        }
    }

    #[test]
    fn html_reaches_backend_neutral_paint_commands() {
        let result = render_html(
            "<body><h1>Acrolium</h1><p>Small fast browser core.</p></body>",
            Size::new(800.0, 600.0),
            &FixedMeasurer,
        )
        .unwrap();

        assert!(result.document.len() > 1);
        assert!(result.layout.content_size.height > 0.0);
        assert!(
            result
                .display_list
                .commands
                .iter()
                .any(|command| matches!(command, DisplayCommand::DrawText { .. }))
        );
    }
}
