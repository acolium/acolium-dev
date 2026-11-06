# CSS `overflow-wrap:anywhere` evidence

## Scope

The supported inherited values are `normal`, `anywhere` and `break-word`; the legacy `word-wrap` property aliases `overflow-wrap`. `anywhere` and `break-word` retain ordinary Unicode opportunities and add a grapheme-safe emergency boundary only when no ordinary break fits the current line. A boundary also cannot cross a supplied shaping cluster. `white-space:nowrap` disables soft wrapping, including emergency opportunities; mandatory line breaks remain active.

The implementation covers line layout and does not apply emergency opportunities to intrinsic min-content sizing. The computed `break-word` value remains distinct while sharing the `anywhere` layout path. The separate inherited `word-break:normal|break-all` subset is documented in [word-break evidence](word-break-break-all.md); `keep-all`, language tailoring and complete CSS Text conformance remain unsupported.

Focused verification passed with Rust 1.87.0: `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-text -p acro-style -p acro-layout` (27 text, 139 style and 110 layout tests). The tests include parser/cascade inheritance, an unbreakable ASCII token, ordinary and mandatory opportunities, multibyte graphemes, supplied shaped-cluster boundaries, inline descendants and `nowrap` suppression.

`ComputedStyle` measured 156 bytes both before and after this field on the same macOS arm64/Rust 1.87.0 target. The baseline measurement compiled the current `HEAD` source from an isolated archive; this comparison excludes `StyleTree` vector allocation.

The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate passed, including workspace/example tests, strict Clippy, formatting and the no-hosted-CI policy check. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the refreshed computed-style trace. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` failed before application capture because LaunchServices returned `NSOSStatusErrorDomain -10822`; native pixel acceptance is unverified.

## Grapheme boundaries across inline text resources

CSS Text Level 3 keeps grapheme clusters intact for `overflow-wrap:anywhere` and `break-word`, and prohibits soft-wrap breaks inside typographic character units ([§5.4](https://www.w3.org/TR/css-text-3/#overflow-wrap-property), [§5.5](https://www.w3.org/TR/css-text-3/#line-breaking)). The layout boundary tracker now carries bounded grapheme context across adjacent inline text resources for either emergency-wrap value, including `white-space:normal`, `pre-wrap`, and `break-spaces`. It retains the existing requirements for compatible untransformed text, zero letter/word spacing, matching font metrics, and an actual adjacent inline position; supplied shaped clusters remain intact.

`overflow_wrap_preserves_combining_graphemes_across_inline_text_resources` compares joined text with a base letter and combining mark split across an inline `<span>`. Before the fix, the `anywhere` case placed the mark 16px below the base. After the fix the mark stays with its base and the following grapheme starts on the next line. Coverage runs the same check for `anywhere` and `break-word` with `normal`, `pre-wrap`, and `break-spaces` wrapping modes. The focused regression passed 1/1, the `acro-layout` suite passed 340/340, and strict `acro-layout` Clippy passed. The final local workspace gate passed its format, all-target check, workspace unit/doc tests, example suite (304 interactive-demo and 2 native-render tests), and strict workspace Clippy; see the current agent handover for its exact command. This gate does not provide native UI input or accessibility acceptance.

The `inline_formatting` benchmark was run on the same macOS arm64 host with Rust 1.95.0. The pre-change source state (commit `fb9d7b377b82e083b1a1203c108a959f787cea1a`) measured mixed-inline / cross-node-keep-all / cross-node-break-all-graphemes at 913.239 / 404.369 / 219.859 µs per layout. Two post-change runs measured 918.439 / 418.928 / 226.699 and 906.208 / 403.461 / 219.201 µs. The harness reports per-workload medians; repeated runs varied, and it does not include a dedicated `overflow-wrap` cross-node grapheme workload. These observations support no performance claim.

## Synthetic planner measurement

Command: `CARGO_NET_OFFLINE=true cargo +1.87.0 bench -p acro-text --bench line_planner --locked`.

The host was arm64 macOS 14.7.1 (Darwin 23.6.0), with Rust 1.87.0. The deterministic fixture is one unbreakable ASCII token with one unit-advance shaping cluster per byte and a 48-unit line width. Each mode reuses `TextLinePlanScratch`. The harness uses seven samples and reports medians, with 24 iterations per sample at 4 KiB and two at 64 KiB. `retained bytes` reports the planner scratch capacity after the run; it excludes allocator metadata and process memory.

| Input | Mode | Output lines | Median µs/run | Retained bytes |
| ---: | --- | ---: | ---: | ---: |
| 4,096 bytes | `normal` | 1 | 62.141 | 98,352 |
| 4,096 bytes | `anywhere` | 86 | 187.920 | 99,840 |
| 65,536 bytes | `normal` | 1 | 854.395 | 1,572,912 |
| 65,536 bytes | `anywhere` | 1,366 | 2,959.729 | 1,597,440 |

The two modes produce different output counts: `normal` retains the overflowing token intact, while `anywhere` emits one line per fitting group of graphemes. The timing difference therefore measures the additional line planning and output work for this synthetic input; it does not establish general browser performance or cost under native shaping.
