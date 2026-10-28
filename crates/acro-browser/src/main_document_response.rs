use std::fmt;

use crate::{NavigationGeneration, NavigationUrl};

/// Largest supported decoded HTML body, in bytes.
///
/// A transport must enforce this limit while streaming and must not first
/// accumulate an unbounded response before calling [`MainDocumentResponse::from_parts`].
pub const MAX_MAIN_DOCUMENT_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainDocumentResponseError {
    StaleGeneration,
    ResponseUrlMismatch,
    UnsupportedStatus(u16),
    UnsupportedMediaType,
    UnsupportedCharset,
    UnsupportedContentEncoding,
    BodyTooLarge,
    InvalidUtf8,
}

impl fmt::Display for MainDocumentResponseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::StaleGeneration => "main document response belongs to a stale navigation",
            Self::ResponseUrlMismatch => "main document response URL does not match its request",
            Self::UnsupportedStatus(status) => {
                return write!(formatter, "unsupported main document HTTP status {status}");
            }
            Self::UnsupportedMediaType => "main document response is not supported HTML",
            Self::UnsupportedCharset => "main document response charset is not UTF-8",
            Self::UnsupportedContentEncoding => {
                "main document response content encoding is unsupported"
            }
            Self::BodyTooLarge => "main document response exceeds the supported byte limit",
            Self::InvalidUtf8 => "main document response is not valid UTF-8",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for MainDocumentResponseError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainDocumentResponseMetadata<'a> {
    pub generation: NavigationGeneration,
    pub url: NavigationUrl,
    pub status: u16,
    pub content_type: Option<&'a str>,
    pub content_encoding: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainDocumentResponse {
    generation: NavigationGeneration,
    url: NavigationUrl,
    html: Box<str>,
}

impl MainDocumentResponse {
    /// Validates response metadata and a body already bounded by its transport.
    ///
    /// Only successful UTF-8 `text/html` responses with identity content encoding
    /// are accepted. The response URL must match the requested URL, excluding its
    /// fragment because fragments are not part of HTTP request targets. The requested
    /// URL and navigation generation are retained with the HTML so callers can reject
    /// stale page work before publishing it. Callers must take `expected_generation`
    /// and `requested_url` from the same navigation request.
    pub fn from_parts(
        expected_generation: NavigationGeneration,
        requested_url: NavigationUrl,
        metadata: MainDocumentResponseMetadata<'_>,
        body: Vec<u8>,
    ) -> Result<Self, MainDocumentResponseError> {
        if metadata.generation != expected_generation {
            return Err(MainDocumentResponseError::StaleGeneration);
        }
        if !same_request_target(&requested_url, &metadata.url) {
            return Err(MainDocumentResponseError::ResponseUrlMismatch);
        }
        if metadata.status != 200 {
            return Err(MainDocumentResponseError::UnsupportedStatus(
                metadata.status,
            ));
        }
        validate_html_content_type(metadata.content_type)?;
        validate_identity_encoding(metadata.content_encoding)?;
        if body.len() > MAX_MAIN_DOCUMENT_RESPONSE_BYTES {
            return Err(MainDocumentResponseError::BodyTooLarge);
        }
        let html = String::from_utf8(body)
            .map_err(|_| MainDocumentResponseError::InvalidUtf8)?
            .into_boxed_str();

        Ok(Self {
            generation: metadata.generation,
            url: requested_url,
            html,
        })
    }

    #[must_use]
    /// Navigation generation that requested this response.
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    #[must_use]
    /// URL associated with this response.
    pub fn url(&self) -> &NavigationUrl {
        &self.url
    }

    #[must_use]
    /// Validated UTF-8 HTML source.
    pub fn html(&self) -> &str {
        &self.html
    }
}

fn same_request_target(requested_url: &NavigationUrl, response_url: &NavigationUrl) -> bool {
    let mut requested = requested_url.as_url().clone();
    requested.set_fragment(None);
    let mut response = response_url.as_url().clone();
    response.set_fragment(None);
    requested == response
}

