# HTML entity decoding evidence

## Workload

The `text_entities` benchmark builds a `<div>` with a text payload containing repeated ASCII `x` characters followed by one `&copy;` reference. Source construction is outside the timed region. The first reference occurs at the end so the prior decoder's initial ampersand-presence scan covers almost the full text before the entity-decoding scan begins. Each case has two warm-ups, seven samples, a size-specific repetition count and reports the median time per full `acro_html::parse` call.

The comparison used Rust 1.87.0 and the same macOS 14.7.1 arm64 host. The baseline source was commit `bece980`; the candidate source includes the decoder change recorded in this commit. These measurements include tokenization, DOM construction and text storage, so they do not isolate the decoder's scan time.

## Results

Command: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench -p acro-html --bench text_entities`.

| Text payload | Source bytes | Baseline µs/parse | Candidate µs/parse | Change |
|---:|---:|---:|---:|---:|
| 16 KiB | 16,395 | 11.440 | 9.294 | -18.8% |
| 256 KiB | 262,155 | 163.875 | 139.401 | -14.9% |
| 512 KiB | 524,299 | 341.125 | 304.750 | -10.7% |

The medians improved on this synthetic entity-at-end workload. This does not establish a broad-site speedup or an allocation count; the candidate's one-pass lookup is also visible in the decoder source. Allocator instrumentation, multi-entity corpora and real-site workloads were not measured.
