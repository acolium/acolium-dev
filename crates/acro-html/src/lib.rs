#![forbid(unsafe_code)]
//! Initial HTML tokenizer/tree builder.
//!
//! This is intentionally a small standards-growing parser, not a regex parser.
//! Its public boundary already separates source parsing from the DOM so the
//! tokenizer and WHATWG tree-construction state machine can grow in place.

use acro_dom::{Attribute, Document, DocumentLimits, DomError, NodeKind};
use acro_foundation::NodeId;
use std::borrow::Cow;
use std::collections::HashSet;

#[cfg(test)]
std::thread_local! {
    static FOSTER_PREDECESSOR_SCAN: std::cell::Cell<(usize, usize)> = const {
        std::cell::Cell::new((0, 0))
    };
}

include!("named_character_references.rs");

#[derive(Clone, Copy)]
enum TextMode {
    RawText,
    RcData { ignore_initial_newline: bool },
}

#[derive(Clone, Copy)]
enum ActiveFormattingEntry {
    Element { node: NodeId, stack_index: usize },
    Marker { node: NodeId, stack_index: usize },
}

#[derive(Clone, Copy)]
enum ScriptDataState {
    Data,
    LessThanSign,
    EndTagOpen,
    EndTagName,
    EscapeStart,
    EscapeStartDash,
    Escaped,
    EscapedDash,
    EscapedDashDash,
    EscapedLessThanSign,
    EscapedEndTagOpen,
    EscapedEndTagName,
    DoubleEscapeStart,
    DoubleEscaped,
    DoubleEscapedDash,
    DoubleEscapedDashDash,
    DoubleEscapedLessThanSign,
    DoubleEscapeEnd,
}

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
    parse_with_limits(source, DocumentLimits::default())
}

/// Parses HTML using caller-selected logical document limits at or below the defaults.
#[must_use = "parsing creates the document used by later rendering stages"]
pub fn parse_with_limits(source: &str, limits: DocumentLimits) -> Result<Document, ParseError> {
    Parser::new(source, limits)?.parse()
}

fn normalize_literal_line_endings(input: &str) -> Cow<'_, str> {
    let Some(first_carriage_return) = input.find('\r') else {
        return Cow::Borrowed(input);
    };

    let normalized_capacity = input.len() - input.match_indices("\r\n").count();
    let mut normalized = String::with_capacity(normalized_capacity);
    normalized.push_str(&input[..first_carriage_return]);
    let mut characters = input[first_carriage_return..].chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\r' {
            if characters.peek() == Some(&'\n') {
                characters.next();
            }
            normalized.push('\n');
        } else {
            normalized.push(character);
        }
    }
    Cow::Owned(normalized)
}

