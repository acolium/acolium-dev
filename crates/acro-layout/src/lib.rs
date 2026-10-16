#![forbid(unsafe_code)]
//! Initial non-recursive normal-flow layout.

use std::sync::Arc;

use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;
use acro_geometry::{Point, Rect, Size};
use acro_style::{Color, Display, StyleTree};
use acro_text::{TextResourceId, TextResources, TextResourcesBuilder};

pub trait TextMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size;

    fn measure_styled(&self, text: &str, font_size: f32, _font_weight: u16, _italic: bool) -> Size {
        self.measure(text, font_size)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoxFragment {
    pub node: NodeId,
    pub rect: Rect,
    pub background: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextFragment {
    pub node: NodeId,
    pub source: TextResourceId,
    pub range: TextRange,
    pub rect: Rect,
    pub color: Color,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub link_target: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageFragment {
    pub node: NodeId,
    pub rect: Rect,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutOutput {
    pub boxes: Vec<BoxFragment>,
    pub text: Vec<TextFragment>,
    pub images: Vec<ImageFragment>,
    pub text_sources: TextResources,
    pub content_size: Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    TextNodeTooLarge,
    TooManyTextResources,
}

enum Event {
    Visit {
        node_id: NodeId,
        link_target: Option<Arc<str>>,
    },
    ExitBlock {
        box_index: usize,
        margin_bottom: f32,
        previous_line_start_x: f32,
    },
}

pub fn layout_document(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    measurer: &dyn TextMeasurer,
) -> Result<LayoutOutput, LayoutError> {
    let mut output = LayoutOutput::default();
    let mut text_sources = TextResourcesBuilder::default();
    let mut flow = Flow::new(viewport.width.max(0.0));
    let mut events = vec![Event::Visit {
        node_id: document.root(),
        link_target: None,
    }];

    while let Some(event) = events.pop() {
        match event {
            Event::Visit {
                node_id,
                link_target,
            } => {
                let Some(node) = document.node(node_id) else {
                    continue;
                };
                if let Some(next) = node.next_sibling() {
                    events.push(Event::Visit {
                        node_id: next,
                        link_target: link_target.clone(),
                    });
                }

                let style = styles.get(node_id);
                if style.display == Display::None {
                    continue;
                }

                match node.kind() {
                    NodeKind::Document => {
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target,
                            });
                        }
                    }
                    NodeKind::Element(element) if element.tag_name.as_ref() == "br" => {
                        if flow.line_height <= 0.0 {
                            flow.line_height = measurer
                                .measure_styled(
                                    " ",
                                    style.font_size,
                                    style.font_weight,
                                    style.italic,
                                )
                                .height;
                        }
                        flow.break_line();
                    }
                    NodeKind::Element(element) if element.tag_name.as_ref() == "img" => {
                        let width = image_dimension(element, "width", 300.0);
                        let height = image_dimension(element, "height", 150.0);
                        let rect = place_inline_image(width, height, style, measurer, &mut flow);
                        output.images.push(ImageFragment {
                            node: node_id,
                            rect,
                        });
                    }
                    NodeKind::Element(element) if style.display == Display::Block => {
                        let previous_line_start_x = flow.line_start_x;
                        flow.break_line();
                        flow.y += style.margin_top;
                        let box_index = output.boxes.len();
                        output.boxes.push(BoxFragment {
                            node: node_id,
                            rect: Rect::new(0.0, flow.y, flow.width, 0.0),
                            background: style.background,
                        });
                        events.push(Event::ExitBlock {
                            box_index,
                            margin_bottom: style.margin_bottom,
                            previous_line_start_x,
                        });
                        match element.tag_name.as_ref() {
                            "ul" | "ol" => flow.indent(24.0),
                            "li" => {
                                if let Some(label) = list_marker_label(document, node_id) {
                                    let source = text_sources
                                        .push(&label)
                                        .map_err(|_| LayoutError::TooManyTextResources)?;
                                    let range_len = u32::try_from(label.len())
                                        .map_err(|_| LayoutError::TextNodeTooLarge)?;
                                    let size = measurer.measure_styled(
                                        &label,
                                        style.font_size,
                                        style.font_weight,
                                        style.italic,
                                    );
                                    output.text.push(TextFragment {
                                        node: node_id,
                                        source,
                                        range: TextRange {
                                            start: 0,
                                            len: range_len,
                                        },
                                        rect: Rect::new(
                                            flow.line_start_x,
                                            flow.y,
                                            size.width,
                                            size.height,
                                        ),
                                        color: style.color,
                                        font_size: style.font_size,
                                        font_weight: style.font_weight,
                                        italic: style.italic,
                                        underline: style.underline,
                                        link_target: link_target.clone(),
                                    });
                                    flow.line_height = flow.line_height.max(size.height);
                                    flow.indent(24.0);
                                }
                            }
                            _ => {}
                        }
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target_for(element, link_target.as_ref()),
                            });
                        }
                    }
                    NodeKind::Element(element) => {
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target_for(element, link_target.as_ref()),
                            });
                        }
                    }
                    NodeKind::Text(text) => {
                        let source = text_sources
                            .push(text)
                            .map_err(|_| LayoutError::TooManyTextResources)?;
                        layout_text(
                            node_id,
                            source,
                            text,
                            style.font_size,
                            style.color,
                            style.font_weight,
                            style.italic,
                            style.underline,
                            link_target,
                            measurer,
                            &mut flow,
                            &mut output.text,
                        )?;
                    }
                }
            }
            Event::ExitBlock {
                box_index,
                margin_bottom,
                previous_line_start_x,
            } => {
                flow.break_line();
                let start_y = output.boxes[box_index].rect.origin.y;
                output.boxes[box_index].rect.size.height = (flow.y - start_y).max(0.0);
                flow.y += margin_bottom;
                flow.line_start_x = previous_line_start_x;
                flow.x = previous_line_start_x;
            }
        }
    }

    flow.break_line();
    output.content_size = Size::new(viewport.width.max(0.0), flow.y);
    output.text_sources = text_sources.finish();
    Ok(output)
}

