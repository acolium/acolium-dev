# Active-formatting parser cost

## Contract and corpus

The current parser implements a bounded subset of HTML active-formatting reconstruction. Its Noah's Ark rule removes the earliest of three equivalent entries, with attribute order ignored. Distinct entries in one marker scope are intentionally retained; the test `active_formatting_retains_distinct_entries_within_one_scope` checks 32 nested `<b>` elements with distinct `data-entry` attributes.

The `active_formatting` benchmark isolates insertion of distinct formatting signatures without end tags. It builds nested `<b data-entry="i">` elements under one paragraph, appends one text node and parses the document. Source generation is outside the timed region. Two warm-ups precede seven samples; each sample averages a size-dependent number of parses, and the median per-parse time is reported. The work includes ordinary tokenization and DOM construction, so the result is not an isolated count of attribute comparisons.

## Synthetic timing

Command: `CARGO_NET_OFFLINE=true cargo bench -p acro-html --bench active_formatting`.

The run below was recorded on macOS 14.7.1, arm64. CPU model was unavailable in the sandbox. Times are observations, not performance thresholds.

| Distinct entries | Source bytes | DOM nodes | Median µs/parse |
|---:|---:|---:|---:|
| 64 | 1,210 | 70 | 48.243 |
| 128 | 2,454 | 134 | 146.167 |
| 256 | 5,014 | 262 | 483.838 |
| 512 | 10,134 | 518 | 1,905.781 |
| 1,024 | 20,398 | 1,030 | 7,499.323 |
| 2,048 | 41,902 | 2,054 | 24,223.771 |

The largest case took about 24 ms and was roughly 502 times slower than the 64-entry case for 32 times as many entries. This pattern is consistent with the current list-wide distinct-entry scan. It identifies adversarial parser cost; it does not establish broad-site slowdown, total parser complexity, or a stable machine-independent limit. The benchmark does not instrument active-list capacity, allocations, RSS, malformed closing-tag work, or marker churn.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-html` passed all 52 tests, including the 32-entry distinct-signature preservation case.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-html --bench active_formatting` completed and emitted the table above.
- A future optimization should preserve attribute-order-insensitive equivalence, marker-scope isolation and the three-equivalent-entry rule, and should measure both distinct signatures and repeated equivalent entries before changing the active-list representation.
