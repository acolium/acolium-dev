# External image response policy evidence

`acro-browser::validate_image_response_headers` is the platform-neutral acceptance policy for a discovered image request. It requires HTTP `200 OK`, an unchanged resource URL (fragment changes are ignored), a PNG or JPEG media type, and absent or `identity` content encoding. Other statuses, including `206 Partial Content`, are rejected because this contract does not validate a range response. `validate_image_response_body_bytes` accepts up to `acro-image::MAX_ENCODED_IMAGE_BYTES` and rejects larger encoded bodies. A transport must enforce the byte limit while streaming, before retaining excess response data.

## Deterministic coverage

`crates/acro-browser/src/image_response.rs` tests PNG/JPEG metadata under HTTP `200 OK`, fragment-insensitive URL identity, rejection of non-200 statuses and changed URLs, unsupported media types and encodings, and exact acceptance at the encoded-byte limit. These tests establish the pure policy only; they do not establish redirect cancellation, network transport, image signature validation, decode, render integration or native interaction.