fn validate_html_content_type(content_type: Option<&str>) -> Result<(), MainDocumentResponseError> {
    let Some(content_type) = content_type else {
        return Err(MainDocumentResponseError::UnsupportedMediaType);
    };
    let (media_type, mut remaining) = split_content_type_parameter(content_type)
        .map_err(|()| MainDocumentResponseError::UnsupportedMediaType)?;
    if !trim_http_whitespace(media_type).eq_ignore_ascii_case("text/html") {
        return Err(MainDocumentResponseError::UnsupportedMediaType);
    }

    let mut saw_charset = false;
    while let Some(parameters) = remaining {
        let (parameter, rest) = split_content_type_parameter(parameters)
            .map_err(|()| MainDocumentResponseError::UnsupportedMediaType)?;
        remaining = rest;
        let Some((name, value)) = parameter.split_once('=') else {
            return Err(MainDocumentResponseError::UnsupportedMediaType);
        };
        if trim_http_whitespace(name).eq_ignore_ascii_case("charset") {
            if saw_charset {
                return Err(MainDocumentResponseError::UnsupportedCharset);
            }
            saw_charset = true;
            let value = trim_http_whitespace(value);
            let value = value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(value);
            if !value.eq_ignore_ascii_case("utf-8") && !value.eq_ignore_ascii_case("utf8") {
                return Err(MainDocumentResponseError::UnsupportedCharset);
            }
        }
    }
    Ok(())
}

