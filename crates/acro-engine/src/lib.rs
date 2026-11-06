#![forbid(unsafe_code)]
//! End-to-end CPU document pipeline.

pub mod resources;

pub use resources::{
    ImageDecodeCompletion, ImageDecodeJob, ImageEnqueueError, ImageRequestId,
    MAX_CONCURRENT_IMAGE_DECODES, MAX_PAGE_ENCODED_IMAGE_BYTES, NavigationGeneration,
    PageResourceOutcome, PageResourceOwner, PageResourceStats, PageResourceUpdate,
    ResourceOwnerError,
};

use acro_dom::Document;
use acro_foundation::NodeId;
use acro_geometry::Size;
use acro_html::ParseError;
use acro_image::ImageResources;
use acro_layout::{LayoutError, LayoutOutput, TextMeasurer, layout_document_with_images};
use acro_paint::{DisplayList, build_display_list_with_images};
use acro_style::{
    LinkedStylesheetError, LinkedStylesheetSource, MediaViewport, StyleInteractionState, StyleTree,
    compute_styles_with_linked_stylesheets_for_viewport_and_interaction_state,
};
use std::time::Instant;

#[derive(Debug)]
pub struct RenderOutput {
    pub document: Document,
    pub styles: StyleTree,
    pub layout: LayoutOutput,
    pub display_list: DisplayList,
    pub metrics: PipelineMetrics,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderOutputMemoryStats {
    pub dom_bytes: usize,
    pub style_bytes: usize,
    pub layout_fragment_bytes: usize,
    pub text_resource_bytes: usize,
    pub display_list_buffer_bytes: usize,
    pub image_resource_bytes: usize,
    /// Peak capacity of the layout scratch buffers currently instrumented by `LayoutOutput`.
    ///
    /// This covers table-grid, inline-box-context, and inline-image-alignment vector buffers. It
    /// does not include text-planning scratch, the event/block/table traversal stacks, allocator
    /// metadata, or other uninstrumented pass-scoped storage, and it is not retained by
    /// `RenderOutput`.
    pub peak_layout_scratch_bytes: usize,
}

impl RenderOutputMemoryStats {
    #[must_use]
    pub fn retained_bytes(self) -> usize {
        self.dom_bytes
            .saturating_add(self.style_bytes)
            .saturating_add(self.layout_fragment_bytes)
            .saturating_add(self.text_resource_bytes)
            .saturating_add(self.display_list_buffer_bytes)
            .saturating_add(self.image_resource_bytes)
    }
}

impl RenderOutput {
    /// Reports explicitly owned CPU capacities and payload bytes for this rendered page.
    ///
    /// Shared text/image allocations are counted once at their resource owner. This cold-path
    /// diagnostic excludes allocator metadata, `Arc`/`Box` headers, link-target payloads, and GPU
    /// or process memory. Its transient-layout field reports only the pass-scoped buffers that
    /// `LayoutOutput` currently instruments; it is not a total peak-layout-memory measurement.
    #[must_use]
    pub fn memory_stats(&self) -> RenderOutputMemoryStats {
        let layout = self.layout.memory_stats();
        let text_resources = self.layout.text_sources.memory_stats();
        RenderOutputMemoryStats {
            dom_bytes: self
                .document
                .memory_stats()
                .accounted_bytes()
                .saturating_sub(text_resources.shared_source_bytes),
            style_bytes: self.styles.memory_stats().accounted_bytes(),
            layout_fragment_bytes: layout.retained_bytes(),
            text_resource_bytes: text_resources.accounted_bytes(),
            display_list_buffer_bytes: self.display_list.memory_stats().accounted_bytes(),
            image_resource_bytes: self
                .display_list
                .image_resources
                .memory_stats()
                .accounted_bytes(),
            peak_layout_scratch_bytes: layout.peak_pass_scratch_capacity_bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipelineMetrics {
    pub parse_ns: u64,
    pub style_ns: u64,
    pub layout_ns: u64,
    pub paint_ns: u64,
    pub dom_nodes: usize,
    pub style_records: usize,
    pub layout_boxes: usize,
    pub text_fragments: usize,
    pub image_fragments: usize,
    pub paint_commands: usize,
    pub text_resource_count: usize,
    pub text_source_bytes: usize,
    pub text_source_capacity_bytes: usize,
    pub image_resource_count: usize,
    pub image_decoded_bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    Html(ParseError),
    Layout(LayoutError),
    LinkedStylesheet(LinkedStylesheetError),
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

impl From<LinkedStylesheetError> for RenderError {
    fn from(error: LinkedStylesheetError) -> Self {
        Self::LinkedStylesheet(error)
    }
}

pub fn render_html(
    source: &str,
    viewport: Size,
    measurer: &dyn TextMeasurer,
) -> Result<RenderOutput, RenderError> {
    render_html_with_images(source, viewport, measurer, &ImageResources::default())
}

pub fn render_html_with_images(
    source: &str,
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
) -> Result<RenderOutput, RenderError> {
    render_html_with_images_and_hover_target(source, viewport, measurer, images, None)
}

/// Renders HTML with decoded images and an optional current hover target.
pub fn render_html_with_images_and_hover_target(
    source: &str,
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    hover_target: Option<NodeId>,
) -> Result<RenderOutput, RenderError> {
    let started = Instant::now();
    let document = acro_html::parse(source)?;
    let parse_ns = elapsed_ns(started);
    render_document_with_stylesheet_sources(
        document,
        &[],
        viewport,
        measurer,
        images,
        parse_ns,
        StyleInteractionState {
            hover_target,
            ..StyleInteractionState::default()
        },
    )
}

/// Renders a parsed document with available linked stylesheet text and no decoded images.
pub fn render_document_with_linked_stylesheets(
    document: Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: Size,
    measurer: &dyn TextMeasurer,
) -> Result<RenderOutput, RenderError> {
    render_document_with_linked_stylesheets_and_images(
        document,
        linked_sources,
        viewport,
        measurer,
        &ImageResources::default(),
    )
}

/// Renders a parsed document with available linked stylesheet text and decoded images.
pub fn render_document_with_linked_stylesheets_and_images(
    document: Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
) -> Result<RenderOutput, RenderError> {
    render_document_with_linked_stylesheets_and_images_with_hover_target(
        document,
        linked_sources,
        viewport,
        measurer,
        images,
        None,
    )
}

/// Renders a parsed document with available stylesheets, decoded images and an optional hover target.
pub fn render_document_with_linked_stylesheets_and_images_with_hover_target(
    document: Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    hover_target: Option<NodeId>,
) -> Result<RenderOutput, RenderError> {
    render_document_with_linked_stylesheets_and_images_with_interaction_state(
        document,
        linked_sources,
        viewport,
        measurer,
        images,
        StyleInteractionState {
            hover_target,
            ..StyleInteractionState::default()
        },
    )
}

/// Renders a parsed document with decoded images and explicit hover and focus targets.
pub fn render_document_with_linked_stylesheets_and_images_with_interaction_state(
    document: Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    interaction: StyleInteractionState,
) -> Result<RenderOutput, RenderError> {
    render_document_with_stylesheet_sources(
        document,
        linked_sources,
        viewport,
        measurer,
        images,
        0,
        interaction,
    )
}

/// Renders a hovered document only when the target changes computed styles.
///
/// A `None` result skips layout and paint while allowing callers to update their logical hover
/// target without replacing the retained scene.
pub fn render_document_with_linked_stylesheets_and_images_with_hover_target_if_styles_changed(
    document: &Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    hover_target: Option<NodeId>,
    current_styles: &StyleTree,
) -> Result<Option<RenderOutput>, RenderError> {
    render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed(
        document,
        linked_sources,
        viewport,
        measurer,
        images,
        StyleInteractionState {
            hover_target,
            ..StyleInteractionState::default()
        },
        current_styles,
    )
}

/// Re-renders when explicit interaction changes computed styles or a text-input caret.
pub fn render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed(
    document: &Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    interaction: StyleInteractionState,
    current_styles: &StyleTree,
) -> Result<Option<RenderOutput>, RenderError> {
    let started = Instant::now();
    let styles = compute_styles_with_linked_stylesheets_for_viewport_and_interaction_state(
        document,
        linked_sources,
        MediaViewport::new(viewport.width, viewport.height),
        interaction,
    )?;
    let style_ns = elapsed_ns(started);
    let text_input_focus_changed = styles.focus_target() != current_styles.focus_target()
        && (styles
            .focus_target()
            .is_some_and(|node| document.text_input_caret_offset(node).is_some())
            || current_styles
                .focus_target()
                .is_some_and(|node| document.text_input_caret_offset(node).is_some()));
    if styles.has_same_computed_values(current_styles) && !text_input_focus_changed {
        return Ok(None);
    }
    render_document_with_computed_styles(
        document.clone(),
        styles,
        viewport,
        measurer,
        images,
        0,
        style_ns,
    )
    .map(Some)
}

fn render_document_with_stylesheet_sources(
    document: Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    parse_ns: u64,
    interaction: StyleInteractionState,
) -> Result<RenderOutput, RenderError> {
    let started = Instant::now();
    let styles = compute_styles_with_linked_stylesheets_for_viewport_and_interaction_state(
        &document,
        linked_sources,
        MediaViewport::new(viewport.width, viewport.height),
        interaction,
    )?;
    let style_ns = elapsed_ns(started);
    render_document_with_computed_styles(
        document, styles, viewport, measurer, images, parse_ns, style_ns,
    )
}

fn render_document_with_computed_styles(
    document: Document,
    styles: StyleTree,
    viewport: Size,
    measurer: &dyn TextMeasurer,
    images: &ImageResources,
    parse_ns: u64,
    style_ns: u64,
) -> Result<RenderOutput, RenderError> {
    let started = Instant::now();
    let layout = layout_document_with_images(&document, &styles, viewport, measurer, images)?;
    let layout_ns = elapsed_ns(started);
    let text_stats = layout.text_sources.stats();
    let started = Instant::now();
    let display_list = build_display_list_with_images(&layout, images);
    let paint_ns = elapsed_ns(started);
    let metrics = PipelineMetrics {
        parse_ns,
        style_ns,
        layout_ns,
        paint_ns,
        dom_nodes: document.len(),
        style_records: styles.len(),
        layout_boxes: layout.boxes.len(),
        text_fragments: layout.text.len(),
        image_fragments: layout.images.len(),
        paint_commands: display_list.commands.len(),
        text_resource_count: text_stats.resource_count,
        text_source_bytes: text_stats.source_bytes,
        text_source_capacity_bytes: text_stats.source_capacity_bytes,
        image_resource_count: images.stats().resource_count,
        image_decoded_bytes: images.stats().decoded_bytes,
    };
    Ok(RenderOutput {
        document,
        styles,
        layout,
        display_list,
        metrics,
    })
}

fn elapsed_ns(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use acro_dom::NodeKind;
    use acro_geometry::{Point, Rect, Size};
    use acro_image::{ImageResources, ImageResourcesBuilder};
    use acro_interaction::{
        ContentViewport, ImageSelectionController, LinkInteractionController,
        TextSelectionController, hit_text_input_caret,
    };
    use acro_layout::TextMeasurer;
    use acro_paint::DisplayCommand;
    use acro_platform::PointerButton;
    use acro_scene::Scene;

    use acro_style::LinkedStylesheetSource;

    use super::{
        render_document_with_linked_stylesheets,
        render_document_with_linked_stylesheets_and_images_with_hover_target,
        render_document_with_linked_stylesheets_and_images_with_hover_target_if_styles_changed,
        render_document_with_linked_stylesheets_and_images_with_interaction_state,
        render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed,
        render_html, render_html_with_images,
    };
    use acro_style::StyleInteractionState;

    struct FixedMeasurer;
    struct FullWidthMeasurer;

    impl TextMeasurer for FixedMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(
                text.chars().count() as f32 * font_size * 0.5,
                font_size * 1.2,
            )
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
            Size::new(width, font_size * 1.2)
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
        assert_eq!(result.metrics.dom_nodes, result.document.len());
        assert_eq!(result.metrics.style_records, result.styles.len());
        assert_eq!(result.metrics.layout_boxes, result.layout.boxes.len());
        assert_eq!(result.metrics.text_fragments, result.layout.text.len());
        assert_eq!(
            result.metrics.paint_commands,
            result.display_list.commands.len()
        );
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
        let memory = result.memory_stats();
        assert!(memory.dom_bytes > 0);
        assert!(memory.style_bytes > 0);
        assert!(memory.layout_fragment_bytes > 0);
        assert!(memory.text_resource_bytes > 0);
        assert!(memory.display_list_buffer_bytes > 0);
        assert_eq!(
            memory.retained_bytes(),
            memory.dom_bytes
                + memory.style_bytes
                + memory.layout_fragment_bytes
                + memory.text_resource_bytes
                + memory.display_list_buffer_bytes
                + memory.image_resource_bytes
        );
    }

    #[test]
    fn placeholder_style_capacity_is_included_in_render_memory_stats() {
        let output = render_html(
            "<style>input::placeholder { color: red; text-decoration-line:underline; text-decoration-style:double; text-decoration-color:green; }</style><input placeholder='hint'>",
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let style_memory = output.styles.memory_stats();

        assert_eq!(style_memory.placeholder_color_count, 1);
        assert_eq!(style_memory.placeholder_decoration_count, 1);
        assert_eq!(
            output.memory_stats().style_bytes,
            style_memory.accounted_bytes()
        );
    }

    #[test]
    fn absolute_inset_style_capacity_is_included_in_render_memory_stats() {
        let output = render_html(
            "<div id='container' style='position:relative;width:40px;height:20px'><div style='position:absolute;right:1px;bottom:2px;width:8px;height:6px'></div></div>",
            Size::new(100.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let style_memory = output.styles.memory_stats();

        assert_eq!(style_memory.absolute_inset_override_count, 1);
        assert!(style_memory.absolute_inset_override_buffer_capacity_bytes > 0);
        assert_eq!(
            output.memory_stats().style_bytes,
            style_memory.accounted_bytes()
        );
    }

    #[test]
    fn shared_display_text_is_counted_once_in_render_memory_stats() {
        let text = "large ordinary text ".repeat(1_600);
        let alt = "a long alternative description ".repeat(40);
        let html = format!("<p>{text}</p><img src='memory:missing' alt='{alt}'>");
        let output = render_html(&html, Size::new(320.0, 20_000.0), &FixedMeasurer).unwrap();
        let shared_source_bytes = output
            .layout
            .text_sources
            .memory_stats()
            .shared_source_bytes;
        let memory = output.memory_stats();

        assert_eq!(shared_source_bytes, text.len() + alt.len());
        assert_eq!(
            memory.dom_bytes,
            output
                .document
                .memory_stats()
                .accounted_bytes()
                .saturating_sub(shared_source_bytes)
        );
        assert!(memory.text_resource_bytes > shared_source_bytes);
    }

    #[test]
    fn adjacent_sibling_style_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-adjacent.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "rendered"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(0, 128, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Adjacent target")
                    && *color == expected
        )));
    }

    #[test]
    fn general_sibling_style_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-general-sibling.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "rendered"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Matched sibling")
                    && *color == expected
        )));
    }

