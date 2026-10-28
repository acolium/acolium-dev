use std::collections::HashMap;

use acro_foundation::NodeId;

use crate::{MAX_STYLESHEET_LINK_REFERENCES, NavigationGeneration, StylesheetDiscovery};

pub const MAX_STYLESHEET_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylesheetResponseFailure {
    TransportFailure,
    HttpStatus(u16),
    UnsupportedMediaType,
    UnsupportedCharset,
    SourceBytesExceeded,
    InvalidUtf8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylesheetResponseState {
    Pending,
    Loaded,
    Failed(StylesheetResponseFailure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylesheetResponseError {
    TooManyReferences,
    DuplicateLinkNode,
    StaleGeneration,
    UnknownLinkNode,
    AlreadyCompleted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StylesheetResponseStats {
    pub generation: NavigationGeneration,
    pub reference_count: usize,
    pub pending_count: usize,
    pub loaded_count: usize,
    pub failed_count: usize,
    pub retained_source_bytes: usize,
}

struct StylesheetResponseEntry {
    link_node: NodeId,
    state: StylesheetResponseState,
    source: Option<Box<str>>,
}

/// A response is retained only for a stylesheet reference in its navigation generation.
pub struct StylesheetResponseSet {
    generation: NavigationGeneration,
    entries: Vec<StylesheetResponseEntry>,
    entry_by_link: HashMap<NodeId, usize>,
    retained_source_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedStylesheetSource<'a> {
    pub link_node: NodeId,
    pub source: &'a str,
}

impl StylesheetResponseSet {
    pub fn new(
        generation: NavigationGeneration,
        discovery: &StylesheetDiscovery,
    ) -> Result<Self, StylesheetResponseError> {
        let references = discovery.references();
        if references.len() > MAX_STYLESHEET_LINK_REFERENCES {
            return Err(StylesheetResponseError::TooManyReferences);
        }

        let mut entries = Vec::with_capacity(references.len());
        let mut entry_by_link = HashMap::with_capacity(references.len());
        for reference in references {
            let index = entries.len();
            if entry_by_link.insert(reference.link_node, index).is_some() {
                return Err(StylesheetResponseError::DuplicateLinkNode);
            }
            entries.push(StylesheetResponseEntry {
                link_node: reference.link_node,
                state: StylesheetResponseState::Pending,
                source: None,
            });
        }

        Ok(Self {
            generation,
            entries,
            entry_by_link,
            retained_source_bytes: 0,
        })
    }

    /// Records a completed fetch without allowing it to publish into another navigation.
    ///
    /// The transport must enforce streaming/decompressed body limits before constructing `body`.
    /// This method independently bounds retained UTF-8 stylesheet text and validates status and
    /// media type; it does not perform networking, redirects, MIME sniffing or decoding.
    pub fn complete_response(
        &mut self,
        generation: NavigationGeneration,
        link_node: NodeId,
        status: u16,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> Result<(), StylesheetResponseError> {
        if generation != self.generation {
            return Err(StylesheetResponseError::StaleGeneration);
        }
        let Some(&index) = self.entry_by_link.get(&link_node) else {
            return Err(StylesheetResponseError::UnknownLinkNode);
        };
        let entry = &mut self.entries[index];
        if entry.state != StylesheetResponseState::Pending {
            return Err(StylesheetResponseError::AlreadyCompleted);
        }

        let failure = if !(200..300).contains(&status) {
            Some(StylesheetResponseFailure::HttpStatus(status))
        } else if let Err(failure) = validate_css_content_type(content_type) {
            Some(failure)
        } else if self
            .retained_source_bytes
            .checked_add(body.len())
            .is_none_or(|bytes| bytes > MAX_STYLESHEET_RESPONSE_BYTES)
        {
            Some(StylesheetResponseFailure::SourceBytesExceeded)
        } else {
            None
        };

        if let Some(failure) = failure {
            entry.state = StylesheetResponseState::Failed(failure);
            return Ok(());
        }

        match String::from_utf8(body) {
            Ok(source) => {
                self.retained_source_bytes += source.len();
                entry.source = Some(source.into_boxed_str());
                entry.state = StylesheetResponseState::Loaded;
            }
            Err(_) => {
                entry.state =
                    StylesheetResponseState::Failed(StylesheetResponseFailure::InvalidUtf8)
            }
        }
        Ok(())
    }

    /// Records a failed network request without retaining a response body.
    pub fn fail_transport(
        &mut self,
        generation: NavigationGeneration,
        link_node: NodeId,
    ) -> Result<(), StylesheetResponseError> {
        if generation != self.generation {
            return Err(StylesheetResponseError::StaleGeneration);
        }
        let Some(&index) = self.entry_by_link.get(&link_node) else {
            return Err(StylesheetResponseError::UnknownLinkNode);
        };
        let entry = &mut self.entries[index];
        if entry.state != StylesheetResponseState::Pending {
            return Err(StylesheetResponseError::AlreadyCompleted);
        }
        entry.state = StylesheetResponseState::Failed(StylesheetResponseFailure::TransportFailure);
        Ok(())
    }

    #[must_use]
    pub fn state(&self, link_node: NodeId) -> Option<StylesheetResponseState> {
        let index = *self.entry_by_link.get(&link_node)?;
        Some(self.entries[index].state)
    }

    /// Yields successful sources in reference order, independent of completion order.
    pub fn loaded_sources(&self) -> impl Iterator<Item = LoadedStylesheetSource<'_>> {
        self.entries.iter().filter_map(|entry| {
            entry
                .source
                .as_deref()
                .map(|source| LoadedStylesheetSource {
                    link_node: entry.link_node,
                    source,
                })
        })
    }

    #[must_use]
    pub fn stats(&self) -> StylesheetResponseStats {
        let mut stats = StylesheetResponseStats {
            generation: self.generation,
            reference_count: self.entries.len(),
            pending_count: 0,
            loaded_count: 0,
            failed_count: 0,
            retained_source_bytes: self.retained_source_bytes,
        };
        for entry in &self.entries {
            match entry.state {
                StylesheetResponseState::Pending => stats.pending_count += 1,
                StylesheetResponseState::Loaded => stats.loaded_count += 1,
                StylesheetResponseState::Failed(_) => stats.failed_count += 1,
            }
        }
        stats
    }
}

fn validate_css_content_type(content_type: Option<&str>) -> Result<(), StylesheetResponseFailure> {
    let Some(content_type) = content_type else {
        return Err(StylesheetResponseFailure::UnsupportedMediaType);
    };
    let (media_type, mut remaining) = split_content_type_parameter(content_type)
        .map_err(|()| StylesheetResponseFailure::UnsupportedMediaType)?;
    if !trim_http_whitespace(media_type).eq_ignore_ascii_case("text/css") {
        return Err(StylesheetResponseFailure::UnsupportedMediaType);
    }

    let mut saw_charset = false;
    while let Some(parameters) = remaining {
        let (parameter, rest) = split_content_type_parameter(parameters)
            .map_err(|()| StylesheetResponseFailure::UnsupportedMediaType)?;
        remaining = rest;
        let Some((name, value)) = parameter.split_once('=') else {
            return Err(StylesheetResponseFailure::UnsupportedMediaType);
        };
        if trim_http_whitespace(name).eq_ignore_ascii_case("charset") {
            if saw_charset {
                return Err(StylesheetResponseFailure::UnsupportedCharset);
            }
            saw_charset = true;
            let value = trim_http_whitespace(value);
            let value = value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(value);
            if !value.eq_ignore_ascii_case("utf-8") && !value.eq_ignore_ascii_case("utf8") {
                return Err(StylesheetResponseFailure::UnsupportedCharset);
            }
        }
    }

    Ok(())
}

fn split_content_type_parameter(value: &str) -> Result<(&str, Option<&str>), ()> {
    let mut quoted = false;
    let mut escaped = false;
    for (index, byte) in value.bytes().enumerate() {
        if quoted {
            if escaped {
                escaped = false;
                continue;
            }
            match byte {
                b'\\' => escaped = true,
                b'"' => quoted = false,
                _ => {}
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b';' => return Ok((&value[..index], Some(&value[index + 1..]))),
                _ => {}
            }
        }
    }

    if quoted || escaped {
        return Err(());
    }
    Ok((value, None))
}

fn trim_http_whitespace(value: &str) -> &str {
    value.trim_matches(|character| matches!(character, '\t' | ' '))
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_STYLESHEET_RESPONSE_BYTES, StylesheetResponseError, StylesheetResponseFailure,
        StylesheetResponseSet, StylesheetResponseState,
    };
    use crate::{LoadState, NavigationController, NavigationUrl, discover_stylesheet_references};
    use acro_foundation::NodeId;

    fn response_set() -> (
        NavigationController<String>,
        StylesheetResponseSet,
        [NodeId; 2],
    ) {
        let mut navigation = NavigationController::new(
            NavigationUrl::parse("https://example.test/index.html")
                .unwrap()
                .as_str()
                .to_owned(),
        );
        let generation = navigation.navigate("https://example.test/index.html".to_owned());
        assert_eq!(navigation.load_state(), LoadState::Loading);
        let document = acro_html::parse(
            "<html><head><link rel='stylesheet' href='first.css'><link rel='stylesheet' href='second.css'></head><body></body></html>",
        )
        .unwrap();
        let page = NavigationUrl::parse("https://example.test/index.html").unwrap();
        let discovery = discover_stylesheet_references(&page, &document);
        let links = discovery
            .references()
            .iter()
            .map(|reference| reference.link_node)
            .collect::<Vec<_>>();
        let links: [NodeId; 2] = links.try_into().unwrap();
        let responses = StylesheetResponseSet::new(generation, &discovery).unwrap();
        (navigation, responses, links)
    }

    #[test]
    fn loaded_sources_follow_discovery_order_when_responses_arrive_out_of_order() {
        let (navigation, mut responses, links) = response_set();
        let generation = navigation.current_generation();
        responses
            .complete_response(
                generation,
                links[1],
                200,
                Some("TEXT/CSS; note=\"a;b\"; charset=\"utf-8\""),
                b"p { color: blue; }".to_vec(),
            )
            .unwrap();
        responses
            .complete_response(
                generation,
                links[0],
                200,
                Some("text/css"),
                b"p { color: red; }".to_vec(),
            )
            .unwrap();

        let sources = responses.loaded_sources().collect::<Vec<_>>();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].link_node, links[0]);
        assert_eq!(sources[0].source, "p { color: red; }");
        assert_eq!(sources[1].link_node, links[1]);
        assert_eq!(sources[1].source, "p { color: blue; }");
        assert_eq!(responses.stats().retained_source_bytes, 35);
    }

    #[test]
    fn response_failures_are_visible_and_retain_no_body() {
        let (navigation, mut responses, links) = response_set();
        let generation = navigation.current_generation();
        let cases = [
            (
                links[0],
                404,
                Some("text/css"),
                b"missing".to_vec(),
                StylesheetResponseFailure::HttpStatus(404),
            ),
            (
                links[1],
                200,
                Some("text/cssish"),
                b"<p>wrong type</p>".to_vec(),
                StylesheetResponseFailure::UnsupportedMediaType,
            ),
        ];
        for (link_node, status, content_type, body, failure) in cases {
            responses
                .complete_response(generation, link_node, status, content_type, body)
                .unwrap();
            assert_eq!(
                responses.state(link_node),
                Some(StylesheetResponseState::Failed(failure))
            );
        }
        assert_eq!(responses.stats().retained_source_bytes, 0);
        assert_eq!(responses.stats().failed_count, 2);

        let (navigation, mut responses, links) = response_set();
        responses
            .complete_response(
                navigation.current_generation(),
                links[0],
                200,
                Some("text/css; charset=iso-8859-1"),
                b"p { color: red; }".to_vec(),
            )
            .unwrap();
        assert_eq!(
            responses.state(links[0]),
            Some(StylesheetResponseState::Failed(
                StylesheetResponseFailure::UnsupportedCharset
            ))
        );
    }

    #[test]
    fn response_generation_reference_and_completion_are_checked() {
        let (mut navigation, mut responses, links) = response_set();
        let generation = navigation.current_generation();
        let stale = navigation.navigate("https://example.test/next.html".to_owned());
        assert_ne!(generation, stale);
        assert_eq!(navigation.load_state(), LoadState::Loading);

        assert_eq!(
            responses.complete_response(
                stale,
                links[0],
                200,
                Some("text/css"),
                b"p { color: red; }".to_vec(),
            ),
            Err(StylesheetResponseError::StaleGeneration)
        );
        assert_eq!(
            responses.state(links[0]),
            Some(StylesheetResponseState::Pending)
        );
        assert_eq!(
            responses.complete_response(
                generation,
                NodeId::from_index(100_000).unwrap(),
                200,
                Some("text/css"),
                Vec::new(),
            ),
            Err(StylesheetResponseError::UnknownLinkNode)
        );

        responses
            .complete_response(
                generation,
                links[0],
                200,
                Some("text/css"),
                b"p { color: red; }".to_vec(),
            )
            .unwrap();
        assert_eq!(
            responses.complete_response(
                generation,
                links[0],
                200,
                Some("text/css"),
                b"p { color: blue; }".to_vec(),
            ),
            Err(StylesheetResponseError::AlreadyCompleted)
        );
        assert_eq!(
            responses.fail_transport(generation, links[0]),
            Err(StylesheetResponseError::AlreadyCompleted)
        );
    }

    #[test]
    fn transport_failures_are_generation_checked_and_retain_no_body() {
        let (mut navigation, mut responses, links) = response_set();
        let generation = navigation.current_generation();
        let stale = navigation.navigate("https://example.test/next.html".to_owned());
        assert_eq!(
            responses.fail_transport(stale, links[0]),
            Err(StylesheetResponseError::StaleGeneration)
        );
        responses.fail_transport(generation, links[0]).unwrap();
        assert_eq!(
            responses.state(links[0]),
            Some(StylesheetResponseState::Failed(
                StylesheetResponseFailure::TransportFailure
            ))
        );
        assert_eq!(responses.stats().retained_source_bytes, 0);
    }

    #[test]
    fn retained_source_bytes_and_utf8_are_bounded() {
        let (navigation, mut responses, links) = response_set();
        let generation = navigation.current_generation();
        let first = vec![b'a'; MAX_STYLESHEET_RESPONSE_BYTES];
        responses
            .complete_response(generation, links[0], 200, Some("text/css"), first)
            .unwrap();
        responses
            .complete_response(generation, links[1], 200, Some("text/css"), vec![b'b'])
            .unwrap();

        assert_eq!(
            responses.state(links[0]),
            Some(StylesheetResponseState::Loaded)
        );
        assert_eq!(
            responses.state(links[1]),
            Some(StylesheetResponseState::Failed(
                StylesheetResponseFailure::SourceBytesExceeded
            ))
        );
        assert_eq!(
            responses.stats().retained_source_bytes,
            MAX_STYLESHEET_RESPONSE_BYTES
        );

        let (_, mut responses, links) = response_set();
        let generation = responses.stats().generation;
        responses
            .complete_response(generation, links[0], 200, Some("text/css"), vec![0xff])
            .unwrap();
        assert_eq!(
            responses.state(links[0]),
            Some(StylesheetResponseState::Failed(
                StylesheetResponseFailure::InvalidUtf8
            ))
        );
        assert_eq!(responses.stats().retained_source_bytes, 0);
    }
}
