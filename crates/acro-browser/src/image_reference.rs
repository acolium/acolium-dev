use std::sync::Arc;

use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;
use acro_image::{MAX_IMAGE_SOURCE_BYTES, MAX_IMAGES_PER_COLLECTION};

use crate::NavigationUrl;

pub const MAX_IMAGE_REFERENCE_COUNT: usize = MAX_IMAGES_PER_COLLECTION;
pub const MAX_IMAGE_REFERENCE_URL_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageReferenceDiscoveryLimit {
    DocumentTraversal,
    ReferenceCount,
    UrlBytes,
}

/// A supported page image request candidate.
///
/// `source` is the exact authored `<img src>` key used by layout and image resources. `url` is
/// its separately resolved, canonical HTTPS fetch URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageReference {
    pub source: Arc<str>,
    pub url: NavigationUrl,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImageReferenceDiscovery {
    references: Vec<ImageReference>,
    nodes_visited: usize,
    references_considered: usize,
    rejected_source_count: usize,
    rejected_url_count: usize,
    duplicate_source_count: usize,
    url_bytes: usize,
    limit: Option<ImageReferenceDiscoveryLimit>,
}

impl ImageReferenceDiscovery {
    #[must_use]
    pub fn references(&self) -> &[ImageReference] {
        &self.references
    }

    #[must_use]
    pub const fn nodes_visited(&self) -> usize {
        self.nodes_visited
    }

    #[must_use]
    pub const fn references_considered(&self) -> usize {
        self.references_considered
    }

    #[must_use]
    pub const fn rejected_source_count(&self) -> usize {
        self.rejected_source_count
    }

    #[must_use]
    pub const fn rejected_url_count(&self) -> usize {
        self.rejected_url_count
    }

    #[must_use]
    pub const fn duplicate_source_count(&self) -> usize {
        self.duplicate_source_count
    }

    #[must_use]
    pub const fn url_bytes(&self) -> usize {
        self.url_bytes
    }

    #[must_use]
    pub const fn limit(&self) -> Option<ImageReferenceDiscoveryLimit> {
        self.limit
    }
}

/// Discovers bounded, connected, same-origin `<img src>` candidates without fetching them.
///
/// URL parsing strips surrounding HTML ASCII whitespace, while each returned resource keeps the
/// original authored source string as its render lookup key. Duplicate source keys are returned
/// once. Tree traversal is iterative and bounded by the document's node count.
#[must_use]
pub fn discover_image_references(
    page_url: &NavigationUrl,
    document: &Document,
) -> ImageReferenceDiscovery {
    let mut discovery = ImageReferenceDiscovery::default();
    let base_url = page_url.document_base_url(document);
    let root = document.root();
    let mut current = Some(root);

    while let Some(node_id) = current {
        if discovery.nodes_visited >= document.len() {
            discovery.limit = Some(ImageReferenceDiscoveryLimit::DocumentTraversal);
            break;
        }
        discovery.nodes_visited += 1;

        if let Some(node) = document.node(node_id) {
            if let NodeKind::Element(element) = node.kind() {
                if element.tag_name.eq_ignore_ascii_case("img") {
                    if let Some(source) = attribute_value(element, "src") {
                        if discovery.references_considered == MAX_IMAGE_REFERENCE_COUNT {
                            discovery.limit = Some(ImageReferenceDiscoveryLimit::ReferenceCount);
                            break;
                        }
                        discovery.references_considered += 1;

                        if source.len() > MAX_IMAGE_SOURCE_BYTES {
                            discovery.rejected_source_count += 1;
                        } else if discovery
                            .references
                            .iter()
                            .any(|reference| reference.source.as_ref() == source.as_ref())
                        {
                            discovery.duplicate_source_count += 1;
                        } else {
                            let url_reference = source.trim_matches(is_html_ascii_whitespace);
                            if url_reference.is_empty() {
                                discovery.rejected_url_count += 1;
                            } else {
                                match base_url.resolve(url_reference) {
                                    Ok(url)
                                        if page_url.as_url().origin() == url.as_url().origin() =>
                                    {
                                        let url_bytes =
                                            discovery.url_bytes.saturating_add(url.as_str().len());
                                        if url_bytes > MAX_IMAGE_REFERENCE_URL_BYTES {
                                            discovery.limit =
                                                Some(ImageReferenceDiscoveryLimit::UrlBytes);
                                            break;
                                        }
                                        discovery.url_bytes = url_bytes;
                                        discovery.references.push(ImageReference {
                                            source: Arc::clone(source),
                                            url,
                                        });
                                    }
                                    Ok(_) | Err(_) => discovery.rejected_url_count += 1,
                                }
                            }
                        }
                    }
                }
            }
        }

        current = next_preorder_node(document, node_id, root);
    }

    discovery
}

fn next_preorder_node(document: &Document, node_id: NodeId, root: NodeId) -> Option<NodeId> {
    let node = document.node(node_id)?;
    let foreign_content_root = matches!(
        node.kind(),
        NodeKind::Element(element)
            if element.tag_name.eq_ignore_ascii_case("svg")
                || element.tag_name.eq_ignore_ascii_case("math")
    );
    if !foreign_content_root {
        if let Some(child) = node.first_child() {
            return Some(child);
        }
    }

    let mut branch = node_id;
    while branch != root {
        let node = document.node(branch)?;
        if let Some(sibling) = node.next_sibling() {
            return Some(sibling);
        }
        branch = node.parent()?;
    }

    None
}

fn attribute_value<'a>(element: &'a acro_dom::ElementData, name: &str) -> Option<&'a Arc<str>> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| &attribute.value)
}

fn is_html_ascii_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
}
