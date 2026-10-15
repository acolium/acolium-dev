#![forbid(unsafe_code)]
//! Initial HTML tokenizer/tree builder.
//!
//! This is intentionally a small standards-growing parser, not a regex parser.
//! Its public boundary already separates source parsing from the DOM so the
//! tokenizer and WHATWG tree-construction state machine can grow in place.

use acro_dom::{Attribute, Document, DomError, NodeKind};
use acro_foundation::NodeId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub byte_offset: usize,
    pub kind: ParseErrorKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    Dom(DomError),
}

impl From<(usize, DomError)> for ParseError {
    fn from((byte_offset, error): (usize, DomError)) -> Self {
        Self {
            byte_offset,
            kind: ParseErrorKind::Dom(error),
        }
    }
}

#[must_use = "parsing creates the document used by later rendering stages"]
pub fn parse(source: &str) -> Result<Document, ParseError> {
    Parser::new(source).parse()
}

struct Parser<'a> {
    source: &'a str,
    bytes: &'a [u8],
    position: usize,
    document: Document,
    open_elements: Vec<NodeId>,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        let document = Document::new();
        let root = document.root();
        Self {
            source,
            bytes: source.as_bytes(),
            position: 0,
            document,
            open_elements: vec![root],
        }
    }

    fn parse(mut self) -> Result<Document, ParseError> {
        while self.position < self.bytes.len() {
            if self.starts_with(b"<!--") {
                self.consume_comment();
            } else if self.starts_with(b"</") {
                self.consume_end_tag();
            } else if self.starts_with(b"<!") || self.starts_with(b"<?") {
                self.consume_declaration();
            } else if self.bytes[self.position] == b'<' {
                self.consume_start_tag()?;
            } else {
                self.consume_text()?;
            }
        }
        Ok(self.document)
    }

    fn current_parent(&self) -> NodeId {
        *self
            .open_elements
            .last()
            .expect("document root remains open")
    }

    fn consume_comment(&mut self) {
        self.position += 4;
        while self.position + 2 < self.bytes.len() && !self.starts_with(b"-->") {
            self.position += 1;
        }
        self.position = (self.position + 3).min(self.bytes.len());
    }

    fn consume_declaration(&mut self) {
        self.position += 2;
        self.consume_until_gt();
    }

    fn consume_end_tag(&mut self) {
        self.position += 2;
        self.skip_ascii_whitespace();
        let (name_start, name_end) = self.consume_name_span();
        self.consume_until_gt();
        let name = &self.source[name_start..name_end];

        if let Some(stack_index) = self.open_elements.iter().rposition(|&id| {
            matches!(
                self.document.node(id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case(name)
            )
        }) {
            self.open_elements.truncate(stack_index);
        }
    }

    fn consume_start_tag(&mut self) -> Result<(), ParseError> {
        let start = self.position;
        self.position += 1;
        self.skip_ascii_whitespace();
        let (name_start, name_end) = self.consume_name_span();
        let name = self.source[name_start..name_end].to_ascii_lowercase();
        if name.is_empty() {
            // Treat a stray '<' as text rather than losing source content.
            let text = self
                .document
                .create_text("<")
                .map_err(|error| (start, error))?;
            self.document
                .append_child(self.current_parent(), text)
                .map_err(|error| (start, error))?;
            return Ok(());
        }

        let mut attributes = Vec::new();
        loop {
            self.skip_ascii_whitespace();
            match self.bytes.get(self.position).copied() {
                None => break,
                Some(b'>') => {
                    self.position += 1;
                    break;
                }
                Some(b'/') if self.bytes.get(self.position + 1) == Some(&b'>') => {
                    self.position += 2;
                    break;
                }
                _ => {
                    if let Some(attribute) = self.consume_attribute() {
                        attributes.push(attribute);
                    } else {
                        self.position += 1;
                    }
                }
            }
        }

        let is_void = is_void_element(&name);
        let node = self
            .document
            .create_element(name, attributes)
            .map_err(|error| (start, error))?;
        self.document
            .append_child(self.current_parent(), node)
            .map_err(|error| (start, error))?;

        if !is_void {
            self.open_elements.push(node);
        }
        Ok(())
    }

    fn consume_attribute(&mut self) -> Option<Attribute> {
        let name_start = self.position;
        while let Some(byte) = self.bytes.get(self.position).copied() {
            if byte.is_ascii_whitespace() || matches!(byte, b'=' | b'/' | b'>') {
                break;
            }
            self.position += 1;
        }
        if self.position == name_start {
            return None;
        }
        let name = self.source[name_start..self.position].to_ascii_lowercase();
        self.skip_ascii_whitespace();
        if self.bytes.get(self.position) != Some(&b'=') {
            return Some(Attribute::new(name, ""));
        }
        self.position += 1;
        self.skip_ascii_whitespace();

        let value = match self.bytes.get(self.position).copied() {
            Some(quote @ (b'\'' | b'"')) => {
                self.position += 1;
                let start = self.position;
                while self.bytes.get(self.position).copied() != Some(quote)
                    && self.position < self.bytes.len()
                {
                    self.position += 1;
                }
                let value = decode_entities(&self.source[start..self.position]);
                if self.position < self.bytes.len() {
                    self.position += 1;
                }
                value
            }
            _ => {
                let start = self.position;
                while let Some(byte) = self.bytes.get(self.position).copied() {
                    if byte.is_ascii_whitespace() || byte == b'>' {
                        break;
                    }
                    self.position += 1;
                }
                decode_entities(&self.source[start..self.position])
            }
        };
        Some(Attribute::new(name, value))
    }

    fn consume_text(&mut self) -> Result<(), ParseError> {
        let start = self.position;
        while self.position < self.bytes.len() && self.bytes[self.position] != b'<' {
            self.position += 1;
        }
        if self.position == start {
            return Ok(());
        }
        let decoded = decode_entities(&self.source[start..self.position]);
        if decoded.is_empty() {
            return Ok(());
        }
        let text = self
            .document
            .create_text(decoded)
            .map_err(|error| (start, error))?;
        self.document
            .append_child(self.current_parent(), text)
            .map_err(|error| (start, error))?;
        Ok(())
    }

    fn consume_name_span(&mut self) -> (usize, usize) {
        let start = self.position;
        while let Some(byte) = self.bytes.get(self.position).copied() {
            if byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>' | b'=') {
                break;
            }
            self.position += 1;
        }
        (start, self.position)
    }

    fn consume_until_gt(&mut self) {
        while self.position < self.bytes.len() && self.bytes[self.position] != b'>' {
            self.position += 1;
        }
        if self.position < self.bytes.len() {
            self.position += 1;
        }
    }

    fn skip_ascii_whitespace(&mut self) {
        while self
            .bytes
            .get(self.position)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.position += 1;
        }
    }

    fn starts_with(&self, needle: &[u8]) -> bool {
        self.bytes[self.position..].starts_with(needle)
    }
}

