use acro_browser::{
    MAX_STYLESHEET_HEAD_CHILDREN, MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN,
    MAX_STYLESHEET_LINK_REFERENCES, MAX_STYLESHEET_REFERENCE_URL_BYTES, NavigationUrl,
    StylesheetDiscoveryLimit, discover_stylesheet_references,
};
use acro_dom::{Attribute, Document};
use acro_foundation::NodeId;

fn document_with_head() -> (Document, NodeId) {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    let head = document.create_element("head", Vec::new()).unwrap();
    let body = document.create_element("body", Vec::new()).unwrap();
    document.append_child(document.root(), html).unwrap();
    document.append_child(html, head).unwrap();
    document.append_child(html, body).unwrap();
    (document, head)
}

fn append_link(document: &mut Document, head: NodeId, rel: &str, href: &str) -> NodeId {
    let link = document
        .create_element(
            "link",
            vec![Attribute::new("rel", rel), Attribute::new("href", href)],
        )
        .unwrap();
    document.append_child(head, link).unwrap();
    link
}

#[test]
fn resolves_default_stylesheet_links_against_base_in_head_order() {
    let document = acro_html::parse(
        "<!doctype html><html><head><link rel='icon\nStYleShEeT' href='first.css'><base href='https://cdn.example/assets/'><style></style><link rel='alternate stylesheet' href='../alternate.css'></head><body><link rel='stylesheet' href='body.css'></body></html>",
    )
    .unwrap();
    let page = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(
        discovery
            .references()
            .iter()
            .map(|reference| reference.url.as_str())
            .collect::<Vec<_>>(),
        ["https://cdn.example/assets/first.css"]
    );
    assert_eq!(discovery.rejected_url_count(), 0);
    assert_eq!(discovery.limit(), None);
    assert_eq!(discovery.link_references_considered(), 2);
}

#[test]
fn follows_head_tree_order_and_keeps_duplicate_urls_as_distinct_links() {
    let (mut document, head) = document_with_head();
    let first_allocated = document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "same.css"),
            ],
        )
        .unwrap();
    let second_allocated = document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "same.css"),
            ],
        )
        .unwrap();
    document.append_child(head, second_allocated).unwrap();
    document.append_child(head, first_allocated).unwrap();
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(
        discovery
            .references()
            .iter()
            .map(|reference| reference.link_node)
            .collect::<Vec<_>>(),
        [second_allocated, first_allocated]
    );
    assert!(
        discovery
            .references()
            .iter()
            .all(|reference| reference.url.as_str() == "https://example.test/same.css")
    );
}

#[test]
fn ignores_non_stylesheet_links_missing_urls_and_empty_urls() {
    let (mut document, head) = document_with_head();
    append_link(&mut document, head, "stylesheetish", "not-css.css");
    let missing_href = document
        .create_element("link", vec![Attribute::new("rel", "stylesheet")])
        .unwrap();
    document.append_child(head, missing_href).unwrap();
    append_link(&mut document, head, "stylesheet", "");
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert!(discovery.references().is_empty());
    assert_eq!(discovery.rejected_url_count(), 0);
    assert_eq!(discovery.limit(), None);
}

#[test]
fn disabled_stylesheets_are_not_discovered_for_fetching() {
    let (mut document, head) = document_with_head();
    document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "disabled.css"),
                Attribute::new("DISABLED", "false"),
            ],
        )
        .and_then(|link| document.append_child(head, link))
        .unwrap();
    let enabled = append_link(&mut document, head, "stylesheet", "enabled.css");
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(discovery.references().len(), 1);
    assert_eq!(discovery.references()[0].link_node, enabled);
    assert_eq!(
        discovery.references()[0].url.as_str(),
        "https://example.test/enabled.css"
    );
    assert_eq!(discovery.link_references_considered(), 2);
}

#[test]
fn unsupported_stylesheet_type_hints_are_not_discovered_for_fetching() {
    let (mut document, head) = document_with_head();
    append_link(&mut document, head, "stylesheet", "default.css");
    let css_hint = document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "typed.css"),
                Attribute::new("type", "TeXt/CsS; charset=utf-8"),
            ],
        )
        .unwrap();
    document.append_child(head, css_hint).unwrap();
    let unsupported = document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "plain.css"),
                Attribute::new("type", "text/plain"),
            ],
        )
        .unwrap();
    document.append_child(head, unsupported).unwrap();
    let malformed = document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "malformed.css"),
                Attribute::new("type", "; charset=utf-8"),
            ],
        )
        .unwrap();
    document.append_child(head, malformed).unwrap();
    let empty = document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "empty.css"),
                Attribute::new("type", ""),
            ],
        )
        .unwrap();
    document.append_child(head, empty).unwrap();
    let whitespace = document
        .create_element(
            "link",
            vec![
                Attribute::new("rel", "stylesheet"),
                Attribute::new("href", "whitespace.css"),
                Attribute::new("type", " \t "),
            ],
        )
        .unwrap();
    document.append_child(head, whitespace).unwrap();
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(
        discovery
            .references()
            .iter()
            .map(|reference| reference.link_node)
            .collect::<Vec<_>>(),
        [document.children(head).next().unwrap(), css_hint]
    );
    assert_eq!(discovery.link_references_considered(), 6);
}