struct Parser<'a> {
    source: &'a str,
    bytes: &'a [u8],
    position: usize,
    document: Document,
    open_elements: Vec<NodeId>,
    html: NodeId,
    head: NodeId,
    body: NodeId,
    in_head: bool,
    foster_predecessor: Option<(NodeId, NodeId, NodeId)>,
    active_formatting: Vec<ActiveFormattingEntry>,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str, limits: DocumentLimits) -> Result<Self, ParseError> {
        let mut document = Document::with_limits(limits).map_err(|error| (0, error))?;
        let root = document.root();
        let html = document
            .create_element("html", Vec::new())
            .map_err(|error| (0, error))?;
        let head = document
            .create_element("head", Vec::new())
            .map_err(|error| (0, error))?;
        let body = document
            .create_element("body", Vec::new())
            .map_err(|error| (0, error))?;
        document
            .append_child(root, html)
            .map_err(|error| (0, error))?;
        document
            .append_child(html, head)
            .map_err(|error| (0, error))?;
        document
            .append_child(html, body)
            .map_err(|error| (0, error))?;
        Ok(Self {
            source,
            bytes: source.as_bytes(),
            position: 0,
            document,
            open_elements: vec![root, html, head],
            html,
            head,
            body,
            in_head: true,
            foster_predecessor: None,
            active_formatting: Vec::new(),
        })
    }

    fn parse(mut self) -> Result<Document, ParseError> {
        while self.position < self.bytes.len() {
            if self.starts_with(b"<!--") {
                self.consume_comment();
            } else if self.bytes[self.position] == b'<' {
                self.consume_tag_open()?;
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
        if self.starts_with(b">") {
            self.position += 1;
            return;
        }
        if self.starts_with(b"->") {
            self.position += 2;
            return;
        }
        while self.position < self.bytes.len() {
            if self.starts_with(b"-->") {
                self.position += 3;
                return;
            }
            if self.starts_with(b"--!>") {
                self.position += 4;
                return;
            }
            self.position += 1;
        }
    }

    fn consume_tag_open(&mut self) -> Result<(), ParseError> {
        let start = self.position;
        match self.bytes.get(start + 1).copied() {
            Some(b'!') => {
                self.consume_declaration();
                Ok(())
            }
            Some(b'/') => self.consume_end_tag(),
            Some(b'?') => {
                self.position += 2;
                self.consume_until_gt();
                Ok(())
            }
            Some(byte) if byte.is_ascii_alphabetic() => self.consume_start_tag(),
            _ => {
                self.position += 1;
                self.insert_text(Box::from("<"), start)
            }
        }
    }

    fn consume_declaration(&mut self) {
        self.position += 2;
        self.consume_until_gt();
    }

    fn consume_end_tag(&mut self) -> Result<(), ParseError> {
        let start = self.position;
        self.position += 2;
        match self.bytes.get(self.position).copied() {
            Some(byte) if byte.is_ascii_alphabetic() => {}
            Some(b'>') => {
                self.position += 1;
                return Ok(());
            }
            None => return self.insert_text(Box::from("</"), start),
            Some(_) => {
                self.consume_until_gt();
                return Ok(());
            }
        }
        let (name_start, name_end) = self.consume_name_span();
        self.consume_until_gt();
        let name = &self.source[name_start..name_end];

        if self.handle_table_end_tag(name) {
            return Ok(());
        }

        if name.eq_ignore_ascii_case("html")
            || name.eq_ignore_ascii_case("body")
            || name.eq_ignore_ascii_case("head")
        {
            self.enter_body();
            return Ok(());
        }

        if name.eq_ignore_ascii_case("p") {
            if let Some(stack_index) = self.open_element_index("p") {
                self.truncate_open_elements(stack_index);
            } else {
                self.insert_empty_paragraph(name_start)?;
            }
            return Ok(());
        }

        if ["applet", "marquee", "object", "template"]
            .iter()
            .any(|tag| name.eq_ignore_ascii_case(tag))
        {
            if let Some(stack_index) = self.open_element_index(name) {
                let node = self.open_elements[stack_index];
                self.clear_active_formatting_for_scope(node);
                self.truncate_open_elements(stack_index);
            }
            return Ok(());
        }

        if is_active_formatting_tag(name) {
            if let Some(formatting_index) = self.active_formatting_element_index(name) {
                if let Some(stack_index) = self.open_element_index(name) {
                    self.truncate_open_elements(stack_index);
                }
                self.active_formatting.remove(formatting_index);
            }
            return Ok(());
        }

        if let Some(stack_index) = self.open_element_index(name) {
            self.truncate_open_elements(stack_index);
        }
        Ok(())
    }

    fn consume_start_tag(&mut self) -> Result<(), ParseError> {
        let start = self.position;
        self.position += 1;
        self.skip_html_ascii_whitespace();
        let (name_start, name_end) = self.consume_name_span();
        let name = self.source[name_start..name_end].to_ascii_lowercase();
        if name.is_empty() {
            // Treat a stray '<' as text rather than losing source content.
            if self.in_head && self.current_parent() == self.head {
                self.enter_body();
            }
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
        let mut attribute_names = HashSet::new();
        loop {
            self.skip_html_ascii_whitespace();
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
                        if attribute_names.insert(attribute.name.clone()) {
                            attributes.push(attribute);
                        }
                    } else {
                        self.position += 1;
                    }
                }
            }
        }

        if name == "html" {
            self.document
                .set_element_attributes(self.html, attributes)
                .map_err(|error| (start, error))?;
            return Ok(());
        }
        if name == "head" {
            self.document
                .set_element_attributes(self.head, attributes)
                .map_err(|error| (start, error))?;
            if self.in_head {
                self.truncate_open_elements(3);
            }
            return Ok(());
        }
        if name == "body" {
            self.document
                .set_element_attributes(self.body, attributes)
                .map_err(|error| (start, error))?;
            self.enter_body();
            return Ok(());
        }

        if self.in_head && is_head_element(&name) {
            let is_void = is_void_element(&name);
            return self.append_element(name, attributes, start, is_void, false);
        }
        if self.in_head {
            self.enter_body();
        }
        if is_active_formatting_tag(&name)
            || (name != "p"
                && !closes_paragraph(&name)
                && !is_table_context_start_tag(&name, &attributes))
        {
            self.reconstruct_active_formatting_elements(start)?;
        }
        if name == "p" || closes_paragraph(&name) {
            self.close_open_paragraph();
        }
        if name == "li" {
            self.close_open_list_item();
        }

        if name == "table" {
            self.close_table_before_nested_start();
        }
        let foster_parent =
            self.should_foster_table_content() && !is_table_context_start_tag(&name, &attributes);
        self.prepare_table_start_tag(&name, start)?;
        let is_void = is_void_element(&name);
        self.append_element(
            name.clone(),
            attributes.clone(),
            start,
            is_void,
            foster_parent,
        )?;
        if is_active_formatting_tag(&name) {
            if let Some(&node) = self.open_elements.last() {
                self.add_active_formatting_element(
                    node,
                    self.open_elements.len() - 1,
                    &name,
                    &attributes,
                );
            }
        } else if matches!(
            name.as_str(),
            "applet" | "caption" | "marquee" | "object" | "td" | "template" | "th"
        ) {
            if let Some(&node) = self.open_elements.last() {
                self.active_formatting.push(ActiveFormattingEntry::Marker {
                    node,
                    stack_index: self.open_elements.len() - 1,
                });
            }
        }
        Ok(())
    }

    fn handle_table_end_tag(&mut self, name: &str) -> bool {
        let Some(table_index) = self.open_element_index("table") else {
            return false;
        };
        let normalized = name.to_ascii_lowercase();
        match normalized.as_str() {
            "table" => {
                self.clear_table_formatting_markers(table_index);
                self.truncate_open_elements(table_index);
            }
            "tbody" | "tfoot" | "thead" | "tr" | "td" | "th" | "caption" | "colgroup" => {
                if matches!(normalized.as_str(), "tbody" | "tfoot" | "thead" | "tr") {
                    self.close_table_cell(table_index);
                    self.close_table_caption(table_index);
                }
                if let Some(stack_index) = self.table_descendant_index(table_index, &[&normalized])
                {
                    if matches!(normalized.as_str(), "td" | "th" | "caption") {
                        let node = self.open_elements[stack_index];
                        self.clear_active_formatting_for_scope(node);
                    }
                    self.truncate_open_elements(stack_index);
                }
            }
            "body" | "head" | "html" | "col" => {}
            _ => return false,
        }
        true
    }

    fn close_table_before_nested_start(&mut self) {
        if let Some(table_index) = self.open_element_index("table") {
            if self
                .table_descendant_index(table_index, &["td", "th"])
                .is_none()
            {
                self.clear_table_formatting_markers(table_index);
                self.truncate_open_elements(table_index);
            }
        }
    }

    fn should_foster_table_content(&self) -> bool {
        let parent = self.current_parent();
        matches!(
            self.document.node(parent).map(|node| node.kind()),
            Some(NodeKind::Element(element))
                if matches!(
                    &*element.tag_name,
                    "table" | "tbody" | "thead" | "tfoot" | "tr"
                )
        ) && self.open_element_index("table").is_some()
    }

    fn insert_before_table(&mut self, node: NodeId, byte_offset: usize) -> Result<(), ParseError> {
        let Some(table_index) = self.open_element_index("table") else {
            return self
                .document
                .append_child(self.current_parent(), node)
                .map_err(|error| (byte_offset, error).into());
        };
        let table = self.open_elements[table_index];
        let parent = self
            .document
            .node(table)
            .and_then(|table_node| table_node.parent())
            .or_else(|| {
                table_index
                    .checked_sub(1)
                    .map(|index| self.open_elements[index])
            })
            .unwrap_or(self.current_parent());
        let cached_predecessor =
            self.foster_predecessor
                .and_then(|(cached_parent, cached_table, predecessor)| {
                    (cached_parent == parent
                        && cached_table == table
                        && self.document.node(predecessor).is_some_and(|node| {
                            node.parent() == Some(parent) && node.next_sibling() == Some(table)
                        }))
                    .then_some(predecessor)
                });
        let predecessor = cached_predecessor.map(Some).or_else(|| {
            self.document
                .node(parent)
                .is_some_and(|node| node.first_child() == Some(table))
                .then_some(None)
        });
        let insertion = if let Some(predecessor) = predecessor {
            match self
                .document
                .insert_before_with_predecessor(parent, table, predecessor, node)
            {
                Ok(()) => Ok(()),
                Err(DomError::InvalidParent) => {
                    #[cfg(test)]
                    record_foster_predecessor_scan(&self.document, parent, table);
                    self.document.insert_before(parent, table, node)
                }
                Err(error) => Err(error),
            }
        } else {
            #[cfg(test)]
            record_foster_predecessor_scan(&self.document, parent, table);
            self.document.insert_before(parent, table, node)
        };
        insertion.map_err(|error| ParseError::from((byte_offset, error)))?;
        self.foster_predecessor = Some((parent, table, node));
        Ok(())
    }

    fn prepare_table_start_tag(&mut self, name: &str, start: usize) -> Result<(), ParseError> {
        if !matches!(
            name,
            "caption" | "colgroup" | "col" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th"
        ) {
            return Ok(());
        }
        let Some(table_index) = self.open_element_index("table") else {
            return Ok(());
        };

        match name {
            "caption" | "colgroup" => {
                self.close_table_cell(table_index);
                self.close_table_caption(table_index);
                self.close_table_row(table_index);
                self.truncate_open_elements(table_index + 1);
            }
            "col" => {
                self.close_table_cell(table_index);
                self.close_table_caption(table_index);
                self.close_table_row(table_index);
                if let Some(colgroup_index) =
                    self.table_descendant_index(table_index, &["colgroup"])
                {
                    self.truncate_open_elements(colgroup_index + 1);
                } else {
                    self.truncate_open_elements(table_index + 1);
                    self.append_element("colgroup".to_owned(), Vec::new(), start, false, false)?;
                }
            }
            "tbody" | "thead" | "tfoot" => {
                self.close_table_cell(table_index);
                self.close_table_caption(table_index);
                self.close_table_row(table_index);
                self.truncate_open_elements(table_index + 1);
            }
            "tr" => {
                self.close_table_cell(table_index);
                self.close_table_caption(table_index);
                self.close_table_row(table_index);
                self.ensure_table_section(table_index, start)?;
            }
            "td" | "th" => {
                self.close_table_cell(table_index);
                self.close_table_caption(table_index);
                if let Some(row_index) = self.table_descendant_index(table_index, &["tr"]) {
                    self.truncate_open_elements(row_index + 1);
                } else {
                    self.ensure_table_section(table_index, start)?;
                    self.append_element("tr".to_owned(), Vec::new(), start, false, false)?;
                }
            }
            _ => unreachable!("only table insertion tags are handled"),
        }
        Ok(())
    }

    fn ensure_table_section(&mut self, table_index: usize, start: usize) -> Result<(), ParseError> {
        if let Some(section_index) =
            self.table_descendant_index(table_index, &["tbody", "thead", "tfoot"])
        {
            self.truncate_open_elements(section_index + 1);
        } else {
            self.truncate_open_elements(table_index + 1);
            self.append_element("tbody".to_owned(), Vec::new(), start, false, false)?;
        }
        Ok(())
    }

    fn close_table_cell(&mut self, table_index: usize) {
        if let Some(cell_index) = self.table_descendant_index(table_index, &["td", "th"]) {
            let node = self.open_elements[cell_index];
            self.clear_active_formatting_for_scope(node);
            self.truncate_open_elements(cell_index);
        }
    }

    fn close_table_caption(&mut self, table_index: usize) {
        if let Some(caption_index) = self.table_descendant_index(table_index, &["caption"]) {
            let node = self.open_elements[caption_index];
            self.clear_active_formatting_for_scope(node);
            self.truncate_open_elements(caption_index);
        }
    }

    fn clear_table_formatting_markers(&mut self, table_index: usize) {
        if let Some(marker_index) = self.active_formatting.iter().position(|entry| {
            matches!(entry, ActiveFormattingEntry::Marker { stack_index, .. } if *stack_index > table_index)
        }) {
            self.active_formatting.truncate(marker_index);
        }
    }

    fn clear_active_formatting_for_scope(&mut self, node: NodeId) {
        if let Some(marker_index) = self.active_formatting.iter().position(|entry| {
            matches!(entry, ActiveFormattingEntry::Marker { node: marker_node, .. } if *marker_node == node)
        }) {
            self.active_formatting.truncate(marker_index);
        }
    }

    fn truncate_open_elements(&mut self, new_len: usize) {
        if new_len >= self.open_elements.len() {
            return;
        }
        let removed = &self.open_elements[new_len..];
        if let Some(marker_index) = self.active_formatting.iter().position(|entry| {
            matches!(entry, ActiveFormattingEntry::Marker { node, .. } if removed.contains(node))
        }) {
            self.active_formatting.truncate(marker_index);
        }
        self.open_elements.truncate(new_len);
    }

    fn active_formatting_element_index(&self, name: &str) -> Option<usize> {
        self.active_formatting
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, entry)| !matches!(entry, ActiveFormattingEntry::Marker { .. }))
            .find_map(|(index, entry)| match entry {
                ActiveFormattingEntry::Element { node, .. } => matches!(
                    self.document.node(*node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case(name)
                )
                .then_some(index),
                ActiveFormattingEntry::Marker { .. } => None,
            })
    }

    fn add_active_formatting_element(
        &mut self,
        node: NodeId,
        stack_index: usize,
        name: &str,
        attributes: &[Attribute],
    ) {
        let start = self
            .active_formatting
            .iter()
            .rposition(|entry| matches!(entry, ActiveFormattingEntry::Marker { .. }))
            .map_or(0, |index| index + 1);
        let mut earliest_match = None;
        let mut match_count = 0;
        for index in start..self.active_formatting.len() {
            let ActiveFormattingEntry::Element { node: existing, .. } =
                self.active_formatting[index]
            else {
                continue;
            };
            if self.document.node(existing).is_some_and(|node| {
                matches!(
                    node.kind(),
                    NodeKind::Element(element)
                        if element.tag_name.eq_ignore_ascii_case(name)
                            && same_attributes(&element.attributes, attributes)
                )
            }) {
                earliest_match.get_or_insert(index);
                match_count += 1;
            }
        }
        if match_count >= 3 {
            self.active_formatting
                .remove(earliest_match.expect("three matches exist"));
        }
        self.active_formatting
            .push(ActiveFormattingEntry::Element { node, stack_index });
    }

    fn reconstruct_active_formatting_elements(
        &mut self,
        byte_offset: usize,
    ) -> Result<(), ParseError> {
        let Some(mut first_stale) = self.active_formatting.len().checked_sub(1) else {
            return Ok(());
        };
        match self.active_formatting[first_stale] {
            ActiveFormattingEntry::Marker { .. } => return Ok(()),
            ActiveFormattingEntry::Element { node, stack_index }
                if self.open_elements.get(stack_index) == Some(&node) =>
            {
                return Ok(());
            }
            ActiveFormattingEntry::Element { .. } => {}
        }

        while first_stale > 0 {
            match self.active_formatting[first_stale - 1] {
                ActiveFormattingEntry::Marker { .. } => break,
                ActiveFormattingEntry::Element { node, stack_index }
                    if self.open_elements.get(stack_index) == Some(&node) =>
                {
                    break;
                }
                ActiveFormattingEntry::Element { .. } => first_stale -= 1,
            }
        }

        for index in first_stale..self.active_formatting.len() {
            let ActiveFormattingEntry::Element { node: old_node, .. } =
                self.active_formatting[index]
            else {
                continue;
            };
            let (name, attributes) = match self.document.node(old_node).map(|node| node.kind()) {
                Some(NodeKind::Element(element)) => {
                    (element.tag_name.to_string(), element.attributes.clone())
                }
                _ => continue,
            };
            let clone = self
                .document
                .create_element(name, attributes)
                .map_err(|error| (byte_offset, error))?;
            if self.should_foster_table_content() {
                self.insert_before_table(clone, byte_offset)?;
            } else {
                self.document
                    .append_child(self.current_parent(), clone)
                    .map_err(|error| (byte_offset, error))?;
            }
            self.open_elements.push(clone);
            self.active_formatting[index] = ActiveFormattingEntry::Element {
                node: clone,
                stack_index: self.open_elements.len() - 1,
            };
        }
        Ok(())
    }

    fn close_table_row(&mut self, table_index: usize) {
        if let Some(row_index) = self.table_descendant_index(table_index, &["tr"]) {
            self.truncate_open_elements(row_index);
        }
    }

    fn table_descendant_index(&self, table_index: usize, names: &[&str]) -> Option<usize> {
        (table_index + 1..self.open_elements.len())
            .rev()
            .find(|&stack_index| {
                matches!(
                    self.document
                        .node(self.open_elements[stack_index])
                        .map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if names.contains(&element.tag_name.as_ref())
                )
            })
    }

    fn append_element(
        &mut self,
        name: String,
        attributes: Vec<Attribute>,
        start: usize,
        is_void: bool,
        foster_parent: bool,
    ) -> Result<(), ParseError> {
        let node = self
            .document
            .create_element(name.clone(), attributes)
            .map_err(|error| (start, error))?;
        if foster_parent && self.should_foster_table_content() {
            self.insert_before_table(node, start)?;
        } else {
            self.document
                .append_child(self.current_parent(), node)
                .map_err(|error| (start, error))?;
        }

        if !is_void {
            self.open_elements.push(node);
            let text_mode = match name.as_str() {
                "script" | "style" => Some(TextMode::RawText),
                "title" => Some(TextMode::RcData {
                    ignore_initial_newline: false,
                }),
                "textarea" => Some(TextMode::RcData {
                    ignore_initial_newline: true,
                }),
                _ => None,
            };
            if let Some(mode) = text_mode {
                self.consume_text_element(&name, mode)?;
            }
        }
        Ok(())
    }

    fn consume_text_element(&mut self, name: &str, mode: TextMode) -> Result<(), ParseError> {
        if matches!(
            mode,
            TextMode::RcData {
                ignore_initial_newline: true
            }
        ) {
            self.consume_initial_newline();
        }
        let text_start = self.position;
        let closing_start = match mode {
            TextMode::RawText if name == "script" => self.find_script_end_tag(),
            TextMode::RawText | TextMode::RcData { .. } => self.find_appropriate_end_tag(name),
        };
        let text_end = closing_start.unwrap_or(self.bytes.len());
        if text_start < text_end {
            let source_text = normalize_literal_line_endings(&self.source[text_start..text_end]);
            let text = match mode {
                TextMode::RawText => Box::<str>::from(source_text.into_owned()),
                TextMode::RcData { .. } => decode_normalized_entities(source_text, false),
            };
            if !text.is_empty() {
                let text = self
                    .document
                    .create_text(text)
                    .map_err(|error| (text_start, error))?;
                self.document
                    .append_child(self.current_parent(), text)
                    .map_err(|error| (text_start, error))?;
            }
        }

        if let Some(closing_start) = closing_start {
            self.position = closing_start;
            self.consume_end_tag()?;
        } else {
            self.position = self.bytes.len();
        }
        Ok(())
    }

    fn consume_initial_newline(&mut self) {
        match self.bytes.get(self.position).copied() {
            Some(b'\n') => self.position += 1,
            Some(b'\r') => {
                self.position += 1;
                if self.bytes.get(self.position) == Some(&b'\n') {
                    self.position += 1;
                }
            }
            _ => {}
        }
    }

    fn find_appropriate_end_tag(&self, name: &str) -> Option<usize> {
        let name = name.as_bytes();
        let mut position = self.position;
        while position + name.len() + 2 <= self.bytes.len() {
            if self.bytes[position..].starts_with(b"</") {
                let name_start = position + 2;
                let name_end = name_start + name.len();
                let boundary = self.bytes.get(name_end).copied();
                if self.bytes[name_start..name_end].eq_ignore_ascii_case(name)
                    && boundary.is_some_and(is_appropriate_end_tag_delimiter)
                {
                    return Some(position);
                }
            }
            position += 1;
        }
        None
    }

    fn find_script_end_tag(&self) -> Option<usize> {
        let mut position = self.position;
        let mut state = ScriptDataState::Data;
        let mut tag_start = 0;
        let mut tag_name_start = 0;
        let mut temporary_start = 0;

        while let Some(byte) = self.bytes.get(position).copied() {
            match state {
                ScriptDataState::Data => {
                    if byte == b'<' {
                        tag_start = position;
                        position += 1;
                        state = ScriptDataState::LessThanSign;
                    } else {
                        position += 1;
                    }
                }
                ScriptDataState::LessThanSign => match byte {
                    b'/' => {
                        position += 1;
                        state = ScriptDataState::EndTagOpen;
                    }
                    b'!' => {
                        position += 1;
                        state = ScriptDataState::EscapeStart;
                    }
                    _ => state = ScriptDataState::Data,
                },
                ScriptDataState::EndTagOpen | ScriptDataState::EscapedEndTagOpen => {
                    if byte.is_ascii_alphabetic() {
                        tag_name_start = position;
                        state = if matches!(state, ScriptDataState::EndTagOpen) {
                            ScriptDataState::EndTagName
                        } else {
                            ScriptDataState::EscapedEndTagName
                        };
                    } else {
                        state = if matches!(state, ScriptDataState::EndTagOpen) {
                            ScriptDataState::Data
                        } else {
                            ScriptDataState::Escaped
                        };
                    }
                }
                ScriptDataState::EndTagName | ScriptDataState::EscapedEndTagName => {
                    if is_appropriate_end_tag_delimiter(byte) {
                        if self.bytes[tag_name_start..position].eq_ignore_ascii_case(b"script") {
                            return Some(tag_start);
                        }
                        state = if matches!(state, ScriptDataState::EndTagName) {
                            ScriptDataState::Data
                        } else {
                            ScriptDataState::Escaped
                        };
                    } else {
                        position += 1;
                    }
                }
                ScriptDataState::EscapeStart => {
                    if byte == b'-' {
                        position += 1;
                        state = ScriptDataState::EscapeStartDash;
                    } else {
                        state = ScriptDataState::Data;
                    }
                }
                ScriptDataState::EscapeStartDash => {
                    if byte == b'-' {
                        position += 1;
                        state = ScriptDataState::EscapedDashDash;
                    } else {
                        state = ScriptDataState::Data;
                    }
                }
                ScriptDataState::Escaped => match byte {
                    b'-' => {
                        position += 1;
                        state = ScriptDataState::EscapedDash;
                    }
                    b'<' => {
                        tag_start = position;
                        position += 1;
                        state = ScriptDataState::EscapedLessThanSign;
                    }
                    _ => position += 1,
                },
                ScriptDataState::EscapedDash => match byte {
                    b'-' => {
                        position += 1;
                        state = ScriptDataState::EscapedDashDash;
                    }
                    b'<' => {
                        tag_start = position;
                        position += 1;
                        state = ScriptDataState::EscapedLessThanSign;
                    }
                    _ => {
                        position += 1;
                        state = ScriptDataState::Escaped;
                    }
                },
                ScriptDataState::EscapedDashDash => match byte {
                    b'-' => position += 1,
                    b'<' => {
                        tag_start = position;
                        position += 1;
                        state = ScriptDataState::EscapedLessThanSign;
                    }
                    b'>' => {
                        position += 1;
                        state = ScriptDataState::Data;
                    }
                    _ => {
                        position += 1;
                        state = ScriptDataState::Escaped;
                    }
                },
                ScriptDataState::EscapedLessThanSign => match byte {
                    b'/' => {
                        position += 1;
                        state = ScriptDataState::EscapedEndTagOpen;
                    }
                    byte if byte.is_ascii_alphabetic() => {
                        temporary_start = position;
                        state = ScriptDataState::DoubleEscapeStart;
                    }
                    _ => state = ScriptDataState::Escaped,
                },
                ScriptDataState::DoubleEscapeStart => {
                    if byte.is_ascii_alphabetic() {
                        position += 1;
                    } else if is_appropriate_end_tag_delimiter(byte) {
                        state = if self.bytes[temporary_start..position]
                            .eq_ignore_ascii_case(b"script")
                        {
                            ScriptDataState::DoubleEscaped
                        } else {
                            ScriptDataState::Escaped
                        };
                        position += 1;
                    } else {
                        state = ScriptDataState::Escaped;
                    }
                }
                ScriptDataState::DoubleEscaped => match byte {
                    b'-' => {
                        position += 1;
                        state = ScriptDataState::DoubleEscapedDash;
                    }
                    b'<' => {
                        position += 1;
                        state = ScriptDataState::DoubleEscapedLessThanSign;
                    }
                    _ => position += 1,
                },
                ScriptDataState::DoubleEscapedDash => match byte {
                    b'-' => {
                        position += 1;
                        state = ScriptDataState::DoubleEscapedDashDash;
                    }
                    b'<' => {
                        position += 1;
                        state = ScriptDataState::DoubleEscapedLessThanSign;
                    }
                    _ => {
                        position += 1;
                        state = ScriptDataState::DoubleEscaped;
                    }
                },
                ScriptDataState::DoubleEscapedDashDash => match byte {
                    b'-' => position += 1,
                    b'<' => {
                        position += 1;
                        state = ScriptDataState::DoubleEscapedLessThanSign;
                    }
                    b'>' => {
                        position += 1;
                        state = ScriptDataState::Data;
                    }
                    _ => {
                        position += 1;
                        state = ScriptDataState::DoubleEscaped;
                    }
                },
                ScriptDataState::DoubleEscapedLessThanSign => {
                    if byte == b'/' {
                        position += 1;
                        temporary_start = position;
                        state = ScriptDataState::DoubleEscapeEnd;
                    } else {
                        state = ScriptDataState::DoubleEscaped;
                    }
                }
                ScriptDataState::DoubleEscapeEnd => {
                    if byte.is_ascii_alphabetic() {
                        position += 1;
                    } else if is_appropriate_end_tag_delimiter(byte) {
                        state = if self.bytes[temporary_start..position]
                            .eq_ignore_ascii_case(b"script")
                        {
                            ScriptDataState::Escaped
                        } else {
                            ScriptDataState::DoubleEscaped
                        };
                        position += 1;
                    } else {
                        state = ScriptDataState::DoubleEscaped;
                    }
                }
            }
        }
        None
    }

    fn consume_attribute(&mut self) -> Option<Attribute> {
        let name_start = self.position;
        while let Some(byte) = self.bytes.get(self.position).copied() {
            if is_html_ascii_whitespace(byte) || matches!(byte, b'=' | b'/' | b'>') {
                break;
            }
            self.position += 1;
        }
        if self.position == name_start {
            return None;
        }
        let name = self.source[name_start..self.position].to_ascii_lowercase();
        self.skip_html_ascii_whitespace();
        if self.bytes.get(self.position) != Some(&b'=') {
            return Some(Attribute::new(name, ""));
        }
        self.position += 1;
        self.skip_html_ascii_whitespace();

        let value = match self.bytes.get(self.position).copied() {
            Some(quote @ (b'\'' | b'"')) => {
                self.position += 1;
                let start = self.position;
                while self.bytes.get(self.position).copied() != Some(quote)
                    && self.position < self.bytes.len()
                {
                    self.position += 1;
                }
                let source_value =
                    normalize_literal_line_endings(&self.source[start..self.position]);
                let value = decode_normalized_entities(source_value, true);
                if self.position < self.bytes.len() {
                    self.position += 1;
                }
                value
            }
            _ => {
                let start = self.position;
                while let Some(byte) = self.bytes.get(self.position).copied() {
                    if is_html_ascii_whitespace(byte) || byte == b'>' {
                        break;
                    }
                    self.position += 1;
                }
                let source_value =
                    normalize_literal_line_endings(&self.source[start..self.position]);
                decode_normalized_entities(source_value, true)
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
        let source_text = normalize_literal_line_endings(&self.source[start..self.position]);
        let decoded = decode_normalized_entities(source_text, false);
        if decoded.is_empty() {
            return Ok(());
        }
        self.insert_text(decoded, start)
    }

    fn insert_text(&mut self, text: Box<str>, byte_offset: usize) -> Result<(), ParseError> {
        if text.is_empty() {
            return Ok(());
        }
        if self.in_head
            && self.current_parent() == self.head
            && !text.chars().all(char::is_whitespace)
        {
            self.enter_body();
        }
        let table_whitespace = text.chars().all(is_html_whitespace);
        let preserve_table_whitespace = table_whitespace && self.should_foster_table_content();
        if !preserve_table_whitespace {
            self.reconstruct_active_formatting_elements(byte_offset)?;
        }
        let text = self
            .document
            .create_text(text)
            .map_err(|error| (byte_offset, error))?;
        if self.should_foster_table_content() && !table_whitespace {
            self.insert_before_table(text, byte_offset)?;
        } else {
            self.document
                .append_child(self.current_parent(), text)
                .map_err(|error| (byte_offset, error))?;
        }
        Ok(())
    }

    fn enter_body(&mut self) {
        self.in_head = false;
        self.active_formatting.clear();
        self.open_elements.clear();
        self.open_elements
            .extend([self.document.root(), self.html, self.body]);
    }

    fn close_open_paragraph(&mut self) {
        if let Some(stack_index) = self.open_element_index("p") {
            self.truncate_open_elements(stack_index);
        }
    }

    fn close_open_list_item(&mut self) {
        let Some(list_parent) = self.open_elements.iter().rev().copied().find(|&id| {
            matches!(
                self.document.node(id).map(|node| node.kind()),
                Some(NodeKind::Element(element))
                    if matches!(&*element.tag_name, "ol" | "ul")
            )
        }) else {
            return;
        };
        if let Some(stack_index) = self.open_elements.iter().rposition(|&id| {
            self.document.node(id).is_some_and(|node| {
                node.parent() == Some(list_parent)
                    && matches!(node.kind(),
                        NodeKind::Element(element) if &*element.tag_name == "li")
            })
        }) {
            self.truncate_open_elements(stack_index);
        }
    }

    fn insert_empty_paragraph(&mut self, byte_offset: usize) -> Result<(), ParseError> {
        if self.in_head {
            self.enter_body();
        }
        let paragraph = self
            .document
            .create_element("p", Vec::new())
            .map_err(|error| (byte_offset, error))?;
        let parent = self.current_parent();
        self.document
            .append_child(parent, paragraph)
            .map_err(|error| (byte_offset, error))?;
        Ok(())
    }

    fn open_element_index(&self, name: &str) -> Option<usize> {
        self.open_elements.iter().rposition(|&id| {
            matches!(
                self.document.node(id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case(name)
            )
        })
    }

    fn consume_name_span(&mut self) -> (usize, usize) {
        let start = self.position;
        while let Some(byte) = self.bytes.get(self.position).copied() {
            if is_html_ascii_whitespace(byte) || matches!(byte, b'/' | b'>' | b'=') {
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

    fn skip_html_ascii_whitespace(&mut self) {
        while self
            .bytes
            .get(self.position)
            .is_some_and(|&byte| is_html_ascii_whitespace(byte))
        {
            self.position += 1;
        }
    }

    fn starts_with(&self, needle: &[u8]) -> bool {
        self.bytes[self.position..].starts_with(needle)
    }
}

fn is_head_element(name: &str) -> bool {
    matches!(
        name,
        "base" | "link" | "meta" | "script" | "style" | "title"
    )
}

fn is_active_formatting_tag(name: &str) -> bool {
    matches!(
        name,
        "a" | "b"
            | "big"
            | "code"
            | "em"
            | "font"
            | "i"
            | "nobr"
            | "s"
            | "small"
            | "strike"
            | "strong"
            | "tt"
            | "u"
    )
}

fn same_attributes(left: &[Attribute], right: &[Attribute]) -> bool {
    left.len() == right.len()
        && left.iter().all(|left_attribute| {
            right.iter().any(|right_attribute| {
                left_attribute.name == right_attribute.name
                    && left_attribute.value == right_attribute.value
            })
        })
}

fn is_html_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | b'\x0C' | b'\r' | b' ')
}

fn is_html_whitespace(character: char) -> bool {
    character.is_ascii() && is_html_ascii_whitespace(character as u8)
}

fn is_table_context_start_tag(name: &str, attributes: &[Attribute]) -> bool {
    matches!(
        name,
        "table"
            | "caption"
            | "col"
            | "colgroup"
            | "tbody"
            | "tfoot"
            | "thead"
            | "tr"
            | "td"
            | "th"
            | "style"
            | "script"
    ) || (name == "input"
        && attributes.iter().any(|attribute| {
            attribute.name.as_ref() == "type" && attribute.value.eq_ignore_ascii_case("hidden")
        }))
}

fn is_appropriate_end_tag_delimiter(byte: u8) -> bool {
    is_html_ascii_whitespace(byte) || matches!(byte, b'/' | b'>')
}

#[cfg(test)]
fn record_foster_predecessor_scan(document: &Document, parent: NodeId, reference: NodeId) {
    let traversed = document
        .children(parent)
        .take_while(|&id| id != reference)
        .count();
    FOSTER_PREDECESSOR_SCAN.with(|stats| {
        let (scans, steps) = stats.get();
        stats.set((scans + 1, steps + traversed));
    });
}

fn closes_paragraph(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "div"
            | "dl"
            | "fieldset"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "pre"
            | "section"
            | "table"
            | "ul"
    )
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

fn decode_normalized_entities(input: Cow<'_, str>, in_attribute: bool) -> Box<str> {
    let text = input.as_ref();
    let Some(first_ampersand) = text.find('&') else {
        return match input {
            Cow::Borrowed(input) => input.into(),
            Cow::Owned(input) => input.into_boxed_str(),
        };
    };

    decode_entities_from(text, first_ampersand, in_attribute)
}

#[cfg(test)]
fn decode_entities(input: &str, in_attribute: bool) -> Box<str> {
    let Some(first_ampersand) = input.find('&') else {
        return input.into();
    };

    decode_entities_from(input, first_ampersand, in_attribute)
}

fn decode_entities_from(input: &str, first_ampersand: usize, in_attribute: bool) -> Box<str> {
    let mut decoded = String::with_capacity(input.len());
    decoded.push_str(&input[..first_ampersand]);
    let mut cursor = first_ampersand;
    while let Some(relative_ampersand) = input[cursor..].find('&') {
        let ampersand = cursor + relative_ampersand;
        decoded.push_str(&input[cursor..ampersand]);

        let remaining = &input[ampersand..];
        if let Some((consumed, character)) = decode_numeric_reference(remaining) {
            decoded.push(character);
            cursor = ampersand + consumed;
            continue;
        }
        if let Some((consumed, characters)) = decode_named_reference(remaining, in_attribute) {
            decoded.push_str(characters);
            cursor = ampersand + consumed;
        } else {
            decoded.push('&');
            cursor = ampersand + 1;
        }
    }
    decoded.push_str(&input[cursor..]);
    decoded.into_boxed_str()
}

fn decode_named_reference(input: &str, in_attribute: bool) -> Option<(usize, &'static str)> {
    let bytes = input.as_bytes();
    if bytes.first() != Some(&b'&') {
        return None;
    }
    let mut name_end = 1;
    while bytes.get(name_end).is_some_and(u8::is_ascii_alphanumeric) {
        name_end += 1;
    }
    if name_end == 1 {
        return None;
    }

    let mut longest_end = name_end;
    if bytes.get(name_end) == Some(&b';') {
        longest_end += 1;
    }
    for end in (2..=longest_end).rev() {
        let name = &input[1..end];
        let Ok(index) =
            NAMED_CHARACTER_REFERENCES.binary_search_by(|(candidate, _)| candidate.cmp(&name))
        else {
            continue;
        };
        if !name.ends_with(';')
            && in_attribute
            && bytes
                .get(end)
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'=')
        {
            return None;
        }
        return Some((end, NAMED_CHARACTER_REFERENCES[index].1));
    }
    None
}

fn decode_numeric_reference(input: &str) -> Option<(usize, char)> {
    let bytes = input.as_bytes();
    if bytes.get(0..2) != Some(b"&#") {
        return None;
    }

    let (radix, mut cursor) = if matches!(bytes.get(2), Some(b'x' | b'X')) {
        (16, 3)
    } else {
        (10, 2)
    };
    let digits_start = cursor;
    while bytes.get(cursor).is_some_and(|byte| match radix {
        16 => byte.is_ascii_hexdigit(),
        _ => byte.is_ascii_digit(),
    }) {
        cursor += 1;
    }
    if cursor == digits_start {
        return None;
    }

    let code_point = u32::from_str_radix(&input[digits_start..cursor], radix)
        .unwrap_or(char::REPLACEMENT_CHARACTER as u32);
    if bytes.get(cursor) == Some(&b';') {
        cursor += 1;
    }
    let code_point = match code_point {
        0 => char::REPLACEMENT_CHARACTER as u32,
        0x80..=0x9f => windows_1252_reference(code_point),
        0xd800..=0xdfff | 0x11_0000..=u32::MAX => char::REPLACEMENT_CHARACTER as u32,
        _ => code_point,
    };
    Some((
        cursor,
        char::from_u32(code_point).unwrap_or(char::REPLACEMENT_CHARACTER),
    ))
}

fn windows_1252_reference(code_point: u32) -> u32 {
    match code_point {
        0x80 => 0x20ac,
        0x82 => 0x201a,
        0x83 => 0x0192,
        0x84 => 0x201e,
        0x85 => 0x2026,
        0x86 => 0x2020,
        0x87 => 0x2021,
        0x88 => 0x02c6,
        0x89 => 0x2030,
        0x8a => 0x0160,
        0x8b => 0x2039,
        0x8c => 0x0152,
        0x8e => 0x017d,
        0x91 => 0x2018,
        0x92 => 0x2019,
        0x93 => 0x201c,
        0x94 => 0x201d,
        0x95 => 0x2022,
        0x96 => 0x2013,
        0x97 => 0x2014,
        0x98 => 0x02dc,
        0x99 => 0x2122,
        0x9a => 0x0161,
        0x9b => 0x203a,
        0x9c => 0x0153,
        0x9e => 0x017e,
        0x9f => 0x0178,
        unmapped => unmapped,
    }
}

#[cfg(test)]
mod tests {
    use acro_dom::Attribute;
    use acro_dom::Document;
    use acro_dom::NodeKind;
    use acro_foundation::NodeId;

    use super::{
        FOSTER_PREDECESSOR_SCAN, NAMED_CHARACTER_REFERENCES, decode_entities,
        is_html_ascii_whitespace, parse, parse_with_limits,
    };
    use acro_dom::{DocumentLimits, DomError};

    #[test]
    fn html_ascii_whitespace_is_exactly_the_five_html_bytes() {
        for byte in 0..=u8::MAX {
            let expected = matches!(byte, b'\t' | b'\n' | b'\x0C' | b'\r' | b' ');
            assert_eq!(is_html_ascii_whitespace(byte), expected, "byte {byte:#04x}");
        }
    }

    #[test]
    fn parser_enforces_custom_document_limits_with_source_offsets() {
        let limits = DocumentLimits {
            max_nodes: 6,
            max_attributes: 0,
            max_string_payload_bytes: 15,
        };
        let document = parse_with_limits("<p>ab", limits).unwrap();
        let stats = document.memory_stats();
        assert_eq!(stats.node_count, 6);
        assert_eq!(stats.attribute_count, 0);
        assert_eq!(stats.string_payload_bytes, 15);

        let error = parse_with_limits(
            "<p>ab",
            DocumentLimits {
                max_string_payload_bytes: 14,
                ..limits
            },
        )
        .unwrap_err();
        assert_eq!(error.byte_offset, 3);
        assert_eq!(
            error.kind,
            super::ParseErrorKind::Dom(DomError::StringPayloadLimitExceeded)
        );

        let attribute_limits = DocumentLimits {
            max_nodes: 6,
            max_attributes: 1,
            max_string_payload_bytes: 16,
        };
        let document = parse_with_limits("<p x='y'>z", attribute_limits).unwrap();
        assert_eq!(document.memory_stats().attribute_count, 1);
        assert_eq!(document.memory_stats().string_payload_bytes, 16);

        let error = parse_with_limits(
            "<p x='y'>z",
            DocumentLimits {
                max_attributes: 0,
                ..attribute_limits
            },
        )
        .unwrap_err();
        assert_eq!(error.byte_offset, 0);
        assert_eq!(
            error.kind,
            super::ParseErrorKind::Dom(DomError::AttributeLimitExceeded)
        );
    }

    fn child_element(document: &Document, parent: NodeId, name: &str) -> Option<NodeId> {
        document.children(parent).find(|&id| {
            matches!(
                document.node(id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if &*element.tag_name == name
            )
        })
    }

    fn child_elements(document: &Document, parent: NodeId, name: &str) -> Vec<NodeId> {
        document
            .children(parent)
            .filter(|&id| {
                matches!(
                    document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == name
                )
            })
            .collect()
    }

    fn child_element_with_id(
        document: &Document,
        parent: NodeId,
        id_value: &str,
    ) -> Option<NodeId> {
        document.children(parent).find(|&id| {
            matches!(
                document.node(id).map(|node| node.kind()),
                Some(NodeKind::Element(element))
                    if &*element.tag_name == "table"
                        && element.attributes.iter().any(|attribute|
                            attribute.name.as_ref() == "id" && attribute.value.as_ref() == id_value)
            )
        })
    }

    fn body(document: &Document) -> NodeId {
        let html = child_element(document, document.root(), "html").unwrap();
        child_element(document, html, "body").unwrap()
    }

    fn direct_text(document: &Document, parent: NodeId) -> String {
        document
            .children(parent)
            .filter_map(|id| match document.node(id).map(|node| node.kind()) {
                Some(NodeKind::Text(text)) => Some(text.as_ref()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn builds_nested_elements_attributes_and_text() {
        let document = parse("<div id='app'><p>Hello &amp; <b>Acrolium</b></p><br></div>").unwrap();
        let root_children = document.children(body(&document)).collect::<Vec<_>>();
        assert_eq!(root_children.len(), 1);
        let div = root_children[0];
        assert!(
            matches!(document.node(div).unwrap().kind(), NodeKind::Element(element) if &*element.tag_name == "div" && element.attributes[0].value.as_ref() == "app")
        );
        assert_eq!(document.len(), 10);
    }

    #[test]
    fn mixed_case_end_tags_close_normalized_elements() {
        let document = parse("<DIV>one</dIv><span>two</SPAN>").unwrap();
        let elements = document
            .children(body(&document))
            .filter(|&id| matches!(document.node(id).unwrap().kind(), NodeKind::Element(_)))
            .collect::<Vec<_>>();

        assert_eq!(elements.len(), 2);
    }

    #[test]
    fn named_entities_decode_once_and_preserve_unknown_references() {
        let decoded = decode_entities("&lt;&amp;&gt;&quot;&apos; &amp;lt; &unknown;", false);
        assert_eq!(decoded.as_ref(), "<&>\"' &lt; &unknown;");
    }

    #[test]
    fn common_named_punctuation_references_decode_once() {
        assert_eq!(
            decode_entities("&copy; &reg; &euro; &mdash; &hellip; &unknown;", false).as_ref(),
            "© ® € — … &unknown;"
        );
    }

    #[test]
    fn numeric_references_decode_decimal_hex_and_legacy_windows_1252_values() {
        assert_eq!(
            decode_entities("&#65; &#x1F980; &#163 &#128;", false).as_ref(),
            "A 🦀 £ €"
        );
        assert_eq!(decode_entities("&#; &#x;", false).as_ref(), "&#; &#x;");
    }

    #[test]
    fn invalid_numeric_references_use_the_replacement_character() {
        assert_eq!(
            decode_entities("&#0; &#xD800; &#1114112; &#99999999999999999999;", false).as_ref(),
            "� � � �"
        );
    }

    #[test]
    fn numeric_control_references_apply_the_complete_c1_replacement_table() {
        let replacements = [
            0x20ac, 0x81, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160,
            0x2039, 0x0152, 0x8d, 0x017d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022,
            0x2013, 0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0x9d, 0x017e, 0x0178,
        ];
        let input = (0x80..=0x9f)
            .map(|code_point| format!("&#x{code_point:X};"))
            .collect::<String>();
        let expected = replacements
            .into_iter()
            .map(|code_point| char::from_u32(code_point).unwrap())
            .collect::<String>();

        assert_eq!(decode_entities(&input, false).as_ref(), expected);
        assert_eq!(
            decode_entities("&#1; &#11; &#13; &#127; &#xFDD0; &#xFFFF;", false).as_ref(),
            "\u{1} \u{b} \r \u{7f} \u{fdd0} \u{ffff}"
        );
    }

    #[test]
    fn named_reference_prefixes_and_attribute_ambiguity_follow_context() {
        assert_eq!(
            decode_entities("&notin &copyx &copy=1 &NotEqualTilde;", false).as_ref(),
            "¬in ©x ©=1 ≂̸"
        );
        assert_eq!(
            decode_entities("&notin &copyx &copy=1 &NotEqualTilde;", true).as_ref(),
            "&notin &copyx &copy=1 ≂̸"
        );
    }

    #[test]
    fn generated_named_reference_table_is_sorted_and_complete() {
        assert_eq!(NAMED_CHARACTER_REFERENCES.len(), 2_231);
        assert!(
            NAMED_CHARACTER_REFERENCES
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0)
        );
        for (name, expected) in NAMED_CHARACTER_REFERENCES {
            let source = format!("&{name}");
            assert_eq!(
                decode_entities(&source, false).as_ref(),
                *expected,
                "{name}"
            );
        }
        assert_eq!(
            decode_entities("&NotEqualTilde; &fjlig; &copy x &notin;", false).as_ref(),
            "≂̸ fj © x ∉"
        );
    }

    #[test]
    fn semicolonless_named_references_follow_text_and_attribute_contexts() {
        let document = parse(
            "<div data-a='&copy x' data-b='&copyx' data-c='&copy;' data-d='&NotEqualTilde;'></div>",
        )
        .unwrap();
        let div = child_element(&document, body(&document), "div").unwrap();
        let NodeKind::Element(element) = document.node(div).unwrap().kind() else {
            panic!("expected the div element");
        };

        assert_eq!(element.attributes[0].value.as_ref(), "© x");
        assert_eq!(element.attributes[1].value.as_ref(), "&copyx");
        assert_eq!(element.attributes[2].value.as_ref(), "©");
        assert_eq!(element.attributes[3].value.as_ref(), "≂̸");
    }

    #[test]
    fn numeric_references_decode_in_text_and_attribute_values() {
        let document = parse("<div data='&#x1F680; &#128;'>&#65;&#x1F980</div>").unwrap();
        let div = document.children(body(&document)).next().unwrap();
        let node = document.node(div).unwrap();
        assert!(matches!(node.kind(), NodeKind::Element(element)
            if element.attributes[0].value.as_ref() == "🚀 €"));
        let text = document.children(div).next().unwrap();
        assert!(
            matches!(document.node(text).unwrap().kind(), NodeKind::Text(value)
            if &**value == "A🦀")
        );
    }

    #[test]
    fn ignores_comments_and_declarations() {
        let document = parse("<!doctype html><!-- x --><p>ok</p>").unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        assert!(child_element(&document, html, "head").is_some());
        assert!(child_element(&document, html, "body").is_some());
    }

    #[test]
    fn comment_abrupt_closures_resume_parsing_after_the_comment() {
        let document = parse(include_str!(
            "../../../tests/fixtures/comment-termination.html"
        ))
        .unwrap();
        let paragraphs = child_elements(&document, body(&document), "p");

        assert_eq!(paragraphs.len(), 3);
        for (paragraph, expected) in paragraphs.into_iter().zip(["first", "second", "third"]) {
            assert!(matches!(
                document.children(paragraph).next().and_then(|id| document.node(id)),
                Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == expected)
            ));
        }
    }

    #[test]
    fn end_tag_open_at_eof_is_retained_as_text() {
        let document = parse("<p>before</").unwrap();
        let paragraph = child_element(&document, body(&document), "p").unwrap();
        let text = document
            .children(paragraph)
            .filter_map(|id| match document.node(id).map(|node| node.kind()) {
                Some(NodeKind::Text(text)) => Some(text.as_ref()),
                _ => None,
            })
            .collect::<String>();

        assert_eq!(text, "before</");
    }

    #[test]
    fn end_tag_open_ascii_whitespace_enters_bogus_comment_handling() {
        let document = parse("<p>one</ p>two</p>").unwrap();
        let paragraphs = child_elements(&document, body(&document), "p");

        assert_eq!(paragraphs.len(), 1);
        assert_eq!(direct_text(&document, paragraphs[0]), "onetwo");
    }

    #[test]
    fn end_tag_open_non_alpha_cases_do_not_close_the_open_element() {
        for source in [
            "<p>one</!p>two</p>",
            "<p>one</>two</p>",
            "<p>one</\u{00a0}p>two</p>",
        ] {
            let document = parse(source).unwrap();
            let paragraph = child_element(&document, body(&document), "p").unwrap();

            assert_eq!(direct_text(&document, paragraph), "onetwo", "{source:?}");
        }
    }

    #[test]
    fn bogus_end_tag_input_in_table_context_preserves_foster_order() {
        let document = parse(
            "<div id=before></div><table id=target><p>one</ p>two</p><tr><td>cell</td></tr></table>tail",
        )
        .unwrap();
        let body = body(&document);
        let children = document.children(body).collect::<Vec<_>>();

        assert_eq!(children.len(), 4);
        assert!(matches!(document.node(children[0]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "div"));
        assert!(matches!(document.node(children[1]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "p"));
        assert!(matches!(document.node(children[2]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "table"));
        assert!(matches!(document.node(children[3]).unwrap().kind(),
            NodeKind::Text(text) if &**text == "tail"));

        let paragraph = children[1];
        assert_eq!(direct_text(&document, paragraph), "onetwo");
        let table = children[2];
        assert!(child_elements(&document, table, "p").is_empty());
        let section = child_element(&document, table, "tbody").unwrap();
        let row = child_element(&document, section, "tr").unwrap();
        let cell = child_element(&document, row, "td").unwrap();
        assert_eq!(direct_text(&document, cell), "cell");
    }

    #[test]
    fn tag_open_non_alpha_characters_are_reconsumed_as_data() {
        let source = "< p>one<1tag>two<";
        let document = parse(source).unwrap();
        let body = body(&document);

        assert!(
            document
                .children(body)
                .all(|id| matches!(document.node(id).unwrap().kind(), NodeKind::Text(_)))
        );
        assert_eq!(direct_text(&document, body), source);
    }

    #[test]
    fn implied_document_and_paragraph_recovery_match_fixture() {
        let document = parse(include_str!(
            "../../../tests/fixtures/paragraph-recovery.html"
        ))
        .unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let body = child_element(&document, html, "body").unwrap();
        let title = child_element(&document, head, "title").unwrap();
        assert!(matches!(
            document.children(title).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "Implied document")
        ));

        let body_children = document.children(body).collect::<Vec<_>>();
        assert_eq!(body_children.len(), 4);
        for (index, (name, text)) in [("p", "one"), ("p", "two"), ("div", "block"), ("p", "tail")]
            .into_iter()
            .enumerate()
        {
            assert!(matches!(
                document.node(body_children[index]).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if &*element.tag_name == name
            ));
            assert!(matches!(
                document.children(body_children[index]).next().and_then(|id| document.node(id)),
                Some(node)
                    if matches!(node.kind(), NodeKind::Text(value) if value.trim_end_matches('\n') == text)
            ));
        }
    }

    #[test]
    fn explicit_document_wrappers_keep_attributes_without_duplicates() {
        let document = parse(
            "<html lang=en><head><title>explicit</title></head><body class=page><p>x</p></body></html>",
        )
        .unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let body = child_element(&document, html, "body").unwrap();
        assert_eq!(document.children(document.root()).count(), 1);
        assert_eq!(document.children(html).count(), 2);
        assert!(matches!(document.node(html).unwrap().kind(),
            NodeKind::Element(element) if element.attributes[0].name.as_ref() == "lang" && element.attributes[0].value.as_ref() == "en"));
        assert!(matches!(document.node(body).unwrap().kind(),
            NodeKind::Element(element) if element.attributes[0].name.as_ref() == "class" && element.attributes[0].value.as_ref() == "page"));
        assert!(child_element(&document, head, "title").is_some());
    }

    #[test]
    fn style_and_script_contents_preserve_raw_text_and_matching_end_tags() {
        let document = parse(
            "<style>.x { content: '<b>'; } &amp; </stylex></STYLE><script>if (a < b && c > d) { s = '&amp; </scriptx>'; }</script><p>after</p>",
        )
        .unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let style = child_element(&document, head, "style").unwrap();
        let script = child_element(&document, head, "script").unwrap();

        assert!(matches!(
            document.children(style).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == ".x { content: '<b>'; } &amp; </stylex>")
        ));
        assert!(matches!(
            document.children(script).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "if (a < b && c > d) { s = '&amp; </scriptx>'; }")
        ));
        assert_eq!(document.children(style).count(), 1);
        assert_eq!(document.children(script).count(), 1);

        let paragraph = child_element(&document, body(&document), "p").unwrap();
        assert!(matches!(
            document.children(paragraph).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "after")
        ));
    }

    #[test]
    fn title_and_textarea_use_rcdata_until_the_matching_end_tag() {
        let document = parse(include_str!("../../../tests/fixtures/rcdata.html")).unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let title = child_element(&document, head, "title").unwrap();
        let textarea = child_element(&document, body(&document), "textarea").unwrap();
        let paragraph = child_element(&document, body(&document), "p").unwrap();

        assert!(matches!(
            document.children(title).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "A & B <b>x</b> </not-title>")
        ));
        assert_eq!(document.children(title).count(), 1);
        assert!(matches!(
            document.children(textarea).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "<b><b>x</b>")
        ));
        assert_eq!(document.children(textarea).count(), 1);
        assert!(matches!(
            document.children(paragraph).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "after")
        ));
    }

    #[test]
    fn rcdata_and_script_end_tags_reject_vertical_tab_delimiters() {
        let title_document =
            parse("<title>before</title\u{000B}>after</title><p>body</p>").unwrap();
        let title_html = child_element(&title_document, title_document.root(), "html").unwrap();
        let title_head = child_element(&title_document, title_html, "head").unwrap();
        let title = child_element(&title_document, title_head, "title").unwrap();
        assert!(matches!(
            title_document
                .children(title)
                .next()
                .and_then(|id| title_document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "before</title\u{000B}>after")
        ));
        assert!(child_element(&title_document, body(&title_document), "p").is_some());

        let textarea_document =
            parse("<textarea>before</textarea\u{000B}>after</textarea><p>body</p>").unwrap();
        let textarea =
            child_element(&textarea_document, body(&textarea_document), "textarea").unwrap();
        assert!(matches!(
            textarea_document
                .children(textarea)
                .next()
                .and_then(|id| textarea_document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "before</textarea\u{000B}>after")
        ));
        assert!(child_element(&textarea_document, body(&textarea_document), "p").is_some());

        let script_document =
            parse("<script>before</script\u{000B}>after</script><p>body</p>").unwrap();
        let script_html = child_element(&script_document, script_document.root(), "html").unwrap();
        let script_head = child_element(&script_document, script_html, "head").unwrap();
        let script = child_element(&script_document, script_head, "script").unwrap();
        assert!(matches!(
            script_document
                .children(script)
                .next()
                .and_then(|id| script_document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "before</script\u{000B}>after")
        ));
        assert!(child_element(&script_document, body(&script_document), "p").is_some());
    }

    #[test]
    fn rcdata_and_script_end_tags_accept_all_html_whitespace_delimiters() {
        for delimiter in ["\t", "\n", "\u{000C}", "\r", " "] {
            let title_document =
                parse(&format!("<title>text</title{delimiter}><p>body</p>")).unwrap();
            let title_html = child_element(&title_document, title_document.root(), "html").unwrap();
            let title_head = child_element(&title_document, title_html, "head").unwrap();
            let title = child_element(&title_document, title_head, "title").unwrap();
            assert!(matches!(
                title_document
                    .children(title)
                    .next()
                    .and_then(|id| title_document.node(id)),
                Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "text")
            ));
            assert!(child_element(&title_document, body(&title_document), "p").is_some());

            let script_document =
                parse(&format!("<script>text</script{delimiter}><p>body</p>")).unwrap();
            let script_html =
                child_element(&script_document, script_document.root(), "html").unwrap();
            let script_head = child_element(&script_document, script_html, "head").unwrap();
            let script = child_element(&script_document, script_head, "script").unwrap();
            assert!(matches!(
                script_document
                    .children(script)
                    .next()
                    .and_then(|id| script_document.node(id)),
                Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "text")
            ));
            assert!(child_element(&script_document, body(&script_document), "p").is_some());
        }
    }

    #[test]
    fn vertical_tab_stays_inside_attribute_names_and_unquoted_values() {
        let document = parse("<div a\u{000B}b=first c=second\u{000B}three></div>").unwrap();
        let div = child_element(&document, body(&document), "div").unwrap();
        let NodeKind::Element(element) = document.node(div).unwrap().kind() else {
            panic!("expected the div element");
        };

        assert_eq!(element.attributes.len(), 2);
        assert_eq!(element.attributes[0].name.as_ref(), "a\u{000B}b");
        assert_eq!(element.attributes[0].value.as_ref(), "first");
        assert_eq!(element.attributes[1].name.as_ref(), "c");
        assert_eq!(element.attributes[1].value.as_ref(), "second\u{000B}three");
    }

    #[test]
    fn unclosed_title_consumes_remaining_rcdata_and_decodes_references() {
        let document = parse("<title>open &amp; <b>x</b><div>tail").unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let title = child_element(&document, head, "title").unwrap();

        assert!(matches!(
            document.children(title).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "open & <b>x</b><div>tail")
        ));
        assert_eq!(document.children(title).count(), 1);
        assert_eq!(document.children(body(&document)).count(), 0);
    }

    #[test]
    fn textarea_discards_one_initial_newline_after_input_normalization() {
        for (source, expected) in [
            ("<textarea>\n\nfirst</textarea>", "\nfirst"),
            ("<textarea>\r\nfirst</textarea>", "first"),
            ("<textarea>\rfirst</textarea>", "first"),
        ] {
            let document = parse(source).unwrap();
            let textarea = child_element(&document, body(&document), "textarea").unwrap();
            assert!(matches!(
                document.children(textarea).next().and_then(|id| document.node(id)),
                Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == expected)
            ));
        }
    }

    #[test]
    fn normalizes_literal_line_endings_before_decoding_text_and_attribute_references() {
        for (source, expected) in [
            ("<div>a\r\nb\rc&#13;d</div>", "a\nb\nc\rd"),
            ("<textarea>\r\nfirst\rsecond</textarea>", "first\nsecond"),
            ("<script>raw\r\ntext\rsource</script>", "raw\ntext\nsource"),
        ] {
            let document = parse(source).unwrap();
            assert!(
                document.node_ids().any(|node_id| {
                    matches!(document.node(node_id).map(|node| node.kind()),
                    Some(NodeKind::Text(text)) if &**text == expected)
                }),
                "missing normalized text {expected:?} from {source:?}"
            );
        }

        let document =
            parse("<div title=\"a\r\nb\rc&#13;d\" data-line=\"x\r\ny\rz\"></div>").unwrap();
        let element = document
            .node_ids()
            .find_map(|node_id| match document.node(node_id)?.kind() {
                NodeKind::Element(element) if element.tag_name.as_ref() == "div" => Some(element),
                NodeKind::Document | NodeKind::Text(_) | NodeKind::Element(_) => None,
            })
            .expect("div element");
        let title = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.as_ref() == "title")
            .expect("title attribute");
        let data_line = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.as_ref() == "data-line")
            .expect("data-line attribute");
        assert_eq!(title.value.as_ref(), "a\nb\nc\rd");
        assert_eq!(data_line.value.as_ref(), "x\ny\nz");
    }

    #[test]
    fn duplicate_attributes_keep_the_first_ascii_case_insensitive_name() {
        let document = parse(
            "<html LANG=en lang=fr><body class=first CLASS=second><div ID=first id=second></div></body></html>",
        )
        .unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let body = child_element(&document, html, "body").unwrap();
        let div = child_element(&document, body, "div").unwrap();

        assert!(matches!(document.node(html).unwrap().kind(),
            NodeKind::Element(element)
                if element.attributes.len() == 1
                    && element.attributes[0].name.as_ref() == "lang"
                    && element.attributes[0].value.as_ref() == "en"));
        assert!(matches!(document.node(body).unwrap().kind(),
            NodeKind::Element(element)
                if element.attributes.len() == 1
                    && element.attributes[0].name.as_ref() == "class"
                    && element.attributes[0].value.as_ref() == "first"));
        assert!(matches!(document.node(div).unwrap().kind(),
            NodeKind::Element(element)
                if element.attributes.len() == 1
                    && element.attributes[0].name.as_ref() == "id"
                    && element.attributes[0].value.as_ref() == "first"));
    }

    #[test]
    fn unclosed_raw_text_element_consumes_remaining_source_without_decoding() {
        let document = parse("<script>if (a < b) &amp;").unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let script = child_element(&document, head, "script").unwrap();

        assert!(matches!(
            document.children(script).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "if (a < b) &amp;")
        ));
        assert_eq!(document.children(script).count(), 1);
    }

    #[test]
    fn script_double_escaped_end_tag_is_text_until_double_escape_ends() {
        let document = parse(include_str!("../../../tests/fixtures/script-data.html")).unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let script = child_element(&document, head, "script").unwrap();
        let paragraph = child_element(&document, body(&document), "p").unwrap();

        assert!(matches!(
            document.children(script).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "<!--before <ScRiPt>inside </scriptx> </sCrIpT/> after")
        ));
        assert_eq!(document.children(script).count(), 1);
        assert!(matches!(
            document.children(paragraph).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "body")
        ));
    }

    #[test]
    fn script_escaped_matching_end_tag_closes_without_double_escape() {
        let document = parse("<script><!-- escaped </script><p>after</p>").unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let script = child_element(&document, head, "script").unwrap();

        assert!(matches!(
            document.children(script).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "<!-- escaped ")
        ));
        assert!(child_element(&document, body(&document), "p").is_some());
    }

    #[test]
    fn script_escape_dash_states_return_to_the_correct_data_mode() {
        let cases = [
            (
                "<script><!-- one --> <script>two</script>tail</script><p>after</p>",
                "<!-- one --> <script>two",
            ),
            (
                "<script><!--<script>one --> <script>two</script>tail</script><p>after</p>",
                "<!--<script>one --> <script>two",
            ),
        ];

        for (source, expected) in cases {
            let document = parse(source).unwrap();
            let html = child_element(&document, document.root(), "html").unwrap();
            let head = child_element(&document, html, "head").unwrap();
            let script = child_element(&document, head, "script").unwrap();
            assert!(matches!(
                document.children(script).next().and_then(|id| document.node(id)),
                Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == expected)
            ));
        }
    }

    #[test]
    fn malformed_script_end_tag_candidates_remain_text() {
        let document =
            parse("<script>before </scriptx> middle </script=foo> after</script><p>body</p>")
                .unwrap();
        let html = child_element(&document, document.root(), "html").unwrap();
        let head = child_element(&document, html, "head").unwrap();
        let script = child_element(&document, head, "script").unwrap();
        let paragraph = child_element(&document, body(&document), "p").unwrap();

        assert!(matches!(
            document.children(script).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text)
                if &**text == "before </scriptx> middle </script=foo> after")
        ));
        assert!(matches!(
            document.children(paragraph).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "body")
        ));
    }

    #[test]
    fn unmatched_paragraph_end_tag_recovers_as_empty_paragraph() {
        let document = parse("</p><div>after</div>").unwrap();
        let body = body(&document);
        let mut children = document.children(body);
        let paragraph = children.next().unwrap();
        let following = children.next().unwrap();
        assert_eq!(document.children(paragraph).count(), 0);
        assert!(matches!(
            document.node(paragraph).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if &*element.tag_name == "p"
        ));
        assert!(matches!(
            document.node(following).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if &*element.tag_name == "div"
        ));
    }

    #[test]
    fn list_fixture_recovers_missing_item_end_tags_and_nested_scopes() {
        let document = parse(include_str!("../../../tests/fixtures/lists.html")).unwrap();
        let body = body(&document);
        let unordered = child_element(&document, body, "ul").unwrap();
        let ordered = child_element(&document, body, "ol").unwrap();
        let unordered_items = document
            .children(unordered)
            .filter(|&id| {
                matches!(document.node(id).unwrap().kind(),
                NodeKind::Element(element) if &*element.tag_name == "li")
            })
            .collect::<Vec<_>>();
        let ordered_items = document
            .children(ordered)
            .filter(|&id| {
                matches!(document.node(id).unwrap().kind(),
                NodeKind::Element(element) if &*element.tag_name == "li")
            })
            .collect::<Vec<_>>();
        assert_eq!(unordered_items.len(), 2);
        assert_eq!(ordered_items.len(), 2);
        assert!(matches!(
            document.children(unordered_items[0]).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(value) if &**value == "Unordered first")
        ));
        assert!(matches!(
            document.children(unordered_items[1]).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(value) if &**value == "Unordered second")
        ));

        let nested_parent = unordered_items[1];
        let nested_list = child_element(&document, nested_parent, "ul").unwrap();
        assert_eq!(
            document
                .children(nested_list)
                .filter(|&id| matches!(document.node(id).unwrap().kind(),
                    NodeKind::Element(element) if &*element.tag_name == "li"))
                .count(),
            1
        );
    }

    #[test]
    fn table_fixture_implies_sections_rows_and_closes_open_cells() {
        let document = parse(include_str!("../../../tests/fixtures/table-recovery.html")).unwrap();
        let body = body(&document);
        let omitted_sections = child_element_with_id(&document, body, "omitted-sections").unwrap();
        let omitted_row = child_element_with_id(&document, body, "omitted-row").unwrap();
        let explicit_section = child_element_with_id(&document, body, "explicit-section").unwrap();
        let nested_table = child_element_with_id(&document, body, "nested-table").unwrap();

        let sections = child_elements(&document, omitted_sections, "tbody");
        assert_eq!(sections.len(), 1);
        let rows = child_elements(&document, sections[0], "tr");
        assert_eq!(rows.len(), 2);
        let headings = child_elements(&document, rows[0], "th");
        let values = child_elements(&document, rows[1], "td");
        assert_eq!(headings.len(), 2);
        assert_eq!(values.len(), 2);
        assert!(matches!(
            document.children(headings[0]).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "Item")
        ));
        assert!(matches!(
            document.children(values[1]).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if text.trim_end() == "2")
        ));

        let omitted_row = child_elements(&document, omitted_row, "tbody");
        assert_eq!(omitted_row.len(), 1);
        let rows = child_elements(&document, omitted_row[0], "tr");
        assert_eq!(rows.len(), 1);
        assert_eq!(child_elements(&document, rows[0], "td").len(), 2);

        let explicit_sections = child_elements(&document, explicit_section, "tbody");
        assert_eq!(explicit_sections.len(), 1);
        assert_eq!(
            child_elements(&document, explicit_sections[0], "tr").len(),
            1
        );

        let outer_section = child_element(&document, nested_table, "tbody").unwrap();
        let outer_row = child_element(&document, outer_section, "tr").unwrap();
        let outer_cell = child_element(&document, outer_row, "td").unwrap();
        let inner_table = child_element(&document, outer_cell, "table").unwrap();
        let inner_section = child_element(&document, inner_table, "tbody").unwrap();
        let inner_row = child_element(&document, inner_section, "tr").unwrap();
        let inner_cell = child_element(&document, inner_row, "td").unwrap();
        assert!(matches!(
            document.children(inner_cell).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "inner")
        ));
    }

    #[test]
    fn table_fixture_foster_parents_inappropriate_content_and_bounds_nested_tables() {
        let document = parse(include_str!("../../../tests/fixtures/table-foster.html")).unwrap();
        let body = body(&document);
        let children = document.children(body).collect::<Vec<_>>();

        assert_eq!(children.len(), 6);
        assert!(matches!(document.node(children[0]).unwrap().kind(),
            NodeKind::Text(text) if &**text == "A"));
        assert!(matches!(document.node(children[1]).unwrap().kind(),
            NodeKind::Text(text) if &**text == "\u{00a0}before "));
        assert!(matches!(document.node(children[2]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "b"));
        assert!(matches!(document.node(children[3]).unwrap().kind(),
            NodeKind::Text(text) if &**text == " after"));
        assert!(matches!(document.node(children[4]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "table"));
        assert!(matches!(document.node(children[5]).unwrap().kind(),
            NodeKind::Text(text) if &**text == " tail\n"));

        let outer = child_element_with_id(&document, body, "outer").unwrap();
        let table_children = document.children(outer).collect::<Vec<_>>();
        assert!(matches!(document.node(table_children[0]).unwrap().kind(),
            NodeKind::Text(text) if &**text == " \n"));
        let outer_section = child_element(&document, outer, "tbody").unwrap();
        let outer_row = child_element(&document, outer_section, "tr").unwrap();
        let outer_cell = child_element(&document, outer_row, "td").unwrap();
        let inner = child_element_with_id(&document, outer_cell, "inner").unwrap();
        let inner_section = child_element(&document, inner, "tbody").unwrap();
        let inner_row = child_element(&document, inner_section, "tr").unwrap();
        let inner_cell = child_element(&document, inner_row, "td").unwrap();
        assert!(
            matches!(document.children(inner_cell).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "nested cell"))
        );

        let foster_bold = children[2];
        assert!(child_element(&document, foster_bold, "i").is_some());
        assert!(
            matches!(document.children(foster_bold).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "bold "))
        );
    }

    #[test]
    fn large_foster_parent_work_uses_one_initial_sibling_scan() {
        const FOSTERED_RUNS: usize = 256;
        FOSTER_PREDECESSOR_SCAN.with(|stats| stats.set((0, 0)));

        let mut source = String::from("<div>existing</div><table>");
        for _ in 0..FOSTERED_RUNS {
            source.push_str("x<!--split-->");
        }
        source.push_str("</table>");
        let document = parse(&source).unwrap();

        let (scans, steps) = FOSTER_PREDECESSOR_SCAN.with(std::cell::Cell::get);
        assert_eq!(scans, 1);
        assert_eq!(steps, 1);

        let children = document.children(body(&document)).collect::<Vec<_>>();
        assert_eq!(children.len(), FOSTERED_RUNS + 2);
        assert!(matches!(
            document.node(children[0]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "div"
        ));
        for &child in &children[1..=FOSTERED_RUNS] {
            assert!(matches!(
                document.node(child).unwrap().kind(),
                NodeKind::Text(text) if &**text == "x"
            ));
        }
        assert!(matches!(
            document.node(children[FOSTERED_RUNS + 1]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "table"
        ));
    }

    #[test]
    fn foster_predecessor_cache_tracks_sibling_tables() {
        FOSTER_PREDECESSOR_SCAN.with(|stats| stats.set((0, 0)));
        let document =
            parse("<table id=first>x<!--split--></table><table id=second>y<!--split-->z</table>")
                .unwrap();
        assert_eq!(FOSTER_PREDECESSOR_SCAN.with(std::cell::Cell::get), (1, 2));

        let children = document.children(body(&document)).collect::<Vec<_>>();
        assert_eq!(children.len(), 5);
        assert!(matches!(
            document.node(children[0]).unwrap().kind(),
            NodeKind::Text(text) if &**text == "x"
        ));
        assert!(matches!(
            document.node(children[1]).unwrap().kind(),
            NodeKind::Element(element)
                if &*element.tag_name == "table"
                    && element.attributes[0].value.as_ref() == "first"
        ));
        for (child, expected) in [(children[2], "y"), (children[3], "z")] {
            assert!(matches!(
                document.node(child).unwrap().kind(),
                NodeKind::Text(text) if &**text == expected
            ));
        }
        assert!(matches!(
            document.node(children[4]).unwrap().kind(),
            NodeKind::Element(element)
                if &*element.tag_name == "table"
                    && element.attributes[0].value.as_ref() == "second"
        ));
    }

    #[test]
    fn foster_predecessor_is_revalidated_after_parent_and_table_change() {
        FOSTER_PREDECESSOR_SCAN.with(|stats| stats.set((0, 0)));
        let document = parse(
            "<div id=before></div><table id=outer><tr><td>cell<table id=inner>misplaced<tbody><tr><td>nested</td></tr></tbody></table></td></tr>outer misplaced</table>",
        )
        .unwrap();
        assert_eq!(FOSTER_PREDECESSOR_SCAN.with(std::cell::Cell::get), (2, 2));

        let body = body(&document);
        let body_children = document.children(body).collect::<Vec<_>>();
        assert_eq!(body_children.len(), 3);
        assert!(matches!(
            document.node(body_children[0]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "div"
        ));
        assert!(matches!(
            document.node(body_children[1]).unwrap().kind(),
            NodeKind::Text(text) if &**text == "outer misplaced"
        ));
        let outer = child_element_with_id(&document, body, "outer").unwrap();
        let outer_section = child_element(&document, outer, "tbody").unwrap();
        let outer_row = child_element(&document, outer_section, "tr").unwrap();
        let outer_cell = child_element(&document, outer_row, "td").unwrap();
        let cell_children = document.children(outer_cell).collect::<Vec<_>>();
        assert_eq!(cell_children.len(), 3);
        assert!(matches!(
            document.node(cell_children[0]).unwrap().kind(),
            NodeKind::Text(text) if &**text == "cell"
        ));
        assert!(matches!(
            document.node(cell_children[1]).unwrap().kind(),
            NodeKind::Text(text) if &**text == "misplaced"
        ));
        assert!(matches!(
            document.node(cell_children[2]).unwrap().kind(),
            NodeKind::Element(element)
                if &*element.tag_name == "table"
                    && element.attributes.iter().any(|attribute|
                        &*attribute.name == "id" && &*attribute.value == "inner")
        ));
    }

    #[test]
    fn long_table_whitespace_stays_in_table_while_fostered_text_keeps_order() {
        const WHITESPACE_RUNS: usize = 2_048;
        const FOSTERED_RUNS: usize = 128;
        FOSTER_PREDECESSOR_SCAN.with(|stats| stats.set((0, 0)));

        let whitespace = " \n".repeat(WHITESPACE_RUNS);
        let mut source = String::from("<div id=before></div><table id=target>");
        source.push_str(&whitespace);
        source.push_str("<!--split whitespace from fostered text-->");
        for _ in 0..FOSTERED_RUNS {
            source.push_str("x<!--split fostered text runs-->");
        }
        source.push_str("</table>");

        let document = parse(&source).unwrap();
        assert_eq!(FOSTER_PREDECESSOR_SCAN.with(std::cell::Cell::get), (1, 1));

        let body = body(&document);
        let children = document.children(body).collect::<Vec<_>>();
        assert_eq!(children.len(), FOSTERED_RUNS + 2);
        assert!(matches!(
            document.node(children[0]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "div"
        ));
        for &child in &children[1..=FOSTERED_RUNS] {
            assert!(matches!(
                document.node(child).unwrap().kind(),
                NodeKind::Text(text) if &**text == "x"
            ));
        }
        let table = child_element_with_id(&document, body, "target").unwrap();
        assert!(matches!(
            document.children(table).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if text.as_ref() == whitespace.as_str())
        ));
    }

    #[test]
    fn table_columns_imply_a_column_group_and_new_tables_close_table_scope() {
        let document = parse(
            "<table id=first><caption>caption</caption><col><tr><td>one</td></tr><table id=second><tr><td>two</td></tr></table>",
        )
        .unwrap();
        let body = body(&document);
        let tables = child_elements(&document, body, "table");
        assert_eq!(tables.len(), 2);

        let first_children = document.children(tables[0]).collect::<Vec<_>>();
        assert!(matches!(document.node(first_children[0]).unwrap().kind(),
            NodeKind::Element(element) if &*element.tag_name == "caption"));
        let column_group = child_element(&document, tables[0], "colgroup").unwrap();
        assert!(child_element(&document, column_group, "col").is_some());
        assert!(child_element(&document, tables[0], "tbody").is_some());

        let first_section = child_element(&document, tables[0], "tbody").unwrap();
        let first_row = child_element(&document, first_section, "tr").unwrap();
        let first_cell = child_element(&document, first_row, "td").unwrap();
        assert!(
            matches!(document.children(first_cell).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "one"))
        );

        let second_section = child_element(&document, tables[1], "tbody").unwrap();
        let second_row = child_element(&document, second_section, "tr").unwrap();
        let second_cell = child_element(&document, second_row, "td").unwrap();
        assert!(
            matches!(document.children(second_cell).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "two"))
        );
    }

    #[test]
    fn active_formatting_reconstructs_after_an_implied_paragraph_close() {
        let document = parse("<p><b class=marked>one<p>two").unwrap();
        let paragraphs = child_elements(&document, body(&document), "p");
        assert_eq!(paragraphs.len(), 2);

        let first_bold = child_element(&document, paragraphs[0], "b").unwrap();
        assert!(matches!(
            document.children(first_bold).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "one")
        ));
        let reconstructed_bold = child_element(&document, paragraphs[1], "b").unwrap();
        assert!(matches!(
            document.children(reconstructed_bold).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "two")
        ));
        assert!(matches!(
            document.node(reconstructed_bold).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.attributes == [Attribute::new("class", "marked")]
        ));
    }

    #[test]
    fn active_formatting_reconstructs_before_whitespace_character_runs() {
        let document = parse("<p><b>one<p> two").unwrap();
        let paragraphs = child_elements(&document, body(&document), "p");
        let reconstructed_bold = child_element(&document, paragraphs[1], "b").unwrap();
        assert!(matches!(
            document.children(reconstructed_bold).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == " two")
        ));
    }

    #[test]
    fn active_formatting_reconstructs_nested_elements_after_a_simple_misnested_end_tag() {
        let document = parse("<p><b><i>one</b>two</i>three").unwrap();
        let paragraph = child_element(&document, body(&document), "p").unwrap();
        let children = document.children(paragraph).collect::<Vec<_>>();
        assert_eq!(children.len(), 3);

        let bold = children[0];
        let italic_inside_bold = child_element(&document, bold, "i").unwrap();
        assert!(matches!(
            document.children(italic_inside_bold).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "one")
        ));
        assert!(matches!(
            document.node(children[1]).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if &*element.tag_name == "i"
        ));
        assert!(matches!(
            document.children(children[1]).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "two")
        ));
        assert!(matches!(
            document.node(children[2]).map(|node| node.kind()),
            Some(NodeKind::Text(text)) if &**text == "three"
        ));
    }

    #[test]
    fn active_formatting_applies_the_three_entry_duplicate_limit_and_cell_markers() {
        let duplicate_document = parse("<p><b><b><b><b>one<p>two").unwrap();
        let paragraphs = child_elements(&duplicate_document, body(&duplicate_document), "p");
        let mut reconstructed = child_element(&duplicate_document, paragraphs[1], "b");
        let mut depth = 0;
        while let Some(element) = reconstructed {
            depth += 1;
            reconstructed = child_element(&duplicate_document, element, "b");
        }
        assert_eq!(depth, 3);

        let reordered_attributes_document =
            parse("<p><b class=x id=y><b id=y class=x><b class=x id=y><b id=y class=x>one<p>two")
                .unwrap();
        let paragraphs = child_elements(
            &reordered_attributes_document,
            body(&reordered_attributes_document),
            "p",
        );
        let mut reconstructed = child_element(&reordered_attributes_document, paragraphs[1], "b");
        let mut depth = 0;
        while let Some(element) = reconstructed {
            depth += 1;
            reconstructed = child_element(&reordered_attributes_document, element, "b");
        }
        assert_eq!(depth, 3);

        let cell_document = parse("<table><tr><td><b>one<td>two</tr></table><p>three").unwrap();
        let table = child_element(&cell_document, body(&cell_document), "table").unwrap();
        let section = child_element(&cell_document, table, "tbody").unwrap();
        let row = child_element(&cell_document, section, "tr").unwrap();
        let cells = child_elements(&cell_document, row, "td");
        assert_eq!(cells.len(), 2);
        assert!(child_element(&cell_document, cells[0], "b").is_some());
        assert!(child_element(&cell_document, cells[1], "b").is_none());
        assert!(child_element(&cell_document, cells[1], "i").is_none());
        let paragraph = child_element(&cell_document, body(&cell_document), "p").unwrap();
        assert!(child_element(&cell_document, paragraph, "b").is_none());

        let explicit_close_document =
            parse("<table><tr><td><b>one</td></tr></table><p>two").unwrap();
        let paragraph = child_element(
            &explicit_close_document,
            body(&explicit_close_document),
            "p",
        )
        .unwrap();
        assert!(child_element(&explicit_close_document, paragraph, "b").is_none());

        let closed_table_document = parse("<table><tr><td><b>one</table><p>two").unwrap();
        let paragraph =
            child_element(&closed_table_document, body(&closed_table_document), "p").unwrap();
        assert!(child_element(&closed_table_document, paragraph, "b").is_none());

        let closed_caption_document = parse("<table><caption><i>one</table><p>two").unwrap();
        let paragraph = child_element(
            &closed_caption_document,
            body(&closed_caption_document),
            "p",
        )
        .unwrap();
        assert!(child_element(&closed_caption_document, paragraph, "i").is_none());
    }

    #[test]
    fn active_formatting_retains_distinct_entries_within_one_scope() {
        const ENTRY_COUNT: usize = 32;
        let mut source = String::from("<p>");
        for index in 0..ENTRY_COUNT {
            source.push_str(&format!("<b data-entry='{index}'>"));
        }
        source.push('x');

        let document = parse(&source).unwrap();
        let mut current = child_element(&document, body(&document), "p").unwrap();
        for index in 0..ENTRY_COUNT {
            current = child_element(&document, current, "b").unwrap();
            let expected = Attribute::new("data-entry", index.to_string());
            assert!(matches!(
                document.node(current).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.attributes == [expected]
            ));
        }
        assert!(matches!(
            document.children(current).next().and_then(|id| document.node(id)),
            Some(node) if matches!(node.kind(), NodeKind::Text(text) if &**text == "x")
        ));
    }

    #[test]
    fn formatting_markers_prevent_scope_elements_from_leaking() {
        for scope in ["applet", "marquee", "object", "template"] {
            let source = format!("<p><{scope}><b>inside</{scope}><p>outside");
            let document = parse(&source).unwrap();
            let paragraphs = child_elements(&document, body(&document), "p");
            assert_eq!(paragraphs.len(), 2, "scope element: {scope}");
            assert!(
                child_element(&document, paragraphs[1], "b").is_none(),
                "formatting leaked past {scope} marker"
            );
        }
    }

    #[test]
    fn malformed_table_seed_corpus_preserves_tree_links_and_table_ancestry() {
        const SEEDS: &[&str] = &[
            "<tr><td>a<td>b</tr><tr><th>c<th>d",
            "<tbody><td>a</tbody><tfoot><tr><td>b",
            "<thead><tfoot><tr><th>x<td>y",
            "<tr><td><b>one<td>two</tr><tr><td>three",
            "<tr><td>one</tbody>",
            "<caption>summary<tr><td>x</caption><col><colgroup><col>",
            "<tr><td>outer<table><tr><td>inner</table>tail",
            "</tr></tbody></td></table><tr><td>after",
            "<tr><td>a</tr></tr><tbody><tr><td>b",
            "<td>orphan</td><th>orphan too",
            "<tr><td>x</table><table><tr><td>y",
            "<col><col><tbody><tr><td>z",
            "<p><b>one<p>two",
            "<table><tr><td><b>one<td>two</tr></table><p>three",
            "<p><b><i>one</b>two</i>three",
        ];
        const TOKENS: &[&str] = &[
            "<tr>",
            "</tr>",
            "<td>",
            "</td>",
            "<th>",
            "</th>",
            "<tbody>",
            "</tbody>",
            "<thead>",
            "</thead>",
            "<tfoot>",
            "</tfoot>",
            "<caption>",
            "</caption>",
            "<col>",
            "<colgroup>",
            "</colgroup>",
            "<table>",
            "</table>",
            "<b>",
            "</b>",
            "x",
            "<!--c-->",
        ];

        let assert_invariants = |source: &str, label: &str| {
            let document = parse(source).unwrap();
            let all_nodes = document.node_ids().collect::<Vec<_>>();
            let mut pending = vec![document.root()];
            let mut visited = Vec::with_capacity(all_nodes.len());
            while let Some(parent) = pending.pop() {
                assert!(
                    !visited.contains(&parent),
                    "duplicate/cyclic DOM node for {label}"
                );
                visited.push(parent);
                let mut child = document.node(parent).unwrap().first_child();
                let mut sibling_steps = 0;
                while let Some(child_id) = child {
                    sibling_steps += 1;
                    assert!(
                        sibling_steps <= all_nodes.len(),
                        "cyclic sibling list for {label}"
                    );
                    let child_node = document.node(child_id).unwrap();
                    assert_eq!(
                        child_node.parent(),
                        Some(parent),
                        "parent link mismatch for {label}"
                    );
                    pending.push(child_id);
                    child = child_node.next_sibling();
                }
            }
            assert_eq!(
                visited.len(),
                all_nodes.len(),
                "unreachable node for {label}"
            );

            let tag = |node_id: NodeId| match document.node(node_id).map(|node| node.kind()) {
                Some(NodeKind::Element(element)) => Some(element.tag_name.as_ref()),
                _ => None,
            };
            for node_id in all_nodes {
                let Some(name) = tag(node_id) else {
                    continue;
                };
                let mut ancestor = document.node(node_id).and_then(|node| node.parent());
                let mut has_table_ancestor = false;
                while let Some(ancestor_id) = ancestor {
                    if tag(ancestor_id) == Some("table") {
                        has_table_ancestor = true;
                        break;
                    }
                    ancestor = document.node(ancestor_id).and_then(|node| node.parent());
                }
                if !has_table_ancestor {
                    continue;
                }

                let parent_tag = document
                    .node(node_id)
                    .and_then(|node| node.parent())
                    .and_then(tag);
                let has_expected_parent = match name {
                    "tbody" | "thead" | "tfoot" | "caption" | "colgroup" => {
                        parent_tag == Some("table")
                    }
                    "tr" => matches!(parent_tag, Some("tbody" | "thead" | "tfoot")),
                    "td" | "th" => parent_tag == Some("tr"),
                    "col" => parent_tag == Some("colgroup"),
                    _ => continue,
                };
                assert!(
                    has_expected_parent,
                    "invalid table ancestry for <{name}> with parent {parent_tag:?} in {label}"
                );
            }
        };

        for (index, seed) in SEEDS.iter().enumerate() {
            let source = format!("<table id=outer>{seed}</table>");
            assert_invariants(&source, &format!("fixed seed {index}: {seed}"));
        }

        for test_seed in 0..64_u32 {
            let mut state = test_seed.wrapping_mul(0x9E37_79B9).wrapping_add(1);
            let mut source = String::from("<table id=outer>");
            for _ in 0..32 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                source.push_str(TOKENS[state as usize % TOKENS.len()]);
            }
            source.push_str("</table>");
            assert_invariants(&source, &format!("generated seed {test_seed}: {source}"));
        }
    }

    #[test]
    fn unquoted_attribute_values_keep_slashes() {
        let document = parse(include_str!(
            "../../../tests/fixtures/unquoted-attribute-slashes.html"
        ))
        .unwrap();
        let elements = document
            .children(body(&document))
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
        let div = document.children(body(&document)).next().unwrap();
        let text = document.children(div).next().unwrap();

        assert!(
            matches!(document.node(text).unwrap().kind(), NodeKind::Text(value) if &**value == "text")
        );
    }
}
