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
fn form_data_replaces_query_normalizes_line_endings_and_preserves_fragment() {
    let action = NavigationUrl::parse("https://example.test/search?old=value#results").unwrap();
    let submitted = action
        .with_urlencoded_form_data([
            ("q", "a b&c=✓"),
            ("q", "first\r\nsecond\nthird\rfourth"),
            ("empty", ""),
            ("symbols", "*~-._"),
            ("line\r\nname\n✓\r", "value"),
        ])
        .unwrap();

    assert_eq!(
        submitted.as_str(),
        "https://example.test/search?q=a+b%26c%3D%E2%9C%93&q=first%0D%0Asecond%0D%0Athird%0D%0Afourth&empty=&symbols=*%7E-._&line%0D%0Aname%0D%0A%E2%9C%93%0D%0A=value#results"
    );
}

#[test]
fn form_data_observes_the_final_navigation_url_byte_limit() {
    let action = NavigationUrl::parse("https://example.test/path?discard=old#fragment").unwrap();
    let mut base = action.as_url().clone();
    base.set_query(None);
    let max_query_len = MAX_NAVIGATION_URL_BYTES - base.as_str().len() - 1;
    let value = "a".repeat(max_query_len - 1);
    let accepted = action
        .with_urlencoded_form_data([("", value.as_str())])
        .unwrap();
    assert_eq!(accepted.as_str().len(), MAX_NAVIGATION_URL_BYTES);
    assert_eq!(accepted.as_url().fragment(), Some("fragment"));

    let overlong_value = format!("{value}a");
    assert_eq!(
        action.with_urlencoded_form_data([("", overlong_value.as_str())]),
        Err(NavigationUrlError::TooLong)
    );
}

#[test]
fn empty_form_data_replaces_an_existing_query_with_an_empty_query() {
    let action = NavigationUrl::parse("https://example.test/search?old=value#results").unwrap();
    let submitted = action
        .with_urlencoded_form_data(std::iter::empty())
        .unwrap();
    assert_eq!(submitted.as_str(), "https://example.test/search?#results");
}

#[test]
fn form_data_accepts_the_dom_entry_iterator_directly() {
    let mut document = Document::new();
    let form = document.create_element("form", Vec::new()).unwrap();
    let field = document
        .create_element(
            "input",
            vec![
                Attribute::new("type", "text"),
                Attribute::new("name", "q"),
                Attribute::new("value", "a b"),
            ],
        )
        .unwrap();
    let submitter = document
        .create_element("button", vec![Attribute::new("type", "submit")])
        .unwrap();
    document.append_child(document.root(), form).unwrap();
    document.append_child(form, field).unwrap();
    document.append_child(form, submitter).unwrap();

    let entries = document
        .form_submission_entries_for_activation(submitter)
        .unwrap()
        .unwrap();
    let action = NavigationUrl::parse("https://example.test/search?old=value").unwrap();
    assert_eq!(
        action
            .with_urlencoded_form_entries(entries)
            .unwrap()
            .as_str(),
        "https://example.test/search?q=a+b"
    );
}

#[test]
fn form_query_encoding_matches_navigation_submission_policy() {
    let entries = [
        ("q", "a b&c=✓"),
        ("line\nname", "first\r\nsecond"),
        ("empty", ""),
    ];

    let query = NavigationUrl::urlencoded_form_query(entries).unwrap();
    let action = NavigationUrl::parse("https://example.test/search?old=value#results").unwrap();
    let submitted = action.with_urlencoded_form_data(entries).unwrap();

    assert_eq!(
        query.as_ref(),
        "q=a+b%26c%3D%E2%9C%93&line%0D%0Aname=first%0D%0Asecond&empty="
    );
    assert_eq!(
        submitted.as_str(),
        format!("https://example.test/search?{query}#results")
    );
}

#[test]
fn form_query_encoding_observes_the_shared_byte_limit() {
    let value = "a".repeat(MAX_NAVIGATION_URL_BYTES - 1);
    let accepted = NavigationUrl::urlencoded_form_query([("", value.as_str())]).unwrap();
    assert_eq!(accepted.len(), MAX_NAVIGATION_URL_BYTES);

    let overlong = format!("{value}a");
    assert_eq!(
        NavigationUrl::urlencoded_form_query([("", overlong.as_str())]),
        Err(NavigationUrlError::TooLong)
    );
}

#[test]
fn form_data_values_accept_owned_as_ref_pairs() {
    let action = NavigationUrl::parse("https://example.test/search?old=value").unwrap();
    let submitted = action
        .with_urlencoded_form_data_values([("q".to_owned(), "a b".to_owned())])
        .unwrap();
    assert_eq!(submitted.as_str(), "https://example.test/search?q=a+b");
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