fn is_void_element(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn decode_entities(input: &str) -> Box<str> {
    if !input.as_bytes().contains(&b'&') {
        return input.into();
    }

    let mut decoded = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(relative_ampersand) = input[cursor..].find('&') {
        let ampersand = cursor + relative_ampersand;
        decoded.push_str(&input[cursor..ampersand]);

        let remaining = &input[ampersand..];
        let replacement = if remaining.starts_with("&lt;") {
            Some(("&lt;", '<'))
        } else if remaining.starts_with("&gt;") {
            Some(("&gt;", '>'))
        } else if remaining.starts_with("&quot;") {
            Some(("&quot;", '"'))
        } else if remaining.starts_with("&apos;") {
            Some(("&apos;", '\''))
        } else if remaining.starts_with("&amp;") {
            Some(("&amp;", '&'))
        } else {
            None
        };

        if let Some((entity, character)) = replacement {
            decoded.push(character);
            cursor = ampersand + entity.len();
        } else {
            decoded.push('&');
            cursor = ampersand + 1;
        }
    }
    decoded.push_str(&input[cursor..]);
    decoded.into_boxed_str()
}

#[cfg(test)]
mod tests {
    use acro_dom::NodeKind;

    use super::{decode_entities, parse};

    #[test]
    fn builds_nested_elements_attributes_and_text() {
        let document = parse("<div id='app'><p>Hello &amp; <b>Acrolium</b></p><br></div>").unwrap();
        let root_children = document.children(document.root()).collect::<Vec<_>>();
        assert_eq!(root_children.len(), 1);
        let div = root_children[0];
        assert!(
            matches!(document.node(div).unwrap().kind(), NodeKind::Element(element) if &*element.tag_name == "div" && element.attributes[0].value.as_ref() == "app")
        );
        assert_eq!(document.len(), 7);
    }

    #[test]
    fn mixed_case_end_tags_close_normalized_elements() {
        let document = parse("<DIV>one</dIv><span>two</SPAN>").unwrap();
        let elements = document
            .children(document.root())
            .filter(|&id| matches!(document.node(id).unwrap().kind(), NodeKind::Element(_)))
            .collect::<Vec<_>>();

        assert_eq!(elements.len(), 2);
    }

    #[test]
    fn named_entities_decode_once_and_preserve_unknown_references() {
        let decoded = decode_entities("&lt;&amp;&gt;&quot;&apos; &amp;lt; &unknown;");
        assert_eq!(decoded.as_ref(), "<&>\"' &lt; &unknown;");
    }

    #[test]
    fn ignores_comments_and_declarations() {
        let document = parse("<!doctype html><!-- x --><p>ok</p>").unwrap();
        assert_eq!(document.children(document.root()).count(), 1);
    }

    #[test]
    fn unquoted_attribute_values_keep_slashes() {
        let document = parse(include_str!(
            "../../../tests/fixtures/unquoted-attribute-slashes.html"
        ))
        .unwrap();
        let elements = document
            .children(document.root())
            .filter(|&id| matches!(document.node(id).unwrap().kind(), NodeKind::Element(_)))
            .collect::<Vec<_>>();

        assert_eq!(elements.len(), 2);
        let NodeKind::Element(image) = document.node(elements[0]).unwrap().kind() else {
            panic!("first child should be an image element");
        };
        assert_eq!(image.attributes[0].name.as_ref(), "src");
        assert_eq!(image.attributes[0].value.as_ref(), "assets/icons/logo.svg");

        let NodeKind::Element(div) = document.node(elements[1]).unwrap().kind() else {
            panic!("second child should be a div element");
        };
        assert_eq!(div.attributes[0].value.as_ref(), "path/");
        let text = document.children(elements[1]).next().unwrap();
        assert!(
            matches!(document.node(text).unwrap().kind(), NodeKind::Text(value) if &**value == "tail")
        );
    }

    #[test]
    fn trailing_solidus_does_not_close_html_elements() {
        let document = parse("<div />text</div>").unwrap();
        let div = document.children(document.root()).next().unwrap();
        let text = document.children(div).next().unwrap();

        assert!(
            matches!(document.node(text).unwrap().kind(), NodeKind::Text(value) if &**value == "text")
        );
    }
}
