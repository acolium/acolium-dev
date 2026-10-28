use acro_browser::{MAX_NAVIGATION_URL_BYTES, NavigationUrl, NavigationUrlError};
use acro_dom::{Attribute, Document};

#[test]
fn parses_and_canonicalizes_bounded_https_urls() {
    let url = NavigationUrl::parse("HTTPS://bücher.example/a b").unwrap();
    assert_eq!(url.as_str(), "https://xn--bcher-kva.example/a%20b");
}

#[test]
fn resolves_relative_and_fragment_references_against_an_explicit_base() {
    let base = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();
    assert_eq!(
        base.resolve("../styles/site.css?theme=dark#section")
            .unwrap()
            .as_str(),
        "https://example.test/styles/site.css?theme=dark#section"
    );
    assert_eq!(
        base.resolve("#chapter-2").unwrap().as_str(),
        "https://example.test/pages/index.html#chapter-2"
    );
}

#[test]
fn decoded_fragment_supports_dom_identifiers_and_keeps_plus_literal() {
    let page = NavigationUrl::parse("https://example.test/#foo%20bar+%E2%9C%93").unwrap();
    assert_eq!(page.decoded_fragment().as_deref(), Some("foo bar+✓"));
    let leading_bom = NavigationUrl::parse("https://example.test/#%EF%BB%BFtarget").unwrap();
    assert_eq!(leading_bom.decoded_fragment().as_deref(), Some("target"));
    assert_eq!(
        NavigationUrl::parse("https://example.test/#")
            .unwrap()
            .decoded_fragment(),
        Some(std::borrow::Cow::Borrowed(""))
    );
}

#[test]
fn rejects_unsupported_schemes_and_embedded_credentials() {
    for source in [
        "http://example.test/",
        "javascript:alert(1)",
        "data:text/plain,hello",
        "file:///etc/passwd",
        "fixture://local/index.html",
    ] {
        assert_eq!(
            NavigationUrl::parse(source),
            Err(NavigationUrlError::UnsupportedScheme),
            "{source}"
        );
    }

    for source in [
        "https://user:password@example.test/",
        "https://@example.test/",
    ] {
        assert_eq!(
            NavigationUrl::parse(source),
            Err(NavigationUrlError::Credentials),
            "{source}"
        );
    }
}

#[test]
fn rejects_control_characters_and_overlong_input_or_normalized_urls() {
    assert_eq!(
        NavigationUrl::parse("https://example.test/a\nb"),
        Err(NavigationUrlError::ControlCharacter)
    );
    assert_eq!(
        NavigationUrl::parse(" https://example.test/ ")
            .unwrap()
            .as_str(),
        "https://example.test/"
    );

    let overlong = format!(
        "https://example.test/{}",
        "a".repeat(MAX_NAVIGATION_URL_BYTES)
    );
    assert_eq!(
        NavigationUrl::parse(&overlong),
        Err(NavigationUrlError::TooLong)
    );

    let expands_when_normalized = format!(
        "https://example.test/{}x",
        " ".repeat(MAX_NAVIGATION_URL_BYTES / 3)
    );
    assert!(expands_when_normalized.len() < MAX_NAVIGATION_URL_BYTES);
    assert_eq!(
        NavigationUrl::parse(&expands_when_normalized),
        Err(NavigationUrlError::TooLong)
    );
}

#[test]
fn relative_resolution_rechecks_scheme_and_size_policy() {
    let base = NavigationUrl::parse("https://example.test/index.html").unwrap();
    assert_eq!(
        base.resolve("http://example.test/insecure"),
        Err(NavigationUrlError::UnsupportedScheme)
    );

    let overlong = format!("/{}", "a".repeat(MAX_NAVIGATION_URL_BYTES));
    assert_eq!(base.resolve(&overlong), Err(NavigationUrlError::TooLong));
}

#[test]
fn document_base_resolves_the_first_base_href_in_tree_order() {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    let head = document.create_element("head", Vec::new()).unwrap();
    let body = document.create_element("body", Vec::new()).unwrap();
    document.append_child(document.root(), html).unwrap();
    document.append_child(html, head).unwrap();
    document.append_child(html, body).unwrap();

    let allocated_first = document
        .create_element(
            "base",
            vec![Attribute::new("href", "https://later.example/assets/")],
        )
        .unwrap();
    let allocated_second = document
        .create_element("base", vec![Attribute::new("href", "../styles/")])
        .unwrap();
    let no_href = document
        .create_element("base", vec![Attribute::new("target", "_blank")])
        .unwrap();
    document.append_child(head, no_href).unwrap();
    document.append_child(head, allocated_second).unwrap();
    document.append_child(head, allocated_first).unwrap();

    let page = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();
    let base = page.document_base_url(&document);
    assert_eq!(base.as_str(), "https://example.test/styles/");
    assert_eq!(
        base.resolve("site.css").unwrap().as_str(),
        "https://example.test/styles/site.css"
    );
}

#[test]
fn invalid_first_document_base_does_not_select_a_later_base() {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    let head = document.create_element("head", Vec::new()).unwrap();
    let body = document.create_element("body", Vec::new()).unwrap();
    document.append_child(document.root(), html).unwrap();
    document.append_child(html, head).unwrap();
    document.append_child(html, body).unwrap();

    let first = document
        .create_element("base", vec![Attribute::new("href", "file:///tmp/site/")])
        .unwrap();
    let second = document
        .create_element(
            "base",
            vec![Attribute::new("href", "https://other.example/site/")],
        )
        .unwrap();
    document.append_child(head, first).unwrap();
    document.append_child(head, second).unwrap();

    let page = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();
    assert_eq!(
        page.document_base_url(&document).as_str(),
        "https://example.test/pages/index.html"
    );
}

#[test]
fn svg_base_named_elements_do_not_override_the_html_document_base() {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    let head = document.create_element("head", Vec::new()).unwrap();
    let body = document.create_element("body", Vec::new()).unwrap();
    let svg = document.create_element("svg", Vec::new()).unwrap();
    let svg_base = document
        .create_element(
            "base",
            vec![Attribute::new("href", "https://svg.example/override/")],
        )
        .unwrap();
    document.append_child(document.root(), html).unwrap();
    document.append_child(html, head).unwrap();
    document.append_child(html, body).unwrap();
    document.append_child(body, svg).unwrap();
    document.append_child(svg, svg_base).unwrap();

    let page = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();
    assert_eq!(
        page.document_base_url(&document).as_str(),
        "https://example.test/pages/index.html"
    );
}

#[test]
fn off_head_base_without_a_head_base_is_ignored_by_the_static_resolver() {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    let head = document.create_element("head", Vec::new()).unwrap();
    let body = document.create_element("body", Vec::new()).unwrap();
    let inserted_base = document
        .create_element(
            "base",
            vec![
                Attribute::new("itemprop", "url"),
                Attribute::new("href", "https://body.example/override/"),
            ],
        )
        .unwrap();
    document.append_child(document.root(), html).unwrap();
    document.append_child(html, head).unwrap();
    document.append_child(html, body).unwrap();
    document.append_child(body, inserted_base).unwrap();

    let page = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();
    assert_eq!(
        page.document_base_url(&document).as_str(),
        "https://example.test/pages/index.html"
    );
}

#[test]
fn parsed_svg_base_named_element_does_not_change_page_base() {
    let document = acro_html::parse(
        "<!doctype html><html><head></head><body><svg><base href='https://svg.example/override/'></svg></body></html>",
    )
    .unwrap();
    let page = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();
    assert_eq!(
        page.document_base_url(&document).as_str(),
        "https://example.test/pages/index.html"
    );
}