fn link_target_for(
    element: &acro_dom::ElementData,
    inherited: Option<&Arc<str>>,
) -> Option<Arc<str>> {
    if element.tag_name.as_ref() == "a" {
        if let Some(href) = element
            .attributes
            .iter()
            .find(|attribute| &*attribute.name == "href")
        {
            return Some(Arc::from(href.value.as_ref()));
        }
    }
    inherited.cloned()
}

fn image_dimension(element: &acro_dom::ElementData, name: &str, fallback: f32) -> f32 {
    element
        .attributes
        .iter()
        .find(|attribute| &*attribute.name == name)
        .and_then(|attribute| {
            attribute
                .value
                .trim_matches(|character: char| character.is_ascii_whitespace())
                .parse::<u32>()
                .ok()
        })
        .map_or(fallback, |dimension| dimension as f32)
}

fn place_inline_image(
    width: f32,
    height: f32,
    style: acro_style::ComputedStyle,
    measurer: &dyn TextMeasurer,
    flow: &mut Flow,
) -> Rect {
    let space_width = if flow.pending_space && flow.x > flow.line_start_x {
        measurer
            .measure_styled(" ", style.font_size, style.font_weight, style.italic)
            .width
    } else {
        0.0
    };

    if flow.x > flow.line_start_x && flow.x + space_width + width > flow.width {
        flow.break_line();
    }
    if flow.pending_space && flow.x > flow.line_start_x {
        flow.x += space_width;
    }

    let rect = Rect::new(flow.x, flow.y, width, height);
    flow.x += width;
    flow.line_height = flow.line_height.max(height);
    flow.pending_space = false;
    rect
}

