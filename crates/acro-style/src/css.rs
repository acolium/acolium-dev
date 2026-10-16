use crate::{Color, Display, LineHeight};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Property {
    Color(Color),
    BackgroundColor(Color),
    Display(Display),
    FontSize(f32),
    LineHeight(LineHeight),
    FontWeight(u16),
    Italic(bool),
    Width(f32),
    Height(f32),
    MarginTop(f32),
    MarginRight(f32),
    MarginBottom(f32),
    MarginLeft(f32),
    PaddingTop(f32),
    PaddingRight(f32),
    PaddingBottom(f32),
    PaddingLeft(f32),
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Specificity(u16, u16, u16);

#[derive(Clone, Debug)]
pub(super) struct Selector {
    tag_name: Option<Box<str>>,
    ids: Vec<Box<str>>,
    classes: Vec<Box<str>>,
    specificity: Specificity,
}

#[derive(Clone, Debug)]
pub(super) struct Rule {
    pub(super) selectors: Vec<Selector>,
    pub(super) declarations: Vec<Property>,
    pub(super) source_order: usize,
}

impl Selector {
    pub(super) fn specificity(&self) -> Specificity {
        self.specificity
    }

    pub(super) fn matches(&self, element: &acro_dom::ElementData) -> bool {
        if self
            .tag_name
            .as_deref()
            .is_some_and(|tag| !element.tag_name.eq_ignore_ascii_case(tag))
        {
            return false;
        }

        self.ids.iter().all(|id| {
            element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "id" && attribute.value.as_ref() == id.as_ref()
            })
        }) && self.classes.iter().all(|class| {
            element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "class"
                    && attribute
                        .value
                        .split_ascii_whitespace()
                        .any(|token| token == &**class)
            })
        })
    }
}

pub(super) fn parse_stylesheet(source: &str, first_source_order: usize) -> Vec<Rule> {
    let source = strip_comments(source);
    let mut rules = Vec::new();
    let mut cursor = 0;

    while cursor < source.len() {
        let Some(relative_open) = source[cursor..].find('{') else {
            break;
        };
        let open = cursor + relative_open;
        let Some(relative_close) = source[open + 1..].find('}') else {
            break;
        };
        let close = open + 1 + relative_close;
        let selectors = source[cursor..open]
            .split(',')
            .filter_map(parse_selector)
            .collect::<Vec<_>>();
        let declarations = parse_declarations(&source[open + 1..close]);
        if !selectors.is_empty() && !declarations.is_empty() {
            rules.push(Rule {
                selectors,
                declarations,
                source_order: first_source_order.saturating_add(rules.len()),
            });
        }
        cursor = close + 1;
    }

    rules
}

fn strip_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes.get(cursor..cursor + 2) == Some(b"/*") {
            cursor += 2;
            while cursor < bytes.len() && bytes.get(cursor..cursor + 2) != Some(b"*/") {
                let byte = bytes[cursor];
                output.push(if byte == b'\n' || byte == b'\r' {
                    byte
                } else {
                    b' '
                });
                cursor += 1;
            }
            cursor = (cursor + 2).min(bytes.len());
        } else {
            output.push(bytes[cursor]);
            cursor += 1;
        }
    }
    String::from_utf8(output).expect("comment replacement preserves UTF-8 outside comments")
}

fn parse_selector(source: &str) -> Option<Selector> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }

    let bytes = source.as_bytes();
    let mut cursor = 0;
    let mut tag_name = None;
    let mut ids = Vec::new();
    let mut classes = Vec::new();

    if bytes[0] == b'*' {
        cursor = 1;
    } else if is_ident_start(bytes[0]) {
        let end = consume_identifier(bytes, 0)?;
        tag_name = Some(source[..end].to_ascii_lowercase().into_boxed_str());
        cursor = end;
    }

    while cursor < bytes.len() {
        let marker = bytes[cursor];
        if marker != b'.' && marker != b'#' {
            return None;
        }
        let start = cursor + 1;
        let end = consume_identifier(bytes, start)?;
        let value = source[start..end].into();
        if marker == b'#' {
            ids.push(value);
        } else {
            classes.push(value);
        }
        cursor = end;
    }

    if tag_name.is_none() && ids.is_empty() && classes.is_empty() && source != "*" {
        return None;
    }

    let specificity = Specificity(
        u16::try_from(ids.len()).unwrap_or(u16::MAX),
        u16::try_from(classes.len()).unwrap_or(u16::MAX),
        u16::from(tag_name.is_some()),
    );
    Some(Selector {
        tag_name,
        ids,
        classes,
        specificity,
    })
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'-'
}

fn is_ident_continue(byte: u8) -> bool {
    is_ident_start(byte) || byte.is_ascii_digit()
}