#[test]
fn invalid_or_unsupported_urls_are_skipped_and_later_references_continue() {
    let (mut document, head) = document_with_head();
    append_link(
        &mut document,
        head,
        "stylesheet",
        "http://insecure.example/site.css",
    );
    append_link(
        &mut document,
        head,
        "stylesheet",
        "https://user@example.test/private.css",
    );
    append_link(&mut document, head, "stylesheet", "./valid.css");
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(discovery.rejected_url_count(), 2);
    assert_eq!(discovery.references().len(), 1);
    assert_eq!(
        discovery.references()[0].url.as_str(),
        "https://example.test/valid.css"
    );
}

#[test]
fn stops_after_considering_the_candidate_link_limit() {
    let (mut document, head) = document_with_head();
    for _ in 0..=MAX_STYLESHEET_LINK_REFERENCES {
        append_link(&mut document, head, "stylesheet", "site.css");
    }
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(discovery.references().len(), MAX_STYLESHEET_LINK_REFERENCES);
    assert_eq!(
        discovery.link_references_considered(),
        MAX_STYLESHEET_LINK_REFERENCES
    );
    assert_eq!(
        discovery.limit(),
        Some(StylesheetDiscoveryLimit::LinkReferenceCount)
    );
}

#[test]
fn rejected_urls_consume_the_candidate_link_limit() {
    let (mut document, head) = document_with_head();
    for _ in 0..MAX_STYLESHEET_LINK_REFERENCES {
        append_link(
            &mut document,
            head,
            "stylesheet",
            "http://insecure.example/site.css",
        );
    }
    append_link(&mut document, head, "stylesheet", "valid.css");
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert!(discovery.references().is_empty());
    assert_eq!(
        discovery.rejected_url_count(),
        MAX_STYLESHEET_LINK_REFERENCES
    );
    assert_eq!(
        discovery.link_references_considered(),
        MAX_STYLESHEET_LINK_REFERENCES
    );
    assert_eq!(
        discovery.limit(),
        Some(StylesheetDiscoveryLimit::LinkReferenceCount)
    );
}

#[test]
fn finds_a_later_base_after_reaching_the_candidate_link_limit() {
    let (mut document, head) = document_with_head();
    for _ in 0..=MAX_STYLESHEET_LINK_REFERENCES {
        append_link(&mut document, head, "stylesheet", "site.css");
    }
    let base = document
        .create_element(
            "base",
            vec![Attribute::new("href", "https://cdn.example/assets/")],
        )
        .unwrap();
    document.append_child(head, base).unwrap();
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(discovery.references().len(), MAX_STYLESHEET_LINK_REFERENCES);
    assert!(
        discovery
            .references()
            .iter()
            .all(|reference| reference.url.as_str() == "https://cdn.example/assets/site.css")
    );
    assert_eq!(
        discovery.limit(),
        Some(StylesheetDiscoveryLimit::LinkReferenceCount)
    );
}

#[test]
fn stops_before_exceeding_the_aggregate_url_byte_limit() {
    let (mut document, head) = document_with_head();
    let href = format!("https://static.example/{}", "a".repeat(7_900));
    for _ in 0..9 {
        append_link(&mut document, head, "stylesheet", &href);
    }
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(discovery.references().len(), 8);
    assert!(discovery.url_bytes() <= MAX_STYLESHEET_REFERENCE_URL_BYTES);
    assert_eq!(discovery.limit(), Some(StylesheetDiscoveryLimit::UrlBytes));
}

#[test]
fn bounds_head_child_scanning() {
    let (mut document, head) = document_with_head();
    append_link(&mut document, head, "stylesheet", "relative.css");
    for _ in 1..MAX_STYLESHEET_HEAD_CHILDREN {
        let text = document.create_text(" ").unwrap();
        document.append_child(head, text).unwrap();
    }
    let base = document
        .create_element(
            "base",
            vec![Attribute::new("href", "https://cdn.example/assets/")],
        )
        .unwrap();
    document.append_child(head, base).unwrap();
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(
        discovery.head_children_scanned(),
        MAX_STYLESHEET_HEAD_CHILDREN
    );
    assert!(discovery.references().is_empty());
    assert_eq!(
        discovery.limit(),
        Some(StylesheetDiscoveryLimit::HeadChildScan)
    );
}

#[test]
fn bounds_document_root_scanning_while_locating_the_html_element() {
    let mut document = Document::new();
    for _ in 0..MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN {
        let text = document.create_text(" ").unwrap();
        document.append_child(document.root(), text).unwrap();
    }
    let html = document.create_element("html", Vec::new()).unwrap();
    let head = document.create_element("head", Vec::new()).unwrap();
    document.append_child(document.root(), html).unwrap();
    document.append_child(html, head).unwrap();
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(
        discovery.head_lookup_children_scanned(),
        MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN
    );
    assert_eq!(discovery.head_children_scanned(), 0);
    assert!(discovery.references().is_empty());
    assert_eq!(
        discovery.limit(),
        Some(StylesheetDiscoveryLimit::HeadLookupScan)
    );
}

#[test]
fn bounds_html_child_scanning_while_locating_the_head_element() {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    document.append_child(document.root(), html).unwrap();
    for _ in 1..MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN {
        let text = document.create_text(" ").unwrap();
        document.append_child(html, text).unwrap();
    }
    let head = document.create_element("head", Vec::new()).unwrap();
    document.append_child(html, head).unwrap();
    let page = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_stylesheet_references(&page, &document);
    assert_eq!(
        discovery.head_lookup_children_scanned(),
        MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN
    );
    assert_eq!(discovery.head_children_scanned(), 0);
    assert!(discovery.references().is_empty());
    assert_eq!(
        discovery.limit(),
        Some(StylesheetDiscoveryLimit::HeadLookupScan)
    );
}
