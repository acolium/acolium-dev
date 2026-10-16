#![forbid(unsafe_code)]
//! Computed style storage and the initial user-agent style rules.

use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    None,
    #[default]
    Inline,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComputedStyle {
    pub display: Display,
    pub color: Color,
    pub background: Color,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub margin_top: f32,
    pub margin_bottom: f32,
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            color: Color::BLACK,
            background: Color::TRANSPARENT,
            font_size: 16.0,
            font_weight: 400,
            italic: false,
            underline: false,
            margin_top: 0.0,
            margin_bottom: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StyleTree {
    styles: Vec<ComputedStyle>,
}

impl StyleTree {
    #[must_use]
    pub fn len(&self) -> usize {
        self.styles.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }

    #[must_use]
    pub fn get(&self, node: NodeId) -> ComputedStyle {
        self.styles[node.index()]
    }
}

#[must_use]
pub fn compute_styles(document: &Document) -> StyleTree {
    let mut styles = vec![ComputedStyle::default(); document.len()];
    let root_style = ComputedStyle {
        display: Display::Block,
        ..ComputedStyle::default()
    };
    let mut stack = vec![(document.root(), root_style)];

    while let Some((node_id, inherited)) = stack.pop() {
        let Some(node) = document.node(node_id) else {
            continue;
        };
        let computed = match node.kind() {
            NodeKind::Document => root_style,
            NodeKind::Text(_) => inherited,
            NodeKind::Element(element) => user_agent_style(
                &element.tag_name,
                inherited,
                element.tag_name.as_ref() == "a"
                    && element
                        .attributes
                        .iter()
                        .any(|attribute| &*attribute.name == "href"),
            ),
        };
        styles[node_id.index()] = computed;

        if let Some(next) = node.next_sibling() {
            stack.push((next, inherited));
        }
        if let Some(child) = node.first_child() {
            stack.push((child, computed));
        }
    }

    StyleTree { styles }
}

fn user_agent_style(tag_name: &str, inherited: ComputedStyle, has_href: bool) -> ComputedStyle {
    let mut style = ComputedStyle {
        color: inherited.color,
        font_size: inherited.font_size,
        font_weight: inherited.font_weight,
        italic: inherited.italic,
        underline: inherited.underline,
        ..ComputedStyle::default()
    };

    style.display = match tag_name {
        "head" | "link" | "meta" | "script" | "style" | "title" => Display::None,
        "html" | "body" | "address" | "article" | "aside" | "blockquote" | "div" | "footer"
        | "header" | "main" | "nav" | "ol" | "p" | "pre" | "section" | "ul" | "h1" | "h2"
        | "h3" | "h4" | "h5" | "h6" | "li" => Display::Block,
        _ => Display::Inline,
    };

    match tag_name {
        "b" | "strong" => style.font_weight = 700,
        "i" | "em" => style.italic = true,
        "body" => style.background = Color::WHITE,
        "p" => {
            style.margin_top = 8.0;
            style.margin_bottom = 8.0;
        }
        "h1" => {
            style.font_size = 32.0;
            style.margin_top = 12.0;
            style.margin_bottom = 8.0;
        }
        "h2" => {
            style.font_size = 24.0;
            style.margin_top = 10.0;
            style.margin_bottom = 6.0;
        }
        "small" => style.font_size = inherited.font_size * 0.8,
        "a" if has_href => {
            style.color = Color::rgb(0, 0, 238);
            style.underline = true;
        }
        _ => {}
    }
    style
}

#[cfg(test)]
mod tests {
    use acro_dom::NodeKind;
    use acro_html::parse;

    use super::{Display, compute_styles};

    #[test]
    fn hidden_head_does_not_enter_layout() {
        let document = parse("<head><title>x</title></head><body><p>y</p></body>").unwrap();
        let styles = compute_styles(&document);
        let html = document.children(document.root()).next().unwrap();
        let head = document.children(html).next().unwrap();
        assert_eq!(styles.get(head).display, Display::None);
    }

    #[test]
    fn traversal_visits_each_node_once_semantically() {
        let document = parse("<div>a</div><p><small>b</small></p><span>c</span>").unwrap();
        let styles = compute_styles(&document);
        assert_eq!(styles.len(), document.len());
        for node in document.node_ids() {
            let _ = styles.get(node);
        }
    }

    #[test]
    fn emphasis_and_small_text_styles_propagate_to_descendants() {
        let document =
            parse("<strong><em>both</em></strong><b>bold</b><i>italic</i><small>small</small>")
                .unwrap();
        let styles = compute_styles(&document);
        let mut strong = false;
        let mut emphasis = false;
        let mut bold = false;
        let mut italic = false;
        let mut small = false;

        for id in document.node_ids() {
            let Some(node) = document.node(id) else {
                continue;
            };
            match node.kind() {
                NodeKind::Element(element) if &*element.tag_name == "strong" => {
                    strong = styles.get(id).font_weight == 700;
                }
                NodeKind::Element(element) if &*element.tag_name == "em" => {
                    emphasis = styles.get(id).font_weight == 700 && styles.get(id).italic;
                }
                NodeKind::Element(element) if &*element.tag_name == "b" => {
                    bold = styles.get(id).font_weight == 700;
                }
                NodeKind::Element(element) if &*element.tag_name == "i" => {
                    italic = styles.get(id).italic;
                }
                NodeKind::Element(element) if &*element.tag_name == "small" => {
                    small = styles.get(id).font_size == 12.8;
                }
                NodeKind::Text(text) if &**text == "both" => {
                    let style = styles.get(id);
                    assert_eq!(style.font_weight, 700);
                    assert!(style.italic);
                }
                _ => {}
            }
        }

        assert!(strong && emphasis && bold && italic && small);
    }

    #[test]
    fn anchors_with_href_get_default_link_style_and_descendants_inherit_it() {
        let document =
            parse("<a href=\"/target\"><span>linked</span></a><a id=\"plain\">plain</a>").unwrap();
        let styles = compute_styles(&document);
        let mut linked = false;
        let mut plain = false;

        for id in document.node_ids() {
            let Some(node) = document.node(id) else {
                continue;
            };
            let NodeKind::Text(text) = node.kind() else {
                continue;
            };
            let style = styles.get(id);
            match &**text {
                "linked" => {
                    linked = style.color == super::Color::rgb(0, 0, 238) && style.underline;
                }
                "plain" => {
                    plain = style.color == super::Color::BLACK && !style.underline;
                }
                _ => {}
            }
        }

        assert!(linked);
        assert!(plain);
    }
}
