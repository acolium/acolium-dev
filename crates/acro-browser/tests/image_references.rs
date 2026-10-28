use acro_browser::{
    ImageReferenceDiscoveryLimit, MAX_IMAGE_REFERENCE_COUNT, MAX_IMAGE_REFERENCE_URL_BYTES,
    NavigationUrl, discover_image_references,
};
use acro_dom::{Attribute, Document};

fn discover(html: &str) -> acro_browser::ImageReferenceDiscovery {
    let document = acro_html::parse(html).unwrap();
    let page_url = NavigationUrl::parse("https://example.test/pages/index.html").unwrap();
    discover_image_references(&page_url, &document)
}

#[test]
fn preserves_authored_source_and_resolves_trimmed_url_in_tree_order() {
    let discovery = discover(
        "<!doctype html><html><head><base href='/assets/'></head><body><img src=' icon.png '><div><img src='second.png'></div></body></html>",
    );

    assert_eq!(discovery.references().len(), 2);
    assert_eq!(discovery.references()[0].source.as_ref(), " icon.png ");
    assert_eq!(
        discovery.references()[0].url.as_str(),
        "https://example.test/assets/icon.png"
    );
    assert_eq!(discovery.references()[1].source.as_ref(), "second.png");
    assert_eq!(
        discovery.references()[1].url.as_str(),
        "https://example.test/assets/second.png"
    );
    assert_eq!(discovery.limit(), None);
}

#[test]
fn skips_empty_invalid_credentialed_and_cross_origin_sources() {
    let discovery = discover(
        "<!doctype html><html><head><base href='https://cdn.example/assets/'></head><body><img src=''><img src='   '><img src='//cdn.example/image.png'><img src='http://example.test/insecure.png'><img src='https://user@example.test/credentialed.png'><img src='https://example.test/absolute.png'></body></html>",
    );

    assert_eq!(discovery.references().len(), 1);
    assert_eq!(
        discovery.references()[0].source.as_ref(),
        "https://example.test/absolute.png"
    );
    assert_eq!(
        discovery.references()[0].url.as_str(),
        "https://example.test/absolute.png"
    );
    assert_eq!(discovery.rejected_url_count(), 5);
}

#[test]
fn deduplicates_exact_source_keys_but_ignores_srcset_and_detached_images() {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    let body = document.create_element("body", Vec::new()).unwrap();
    document.append_child(document.root(), html).unwrap();
    document.append_child(html, body).unwrap();

    let detached = document
        .create_element("img", vec![Attribute::new("src", "detached.png")])
        .unwrap();
    let second_allocated = document
        .create_element(
            "img",
            vec![
                Attribute::new("SRC", "same.png"),
                Attribute::new("srcset", "ignored.png 2x"),
            ],
        )
        .unwrap();
    let first_allocated = document
        .create_element("img", vec![Attribute::new("src", "same.png")])
        .unwrap();
    document.append_child(body, first_allocated).unwrap();
    document.append_child(body, second_allocated).unwrap();
    let page_url = NavigationUrl::parse("https://example.test/index.html").unwrap();

    let discovery = discover_image_references(&page_url, &document);

    assert_eq!(discovery.references().len(), 1);
    assert_eq!(discovery.references()[0].source.as_ref(), "same.png");
    assert_eq!(
        discovery.references()[0].url.as_str(),
        "https://example.test/same.png"
    );
    assert_eq!(discovery.references_considered(), 2);
    assert_eq!(discovery.duplicate_source_count(), 1);
    assert_eq!(discovery.nodes_visited(), 5);
    assert_eq!(document.node(detached).unwrap().parent(), None);
}

#[test]
fn skips_unimplemented_foreign_content_subtrees() {
    let discovery = discover(
        "<!doctype html><html><body><svg><img src='svg-child.png'></svg><math><img src='math-child.png'></math><img src='html-image.png'></body></html>",
    );

    assert_eq!(discovery.references().len(), 1);
    assert_eq!(discovery.references()[0].source.as_ref(), "html-image.png");
}

