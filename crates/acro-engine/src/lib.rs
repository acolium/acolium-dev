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
    use acro_scene::Scene;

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
        assert!(matches!(
            result.display_list.commands.first(),
            Some(DisplayCommand::ClearCanvas {
                color: acro_style::Color::WHITE
            })
        ));
    }

    #[test]
    fn basic_fixture_wraps_in_logical_viewport_widths() {
        let html = include_str!("../../../tests/fixtures/basic.html");
        let narrow = render_html(html, Size::new(320.0, 480.0), &FixedMeasurer).unwrap();
        let wide = render_html(html, Size::new(1000.0, 600.0), &FixedMeasurer).unwrap();

        assert!(narrow.layout.content_size.height > wide.layout.content_size.height);
        assert!(
            narrow
                .layout
                .text
                .iter()
                .any(|fragment| fragment.rect.origin.y > 0.0)
        );
    }

    #[test]
    fn tall_fixture_exceeds_the_logical_scroll_viewport() {
        let html = include_str!("../../../tests/fixtures/tall.html");
        let output = render_html(html, Size::new(320.0, 480.0), &FixedMeasurer).unwrap();

        assert!(output.layout.content_size.height > 480.0);
        assert!(output.layout.text.len() > 8);
    }

    #[test]
    fn retained_scene_resolves_shared_text_sources_after_document_drop() {
        let result = render_html(
            "<span>one two</span>",
            Size::new(800.0, 600.0),
            &FixedMeasurer,
        )
        .unwrap();
        let fragments = &result.layout.text;
        assert_eq!(fragments.len(), 2);
        assert_eq!(fragments[0].source, fragments[1].source);

        let text_id = fragments[0].source;
        let mut scene = Scene::default();
        scene.replace(&result.display_list);
        drop(result);

        assert_eq!(scene.text_source(text_id), Some("one two"));
        assert_eq!(scene.text_resource_stats().resource_count, 1);
        assert!(scene.commands().iter().all(|command| match command {
            DisplayCommand::DrawText { source, range, .. } => {
                scene.text_source(*source).is_some_and(|text| {
                    text.get(range.start as usize..(range.start + range.len) as usize)
                        .is_some()
                })
            }
            DisplayCommand::FillRect { .. } => true,
            DisplayCommand::ClearCanvas { .. } => true,
        }));

        let replacement = render_html(
            "<span>replacement</span>",
            Size::new(800.0, 600.0),
            &FixedMeasurer,
        )
        .unwrap();
        let replacement_id = replacement.layout.text[0].source;
        let generation = scene.generation();
        scene.replace(&replacement.display_list);
        drop(replacement);

        assert!(scene.generation() > generation);
        assert_eq!(scene.text_source(replacement_id), Some("replacement"));
        assert!(scene.commands().iter().all(|command| match command {
            DisplayCommand::DrawText { source, range, .. } => {
                scene.text_source(*source).is_some_and(|text| {
                    text.get(range.start as usize..(range.start + range.len) as usize)
                        .is_some()
                })
            }
            DisplayCommand::FillRect { .. } => true,
            DisplayCommand::ClearCanvas { .. } => true,
        }));
    }

    #[test]
    fn retained_scene_keeps_link_targets_and_hit_regions_after_document_drop() {
        let result = render_html(
            "<a href=\"/target\">open page</a>",
            Size::new(800.0, 600.0),
            &FixedMeasurer,
        )
        .unwrap();
        let region = &result.display_list.link_hit_regions[0];
        assert_eq!(region.rect.size.width, 72.0);
        let point =
            acro_geometry::Point::new(region.rect.origin.x + 36.0, region.rect.origin.y + 1.0);
        let mut scene = Scene::default();
        scene.replace(&result.display_list);
        drop(result);

        assert_eq!(
            scene.hit_test_link(point, acro_geometry::Point::default()),
            Some("/target")
        );
    }
}