    #[test]
    fn first_child_pseudo_style_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-first-child.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "first"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(0, 128, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("First child")
                    && *color == expected
        )));
    }

    #[test]
    fn last_child_pseudo_style_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-last-child.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "last"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(0, 128, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Last child")
                    && *color == expected
        )));
    }

    #[test]
    fn nth_child_pseudo_style_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-nth-child.html"),
            Size::new(320.0, 300.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "three"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(0, 128, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Third item")
                    && *color == expected
        )));
    }

    #[test]
    fn nth_last_child_pseudo_style_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-nth-last-child.html"),
            Size::new(320.0, 300.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "four"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(0, 128, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Fourth item")
                    && *color == expected
        )));
    }

    #[test]
    fn nth_of_type_pseudo_style_reaches_rendered_text_commands() {
        let output = render_html(
            "<style>p:nth-of-type(2) { color: red; }</style><main><span></span><p>First paragraph</p><em></em><p>Second paragraph</p></main>",
            Size::new(320.0, 300.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Second paragraph")
                    && *color == expected
        )));
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("First paragraph")
                    && *color != expected
        )));
    }

    #[test]
    fn empty_pseudo_background_reaches_rendered_box_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-empty.html"),
            Size::new(320.0, 300.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "empty-painted"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(18, 52, 86);
        let target_box = output
            .layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == target)
            .unwrap();

        assert_eq!(output.styles.get(target).background, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, color }
                if *rect == target_box.rect && *color == expected
        )));
    }

    #[test]
    fn attribute_selector_color_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-attributes.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();
        let expected = acro_style::Color::rgb(0, 128, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Selector match")
                    && *color == expected
        )));
    }

    #[test]
    fn negation_selector_color_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-negation.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let find = |id: &str| {
            output
                .document
                .node_ids()
                .find(|node_id| {
                    matches!(output.document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
                })
                .unwrap()
        };
        let target = find("target");
        let excluded = find("excluded");
        let specificity = find("specificity");
        let expected = acro_style::Color::rgb(0, 128, 0);
        let excluded_color = acro_style::Color::rgb(0, 0, 255);
        let specificity_color = acro_style::Color::rgb(0, 0, 128);

        assert_eq!(output.styles.get(target).color, expected);
        assert_eq!(output.styles.get(excluded).color, excluded_color);
        assert_eq!(output.styles.get(specificity).color, specificity_color);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Negation match")
                    && *color == expected
        )));
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Negation specificity")
                    && *color == specificity_color
        )));
    }

    #[test]
    fn only_child_selector_and_specificity_reach_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-only-child.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let find = |id: &str| {
            output
                .document
                .node_ids()
                .find(|node_id| {
                    matches!(output.document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
                })
                .unwrap()
        };
        let only = find("only");
        let multiple = find("first");
        let specificity = find("specificity");
        let html = output
            .document
            .children(output.document.root())
            .find(|&node_id| {
                matches!(output.document.node(node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
            })
            .unwrap();
        let only_color = acro_style::Color::rgb(0, 128, 0);
        let multiple_color = acro_style::Color::rgb(128, 0, 128);
        let specificity_color = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(only).color, only_color);
        assert_eq!(output.styles.get(multiple).color, multiple_color);
        assert_eq!(output.styles.get(specificity).color, specificity_color);
        assert_ne!(
            output.styles.get(html).color,
            acro_style::Color::rgb(0, 0, 255)
        );
        for (text, expected) in [
            ("Only child match", only_color),
            ("Multiple child match", multiple_color),
            ("Only child specificity", specificity_color),
        ] {
            assert!(output.display_list.commands.iter().any(|command| matches!(
                command,
                DisplayCommand::DrawText { source, color, .. }
                    if output.display_list.text_sources.source(*source) == Some(text)
                        && *color == expected
            )));
        }
    }

    #[test]
    fn root_selector_and_specificity_reach_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-root.html"),
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let find_tag = |tag: &str| {
            output
                .document
                .node_ids()
                .find(|node_id| {
                    matches!(output.document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case(tag))
                })
                .unwrap()
        };
        let target = output
            .document
            .node_ids()
            .find(|node_id| {
                matches!(output.document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();
        let html = find_tag("html");
        let body = find_tag("body");
        let root_color = acro_style::Color::rgb(0, 128, 0);
        let non_root_color = acro_style::Color::rgb(128, 0, 128);

        assert_eq!(output.styles.get(html).color, root_color);
        assert_eq!(output.styles.get(body).color, non_root_color);
        assert_eq!(output.styles.get(target).color, non_root_color);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Root selector match")
                    && *color == non_root_color
        )));
    }

    #[test]
    fn language_selector_style_reaches_rendered_text_commands() {
        let output = render_html(
            include_str!("../../../tests/fixtures/selector-language.html"),
            Size::new(320.0, 240.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Inherited French")
                    && *color == expected
        )));
    }

    #[test]
    fn link_selector_style_reaches_rendered_text_commands() {
        let output = render_html(
            "<style>a:link { color: red; } a:visited { color: green; }</style><a href=''>Link pseudo-class text</a>",
            Size::new(320.0, 240.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Link pseudo-class text")
                    && *color == expected
        )));
    }

    #[test]
    fn hovered_styles_reach_layout_and_rendered_text_commands() {
        let document = acro_html::parse(
            "<style>#target:hover { color: red; }</style><p id='target'>Hovered text</p>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets_and_images_with_hover_target(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
            &Default::default(),
            Some(target),
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Hovered text")
                    && *color == expected
        )));
    }

    #[test]
    fn focused_styles_reach_rendered_text_and_preflight_skips_unchanged_styles() {
        let document = acro_html::parse(
            "<style>#target:focus { color: red; }</style><p id='target'>Focused text</p><p id='other'>Plain text</p>",
        )
        .unwrap();
        let find_id = |expected: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == expected))
                })
                .unwrap()
        };
        let target = find_id("target");
        let other = find_id("other");
        let viewport = Size::new(320.0, 200.0);
        let base = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document.clone(),
            &[],
            viewport,
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState::default(),
        )
        .unwrap();

        assert!(
            render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed(
                &document,
                &[],
                viewport,
                &FixedMeasurer,
                &Default::default(),
                StyleInteractionState {
                    focus_target: Some(other),
                    ..StyleInteractionState::default()
                },
                &base.styles,
            )
            .unwrap()
            .is_none()
        );

        let focused =
            render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed(
                &document,
                &[],
                viewport,
                &FixedMeasurer,
                &Default::default(),
                StyleInteractionState {
                    focus_target: Some(target),
                    ..StyleInteractionState::default()
                },
                &base.styles,
            )
            .unwrap()
            .expect("focused target changes computed styles");
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(focused.styles.get(target).color, expected);
        assert!(focused.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if focused.display_list.text_sources.source(*source) == Some("Focused text")
                    && *color == expected
        )));
    }

    #[test]
    fn focus_preflight_renders_and_clears_text_input_caret_without_style_changes() {
        let document =
            acro_html::parse("<input id='field' value='x'><p id='other'>Plain text</p>").unwrap();
        let field = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        let other = document
            .node_ids()
            .find(|node| {
                matches!(document.node(*node).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "other"))
            })
            .unwrap();
        let viewport = Size::new(320.0, 200.0);
        let base = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document.clone(),
            &[],
            viewport,
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState::default(),
        )
        .unwrap();

        let focused = render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed(
            &document,
            &[],
            viewport,
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState {
                focus_target: Some(field),
                ..StyleInteractionState::default()
            },
            &base.styles,
        )
        .unwrap()
        .expect("text-input focus changes caret paint");
        let caret = focused.layout.text_input_caret.unwrap();

        assert!(focused.styles.has_same_computed_values(&base.styles));
        assert!(focused.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, color }
                if *rect == caret.rect && *color == caret.color
        )));

        let blurred = render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed(
            &document,
            &[],
            viewport,
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState {
                focus_target: Some(other),
                ..StyleInteractionState::default()
            },
            &focused.styles,
        )
        .unwrap()
        .expect("moving focus away clears caret paint");
        assert!(blurred.layout.text_input_caret.is_none());
        assert!(blurred.styles.has_same_computed_values(&base.styles));
    }

    #[test]
    fn transformed_textarea_expansion_stays_atomic_across_rows_and_maps_pointer_caret() {
        let mut document = acro_html::parse(
            "<textarea id='area' rows='2' style='width:8px;height:80px;padding:0;border:0;text-transform:uppercase'>a\nßx</textarea>",
        )
        .unwrap();
        let textarea = document
            .node_ids()
            .find(|&node_id| {
                matches!(document.node(node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("textarea") && element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "area"))
            })
            .unwrap();
        assert_eq!(
            document.set_text_input_selection_offsets(textarea, 4, 4),
            Ok(true)
        );

        let output = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document,
            &[],
            Size::new(120.0, 120.0),
            &FixedMeasurer,
            &ImageResources::default(),
            StyleInteractionState {
                focus_target: Some(textarea),
                ..StyleInteractionState::default()
            },
        )
        .unwrap();
        let rows = output
            .layout
            .text
            .iter()
            .filter(|fragment| fragment.node == textarea)
            .collect::<Vec<_>>();
        let source = output
            .layout
            .text_input_hit_fragment
            .as_ref()
            .unwrap()
            .source
            .unwrap();

        assert_eq!(output.layout.text_sources.source(source), Some("a\nßx"));
        assert_eq!(
            output.layout.text_sources.rendered_source(source),
            Some("A\nSSX")
        );
        assert_eq!(
            rows.len(),
            3,
            "ranges={:?}, total_rows={}",
            rows.iter()
                .map(|fragment| (fragment.range.start, fragment.range.len))
                .collect::<Vec<_>>(),
            output
                .layout
                .text_input_hit_fragment
                .as_ref()
                .unwrap()
                .total_visual_line_count
        );
        assert_eq!(
            rows.iter()
                .map(|fragment| (fragment.range.start, fragment.range.len))
                .collect::<Vec<_>>(),
            [(0, 1), (2, 2), (4, 1)]
        );
        assert_eq!(
            output
                .layout
                .text_input_caret
                .as_ref()
                .unwrap()
                .rect
                .origin
                .y,
            rows[2].rect.origin.y
        );

        let hit = output.layout.text_input_hit_fragment.as_ref().unwrap();
        let expansion_line = hit.lines.as_deref().unwrap().get(1).unwrap();
        let point = Point::new(
            expansion_line.rect.origin.x + expansion_line.rect.size.width - 1.0,
            expansion_line.rect.origin.y + expansion_line.rect.size.height * 0.5,
        );
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let (_, source_offset) = hit_text_input_caret(
            &scene,
            ContentViewport::new(Rect::new(0.0, 0.0, 120.0, 120.0), Point::new(0.0, 0.0)),
            point,
        )
        .expect("pointer hit resolves to a textarea source caret");
        assert!(
            source_offset == 2 || source_offset == 4,
            "pointer caret {source_offset} must stay on the ß grapheme boundary"
        );
    }

    #[test]
    fn focus_within_styles_reach_rendered_descendant_text() {
        let document = acro_html::parse(
            "<style>#ancestor:focus-within { color: red; }</style><div id='ancestor'><p id='target'>Focused descendant</p></div>",
        )
        .unwrap();
        let find_id = |expected: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == expected))
                })
                .unwrap()
        };
        let ancestor = find_id("ancestor");
        let target = find_id("target");
        let output = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState {
                focus_target: Some(target),
                ..StyleInteractionState::default()
            },
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(ancestor).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Focused descendant")
                    && *color == expected
        )));
    }

    #[test]
    fn focus_visible_styles_reach_rendered_target_text() {
        let document = acro_html::parse(
            "<style>#target:focus-visible { color: red; } #ancestor:focus-visible { color: blue; }</style><div id='ancestor'><p id='target'>Visible focus</p></div>",
        )
        .unwrap();
        let find_id = |expected: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == expected))
                })
                .unwrap()
        };
        let ancestor = find_id("ancestor");
        let target = find_id("target");
        let expected = acro_style::Color::rgb(255, 0, 0);
        let output = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState {
                focus_target: Some(target),
                focus_visible_target: Some(target),
                ..StyleInteractionState::default()
            },
        )
        .unwrap();

        assert_eq!(output.styles.get(target).color, expected);
        assert_ne!(
            output.styles.get(ancestor).color,
            acro_style::Color::rgb(0, 0, 255)
        );
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Visible focus")
                    && *color == expected
        )));
    }

    #[test]
    fn disabled_fieldset_state_reaches_rendered_button_text() {
        let document = acro_html::parse(
            "<style>button:disabled { color: red; }</style><fieldset disabled><button id='target'>Disabled button</button></fieldset>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(acro_dom::NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Disabled button")
                    && *color == expected
        )));
    }

    #[test]
    fn required_control_selector_reaches_rendered_label_text() {
        let document = acro_html::parse(
            "<style>input:required + label { color: red; }</style><input type='text' required><label id='target'>Required control</label>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(acro_dom::NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Required control")
                    && *color == expected
        )));
    }

    #[test]
    fn optional_control_selector_reaches_rendered_label_text() {
        let document = acro_html::parse(
            "<style>input:optional + label { color: red; }</style><input type='text'><label id='target'>Optional control</label>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(acro_dom::NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Optional control")
                    && *color == expected
        )));
    }

    #[test]
    fn text_input_mutability_selectors_reach_rendered_label_text() {
        let document = acro_html::parse(
            "<style>input:read-write + label { color: red; } input:read-only + label { color: blue; }</style><input type='text'><label id='editable-label'>Editable control</label><input type='text' readonly><label id='readonly-label'>Read-only control</label>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(acro_dom::NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == id))
                })
                .unwrap()
        };
        let editable_label = find("editable-label");
        let readonly_label = find("readonly-label");
        let output = render_document_with_linked_stylesheets(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let editable_color = acro_style::Color::rgb(255, 0, 0);
        let readonly_color = acro_style::Color::rgb(0, 0, 255);

        assert_eq!(output.styles.get(editable_label).color, editable_color);
        assert_eq!(output.styles.get(readonly_label).color, readonly_color);
        for (text, color) in [
            ("Editable control", editable_color),
            ("Read-only control", readonly_color),
        ] {
            assert!(output.display_list.commands.iter().any(|command| matches!(
                command,
                DisplayCommand::DrawText { source, color: actual_color, .. }
                    if output.display_list.text_sources.source(*source) == Some(text)
                        && *actual_color == color
            )));
        }
    }

    #[test]
    fn checked_checkbox_selector_reaches_rendered_adjacent_label_text() {
        let mut document = acro_html::parse(
            "<style>input:checked + label { color: red; }</style><input id='checkbox' type='checkbox'><label id='target'>Checked option</label>",
        )
        .unwrap();
        let checkbox = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(acro_dom::NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "checkbox"))
            })
            .unwrap();
        assert_eq!(document.set_checkbox_checkedness(checkbox, true), Ok(true));
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Checked option")
                    && *color == expected
        )));
    }

    #[test]
    fn indeterminate_checkbox_style_change_reaches_rendered_label_text() {
        let mut document = acro_html::parse(
            "<style>input:indeterminate + label { color: red; }</style><input id='checkbox' type='checkbox'><label id='target'>Mixed selection</label>",
        )
        .unwrap();
        let find = |document: &acro_dom::Document, id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        };
        let checkbox = find(&document, "checkbox");
        let target = find(&document, "target");
        let viewport = Size::new(320.0, 200.0);
        let initial = render_document_with_linked_stylesheets(
            document.clone(),
            &[],
            viewport,
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);
        assert_ne!(initial.styles.get(target).color, expected);

        assert_eq!(document.set_input_indeterminate(checkbox, true), Ok(true));
        let changed =
            render_document_with_linked_stylesheets_and_images_with_hover_target_if_styles_changed(
                &document,
                &[],
                viewport,
                &FixedMeasurer,
                &ImageResources::default(),
                None,
                &initial.styles,
            )
            .unwrap()
            .expect("indeterminate state changes the adjacent label style");

        assert_eq!(changed.styles.get(target).color, expected);
        assert!(changed.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if changed.display_list.text_sources.source(*source) == Some("Mixed selection")
                    && *color == expected
        )));
    }

    #[test]
    fn checked_selected_option_reaches_rendered_option_text() {
        let document = acro_html::parse(
            "<style>option:checked { color: red; }</style><select><option id='target' selected>Selected option text</option><option>Unselected option text</option></select>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Selected option text")
                    && *color == expected
        )));
    }

    #[test]
    fn active_styles_reach_rendered_text_commands() {
        let document = acro_html::parse(
            "<style>#target:active { color: red; }</style><p id='target'>Active text</p><p>Plain text</p>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState {
                active_target: Some(target),
                ..StyleInteractionState::default()
            },
        )
        .unwrap();
        let expected = acro_style::Color::rgb(255, 0, 0);

        assert_eq!(output.styles.get(target).color, expected);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Active text")
                    && *color == expected
        )));
    }

    #[test]
    fn target_styles_reach_rendered_text_and_background_commands() {
        let document = acro_html::parse(
            "<style>#target:target { color: red; background-color: #123456; }</style><p id='target'>Target text</p><p>Other text</p>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document,
            &[],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
            &Default::default(),
            StyleInteractionState {
                target_target: Some(target),
                ..StyleInteractionState::default()
            },
        )
        .unwrap();
        let expected_text = acro_style::Color::rgb(255, 0, 0);
        let expected_background = acro_style::Color::rgb(18, 52, 86);
        let target_box = output
            .layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == target)
            .unwrap();

        assert_eq!(output.styles.get(target).color, expected_text);
        assert_eq!(output.styles.get(target).background, expected_background);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Target text")
                    && *color == expected_text
        )));
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, color }
                if *rect == target_box.rect && *color == expected_background
        )));
    }

    #[test]
    fn css_color_4_hex_alpha_reaches_rendered_text_and_background_commands() {
        let output = render_html(
            "<style>#target { color: #f008; background-color: #12345680; }</style><p id='target'>Alpha text</p>",
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let target = output
            .document
            .node_ids()
            .find(|node_id| {
                matches!(output.document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();
        let expected_text = acro_style::Color::rgba(255, 0, 0, 136);
        let expected_background = acro_style::Color::rgba(0x12, 0x34, 0x56, 0x80);
        let target_box = output
            .layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == target)
            .unwrap();

        assert_eq!(output.styles.get(target).color, expected_text);
        assert_eq!(output.styles.get(target).background, expected_background);
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, color, .. }
                if output.display_list.text_sources.source(*source) == Some("Alpha text")
                    && *color == expected_text
        )));
        assert!(output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, color }
                if *rect == target_box.rect && *color == expected_background
        )));
    }

    #[test]
    fn hover_preflight_skips_layout_when_computed_styles_are_unchanged() {
        let document = acro_html::parse(
            "<style>#target:hover { color: red; }</style><p id='target'>Hovered</p><p id='other'>Plain</p>",
        )
        .unwrap();
        let find_id = |expected: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == expected))
                })
                .unwrap()
        };
        let target = find_id("target");
        let other = find_id("other");
        let viewport = Size::new(320.0, 200.0);
        let base = render_document_with_linked_stylesheets_and_images_with_hover_target(
            document.clone(),
            &[],
            viewport,
            &FixedMeasurer,
            &Default::default(),
            None,
        )
        .unwrap();

        assert!(
            render_document_with_linked_stylesheets_and_images_with_hover_target_if_styles_changed(
                &document,
                &[],
                viewport,
                &FixedMeasurer,
                &Default::default(),
                Some(other),
                &base.styles,
            )
            .unwrap()
            .is_none()
        );

        let hovered =
            render_document_with_linked_stylesheets_and_images_with_hover_target_if_styles_changed(
                &document,
                &[],
                viewport,
                &FixedMeasurer,
                &Default::default(),
                Some(target),
                &base.styles,
            )
            .unwrap()
            .expect("hover style changes the computed tree");
        assert_eq!(
            hovered.styles.get(target).color,
            acro_style::Color::rgb(255, 0, 0)
        );
    }

    #[test]
    fn hover_preflight_detects_overscroll_sidecar_changes() {
        let document = acro_html::parse(
            "<style>#target:hover { overscroll-behavior-y: contain; }</style><div id='target'>Target</div>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let viewport = Size::new(320.0, 200.0);
        let base = render_document_with_linked_stylesheets_and_images_with_hover_target(
            document.clone(),
            &[],
            viewport,
            &FixedMeasurer,
            &Default::default(),
            None,
        )
        .unwrap();

        let hovered =
            render_document_with_linked_stylesheets_and_images_with_hover_target_if_styles_changed(
                &document,
                &[],
                viewport,
                &FixedMeasurer,
                &Default::default(),
                Some(target),
                &base.styles,
            )
            .unwrap()
            .expect("overscroll-only hover style changes the computed tree");

        assert_eq!(
            hovered.styles.overscroll_behavior(&document, target).y,
            acro_style::OverscrollBehavior::Contain
        );
        assert!(!hovered.styles.has_same_computed_values(&base.styles));
    }

    #[test]
    fn hover_preflight_detects_scrollbar_sidecar_changes() {
        let document = acro_html::parse(
            "<style>#target:hover { scrollbar-width: thin; scrollbar-color: red blue; }</style><div id='target'>Target</div>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .unwrap();
        let viewport = Size::new(320.0, 200.0);
        let base = render_document_with_linked_stylesheets_and_images_with_hover_target(
            document.clone(),
            &[],
            viewport,
            &FixedMeasurer,
            &Default::default(),
            None,
        )
        .unwrap();

        let hovered =
            render_document_with_linked_stylesheets_and_images_with_hover_target_if_styles_changed(
                &document,
                &[],
                viewport,
                &FixedMeasurer,
                &Default::default(),
                Some(target),
                &base.styles,
            )
            .unwrap()
            .expect("scrollbar-only hover style changes the computed tree");

        let scrollbar = hovered.styles.scrollbar_style(&document, target);
        assert_eq!(scrollbar.width, acro_style::ScrollbarWidth::Thin);
        assert_eq!(
            scrollbar.color,
            acro_style::ScrollbarColor::Explicit {
                thumb: acro_style::Color::rgb(255, 0, 0),
                track: acro_style::Color::rgb(0, 0, 255),
            }
        );
        assert!(!hovered.styles.has_same_computed_values(&base.styles));
    }

    #[test]
    fn supplied_linked_stylesheet_text_reaches_layout_and_paint() {
        let document = acro_html::parse(
            "<html><head><link rel='stylesheet' href='site.css'></head><body><p id='target'>hidden by linked CSS</p></body></html>",
        )
        .unwrap();
        let link = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "link")
            })
            .unwrap();
        let target = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();
        let output = render_document_with_linked_stylesheets(
            document,
            &[LinkedStylesheetSource {
                link_node: link,
                source: "#target { display: none; }",
            }],
            Size::new(320.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();

        assert_eq!(output.styles.get(target).display, acro_style::Display::None);
        assert!(output.layout.text.is_empty());
        assert!(
            !output
                .display_list
                .commands
                .iter()
                .any(|command| matches!(command, DisplayCommand::DrawText { .. }))
        );
    }

    #[test]
    fn stylesheet_media_groups_track_the_render_viewport() {
        fn assert_stylesheet_state(width: f32, should_hide: bool) {
            let document = acro_html::parse(
                "<html><head><style media='screen and (min-width: 320px)'>#attributed { display: none; }</style><style>@media screen and (min-width: 320px) { #embedded { display: none; } }</style><link rel='stylesheet' href='wide.css' media='screen and (min-width: 320px)'></head><body><p id='target'>viewport</p><p id='embedded'>embedded media</p><p id='attributed'>style media</p></body></html>",
            )
            .unwrap();
            let link = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if &*element.tag_name == "link")
                })
                .unwrap();
            let target = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
                })
                .unwrap();
            let embedded = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "embedded"))
                })
                .unwrap();
            let attributed = document
                .node_ids()
                .find(|id| {
                    matches!(document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "attributed"))
                })
                .unwrap();
            let output = render_document_with_linked_stylesheets(
                document,
                &[LinkedStylesheetSource {
                    link_node: link,
                    source: "#target { display: none; }",
                }],
                Size::new(width, 200.0),
                &FixedMeasurer,
            )
            .unwrap();

            assert_eq!(
                output.styles.get(target).display == acro_style::Display::None,
                should_hide
            );
            assert_eq!(
                output.styles.get(embedded).display == acro_style::Display::None,
                should_hide
            );
            assert_eq!(
                output.styles.get(attributed).display == acro_style::Display::None,
                should_hide
            );
        }

        assert_stylesheet_state(320.0, true);
        assert_stylesheet_state(319.0, false);
    }

    #[test]
    fn body_background_clears_the_canvas_without_painting_a_body_box() {
        let output = render_html(
            "<style>body { background-color: #123456; }</style><p>content</p>",
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let body = output
            .document
            .node_ids()
            .find(|id| {
                matches!(output.document.node(*id).map(|node| node.kind()),
                Some(acro_dom::NodeKind::Element(element)) if &*element.tag_name == "body")
            })
            .unwrap();
        let body_box = output
            .layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == body)
            .unwrap();

        assert_eq!(output.layout.canvas_background.source, Some(body));
        assert_eq!(
            output.layout.canvas_background.color,
            acro_style::Color::rgb(18, 52, 86)
        );
        assert!(matches!(
            output.display_list.commands.first(),
            Some(DisplayCommand::ClearCanvas { color })
                if *color == acro_style::Color::rgb(18, 52, 86)
        ));
        assert!(!output.display_list.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, .. } if *rect == body_box.rect
        )));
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
            DisplayCommand::FillRoundedRect { .. } => true,
            DisplayCommand::FillRoundedBorder { .. } => true,
            DisplayCommand::DrawImage { resource, .. } => scene.image_resource(*resource).is_some(),
            DisplayCommand::ClearCanvas { .. } => true,
            DisplayCommand::BeginViewportFixed => true,
            DisplayCommand::BeginViewportOverlay => true,
            DisplayCommand::SetClip { .. } => true,
            DisplayCommand::SetClipContext { .. } => true,
            DisplayCommand::DrawViewportText { .. } => true,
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
            DisplayCommand::FillRoundedRect { .. } => true,
            DisplayCommand::FillRoundedBorder { .. } => true,
            DisplayCommand::DrawImage { resource, .. } => scene.image_resource(*resource).is_some(),
            DisplayCommand::ClearCanvas { .. } => true,
            DisplayCommand::BeginViewportFixed => true,
            DisplayCommand::BeginViewportOverlay => true,
            DisplayCommand::SetClip { .. } => true,
            DisplayCommand::SetClipContext { .. } => true,
            DisplayCommand::DrawViewportText { .. } => true,
        }));
    }

    #[test]
    fn retained_scene_keeps_decoded_images_after_document_and_owner_drop() {
        let mut builder = ImageResourcesBuilder::default();
        let image_id = builder
            .push_encoded(
                "memory:explicit.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let output = render_html_with_images(
            "<img src='memory:explicit.png' width='80' height='36'>",
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        drop(images);

        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        drop(output);

        let image = scene.image_resource(image_id).unwrap();
        assert_eq!((image.width(), image.height()), (32, 16));
        assert_eq!(image.rgba8().len(), 32 * 16 * 4);
        assert_eq!(scene.resource_stats().image_resource_count, 1);
        assert_eq!(scene.resource_stats().image_decoded_bytes, 32 * 16 * 4);
        assert_eq!(scene.image_hit_regions()[0].resource, Some(image_id));
        assert!(scene.commands().iter().any(|command| matches!(
            command,
            DisplayCommand::DrawImage { resource, .. } if *resource == image_id
        )));
        let region = scene.image_hit_regions()[0];
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());
        let point = Point::new(
            region.rect.origin.x + region.rect.size.width / 2.0,
            region.rect.origin.y + region.rect.size.height / 2.0,
        );
        let mut selection = ImageSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, point);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, point, false);
        assert_eq!(
            selection.selected_image(&scene).unwrap().resource,
            Some(image_id)
        );
        assert_eq!(selection.copy_alt_text(&scene), None);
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

    #[test]
    fn rendered_text_and_image_links_produce_typed_pointer_requests() {
        let output = render_html(
            "<a href='/text'>Open page</a><a href='/image'><img src='/missing' width='20' height='12'></a>",
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());
        let mut controller = LinkInteractionController::default();

        for expected_href in ["/text", "/image"] {
            let region = scene
                .link_hit_regions()
                .iter()
                .find(|region| &*region.target == expected_href)
                .unwrap();
            let expected_node = region.target_node;
            let point = Point::new(
                region.rect.origin.x + region.rect.size.width / 2.0,
                region.rect.origin.y + region.rect.size.height / 2.0,
            );
            controller.pointer_down(&scene, viewport, PointerButton::Primary, point);
            let outcome = controller.pointer_up(&scene, viewport, PointerButton::Primary, point);

            let request = outcome.activated_link.unwrap();
            assert_eq!(&*request.href, expected_href);
            assert_eq!(request.scene_generation, scene.generation());
            assert_eq!(request.source_node, expected_node);
        }
    }

    #[test]
    fn opacity_zero_parent_keeps_descendant_link_pointer_activation() {
        let output = render_html(
            "<div style='opacity:0'><a href='/hidden'>Hidden link</a></div>",
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert!(
            output
                .display_list
                .opacity_groups
                .iter()
                .any(|group| group.opacity == 0.0)
        );

        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene
            .link_hit_regions()
            .iter()
            .find(|region| &*region.target == "/hidden")
            .expect("opacity-zero descendant link remains in the scene hit data");
        let point = Point::new(
            region.rect.origin.x + region.rect.size.width / 2.0,
            region.rect.origin.y + region.rect.size.height / 2.0,
        );
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());
        let mut controller = LinkInteractionController::default();

        controller.pointer_down(&scene, viewport, PointerButton::Primary, point);
        let outcome = controller.pointer_up(&scene, viewport, PointerButton::Primary, point);

        let request = outcome
            .activated_link
            .expect("opacity-zero descendant link remains pointer-activatable");
        assert_eq!(&*request.href, "/hidden");
        assert_eq!(request.scene_generation, scene.generation());
        assert_eq!(request.source_node, region.target_node);
    }

    #[test]
    fn retained_scene_selection_copies_inline_text_and_hard_breaks_without_navigation() {
        let output = render_html(
            "<p>Alpha <a href='/target'>link</a><br>omega</p>",
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let first = scene
            .text_hit_regions()
            .iter()
            .find(|region| scene.text_source(region.source) == Some("Alpha "))
            .unwrap();
        let last = scene
            .text_hit_regions()
            .iter()
            .find(|region| scene.text_source(region.source) == Some("omega"))
            .unwrap();
        let start = Point::new(first.rect.origin.x + 1.0, first.rect.origin.y + 5.0);
        let end = Point::new(
            last.rect.origin.x + last.rect.size.width - 1.0,
            last.rect.origin.y + 5.0,
        );
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());
        let mut selection = TextSelectionController::default();
        let mut links = LinkInteractionController::default();

        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        links.pointer_down(&scene, viewport, PointerButton::Primary, start);
        selection.pointer_moved(&scene, viewport, end);
        links.pointer_moved(&scene, viewport, end);
        let link_outcome = links.pointer_up(&scene, viewport, PointerButton::Primary, end);
        selection.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            end,
            link_outcome.activated_link.is_some(),
        );

        assert!(link_outcome.activated_link.is_none());
        assert_eq!(
            selection.copy_selection(&scene).as_deref(),
            Some("Alpha link\nomega")
        );
        assert!(!selection.selection_rects().is_empty());
        let generation = scene.generation();
        assert!(scene.set_selection_rects(selection.selection_rects()));
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.selection_rects(), selection.selection_rects());
    }

    #[test]
    fn uppercase_expansion_selection_uses_source_offsets_and_copies_original_text() {
        let output = render_html(
            "<p style='text-transform:uppercase'>ﬀ</p>",
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some("ﬀ"));
        assert_eq!(scene.rendered_text_source(region.source), Some("FF"));
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 3 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 2 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        let selection_range = selection.selection().expect("text selected");
        assert_eq!(selection_range.anchor.offset, 0);
        assert_eq!(selection_range.focus.offset, 3);
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("ﬀ"));
        let rects = selection.selection_rects();
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].size.width, region.rect.size.width);
    }

    #[test]
    fn uppercase_full_width_selection_uses_source_offsets_and_copies_original_text() {
        let output = render_html(
            "<p style='text-transform:uppercase full-width'>ß</p>",
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some("ß"));
        assert_eq!(scene.rendered_text_source(region.source), Some("ＳＳ"));
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 2 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 6 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        let selection_range = selection.selection().expect("text selected");
        assert_eq!(selection_range.anchor.offset, 0);
        assert_eq!(selection_range.focus.offset, 2);
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("ß"));
    }

    #[test]
    fn lowercase_full_width_selection_uses_source_offsets_and_copies_original_text() {
        let output = render_html(
            "<p style='text-transform:lowercase full-width'>İ</p>",
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some("İ"));
        assert_eq!(scene.rendered_text_source(region.source), Some("ｉ\u{307}"));
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 2 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 5 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        let selection_range = selection.selection().expect("text selected");
        assert_eq!(selection_range.anchor.offset, 0);
        assert_eq!(selection_range.focus.offset, 2);
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("İ"));
    }

    #[test]
    fn lowercase_full_size_kana_selection_uses_source_offsets_and_copies_original_text() {
        let output = render_html(
            "<p style='text-transform:lowercase full-size-kana'>İぁ</p>",
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some("İぁ"));
        assert_eq!(
            scene.rendered_text_source(region.source),
            Some("i\u{307}あ")
        );
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 5 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 6 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        let selection_range = selection.selection().expect("text selected");
        assert_eq!(selection_range.anchor.offset, 0);
        assert_eq!(selection_range.focus.offset, 5);
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("İぁ"));
    }

    #[test]
    fn lowercase_expansion_selection_uses_source_offsets_and_copies_original_text() {
        let output = render_html(
            "<p style='text-transform:lowercase'>İ</p>",
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some("İ"));
        assert_eq!(scene.rendered_text_source(region.source), Some("i\u{307}"));
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 2 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 3 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        let selection_range = selection.selection().expect("text selected");
        assert_eq!(selection_range.anchor.offset, 0);
        assert_eq!(selection_range.focus.offset, 2);
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("İ"));
    }

    #[test]
    fn full_size_kana_selection_uses_source_offsets_and_copies_original_text() {
        let output = render_html(
            "<p style='text-transform:full-size-kana'>𛄲</p>",
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some("𛄲"));
        assert_eq!(scene.rendered_text_source(region.source), Some("こ"));
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 4 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 3 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        let selection_range = selection.selection().expect("text selected");
        assert_eq!(selection_range.anchor.offset, 0);
        assert_eq!(selection_range.focus.offset, 4);
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("𛄲"));
    }

    #[test]
    fn combined_full_width_and_full_size_kana_selection_copies_original_text() {
        let original = "ｧ𛄲";
        let output = render_html(
            &format!("<p style='text-transform:full-width full-size-kana'>{original}</p>"),
            Size::new(80.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some(original));
        assert_eq!(scene.rendered_text_source(region.source), Some("アこ"));
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 7 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 6 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        assert_eq!(selection.copy_selection(&scene).as_deref(), Some(original));
    }

    #[test]
    fn uppercase_grapheme_boundary_change_keeps_source_selection_and_copy() {
        let original = "α\u{0345}";
        let output = render_html(
            &format!("<p style='text-transform:uppercase'>{original}</p>"),
            Size::new(80.0, 40.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = scene.text_hit_regions().first().unwrap();
        assert_eq!(scene.text_source(region.source), Some(original));
        assert_eq!(scene.rendered_text_source(region.source), Some("ΑΙ"));
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 4 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 4 }
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 80.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        let selection_range = selection.selection().expect("text selected");
        assert_eq!(selection_range.anchor.offset, 0);
        assert_eq!(selection_range.focus.offset, 4);
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some(original));
        let rects = selection.selection_rects();
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].size.width, region.rect.size.width);
    }

    #[test]
    fn full_width_unicode_rendering_keeps_link_selection_and_copy_source() {
        let output = render_html(
            "<a href='/target' style='text-transform:full-width;white-space:pre'>¢ !</a>",
            Size::new(120.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let fragment = &output.layout.text[0];
        assert_eq!(fragment.rect.size.width, 48.0);
        assert_eq!(fragment.range, acro_layout::TextRange { start: 0, len: 9 });
        assert_eq!(
            output.layout.text_sources.source(fragment.source),
            Some("¢ !")
        );
        assert_eq!(
            output.layout.text_sources.rendered_source(fragment.source),
            Some("￠　！")
        );

        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let region = &scene.text_hit_regions()[0];
        assert_eq!(region.range, acro_layout::TextRange { start: 0, len: 4 });
        assert_eq!(
            region.rendered_range,
            acro_layout::TextRange { start: 0, len: 9 }
        );
        assert_eq!(scene.text_source(region.source), Some("¢ !"));
        assert_eq!(scene.rendered_text_source(region.source), Some("￠　！"));
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 120.0, 40.0), Point::default());
        let start = Point::new(region.rect.origin.x + 1.0, region.rect.origin.y + 5.0);
        let end = Point::new(
            region.rect.origin.x + region.rect.size.width - 1.0,
            region.rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("¢ !"));
        let point = Point::new(
            region.rect.origin.x + region.rect.size.width * 0.75,
            region.rect.origin.y + 1.0,
        );
        assert_eq!(
            scene
                .hit_test_link_and_cursor(point, Point::default())
                .0
                .map(|link| link.target.as_ref()),
            Some("/target")
        );
    }

    #[test]
    fn collapsed_full_width_space_keeps_selection_and_original_copy_source() {
        let output = render_html(
            "<a href='/target'>x<span style='text-transform:full-width full-size-kana'> </span>x</a>",
            Size::new(100.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let regions = scene.text_hit_regions();
        assert_eq!(regions.len(), 2);
        assert_eq!(scene.text_source(regions[0].source), Some("x"));
        assert_eq!(scene.text_source(regions[1].source), Some("x"));
        assert_eq!(regions[1].rect.origin.x - regions[0].rect.origin.x, 24.0);

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 40.0), Point::default());
        let start = Point::new(
            regions[0].rect.origin.x + 1.0,
            regions[0].rect.origin.y + 5.0,
        );
        let end = Point::new(
            regions[1].rect.origin.x + regions[1].rect.size.width - 1.0,
            regions[1].rect.origin.y + 5.0,
        );
        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("x x"));
        let collapsed_gap_midpoint = regions[0].rect.origin.x + regions[0].rect.size.width
            - regions[0].collapsed_spacing * 0.5;
        assert!(selection.selection_rects().iter().any(|rect| {
            collapsed_gap_midpoint >= rect.origin.x
                && collapsed_gap_midpoint < rect.origin.x + rect.size.width
        }));

        let mut selection_from_gap = TextSelectionController::default();
        selection_from_gap.pointer_down(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(collapsed_gap_midpoint, regions[0].rect.origin.y + 5.0),
            false,
        );
        selection_from_gap.pointer_moved(&scene, viewport, end);
        selection_from_gap.pointer_up(&scene, viewport, PointerButton::Primary, end, false);
        assert_eq!(
            selection_from_gap.copy_selection(&scene).as_deref(),
            Some("x")
        );
        let anchor = selection_from_gap.selection().unwrap().anchor;
        assert_eq!(anchor.source, regions[0].source);
        assert_eq!(anchor.offset, 1);
        assert!(selection_from_gap.selection_rects().iter().any(|rect| {
            collapsed_gap_midpoint >= rect.origin.x
                && collapsed_gap_midpoint < rect.origin.x + rect.size.width
        }));
    }

    #[test]
    fn rtl_collapsed_full_width_gap_keeps_hit_caret_selection_and_copy_source() {
        let output = render_html(
            "<a href='/target' style='text-transform:full-width'>אב גב</a>",
            Size::new(120.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let regions = scene.text_hit_regions();
        assert_eq!(regions.len(), 2);
        assert_eq!(scene.text_source(regions[0].source), Some("אב גב"));
        assert_eq!(scene.text_source(regions[1].source), Some("אב גב"));

        let gap_midpoint = Point::new(
            regions[0].rect.origin.x + regions[0].rect.size.width + 8.0,
            regions[0].rect.origin.y + 5.0,
        );
        assert_eq!(
            scene.hit_test_link(gap_midpoint, Point::default()),
            Some("/target")
        );

        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 120.0, 40.0), Point::default());
        let mut selection = TextSelectionController::default();
        selection.pointer_down(
            &scene,
            viewport,
            PointerButton::Primary,
            gap_midpoint,
            false,
        );
        assert!(selection.has_pending_gesture());
        let end = Point::new(
            regions[0].rect.origin.x + regions[0].rect.size.width - 1.0,
            regions[0].rect.origin.y + 5.0,
        );
        selection.pointer_moved(&scene, viewport, end);
        assert_eq!(
            selection
                .selection()
                .map(|selection| selection.anchor.offset),
            Some(4)
        );
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("גב"));
        assert!(selection.selection_rects().iter().any(|rect| {
            gap_midpoint.x >= rect.origin.x && gap_midpoint.x < rect.origin.x + rect.size.width
        }));
    }

    #[test]
    fn retained_scene_selection_crosses_inline_wrappers_and_mixed_direction_text() {
        let output = render_html(
            "<p>before <span>inside <b>bold</b></span> עברית mixed <i>tail</i></p>",
            Size::new(1200.0, 200.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let first = scene
            .text_hit_regions()
            .iter()
            .find(|region| scene.text_source(region.source) == Some("before "))
            .unwrap();
        let last = scene
            .text_hit_regions()
            .iter()
            .find(|region| scene.text_source(region.source) == Some("tail"))
            .unwrap();
        let start = Point::new(first.rect.origin.x + 1.0, first.rect.origin.y + 5.0);
        let end = Point::new(
            last.rect.origin.x + last.rect.size.width - 1.0,
            last.rect.origin.y + 5.0,
        );
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 1200.0, 200.0), Point::default());
        let mut selection = TextSelectionController::default();

        selection.pointer_down(&scene, viewport, PointerButton::Primary, start, false);
        selection.pointer_moved(&scene, viewport, end);
        selection.pointer_up(&scene, viewport, PointerButton::Primary, end, false);

        assert_eq!(
            selection.copy_selection(&scene).as_deref(),
            Some("before inside bold עברית mixed tail")
        );
        assert_eq!(selection.selection_rects().len(), 1);
    }

    #[test]
    fn retained_scene_drag_selects_a_linked_broken_image_and_copies_its_alt_text() {
        let output = render_html(
            "<a href='/image'><img src='/missing' alt='missing diagram' width='20' height='12'></a>",
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());
        let image = scene.image_hit_regions()[0];
        let start = Point::new(
            image.rect.origin.x + image.rect.size.width / 2.0,
            image.rect.origin.y + image.rect.size.height / 2.0,
        );
        let end = Point::new(start.x + 8.0, start.y + 6.0);
        let mut links = LinkInteractionController::default();
        let mut selection = ImageSelectionController::default();

        links.pointer_down(&scene, viewport, PointerButton::Primary, start);
        selection.pointer_down(&scene, viewport, PointerButton::Primary, start);
        links.pointer_moved(&scene, viewport, end);
        selection.pointer_moved(&scene, end);
        let link_outcome = links.pointer_up(&scene, viewport, PointerButton::Primary, end);
        let image_outcome = selection.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            end,
            link_outcome.activated_link.is_some(),
        );

        assert!(link_outcome.activated_link.is_none());
        assert!(image_outcome.drag_started);
        assert_eq!(selection.selected_image(&scene).unwrap().node, image.node);
        assert_eq!(selection.selected_image(&scene).unwrap().resource, None);
        assert_eq!(
            selection.copy_alt_text(&scene).as_deref(),
            Some("missing diagram")
        );
        assert_eq!(selection.selection_rects().len(), 4);
    }
}