fn validate_identity_encoding(encoding: Option<&str>) -> Result<(), MainDocumentResponseError> {
    if encoding
        .is_some_and(|encoding| !trim_http_whitespace(encoding).eq_ignore_ascii_case("identity"))
    {
        return Err(MainDocumentResponseError::UnsupportedContentEncoding);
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
        MAX_MAIN_DOCUMENT_RESPONSE_BYTES, MainDocumentResponse, MainDocumentResponseError,
        MainDocumentResponseMetadata,
    };
    use crate::{NavigationController, NavigationUrl};

    fn navigation() -> (
        NavigationController<NavigationUrl>,
        NavigationGenerationPair,
    ) {
        let url = NavigationUrl::parse("https://example.test/index.html").unwrap();
        let mut navigation = NavigationController::new(url.clone());
        let generation = navigation.reload();
        (navigation, NavigationGenerationPair { generation, url })
    }

    struct NavigationGenerationPair {
        generation: crate::NavigationGeneration,
        url: NavigationUrl,
    }

    fn response(
        generation: crate::NavigationGeneration,
        url: NavigationUrl,
        status: u16,
        content_type: Option<&str>,
        content_encoding: Option<&str>,
        body: Vec<u8>,
    ) -> Result<MainDocumentResponse, MainDocumentResponseError> {
        MainDocumentResponse::from_parts(
            generation,
            url.clone(),
            MainDocumentResponseMetadata {
                generation,
                url,
                status,
                content_type,
                content_encoding,
            },
            body,
        )
    }

    #[test]
    fn accepts_utf8_html_and_preserves_its_navigation_identity() {
        let (_, request) = navigation();
        let response = response(
            request.generation,
            request.url.clone(),
            200,
            Some("TEXT/HTML; charset=\"utf-8\"; note=\"a;b\""),
            Some("identity"),
            "<main>hello</main>".as_bytes().to_vec(),
        )
        .unwrap();

        assert_eq!(response.generation(), request.generation);
        assert_eq!(response.url(), &request.url);
        assert_eq!(response.html(), "<main>hello</main>");
    }

    #[test]
    fn rejects_stale_or_non_success_responses() {
        let (mut navigation, request) = navigation();
        let next = NavigationUrl::parse("https://example.test/next.html").unwrap();
        let stale_generation = navigation.navigate(next.clone());
        assert_ne!(stale_generation, request.generation);
        assert_eq!(
            MainDocumentResponse::from_parts(
                stale_generation,
                request.url.clone(),
                MainDocumentResponseMetadata {
                    generation: request.generation,
                    url: request.url.clone(),
                    status: 200,
                    content_type: Some("text/html"),
                    content_encoding: None,
                },
                Vec::new(),
            ),
            Err(MainDocumentResponseError::StaleGeneration)
        );
        assert_eq!(
            response(
                stale_generation,
                next,
                302,
                Some("text/html"),
                None,
                Vec::new(),
            ),
            Err(MainDocumentResponseError::UnsupportedStatus(302))
        );
    }

    #[test]
    fn rejects_a_response_for_another_url_but_ignores_request_fragments() {
        let (_, request) = navigation();
        let fragment_url = NavigationUrl::parse("https://example.test/index.html#section").unwrap();
        let accepted = MainDocumentResponse::from_parts(
            request.generation,
            fragment_url.clone(),
            MainDocumentResponseMetadata {
                generation: request.generation,
                url: request.url.clone(),
                status: 200,
                content_type: Some("text/html"),
                content_encoding: None,
            },
            b"<main>same HTTP target</main>".to_vec(),
        )
        .unwrap();
        assert_eq!(accepted.url(), &fragment_url);

        let other_url = NavigationUrl::parse("https://example.test/other.html").unwrap();
        assert_eq!(
            MainDocumentResponse::from_parts(
                request.generation,
                request.url,
                MainDocumentResponseMetadata {
                    generation: request.generation,
                    url: other_url,
                    status: 200,
                    content_type: Some("text/html"),
                    content_encoding: None,
                },
                b"<main>wrong target</main>".to_vec(),
            ),
            Err(MainDocumentResponseError::ResponseUrlMismatch)
        );
    }

    #[test]
    fn rejects_unsupported_media_charset_and_content_encoding() {
        let (_, request) = navigation();
        let cases = [
            (None, None, MainDocumentResponseError::UnsupportedMediaType),
            (
                Some("application/xhtml+xml"),
                None,
                MainDocumentResponseError::UnsupportedMediaType,
            ),
            (
                Some("text/html; charset=windows-1252"),
                None,
                MainDocumentResponseError::UnsupportedCharset,
            ),
            (
                Some("text/html; charset=utf-8; CHARSET=utf8"),
                None,
                MainDocumentResponseError::UnsupportedCharset,
            ),
            (
                Some("text/html"),
                Some("gzip"),
                MainDocumentResponseError::UnsupportedContentEncoding,
            ),
        ];
        for (content_type, content_encoding, expected) in cases {
            assert_eq!(
                response(
                    request.generation,
                    request.url.clone(),
                    200,
                    content_type,
                    content_encoding,
                    Vec::new(),
                ),
                Err(expected)
            );
        }
    }

    #[test]
    fn bounds_body_bytes_and_requires_valid_utf8() {
        let (_, request) = navigation();
        let at_limit = vec![b'a'; MAX_MAIN_DOCUMENT_RESPONSE_BYTES];
        let accepted = response(
            request.generation,
            request.url.clone(),
            200,
            Some("text/html; charset=utf8"),
            None,
            at_limit,
        )
        .unwrap();
        assert_eq!(accepted.html().len(), MAX_MAIN_DOCUMENT_RESPONSE_BYTES);
        assert_eq!(
            response(
                request.generation,
                request.url.clone(),
                200,
                Some("text/html"),
                None,
                vec![b'a'; MAX_MAIN_DOCUMENT_RESPONSE_BYTES + 1],
            ),
            Err(MainDocumentResponseError::BodyTooLarge)
        );
        assert_eq!(
            response(
                request.generation,
                request.url,
                200,
                Some("text/html"),
                None,
                vec![0xff],
            ),
            Err(MainDocumentResponseError::InvalidUtf8)
        );
    }
}
