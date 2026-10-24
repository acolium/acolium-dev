# CSS `overflow-wrap:anywhere` evidence

## Scope

The supported inherited values are `normal` and `anywhere`. `anywhere` retains ordinary Unicode opportunities and adds a grapheme-safe emergency boundary only when no ordinary break fits the current line. A boundary also cannot cross a supplied shaping cluster. `white-space:nowrap` disables soft wrapping, including emergency opportunities; mandatory line breaks remain active.

The implementation covers line layout. It does not apply emergency opportunities to intrinsic min-content sizing. The `break-word` alias, `word-break`, language tailoring and complete CSS Text conformance remain unsupported.

Focused verification passed with Rust 1.87.0: `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-text -p acro-style -p acro-layout` (27 text, 139 style and 110 layout tests). The tests include parser/cascade inheritance, an unbreakable ASCII token, ordinary and mandatory opportunities, multibyte graphemes, supplied shaped-cluster boundaries, inline descendants and `nowrap` suppression.

`ComputedStyle` measured 156 bytes both before and after this field on the same macOS arm64/Rust 1.87.0 target. The baseline measurement compiled the current `HEAD` source from an isolated archive; this comparison excludes `StyleTree` vector allocation.

The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate passed, including workspace/example tests, strict Clippy, formatting and the no-hosted-CI policy check. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the refreshed computed-style trace. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` failed before application capture because LaunchServices returned `NSOSStatusErrorDomain -10822`; native pixel acceptance is unverified.

## Synthetic planner measurement

Command: `CARGO_NET_OFFLINE=true cargo +1.87.0 bench -p acro-text --bench line_planner --locked`.

The host was arm64 macOS 14.7.1 (Darwin 23.6.0), with Rust 1.87.0. The deterministic fixture is one unbreakable ASCII token with one unit-advance shaping cluster per byte and a 48-unit line width. Each mode reuses `TextLinePlanScratch`. The harness uses seven samples and reports medians, with 24 iterations per sample at 4 KiB and two at 64 KiB. `retained bytes` reports the planner scratch capacity after the run; it excludes allocator metadata and process memory.

| Input | Mode | Output lines | Median µs/run | Retained bytes |
| ---: | --- | ---: | ---: | ---: |
| 4,096 bytes | `normal` | 1 | 53.832 | 98,352 |
| 4,096 bytes | `anywhere` | 86 | 181.618 | 99,840 |
| 65,536 bytes | `normal` | 1 | 908.958 | 1,572,912 |
| 65,536 bytes | `anywhere` | 1,366 | 3,093.459 | 1,597,440 |

The two modes produce different output counts: `normal` retains the overflowing token intact, while `anywhere` emits one line per fitting group of graphemes. The timing difference therefore measures the additional line planning and output work for this synthetic input; it does not establish general browser performance or cost under native shaping.
