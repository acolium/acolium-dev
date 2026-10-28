# External image response policy evidence

`acro-browser::validate_image_response_headers` is the platform-neutral acceptance policy for a discovered image request. It requires HTTP `200 OK`, an unchanged resource URL (fragment changes are ignored), a PNG or JPEG media type, and absent or `identity` content encoding. Other statuses, including `206 Partial Content`, are rejected because this contract does not validate a range response. `validate_image_response_body_bytes` accepts up to `acro-image::MAX_ENCODED_IMAGE_BYTES` and rejects larger encoded bodies. A transport must enforce the byte limit while streaming, before retaining excess response data.

The macOS transport exposes `fetch_image` as a bounded, blocking HTTPS request with cancellation and a 30-second deadline. It validates headers before retaining body chunks, rejects redirects and changed response URLs, and stops before a chunk would exceed the encoded-image limit. Callers must run it on a worker and bound concurrent requests.

`ImageLoader` owns one replaceable document batch. It performs one fetch followed by one `PageResourceOwner` decode at a time on a background thread, rejects stale batches during replacement, and publishes coalesced immutable `ImageResources` snapshots as decoded images become available. The authored `src` key remains the resource lookup key while the canonical URL is used only for fetching.

## Deterministic coverage

`crates/acro-browser/src/image_response.rs` tests PNG/JPEG metadata under HTTP `200 OK`, fragment-insensitive URL identity, rejection of non-200 statuses and changed URLs, unsupported media types and encodings, and exact acceptance at the encoded-byte limit. `crates/acro-platform-macos/src/url_session.rs` tests header rejection before body retention, accepted image format preservation and the streaming byte boundary. `crates/acro-platform-macos/src/image_loader.rs` tests sequential fetch/decode, source-key publication, snapshot updates, same-origin filtering and replacement cancellation with an injected fetcher. These deterministic tests do not establish a live network transfer, native rendering, or end-to-end UI interaction.