fn list_marker_label(document: &Document, item: NodeId) -> Option<String> {
    let parent = document.node(item)?.parent()?;
    let NodeKind::Element(list) = document.node(parent)?.kind() else {
        return None;
    };
    match list.tag_name.as_ref() {
        "ul" => Some("•".to_owned()),
        "ol" => {
            let mut ordinal = 1;
            for sibling in document.children(parent) {
                if sibling == item {
                    break;
                }
                if matches!(
                    document.node(sibling).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "li"
                ) {
                    ordinal += 1;
                }
            }
            Some(format!("{ordinal}."))
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_text(
    node: NodeId,
    source: TextResourceId,
    text: &str,
    font_size: f32,
    color: Color,
    font_weight: u16,
    italic: bool,
    underline: bool,
    link_target: Option<Arc<str>>,
    measurer: &dyn TextMeasurer,
    flow: &mut Flow,
    fragments: &mut Vec<TextFragment>,
) -> Result<(), LayoutError> {
    let mut run_start = 0;
    let mut run_is_whitespace = None;

    for (index, character) in text.char_indices() {
        let is_whitespace = character.is_whitespace();
        match run_is_whitespace {
            None => run_is_whitespace = Some(is_whitespace),
            Some(previous) if previous != is_whitespace => {
                emit_text_run(
                    node,
                    source,
                    text,
                    run_start,
                    index,
                    previous,
                    font_size,
                    color,
                    font_weight,
                    italic,
                    underline,
                    link_target.as_ref(),
                    measurer,
                    flow,
                    fragments,
                )?;
                run_start = index;
                run_is_whitespace = Some(is_whitespace);
            }
            _ => {}
        }
    }

    if let Some(is_whitespace) = run_is_whitespace {
        emit_text_run(
            node,
            source,
            text,
            run_start,
            text.len(),
            is_whitespace,
            font_size,
            color,
            font_weight,
            italic,
            underline,
            link_target.as_ref(),
            measurer,
            flow,
            fragments,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_text_run(
    node: NodeId,
    source: TextResourceId,
    text: &str,
    start: usize,
    end: usize,
    is_whitespace: bool,
    font_size: f32,
    color: Color,
    font_weight: u16,
    italic: bool,
    underline: bool,
    link_target: Option<&Arc<str>>,
    measurer: &dyn TextMeasurer,
    flow: &mut Flow,
    fragments: &mut Vec<TextFragment>,
) -> Result<(), LayoutError> {
    if is_whitespace {
        flow.pending_space = true;
        return Ok(());
    }

    let word = &text[start..end];
    let word_size = measurer.measure_styled(word, font_size, font_weight, italic);
    let space_width = if flow.pending_space && flow.x > flow.line_start_x {
        measurer
            .measure_styled(" ", font_size, font_weight, italic)
            .width
    } else {
        0.0
    };

    if flow.x > flow.line_start_x && flow.x + space_width + word_size.width > flow.width {
        flow.break_line();
    }
    if flow.pending_space && flow.x > flow.line_start_x {
        flow.x += space_width;
    }

    let range_start = u32::try_from(start).map_err(|_| LayoutError::TextNodeTooLarge)?;
    let range_len = u32::try_from(end - start).map_err(|_| LayoutError::TextNodeTooLarge)?;
    let rect = Rect {
        origin: Point::new(flow.x, flow.y),
        size: word_size,
    };
    fragments.push(TextFragment {
        node,
        source,
        range: TextRange {
            start: range_start,
            len: range_len,
        },
        rect,
        color,
        font_size,
        font_weight,
        italic,
        underline,
        link_target: link_target.cloned(),
    });
    flow.x += word_size.width;
    flow.line_height = flow.line_height.max(word_size.height);
    flow.pending_space = false;
    Ok(())
}

struct Flow {
    width: f32,
    x: f32,
    line_start_x: f32,
    y: f32,
    line_height: f32,
    pending_space: bool,
}

impl Flow {
    fn new(width: f32) -> Self {
        Self {
            width,
            x: 0.0,
            line_start_x: 0.0,
            y: 0.0,
            line_height: 0.0,
            pending_space: false,
        }
    }

    fn break_line(&mut self) {
        if self.x > self.line_start_x || self.line_height > 0.0 {
            self.y += self.line_height;
        }
        self.x = self.line_start_x;
        self.line_height = 0.0;
        self.pending_space = false;
    }

    fn indent(&mut self, amount: f32) {
        self.line_start_x = (self.line_start_x + amount).min(self.width);
        self.x = self.line_start_x;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    use acro_geometry::Size;
    use acro_html::parse;
    use acro_style::compute_styles;

    use super::{TextMeasurer, layout_document};

    struct FixedMeasurer;

    impl TextMeasurer for FixedMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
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
            fragment.underline && fragment.link_target.as_deref() == Some("/target")
        }));
        assert!(Arc::ptr_eq(
            linked[0].link_target.as_ref().unwrap(),
            linked[1].link_target.as_ref().unwrap()
        ));
        assert!(!outside.underline);
        assert!(outside.link_target.is_none());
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
}
