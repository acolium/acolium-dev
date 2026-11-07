# CSS `word-break: break-all` evidence

## Scope

This evidence records the `word-break: break-all` slice and its historical checks. The current inherited CSS subset accepts `normal|keep-all|break-all`; see [keep-all evidence](word-break-keep-all.md) for the later behavior. `break-all` adds soft opportunities between adjacent graphemes whose first scalar is alphanumeric or has Unicode line-break class `Alphabetic` or `ComplexContext`. Existing UAX #14 punctuation and mandatory breaks stay in the opportunity stream. A chosen break must remain a grapheme and supplied shaping-cluster boundary. `white-space: nowrap` suppresses the added opportunities.

Opportunities are generated within one text node. Opportunities spanning adjacent text nodes, intrinsic sizing, language tailoring and full CSS Text conformance are not implemented. A separate layout guard keeps a grapheme continuation from wrapping between adjacent text resources when the runs use `word-break:break-all`, `overflow-wrap:normal`, `white-space:normal`, matching font size/weight/italic, no text transform, zero letter/word spacing, and an unchanged inline-flow position. It retains at most 512 bytes of previous context and checks at most 512 bytes of current text with `GraphemeCursor`; if older context is needed, it conservatively suppresses that initial soft wrap. This prevents a split extended grapheme from becoming a line boundary, but does not join shaping runs or add cross-resource break opportunities. Joined-script shaping behavior depends on the supplied text measurer; this evidence does not establish native shaping quality.

Regressions compare joined and split ASCII placement, keep two combining marks split across three text resources on the base line, preserve the same behavior for an RTL base, and confirm that U+200B remains a grapheme-break control before a following combining mark.

## Correctness and performance evidence

At the time of this historical checkpoint, focused verification passed with Rust 1.87.0: `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-text -p acro-style -p acro-layout --locked` (30 text, 141 style and 119 layout tests). Coverage included parsing and inheritance, explicit `normal`, ignored `keep-all` at that time, ASCII letter runs, punctuation, preserved whitespace, mandatory breaks, `nowrap`, combining graphemes, supplied shaping clusters and layout inheritance through inline elements. Current focused results and added `keep-all` coverage are recorded in [keep-all evidence](word-break-keep-all.md).

The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate passed workspace and example tests, strict Clippy, formatting and the no-hosted-CI policy check. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the refreshed computed-style trace; its only change was the default `word_break: Normal` field on 36 nodes. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed all nine pixel baselines and left tracked evidence unchanged. `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` also passed.

The historical synthetic reused-scratch line-planner benchmark ran on macOS arm64 with Rust 1.87.0 using `CARGO_NET_OFFLINE=true cargo +1.87.0 bench --locked -p acro-text --bench line_planner`. Each fixture contains one-byte `x` graphemes with one synthetic shaping cluster per character. One run produced:

| Mode | 4 KiB median | 4 KiB lines | 64 KiB median | 64 KiB lines | 64 KiB retained capacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| `word-break: normal` | 54.352 µs | 1 | 872.167 µs | 1 | 1,572,912 bytes |
| `overflow-wrap: anywhere` | 174.972 µs | 86 | 2,980.146 µs | 1,366 | 1,597,440 bytes |
| `word-break: break-all` | 186.075 µs | 86 | 3,033.438 µs | 1,366 | 1,597,440 bytes |

In this unbreakable-token case, `break-all` produced the same line counts and retained capacity as `anywhere`; its median was 6.3% higher at 4 KiB and 1.8% higher at 64 KiB in this run. This synthetic result is a regression signal, not a general page-performance claim. It does not measure system shaping, allocation count, allocator metadata, RSS or native interaction latency.

The added `WordBreak` field leaves `ComputedStyle` at 156 bytes on macOS arm64 with Rust 1.87.0, matching the parent-commit measurement. This target-specific size excludes `StyleTree` vector allocation and is not a Rust layout guarantee on other targets.

The adjacent-resource guard was measured with `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 bench --locked -p acro-layout --bench inline_formatting` on macOS arm64. The `cross-node-break-all-graphemes` fixture used 3,764 source bytes and 256 text fragments. One seven-sample median run measured 192.491 µs/layout on the pre-guard source and 207.560 µs/layout after the guard. This synthetic case shows a cost of about 7.8% for many tiny grapheme-split resources; it does not establish general page latency or a performance improvement.
