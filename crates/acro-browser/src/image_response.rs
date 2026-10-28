use acro_image::{ImageFormat, MAX_ENCODED_IMAGE_BYTES};

use crate::NavigationUrl;

pub const MAX_IMAGE_RESPONSE_BYTES: usize = MAX_ENCODED_IMAGE_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageResponseFailure {
    HttpStatus(u16),
    ResponseUrlMismatch,
    UnsupportedMediaType,
    UnsupportedContentEncoding,
    BodyTooLarge,
}

/// Validates response metadata before accepting an image body.
///
/// Response URL comparison ignores fragments because fragments are not sent to the server.
/// Content types are restricted to PNG and JPEG, and only absent or identity content encoding is
/// accepted so the transport can enforce the encoded-byte cap while streaming.
pub fn validate_image_response_headers(
    requested_url: &NavigationUrl,
    response_url: &NavigationUrl,
    status: u16,
    content_type: Option<&str>,
    content_encoding: Option<&str>,
) -> Result<ImageFormat, ImageResponseFailure> {
    if status != 200 {
        return Err(ImageResponseFailure::HttpStatus(status));
    }
    if !same_resource_url(requested_url, response_url) {
        return Err(ImageResponseFailure::ResponseUrlMismatch);
    }
    if content_encoding.is_some_and(|encoding| {
        !encoding
            .trim_matches(is_http_whitespace)
            .eq_ignore_ascii_case("identity")
    }) {
        return Err(ImageResponseFailure::UnsupportedContentEncoding);
    }

    let media_type = content_type
        .and_then(|value| value.split(';').next())
        .map(|value| value.trim_matches(is_http_whitespace));
    match media_type {
        Some(media_type) if media_type.eq_ignore_ascii_case("image/png") => Ok(ImageFormat::Png),
        Some(media_type) if media_type.eq_ignore_ascii_case("image/jpeg") => Ok(ImageFormat::Jpeg),
        _ => Err(ImageResponseFailure::UnsupportedMediaType),
    }
}

/// Enforces the encoded response limit; transports should apply it before retaining each chunk.
pub const fn validate_image_response_body_bytes(bytes: usize) -> Result<(), ImageResponseFailure> {
    if bytes > MAX_IMAGE_RESPONSE_BYTES {
        Err(ImageResponseFailure::BodyTooLarge)
    } else {
        Ok(())
    }
}

fn same_resource_url(left: &NavigationUrl, right: &NavigationUrl) -> bool {
    let mut left = left.as_url().clone();
    let mut right = right.as_url().clone();
    left.set_fragment(None);
    right.set_fragment(None);
    left == right
}

fn is_http_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

#[cfg(test)]
mod tests {
    use acro_image::ImageFormat;

    use super::{
        ImageResponseFailure, MAX_IMAGE_RESPONSE_BYTES, validate_image_response_body_bytes,
        validate_image_response_headers,
    };
    use crate::NavigationUrl;

    fn url(value: &str) -> NavigationUrl {
        NavigationUrl::parse(value).unwrap()
    }

    #[test]
    fn accepts_supported_types_and_ignores_response_fragments() {
        let requested = url("https://example.test/image.png#requested");
        let response = url("https://example.test/image.png#response");

        assert_eq!(
            validate_image_response_headers(
                &requested,
                &response,
                200,
                Some(" IMAGE/PNG ; charset=binary"),
                None,
            ),
            Ok(ImageFormat::Png)
        );
        assert_eq!(
            validate_image_response_headers(
                &requested,
                &response,
                200,
                Some("image/jpeg"),
                Some(" Identity\t"),
            ),
            Ok(ImageFormat::Jpeg)
        );
    }

    #[test]
    fn rejects_non_200_status_and_changed_resource_urls() {
        let requested = url("https://example.test/image.png");
        for status in [201, 206, 404] {
            assert_eq!(
                validate_image_response_headers(
                    &requested,
                    &requested,
                    status,
                    Some("image/png"),
                    None,
                ),
                Err(ImageResponseFailure::HttpStatus(status))
            );
        }

        let redirected = url("https://example.test/other.png");
        assert_eq!(
            validate_image_response_headers(&requested, &redirected, 200, Some("image/png"), None,),
            Err(ImageResponseFailure::ResponseUrlMismatch)
        );
    }

    #[test]
    fn rejects_missing_or_unsupported_media_types_and_encodings() {
        let requested = url("https://example.test/image.png");
        for content_type in [None, Some("image/gif"), Some("text/plain")] {
            assert_eq!(
                validate_image_response_headers(&requested, &requested, 200, content_type, None,),
                Err(ImageResponseFailure::UnsupportedMediaType)
            );
        }
        assert_eq!(
            validate_image_response_headers(
                &requested,
                &requested,
                200,
                Some("image/png"),
                Some("gzip"),
            ),
            Err(ImageResponseFailure::UnsupportedContentEncoding)
        );
    }

    #[test]
    fn accepts_exact_encoded_body_limit_and_rejects_the_next_byte() {
        assert_eq!(
            validate_image_response_body_bytes(MAX_IMAGE_RESPONSE_BYTES),
            Ok(())
        );
        assert_eq!(
            validate_image_response_body_bytes(MAX_IMAGE_RESPONSE_BYTES + 1),
            Err(ImageResponseFailure::BodyTooLarge)
        );
    }
}
