use acro_browser::{MAX_NAVIGATION_URL_BYTES, NavigationUrl, NavigationUrlError};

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
