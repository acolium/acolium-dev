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
    InvalidNode,
}

#[derive(Clone, Debug)]
pub struct Document {
    nodes: Vec<Node>,
    root: NodeId,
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
        if self.nodes[child.index()].parent.is_some() || child == self.root {
            return Err(DomError::AlreadyParented);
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
    use super::{Document, NodeKind};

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
}