#[test]
fn rejects_authored_keys_over_the_image_resource_limit() {
    let oversized = "x".repeat(acro_image::MAX_IMAGE_SOURCE_BYTES + 1);
    let html = format!(
        "<!doctype html><html><body><img src='{oversized}'><img src='accepted.png'></body></html>"
    );
    let discovery = discover(&html);

    assert_eq!(discovery.references().len(), 1);
    assert_eq!(discovery.references()[0].source.as_ref(), "accepted.png");
    assert_eq!(discovery.rejected_source_count(), 1);
    assert_eq!(discovery.references_considered(), 2);
}

#[test]
fn accepts_exact_source_and_aggregate_url_budgets() {
    let exact_source = format!("/{}", "x".repeat(acro_image::MAX_IMAGE_SOURCE_BYTES - 1));
    assert_eq!(exact_source.len(), acro_image::MAX_IMAGE_SOURCE_BYTES);
    let source_html =
        format!("<!doctype html><html><body><img src='{exact_source}'></body></html>");
    let source_discovery = discover(&source_html);
    assert_eq!(source_discovery.references().len(), 1);
    assert_eq!(
        source_discovery.references()[0].source.as_ref(),
        exact_source
    );
    assert_eq!(source_discovery.rejected_source_count(), 0);

    let reference_count = 16;
    let url_bytes_per_reference = MAX_IMAGE_REFERENCE_URL_BYTES / reference_count;
    let origin_bytes = "https://example.test".len();
    let path_bytes = url_bytes_per_reference - origin_bytes;
    let mut urls = String::from("<!doctype html><html><body>");
    for index in 0..reference_count {
        let suffix = format!("-{index}");
        let source = format!("/{}{}", "x".repeat(path_bytes - 1 - suffix.len()), suffix);
        assert_eq!(source.len(), path_bytes);
        urls.push_str(&format!("<img src='{source}'>"));
    }
    urls.push_str("</body></html>");
    let url_discovery = discover(&urls);
    assert_eq!(url_discovery.references().len(), reference_count);
    assert_eq!(url_discovery.url_bytes(), MAX_IMAGE_REFERENCE_URL_BYTES);
    assert_eq!(url_discovery.limit(), None);
    assert!(
        url_discovery
            .references()
            .iter()
            .all(|reference| reference.url.as_str().len() == url_bytes_per_reference)
    );
}

#[test]
fn enforces_candidate_and_aggregate_canonical_url_budgets() {
    let mut candidates = String::from("<!doctype html><html><body>");
    for index in 0..=MAX_IMAGE_REFERENCE_COUNT {
        candidates.push_str(&format!("<img src='image-{index}.png'>"));
    }
    candidates.push_str("</body></html>");
    let count_limited = discover(&candidates);
    assert_eq!(count_limited.references().len(), MAX_IMAGE_REFERENCE_COUNT);
    assert_eq!(
        count_limited.references_considered(),
        MAX_IMAGE_REFERENCE_COUNT
    );
    assert_eq!(
        count_limited.limit(),
        Some(ImageReferenceDiscoveryLimit::ReferenceCount)
    );

    let long_path = "x".repeat(3_900);
    let mut urls = String::from("<!doctype html><html><body>");
    for index in 0..MAX_IMAGE_REFERENCE_COUNT {
        urls.push_str(&format!("<img src='/{long_path}-{index}.png'>"));
    }
    urls.push_str("</body></html>");
    let url_limited = discover(&urls);
    assert_eq!(
        url_limited.limit(),
        Some(ImageReferenceDiscoveryLimit::UrlBytes)
    );
    assert!(url_limited.references().len() < MAX_IMAGE_REFERENCE_COUNT);
    assert!(url_limited.url_bytes() <= MAX_IMAGE_REFERENCE_URL_BYTES);
}
