use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;

use crate::NavigationUrl;

pub const MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN: usize = 4_096;
pub const MAX_STYLESHEET_HEAD_CHILDREN: usize = 4_096;
pub const MAX_STYLESHEET_LINK_REFERENCES: usize = 32;
pub const MAX_STYLESHEET_REFERENCE_URL_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylesheetDiscoveryLimit {
    HeadLookupScan,
    HeadChildScan,
    LinkReferenceCount,
    UrlBytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StylesheetReference {
    pub link_node: NodeId,
    pub url: NavigationUrl,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StylesheetDiscovery {
    references: Vec<StylesheetReference>,
    head_lookup_children_scanned: usize,
    head_children_scanned: usize,
    link_references_considered: usize,
    rejected_url_count: usize,
    url_bytes: usize,
    limit: Option<StylesheetDiscoveryLimit>,
}

impl StylesheetDiscovery {
    #[must_use]
    pub fn references(&self) -> &[StylesheetReference] {
        &self.references
    }

    #[must_use]
    pub const fn head_lookup_children_scanned(&self) -> usize {
        self.head_lookup_children_scanned
    }

    #[must_use]
    pub const fn head_children_scanned(&self) -> usize {
        self.head_children_scanned
    }

    #[must_use]
    pub const fn link_references_considered(&self) -> usize {
        self.link_references_considered
    }

    #[must_use]
    pub const fn rejected_url_count(&self) -> usize {
        self.rejected_url_count
    }

    #[must_use]
    pub const fn url_bytes(&self) -> usize {
        self.url_bytes
    }

    #[must_use]
    pub const fn limit(&self) -> Option<StylesheetDiscoveryLimit> {
        self.limit
    }
}

/// Collects bounded stylesheet link references in HTML-head tree order without fetching them.
///
/// Only direct `<link>` children of the HTML `<head>` are considered. The returned `NodeId`s
/// preserve each enabled non-alternate link's place in the document for later stylesheet ordering.
/// Links with the boolean `disabled` attribute and alternate stylesheet links are excluded because
/// this API has no stylesheet-set selection state. Non-empty `type` hints are limited to `text/css`;
/// media is not evaluated here. Locating the HTML head and scanning its children each have explicit
/// sibling-count bounds.
#[must_use]
pub fn discover_stylesheet_references(
    page_url: &NavigationUrl,
    document: &Document,
) -> StylesheetDiscovery {
    let mut discovery = StylesheetDiscovery::default();
    let head = match find_html_head(document, &mut discovery) {
        HeadLookup::Found(head) => head,
        HeadLookup::Missing => return discovery,
        HeadLookup::Limit => {
            discovery.limit = Some(StylesheetDiscoveryLimit::HeadLookupScan);
            return discovery;
        }
    };

    let mut base_href = None;
    let mut hrefs = Vec::new();
    let mut link_limit_reached = false;
    for node_id in document.children(head) {
        if discovery.head_children_scanned == MAX_STYLESHEET_HEAD_CHILDREN {
            discovery.limit = Some(StylesheetDiscoveryLimit::HeadChildScan);
            break;
        }
        discovery.head_children_scanned += 1;

        let Some(node) = document.node(node_id) else {
            continue;
        };
        let NodeKind::Element(element) = node.kind() else {
            continue;
        };
        if element.tag_name.eq_ignore_ascii_case("base") && base_href.is_none() {
            base_href = attribute_value(element, "href");
        }
        if link_limit_reached {
            if base_href.is_some() {
                break;
            }
            continue;
        }
        if !element.tag_name.eq_ignore_ascii_case("link") {
            continue;
        }

        let Some(rel) = attribute_value(element, "rel") else {
            continue;
        };
        if !contains_rel_token(rel, "stylesheet") {
            continue;
        }
        let Some(href) = attribute_value(element, "href") else {
            continue;
        };
        if href.is_empty() {
            continue;
        }
        if discovery.link_references_considered == MAX_STYLESHEET_LINK_REFERENCES {
            if discovery.limit.is_none() {
                discovery.limit = Some(StylesheetDiscoveryLimit::LinkReferenceCount);
            }
            link_limit_reached = true;
            if base_href.is_some() {
                break;
            }
            continue;
        }
        discovery.link_references_considered += 1;
        if !supports_stylesheet_type_hint(attribute_value(element, "type"))
            || element
                .attributes
                .iter()
                .any(|attribute| attribute.name.eq_ignore_ascii_case("disabled"))
            || contains_rel_token(rel, "alternate")
        {
            continue;
        }
        hrefs.push((node_id, href));
    }

    // A base element beyond the scan cap could change every relative result.
    if discovery.limit == Some(StylesheetDiscoveryLimit::HeadChildScan) && base_href.is_none() {
        return discovery;
    }

    let base_url = base_href
        .and_then(|href| page_url.resolve(href).ok())
        .unwrap_or_else(|| page_url.clone());
    for (link_node, href) in hrefs {
        let Ok(url) = base_url.resolve(href) else {
            discovery.rejected_url_count += 1;
            continue;
        };
        let url_bytes = discovery.url_bytes.saturating_add(url.as_str().len());
        if url_bytes > MAX_STYLESHEET_REFERENCE_URL_BYTES {
            if discovery.limit.is_none() {
                discovery.limit = Some(StylesheetDiscoveryLimit::UrlBytes);
            }
            break;
        }

        discovery.url_bytes = url_bytes;
        discovery
            .references
            .push(StylesheetReference { link_node, url });
    }

    discovery
}

enum HeadLookup {
    Found(NodeId),
    Missing,
    Limit,
}

fn find_html_head(document: &Document, discovery: &mut StylesheetDiscovery) -> HeadLookup {
    let mut html = None;
    for node_id in document.children(document.root()) {
        if discovery.head_lookup_children_scanned == MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN {
            return HeadLookup::Limit;
        }
        discovery.head_lookup_children_scanned += 1;
        if matches!(document.node(node_id).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
        {
            html = Some(node_id);
            break;
        }
    }
    let Some(html) = html else {
        return HeadLookup::Missing;
    };

    for node_id in document.children(html) {
        if discovery.head_lookup_children_scanned == MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN {
            return HeadLookup::Limit;
        }
        discovery.head_lookup_children_scanned += 1;
        if matches!(document.node(node_id).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("head"))
        {
            return HeadLookup::Found(node_id);
        }
    }

    HeadLookup::Missing
}

fn attribute_value<'a>(element: &'a acro_dom::ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value.as_ref())
}

fn contains_rel_token(rel: &str, expected: &str) -> bool {
    rel.split(is_html_ascii_whitespace)
        .any(|token| token.eq_ignore_ascii_case(expected))
}

fn supports_stylesheet_type_hint(type_hint: Option<&str>) -> bool {
    type_hint.is_none_or(|type_hint| {
        if type_hint.trim_matches(is_html_ascii_whitespace).is_empty() {
            return true;
        }
        let media_type = type_hint
            .split(';')
            .next()
            .unwrap_or_default()
            .trim_matches(is_html_ascii_whitespace);
        media_type.eq_ignore_ascii_case("text/css")
    })
}

fn is_html_ascii_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
}