fn consume_identifier(bytes: &[u8], start: usize) -> Option<usize> {
    if !bytes.get(start).copied().is_some_and(is_ident_start) {
        return None;
    }
    let mut end = start + 1;
    while bytes.get(end).copied().is_some_and(is_ident_continue) {
        end += 1;
    }
    Some(end)
}

pub(super) fn parse_declarations(source: &str) -> Vec<Property> {
    let mut properties = Vec::new();
    for declaration in source.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        let parsed = match name.to_ascii_lowercase().as_str() {
            "color" => parse_color(value)
                .map(Property::Color)
                .into_iter()
                .collect(),
            "background-color" => parse_color(value)
                .map(Property::BackgroundColor)
                .into_iter()
                .collect(),
            "display" => match value.to_ascii_lowercase().as_str() {
                "none" => Some(Property::Display(Display::None)),
                "inline" => Some(Property::Display(Display::Inline)),
                "block" => Some(Property::Display(Display::Block)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "font-size" => parse_length(value, false)
                .map(Property::FontSize)
                .into_iter()
                .collect(),
            "line-height" => parse_line_height(value)
                .map(Property::LineHeight)
                .into_iter()
                .collect(),
            "font-weight" => parse_font_weight(value)
                .map(Property::FontWeight)
                .into_iter()
                .collect(),
            "font-style" => match value.to_ascii_lowercase().as_str() {
                "normal" => Some(Property::Italic(false)),
                "italic" | "oblique" => Some(Property::Italic(true)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "width" => parse_length(value, false)
                .map(Property::Width)
                .into_iter()
                .collect(),
            "height" => parse_length(value, false)
                .map(Property::Height)
                .into_iter()
                .collect(),
            "margin" => parse_box_shorthand(value, true),
            "padding" => parse_box_shorthand(value, false),
            "margin-top" => parse_length(value, true)
                .map(Property::MarginTop)
                .into_iter()
                .collect(),
            "margin-right" => parse_length(value, true)
                .map(Property::MarginRight)
                .into_iter()
                .collect(),
            "margin-bottom" => parse_length(value, true)
                .map(Property::MarginBottom)
                .into_iter()
                .collect(),
            "margin-left" => parse_length(value, true)
                .map(Property::MarginLeft)
                .into_iter()
                .collect(),
            "padding-top" => parse_length(value, false)
                .map(Property::PaddingTop)
                .into_iter()
                .collect(),
            "padding-right" => parse_length(value, false)
                .map(Property::PaddingRight)
                .into_iter()
                .collect(),
            "padding-bottom" => parse_length(value, false)
                .map(Property::PaddingBottom)
                .into_iter()
                .collect(),
            "padding-left" => parse_length(value, false)
                .map(Property::PaddingLeft)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        properties.extend(parsed);
    }
    properties
}

fn parse_box_shorthand(source: &str, margin: bool) -> Vec<Property> {
    let values = source
        .split_ascii_whitespace()
        .map(|value| parse_length(value, margin))
        .collect::<Option<Vec<_>>>();
    let Some(values) = values.filter(|values| (1..=4).contains(&values.len())) else {
        return Vec::new();
    };
    let [top, right, bottom, left] = match values.as_slice() {
        [all] => [*all, *all, *all, *all],
        [vertical, horizontal] => [*vertical, *horizontal, *vertical, *horizontal],
        [top, horizontal, bottom] => [*top, *horizontal, *bottom, *horizontal],
        [top, right, bottom, left] => [*top, *right, *bottom, *left],
        _ => return Vec::new(),
    };

    if margin {
        vec![
            Property::MarginTop(top),
            Property::MarginRight(right),
            Property::MarginBottom(bottom),
            Property::MarginLeft(left),
        ]
    } else {
        vec![
            Property::PaddingTop(top),
            Property::PaddingRight(right),
            Property::PaddingBottom(bottom),
            Property::PaddingLeft(left),
        ]
    }
}

fn parse_length(source: &str, allow_negative: bool) -> Option<f32> {
    let source = source.trim();
    let (number, has_px) = match source.len().checked_sub(2) {
        Some(unit_start)
            if source
                .get(unit_start..)
                .is_some_and(|unit| unit.eq_ignore_ascii_case("px")) =>
        {
            (source.get(..unit_start)?, true)
        }
        _ => (source, false),
    };
    let value = number.parse::<f32>().ok()?;
    (value.is_finite() && (has_px || value == 0.0) && (allow_negative || value >= 0.0))
        .then_some(value)
}

fn parse_font_weight(source: &str) -> Option<u16> {
    match source.to_ascii_lowercase().as_str() {
        "normal" => Some(400),
        "bold" => Some(700),
        _ => {
            let weight = source.parse::<u16>().ok()?;
            ((100..=900).contains(&weight) && weight % 100 == 0).then_some(weight)
        }
    }
}

fn parse_line_height(source: &str) -> Option<LineHeight> {
    let source = source.trim();
    if source.eq_ignore_ascii_case("normal") {
        return Some(LineHeight::Normal);
    }
    if source
        .get(source.len().saturating_sub(2)..)
        .is_some_and(|unit| unit.eq_ignore_ascii_case("px"))
    {
        return parse_length(source, false).map(LineHeight::Length);
    }
    let value = source.parse::<f32>().ok()?;
    (value.is_finite() && value >= 0.0).then_some(LineHeight::Number(value))
}

fn parse_color(source: &str) -> Option<Color> {
    let source = source.trim();
    if let Some(hex) = source.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let (r, g, b) = match hex.len() {
            3 => (
                hex_digit(bytes[0])? * 17,
                hex_digit(bytes[1])? * 17,
                hex_digit(bytes[2])? * 17,
            ),
            6 => (
                hex_pair(&bytes[0..2])?,
                hex_pair(&bytes[2..4])?,
                hex_pair(&bytes[4..6])?,
            ),
            _ => return None,
        };
        return Some(Color::rgb(r, g, b));
    }

    match source.to_ascii_lowercase().as_str() {
        "black" => Some(Color::BLACK),
        "white" => Some(Color::WHITE),
        "red" => Some(Color::rgb(255, 0, 0)),
        "green" => Some(Color::rgb(0, 128, 0)),
        "blue" => Some(Color::rgb(0, 0, 255)),
        "navy" => Some(Color::rgb(0, 0, 128)),
        "gray" | "grey" => Some(Color::rgb(128, 128, 128)),
        "silver" => Some(Color::rgb(192, 192, 192)),
        "transparent" => Some(Color::TRANSPARENT),
        _ => None,
    }
}

fn hex_pair(bytes: &[u8]) -> Option<u8> {
    Some(hex_digit(*bytes.first()?)? * 16 + hex_digit(*bytes.get(1)?)?)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Property, parse_declarations, parse_length, parse_stylesheet};
    use crate::LineHeight;

    #[test]
    fn parses_zero_without_a_unit_and_nonzero_ascii_case_insensitive_pixels() {
        assert_eq!(parse_length("0", false), Some(0.0));
        assert_eq!(parse_length("+0", false), Some(0.0));
        assert_eq!(parse_length("-0", false), Some(-0.0));
        assert_eq!(parse_length("12px", false), Some(12.0));
        assert_eq!(parse_length("12pX", false), Some(12.0));
        assert_eq!(parse_length("12", false), None);
        assert_eq!(parse_length("12 px", false), None);
        assert_eq!(parse_length("-1px", false), None);
        assert_eq!(parse_length("-1PX", true), Some(-1.0));
        assert_eq!(parse_length("NaNpx", true), None);
    }

    #[test]
    fn invalid_length_declarations_are_ignored_atomically() {
        assert_eq!(
            parse_declarations("width: 12; padding: 1px 2px 3; height: +0; margin: -2pX;"),
            [
                Property::Height(0.0),
                Property::MarginTop(-2.0),
                Property::MarginRight(-2.0),
                Property::MarginBottom(-2.0),
                Property::MarginLeft(-2.0),
            ]
        );
    }

    #[test]
    fn parses_supported_line_height_values_and_rejects_negative_or_relative_values() {
        assert_eq!(
            parse_declarations(
                "line-height: normal; line-height: 1.5; line-height: 24px; line-height: -1; line-height: 120%; line-height: -2px;"
            ),
            [
                Property::LineHeight(LineHeight::Normal),
                Property::LineHeight(LineHeight::Number(1.5)),
                Property::LineHeight(LineHeight::Length(24.0)),
            ]
        );
    }

    #[test]
    fn parses_compound_selectors_comment_and_declaration_shorthands() {
        let rules = parse_stylesheet(
            "/* retained as one parse pass */ p.note#title { margin: 1px 2px 3px; padding: 4px; color: #abc; width: 120px; }",
            0,
        );

        assert_eq!(rules.len(), 1);
        assert_eq!(
            rules[0].selectors[0].specificity(),
            super::Specificity(1, 1, 1)
        );
        assert_eq!(
            rules[0].declarations,
            [
                Property::MarginTop(1.0),
                Property::MarginRight(2.0),
                Property::MarginBottom(3.0),
                Property::MarginLeft(2.0),
                Property::PaddingTop(4.0),
                Property::PaddingRight(4.0),
                Property::PaddingBottom(4.0),
                Property::PaddingLeft(4.0),
                Property::Color(Color::rgb(170, 187, 204)),
                Property::Width(120.0),
            ]
        );
    }

    use crate::Color;
}
