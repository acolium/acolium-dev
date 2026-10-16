#![forbid(unsafe_code)]
//! Initial non-recursive normal-flow layout.

use std::sync::Arc;

use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;
use acro_geometry::{Point, Rect, Size};
use acro_image::{ImageInfo, ImageResourceId, ImageResources};
use acro_style::{CanvasBackground, Color, Display, LineHeight, StyleTree};
use acro_text::{
    ShapedText, ShapedTextId, TextDirection, TextResourceId, TextResources, TextResourcesBuilder,
};
use unicode_bidi::BidiInfo;

pub use acro_text::TextRange;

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

    fn measure_styled(&self, text: &str, font_size: f32, _font_weight: u16, _italic: bool) -> Size {
        self.measure(text, font_size)
    }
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
    pub shaped_text: Option<ShapedTextId>,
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
    pub resource: Option<ImageResourceId>,
    pub rect: Rect,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutOutput {
    pub boxes: Vec<BoxFragment>,
    pub text: Vec<TextFragment>,
    pub images: Vec<ImageFragment>,
    pub text_sources: TextResources,
    pub canvas_background: CanvasBackground,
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
        ordered_list_ordinal: Option<u32>,
    },
    ExitBlock {
        box_index: usize,
        content_start_y: f32,
        specified_height: Option<f32>,
        padding_bottom: f32,
        margin_bottom: f32,
        previous_line_start_x: f32,
        previous_width: f32,
    },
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
    let mut output = LayoutOutput {
        canvas_background: styles.canvas_background(document),
        ..LayoutOutput::default()
    };
    let mut text_sources = TextResourcesBuilder::default();
    let mut flow = Flow::new(viewport.width.max(0.0));
    let mut events = vec![Event::Visit {
        node_id: document.root(),
        link_target: None,
        ordered_list_ordinal: None,
    }];

    while let Some(event) = events.pop() {
        match event {
            Event::Visit {
                node_id,
                link_target,
                ordered_list_ordinal,
            } => {
                let Some(node) = document.node(node_id) else {
                    continue;
                };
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
                                ordered_list_ordinal: None,
                            });
                        }
                    }
                    NodeKind::Element(element) if element.tag_name.as_ref() == "br" => {
                        let measured_height = measurer
                            .measure_styled(" ", style.font_size, style.font_weight, style.italic)
                            .height;
                        flow.line_height = flow.line_height.max(used_line_height(
                            style.line_height,
                            style.font_size,
                            measured_height,
                        ));
                        flow.break_line();
                    }
                    NodeKind::Element(element)
                        if element.tag_name.as_ref() == "img"
                            && style.display == Display::Block =>
                    {
                        let image_info = image_info(element, images);
                        let (width, height) = image_size(element, style, image_info);
                        flow.break_line();
                        flow.y += style.margin_top + style.padding_top;
                        let rect = Rect::new(
                            flow.line_start_x + style.margin_left + style.padding_left,
                            flow.y,
                            width,
                            height,
                        );
                        output.images.push(ImageFragment {
                            node: node_id,
                            resource: image_info.map(|info| info.id),
                            rect,
                        });
                        if image_info.is_none() {
                            append_image_alt_text(
                                node_id,
                                element,
                                style,
                                rect,
                                measurer,
                                &mut text_sources,
                                &mut output.text,
                            )?;
                        }
                        flow.y += height + style.padding_bottom + style.margin_bottom;
                        flow.x = flow.line_start_x;
                    }
                    NodeKind::Element(element) if element.tag_name.as_ref() == "img" => {
                        let image_info = image_info(element, images);
                        let (width, height) = image_size(element, style, image_info);
                        let rect = place_inline_image(width, height, style, measurer, &mut flow);
                        output.images.push(ImageFragment {
                            node: node_id,
                            resource: image_info.map(|info| info.id),
                            rect,
                        });
                        if image_info.is_none() {
                            append_image_alt_text(
                                node_id,
                                element,
                                style,
                                rect,
                                measurer,
                                &mut text_sources,
                                &mut output.text,
                            )?;
                        }
                    }
                    NodeKind::Element(element) if style.display == Display::Block => {
                        let previous_line_start_x = flow.line_start_x;
                        let previous_width = flow.width;
                        flow.break_line();
                        flow.y += style.margin_top;
                        let box_x = flow.line_start_x + style.margin_left;
                        let content_width = style.width.unwrap_or_else(|| {
                            (flow.width
                                - box_x
                                - style.margin_right
                                - style.padding_left
                                - style.padding_right)
                                .max(0.0)
                        });
                        let box_width = content_width + style.padding_left + style.padding_right;
                        let box_index = output.boxes.len();
                        output.boxes.push(BoxFragment {
                            node: node_id,
                            rect: Rect::new(box_x, flow.y, box_width, 0.0),
                            background: style.background,
                        });
                        let content_start_y = flow.y + style.padding_top;
                        events.push(Event::ExitBlock {
                            box_index,
                            content_start_y,
                            specified_height: style.height,
                            padding_bottom: style.padding_bottom,
                            margin_bottom: style.margin_bottom,
                            previous_line_start_x,
                            previous_width,
                        });
                        flow.y = content_start_y;
                        flow.line_start_x = box_x + style.padding_left;
                        flow.x = flow.line_start_x;
                        flow.width = flow.line_start_x + content_width;
                        match element.tag_name.as_ref() {
                            "ul" | "ol" => flow.indent(24.0),
                            "li" => {
                                if let Some(label) =
                                    list_marker_label(document, node_id, ordered_list_ordinal)
                                {
                                    let source = text_sources
                                        .push(&label)
                                        .map_err(|_| LayoutError::TooManyTextResources)?;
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
                                    let shaped_text = shaped
                                        .map(|shaped| text_sources.push_shaped(shaped))
                                        .transpose()
                                        .map_err(|_| LayoutError::TooManyTextResources)?;
                                    output.text.push(TextFragment {
                                        node: node_id,
                                        source,
                                        range: TextRange {
                                            start: 0,
                                            len: range_len,
                                        },
                                        shaped_text,
                                        rect: Rect::new(
                                            flow.line_start_x,
                                            flow.y
                                                + (used_line_height(
                                                    style.line_height,
                                                    style.font_size,
                                                    size.height,
                                                ) - size.height)
                                                    * 0.5,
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
                                    flow.line_height = flow.line_height.max(used_line_height(
                                        style.line_height,
                                        style.font_size,
                                        size.height,
                                    ));
                                    flow.indent(24.0);
                                }
                            }
                            _ => {}
                        }
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target_for(element, link_target.as_ref()),
                                ordered_list_ordinal: (element.tag_name.as_ref() == "ol")
                                    .then_some(1),
                            });
                        }
                    }
                    NodeKind::Element(element) => {
                        if let Some(child) = node.first_child() {
                            events.push(Event::Visit {
                                node_id: child,
                                link_target: link_target_for(element, link_target.as_ref()),
                                ordered_list_ordinal: (element.tag_name.as_ref() == "ol")
                                    .then_some(1),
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
                            style.line_height,
                            style.color,
                            style.font_weight,
                            style.italic,
                            style.underline,
                            link_target,
                            measurer,
                            &mut text_sources,
                            &mut flow,
                            &mut output.text,
                        )?;
                    }
                }
            }
            Event::ExitBlock {
                box_index,
                content_start_y,
                specified_height,
                padding_bottom,
                margin_bottom,
                previous_line_start_x,
                previous_width,
            } => {
                flow.break_line();
                if let Some(height) = specified_height {
                    flow.y = flow.y.max(content_start_y + height);
                }
                flow.y += padding_bottom;
                let start_y = output.boxes[box_index].rect.origin.y;
                output.boxes[box_index].rect.size.height = (flow.y - start_y).max(0.0);
                flow.y += margin_bottom;
                flow.width = previous_width;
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

fn image_attribute<'a>(element: &'a acro_dom::ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value.as_ref())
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

