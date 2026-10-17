#![forbid(unsafe_code)]
//! Compact, document-owned DOM storage.

use acro_foundation::NodeId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: Box<str>,
    pub value: Box<str>,
}

impl Attribute {
    #[must_use]
    pub fn new(name: impl Into<Box<str>>, value: impl Into<Box<str>>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElementData {
    pub tag_name: Box<str>,
    pub attributes: Vec<Attribute>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Document,
    Element(ElementData),
    Text(Box<str>),
}

#[derive(Clone, Debug)]
pub struct Node {
    kind: NodeKind,
    parent: Option<NodeId>,
    first_child: Option<NodeId>,
    last_child: Option<NodeId>,
    next_sibling: Option<NodeId>,
}

impl Node {
    #[must_use]
    pub fn kind(&self) -> &NodeKind {
        &self.kind
    }

    #[must_use]
    pub const fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    #[must_use]
    pub const fn first_child(&self) -> Option<NodeId> {
        self.first_child
    }

    #[must_use]
    pub const fn next_sibling(&self) -> Option<NodeId> {
        self.next_sibling
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomError {
    NodeCapacityExceeded,
    AlreadyParented,
    InvalidParent,
    InvalidNode,
}

#[derive(Clone, Debug)]
pub struct Document {
    nodes: Vec<Node>,
    root: NodeId,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DomMemoryStats {
    pub node_count: usize,
    pub node_buffer_capacity_bytes: usize,
    pub attribute_count: usize,
    pub attribute_buffer_capacity_bytes: usize,
    pub string_payload_bytes: usize,
}

impl DomMemoryStats {
    #[must_use]
    pub fn accounted_bytes(self) -> usize {
        self.node_buffer_capacity_bytes
            .saturating_add(self.attribute_buffer_capacity_bytes)
            .saturating_add(self.string_payload_bytes)
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    #[must_use]
    pub fn new() -> Self {
        let root = NodeId::from_index(0).expect("zero always fits in NodeId");
        Self {
            nodes: vec![Node {
                kind: NodeKind::Document,
                parent: None,
                first_child: None,
                last_child: None,
                next_sibling: None,
            }],
            root,
        }
    }

    #[must_use]
    pub const fn root(&self) -> NodeId {
        self.root
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn memory_stats(&self) -> DomMemoryStats {
        let mut stats = DomMemoryStats {
            node_count: self.nodes.len(),
            node_buffer_capacity_bytes: self.nodes.capacity() * std::mem::size_of::<Node>(),
            ..DomMemoryStats::default()
        };
        for node in &self.nodes {
            match node.kind() {
                NodeKind::Element(element) => {
                    stats.string_payload_bytes = stats
                        .string_payload_bytes
                        .saturating_add(element.tag_name.len());
                    stats.attribute_count = stats
                        .attribute_count
                        .saturating_add(element.attributes.len());
                    stats.attribute_buffer_capacity_bytes =
                        stats.attribute_buffer_capacity_bytes.saturating_add(
                            element.attributes.capacity() * std::mem::size_of::<Attribute>(),
                        );
                    for attribute in &element.attributes {
                        stats.string_payload_bytes = stats
                            .string_payload_bytes
                            .saturating_add(attribute.name.len())
                            .saturating_add(attribute.value.len());
                    }
                }
                NodeKind::Text(text) => {
                    stats.string_payload_bytes =
                        stats.string_payload_bytes.saturating_add(text.len());
                }
                NodeKind::Document => {}
            }
        }
        stats
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn create_element(
        &mut self,
        tag_name: impl Into<Box<str>>,
        attributes: Vec<Attribute>,
    ) -> Result<NodeId, DomError> {
        self.push_node(NodeKind::Element(ElementData {
            tag_name: tag_name.into(),
            attributes,
        }))
    }

    pub fn create_text(&mut self, text: impl Into<Box<str>>) -> Result<NodeId, DomError> {
        self.push_node(NodeKind::Text(text.into()))
    }

    pub fn set_element_attributes(
        &mut self,
        id: NodeId,
        attributes: Vec<Attribute>,
    ) -> Result<(), DomError> {
        let node = self
            .nodes
            .get_mut(id.index())
            .ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &mut node.kind else {
            return Err(DomError::InvalidNode);
        };
        element.attributes = attributes;
        Ok(())
    }

    fn push_node(&mut self, kind: NodeKind) -> Result<NodeId, DomError> {
        let id = NodeId::from_index(self.nodes.len()).ok_or(DomError::NodeCapacityExceeded)?;
        self.nodes.push(Node {
            kind,
            parent: None,
            first_child: None,
            last_child: None,
            next_sibling: None,
        });
        Ok(id)
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), DomError> {
        if parent.index() >= self.nodes.len() || child.index() >= self.nodes.len() {
            return Err(DomError::InvalidNode);
        }
        if parent == child || matches!(&self.nodes[parent.index()].kind, NodeKind::Text(_)) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[child.index()].parent.is_some() || child == self.root {
            return Err(DomError::AlreadyParented);
        }
        if self.would_create_cycle(parent, child) {
            return Err(DomError::InvalidParent);
        }

        let previous_last = self.nodes[parent.index()].last_child;
        self.nodes[child.index()].parent = Some(parent);
        if let Some(last) = previous_last {
            self.nodes[last.index()].next_sibling = Some(child);
        } else {
            self.nodes[parent.index()].first_child = Some(child);
        }
        self.nodes[parent.index()].last_child = Some(child);
        Ok(())
    }

    pub fn insert_before(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        child: NodeId,
    ) -> Result<(), DomError> {
        self.validate_insert_before(parent, reference, child)?;

        let mut previous = None;
        let mut current = self.nodes[parent.index()].first_child;
        while current != Some(reference) {
            previous = current;
            current = current.and_then(|id| self.nodes[id.index()].next_sibling);
        }

        self.link_before(parent, reference, previous, child);
        Ok(())
    }

    /// Inserts before `reference` when the caller already knows its adjacent predecessor.
    /// Returns `InvalidParent` without mutation if `previous` is not adjacent to `reference`.
    pub fn insert_before_with_predecessor(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        previous: Option<NodeId>,
        child: NodeId,
    ) -> Result<(), DomError> {
        self.validate_insert_before(parent, reference, child)?;

        let is_adjacent = match previous {
            Some(previous) => self.nodes.get(previous.index()).is_some_and(|node| {
                node.parent == Some(parent) && node.next_sibling == Some(reference)
            }),
            None => self.nodes[parent.index()].first_child == Some(reference),
        };
        if !is_adjacent {
            return Err(DomError::InvalidParent);
        }

        self.link_before(parent, reference, previous, child);
        Ok(())
    }

    fn validate_insert_before(
        &self,
        parent: NodeId,
        reference: NodeId,
        child: NodeId,
    ) -> Result<(), DomError> {
        if parent.index() >= self.nodes.len()
            || reference.index() >= self.nodes.len()
            || child.index() >= self.nodes.len()
        {
            return Err(DomError::InvalidNode);
        }
        if parent == child || matches!(&self.nodes[parent.index()].kind, NodeKind::Text(_)) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[reference.index()].parent != Some(parent) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[child.index()].parent.is_some() || child == self.root {
            return Err(DomError::AlreadyParented);
        }
        if self.would_create_cycle(parent, child) {
            return Err(DomError::InvalidParent);
        }
        Ok(())
    }

    fn link_before(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        previous: Option<NodeId>,
        child: NodeId,
    ) {
        self.nodes[child.index()].parent = Some(parent);
        self.nodes[child.index()].next_sibling = Some(reference);
        if let Some(previous) = previous {
            self.nodes[previous.index()].next_sibling = Some(child);
        } else {
            self.nodes[parent.index()].first_child = Some(child);
        }
    }

    fn would_create_cycle(&self, parent: NodeId, child: NodeId) -> bool {
        // Newly created nodes are leaves, so parser appends take this constant-time fast path.
        if self.nodes[child.index()].first_child.is_none() {
            return false;
        }

        let mut ancestor = Some(parent);
        while let Some(node_id) = ancestor {
            if node_id == child {
                return true;
            }
            ancestor = self.nodes[node_id.index()].parent;
        }
        false
    }

    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    pub fn node_ids(&self) -> impl ExactSizeIterator<Item = NodeId> + '_ {
        (0..self.nodes.len())
            .map(|index| NodeId::from_index(index).expect("stored node index fits"))
    }

    pub fn children(&self, parent: NodeId) -> Children<'_> {
        Children {
            document: self,
            next: self.node(parent).and_then(Node::first_child),
        }
    }
}

pub struct Children<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.next?;
        self.next = self.document.node(current).and_then(Node::next_sibling);
        Some(current)
    }
}

#[cfg(test)]
mod tests {
    use super::{Attribute, Document, DomError, NodeKind};

    #[test]
    fn append_preserves_child_order_without_child_vectors() {
        let mut document = Document::new();
        let a = document.create_element("a", vec![]).unwrap();
        let b = document.create_text("b").unwrap();
        document.append_child(document.root(), a).unwrap();
        document.append_child(document.root(), b).unwrap();

        assert_eq!(
            document.children(document.root()).collect::<Vec<_>>(),
            vec![a, b]
        );
        assert!(matches!(document.node(b).unwrap().kind(), NodeKind::Text(text) if &**text == "b"));
    }

    #[test]
    fn memory_stats_account_for_node_and_attribute_buffers_and_payloads() {
        let mut document = Document::new();
        let element = document
            .create_element("article", vec![Attribute::new("class", "story")])
            .unwrap();
        let text = document.create_text("hello").unwrap();
        document.append_child(document.root(), element).unwrap();
        document.append_child(element, text).unwrap();

        let stats = document.memory_stats();
        assert_eq!(stats.node_count, 3);
        assert_eq!(stats.attribute_count, 1);
        assert_eq!(
            stats.node_buffer_capacity_bytes,
            document.nodes.capacity() * std::mem::size_of::<super::Node>()
        );
        assert_eq!(
            stats.attribute_buffer_capacity_bytes,
            std::mem::size_of::<Attribute>()
        );
        assert_eq!(
            stats.string_payload_bytes,
            "article".len() + "class".len() + 5 + 5
        );
        assert_eq!(
            stats.accounted_bytes(),
            stats.node_buffer_capacity_bytes
                + stats.attribute_buffer_capacity_bytes
                + stats.string_payload_bytes
        );
    }

    #[test]
    fn append_rejects_self_parenting_without_mutating_links() {
        let mut document = Document::new();
        let element = document.create_element("div", vec![]).unwrap();

        assert_eq!(
            document.append_child(element, element),
            Err(DomError::InvalidParent)
        );
        let node = document.node(element).unwrap();
        assert_eq!(node.parent(), None);
        assert_eq!(node.first_child(), None);
    }

    #[test]
    fn insert_before_preserves_sibling_order_and_rejects_wrong_parent() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let first = document.create_element("first", vec![]).unwrap();
        let last = document.create_element("last", vec![]).unwrap();
        let inserted = document.create_element("inserted", vec![]).unwrap();
        let other_parent = document.create_element("other", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document
            .append_child(document.root(), other_parent)
            .unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, last).unwrap();

        document.insert_before(parent, last, inserted).unwrap();
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![first, inserted, last]
        );
        assert_eq!(
            document.insert_before(other_parent, last, first),
            Err(DomError::InvalidParent)
        );
    }

    #[test]
    fn insert_before_with_predecessor_checks_and_preserves_the_cursor() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let first = document.create_element("first", vec![]).unwrap();
        let reference = document.create_element("reference", vec![]).unwrap();
        let inserted = document.create_element("inserted", vec![]).unwrap();
        let stale = document.create_element("stale", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, reference).unwrap();

        assert_eq!(
            document.insert_before_with_predecessor(parent, reference, None, stale),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.node(stale).unwrap().parent(), None);
        document
            .insert_before_with_predecessor(parent, reference, Some(first), inserted)
            .unwrap();
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![first, inserted, reference]
        );

        let after_first = document.create_element("after-first", vec![]).unwrap();
        document
            .insert_before_with_predecessor(parent, first, None, after_first)
            .unwrap();
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![after_first, first, inserted, reference]
        );
    }

    #[test]
    fn append_rejects_ancestor_cycles_without_mutating_links() {
        let mut document = Document::new();
        let ancestor = document.create_element("div", vec![]).unwrap();
        let child = document.create_element("span", vec![]).unwrap();
        document.append_child(ancestor, child).unwrap();

        assert_eq!(
            document.append_child(child, ancestor),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.node(ancestor).unwrap().parent(), None);
        assert_eq!(document.node(child).unwrap().parent(), Some(ancestor));
        assert_eq!(document.children(ancestor).collect::<Vec<_>>(), vec![child]);
        assert_eq!(document.children(child).next(), None);
    }

    #[test]
    fn text_nodes_cannot_have_children() {
        let mut document = Document::new();
        let text = document.create_text("text").unwrap();
        let child = document.create_element("div", vec![]).unwrap();

        assert_eq!(
            document.append_child(text, child),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.node(child).unwrap().parent(), None);
    }
}