fn image_size(
    element: &acro_dom::ElementData,
    style: acro_style::ComputedStyle,
    image_info: Option<ImageInfo>,
) -> (f32, f32) {
    let width = style.width.or_else(|| image_dimension(element, "width"));
    let height = style.height.or_else(|| image_dimension(element, "height"));
    let intrinsic = image_info.map(|info| (info.width as f32, info.height as f32));
    match (width, height, intrinsic) {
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
    }
}

fn append_image_alt_text(
    node: NodeId,
    element: &acro_dom::ElementData,
    style: acro_style::ComputedStyle,
    rect: Rect,
    measurer: &dyn TextMeasurer,
    text_resources: &mut TextResourcesBuilder,
    fragments: &mut Vec<TextFragment>,
) -> Result<(), LayoutError> {
    let Some(alt) = image_attribute(element, "alt").filter(|alt| !alt.is_empty()) else {
        return Ok(());
    };
    let source = text_resources
        .push(alt)
        .map_err(|_| LayoutError::TooManyTextResources)?;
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
    let shaped_text = shaped
        .map(|shaped| text_resources.push_shaped(shaped))
        .transpose()
        .map_err(|_| LayoutError::TooManyTextResources)?;
    fragments.push(TextFragment {
        node,
        source,
        range: TextRange {
            start: 0,
            len: range_len,
        },
        shaped_text,
        rect: Rect::new(rect.origin.x, rect.origin.y, size.width, size.height),
        color: style.color,
        font_size: style.font_size,
        font_weight: style.font_weight,
        italic: style.italic,
        underline: false,
        link_target: None,
    });
    Ok(())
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

fn list_marker_label(
    document: &Document,
    item: NodeId,
    ordered_list_ordinal: Option<u32>,
) -> Option<String> {
    let parent = document.node(item)?.parent()?;
    let NodeKind::Element(list) = document.node(parent)?.kind() else {
        return None;
    };
    match list.tag_name.as_ref() {
        "ul" => Some("•".to_owned()),
        "ol" => Some(format!("{}.", ordered_list_ordinal?)),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_text(
    node: NodeId,
    source: TextResourceId,
    text: &str,
    font_size: f32,
    line_height: LineHeight,
    color: Color,
    font_weight: u16,
    italic: bool,
    underline: bool,
    link_target: Option<Arc<str>>,
    measurer: &dyn TextMeasurer,
    text_resources: &mut TextResourcesBuilder,
    flow: &mut Flow,
    fragments: &mut Vec<TextFragment>,
) -> Result<(), LayoutError> {
    let bidi = BidiInfo::new(text, None);
    let mut words = Vec::new();
    let mut word_start = None;
    let mut space_before = false;
    for (index, character) in text.char_indices() {
        if character.is_whitespace() {
            if let Some(start) = word_start.take() {
                words.push((start, index, space_before));
            }
            space_before = true;
        } else if word_start.is_none() {
            word_start = Some(index);
        }
    }
    if let Some(start) = word_start {
        words.push((start, text.len(), space_before));
    }

    let mut visual_order = Vec::with_capacity(words.len());
    if bidi.has_rtl() {
        for paragraph in &bidi.paragraphs {
            let (_, visual_runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
            for visual_run in visual_runs {
                let first = words.partition_point(|(start, _, _)| *start < visual_run.start);
                let end = words.partition_point(|(start, _, _)| *start < visual_run.end);
                let is_rtl = first < end
                    && bidi
                        .levels
                        .get(words[first].0)
                        .is_some_and(|level| level.is_rtl());
                if is_rtl {
                    visual_order.extend((first..end).rev());
                } else {
                    visual_order.extend(first..end);
                }
            }
        }
        let mut included = vec![false; words.len()];
        for index in &visual_order {
            included[*index] = true;
        }
        visual_order.extend(
            included
                .iter()
                .enumerate()
                .filter_map(|(index, included)| (!included).then_some(index)),
        );
    } else {
        visual_order.extend(0..words.len());
    }

    for (visual_index, index) in visual_order.into_iter().enumerate() {
        let (start, end, original_space_before) = words[index];
        let has_space_before = visual_index > 0 || original_space_before;
        emit_text_run(
            node,
            source,
            text,
            start,
            end,
            has_space_before,
            font_size,
            line_height,
            color,
            font_weight,
            italic,
            underline,
            link_target.as_ref(),
            measurer,
            if bidi.levels.get(start).is_some_and(|level| level.is_rtl()) {
                TextDirection::RightToLeft
            } else {
                TextDirection::LeftToRight
            },
            text_resources,
            flow,
            fragments,
        )?;
    }
    if text.chars().last().is_some_and(char::is_whitespace) {
        flow.pending_space = true;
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
    space_before: bool,
    font_size: f32,
    line_height: LineHeight,
    color: Color,
    font_weight: u16,
    italic: bool,
    underline: bool,
    link_target: Option<&Arc<str>>,
    measurer: &dyn TextMeasurer,
    direction: TextDirection,
    text_resources: &mut TextResourcesBuilder,
    flow: &mut Flow,
    fragments: &mut Vec<TextFragment>,
) -> Result<(), LayoutError> {
    if space_before {
        flow.pending_space = true;
    }

    let word = &text[start..end];
    let shaped = measurer.shape_styled(word, font_size, font_weight, italic, direction);
    let word_size = shaped.as_ref().map_or_else(
        || measurer.measure_styled(word, font_size, font_weight, italic),
        |shaped| Size::new(shaped.advance, shaped.line_height),
    );
    let used_line_height = used_line_height(line_height, font_size, word_size.height);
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
    let shaped_text = shaped
        .map(|shaped| text_resources.push_shaped(shaped))
        .transpose()
        .map_err(|_| LayoutError::TooManyTextResources)?;
    let rect = Rect {
        origin: Point::new(flow.x, flow.y + (used_line_height - word_size.height) * 0.5),
        size: word_size,
    };
    fragments.push(TextFragment {
        node,
        source,
        range: TextRange {
            start: range_start,
            len: range_len,
        },
        shaped_text,
        rect,
        color,
        font_size,
        font_weight,
        italic,
        underline,
        link_target: link_target.cloned(),
    });
    flow.x += word_size.width;
    flow.line_height = flow.line_height.max(used_line_height);
    flow.pending_space = false;
    Ok(())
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

    use acro_dom::NodeKind;
    use acro_geometry::Size;
    use acro_html::parse;
    use acro_style::compute_styles;
    use acro_text::{FontFaceId, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange};

    use super::{TextMeasurer, layout_document, layout_document_with_images};
    use acro_image::ImageResourcesBuilder;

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
            _font_size: f32,
            _font_weight: u16,
            _italic: bool,
            direction: TextDirection,
        ) -> Option<Arc<ShapedText>> {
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
                    y_advance: 0.0,
                    x_offset: 0.0,
                    y_offset: 0.0,
                })
                .collect::<Vec<_>>();
            let advance = glyphs.iter().map(|glyph| glyph.x_advance).sum();
            Some(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction,
                    source_range: TextRange {
                        start: 0,
                        len: text.len() as u32,
                    },
                    glyphs,
                }],
                advance,
                line_height: 16.0,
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
        assert!(layout.images.iter().all(|image| image.resource.is_some()));
    }

    #[test]
    fn failed_image_keeps_placeholder_geometry_and_emits_alt_text() {
        let document = parse("<img src='memory:missing' alt='unavailable image'>").unwrap();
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
        assert_eq!(layout.images[0].resource, None);
        assert!(layout.text.iter().any(|fragment| {
            let source = layout.text_sources.source(fragment.source).unwrap();
            let start = fragment.range.start as usize;
            let end = start + fragment.range.len as usize;
            &source[start..end] == "unavailable image"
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
