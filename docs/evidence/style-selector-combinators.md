# CSS selector combinator and structural pseudo-class evidence

## Scope and behavior

Before the original ancestry change, each selector-list entry could contain only one type/class/id
compound. The current matcher supports chains joined by whitespace for a descendant relationship or
`>` for a direct-child relationship, followed optionally by one final `+` adjacent-sibling
relationship. Existing descendant/child chains may precede `+`; a selector with a later combinator
is rejected as unsupported. The only supported pseudo-class is structural `:first-child`, which may
appear in any compound. Optional whitespace around `>` and `+` is accepted. Specificity sums IDs,
classes, pseudo-classes and type selectors across all compounds; repeated `:first-child` occurrences
each increase the pseudo-class component. The selector index continues to key each selector by its
rightmost type/class/id, while every indexed candidate is checked against the complete selector
before declarations are applied.

Matching first checks the rightmost compound. Single-compound selectors return at that point and do
not walk the DOM ancestry. For a chain, the matcher iteratively collects element ancestors and uses
top-down dynamic-programming state for child and descendant relationships. For a final `+`, the
rightmost target uses the immediately preceding element sibling, then the existing ancestry matcher
checks the left-hand prefix against that sibling. `:first-child` matches when its parent is an
element and that same previous-element lookup is empty; the document root element does not match.
Text and comment nodes do not affect either result, per [W3C
Selectors Level 3, structural pseudo-classes and specificity](https://www.w3.org/TR/selectors-3/#first-child).
The lookup is a pass-scoped vector keyed by arena `NodeId`, lazily built at most once when a
candidate reaches either predicate. It does not add ancestry fields to `ElementData`. The document's
65,536-node maximum bounds this index to `document.len() * size_of::<Option<NodeId>>()`;
`Option<NodeId>` measured 4 bytes on macOS arm64 with Rust 1.87.0, so the maximum payload there is
256 KiB. All pass scratch is dropped after style computation.

The implemented syntax is intentionally bounded: `+` is supported only as the selector's final
combinator; `~`, other pseudo-classes, pseudo-elements, attribute selectors, namespaces, escaped
identifiers and full CSS tokenization remain unsupported. Adjacent-sibling semantics follow [W3C
Selectors Level 3, §8.3.1](https://www.w3.org/TR/selectors-3/#adjacent-sibling-combinators): the two
elements share a parent and the left element immediately precedes the right. `:first-child` follows
§6.6.5.6 and counts only element siblings. Descendant and child meaning follows the same
specification.

## Correctness evidence

The original descendant/child slice passed 27 `acro-style` unit tests. Current coverage checks
parsing and malformed-chain rejection; descendant matching through multiple levels; direct-child
exclusion of grandchildren; specificity; mixed child/descendant chains with nested repeated classes;
adjacent matching across text and comments; exclusion of intervening elements, first children and
different parents; equal-specificity source order and higher-specificity precedence; and the
selective rule-index path. Structural pseudo-class cases cover case-insensitive parsing, repeated
pseudo-class specificity, rejection of unsupported pseudo syntax, document-root exclusion,
text/comment skipping, matching in rightmost and ancestor compounds, and exclusion of later siblings. The index test asserts that its
rule index is selective before computing styles, so it exercises matching after rightmost-compound
candidate selection rather than only the direct scan. The engine fixtures verify that winning
adjacent and first-child colors reach rendered text commands.

The `compute_styles` API continues to compute the same properties and cascade order. This change
only extends which author selector entries can contribute rules. The basic trace fixture does not
change; the separate adjacent-selector engine fixture checks computed style through layout and
paint-command generation.

## Depth benchmark

The optimized `style_matching` benchmark parses each generated DOM before timing and reports the
median of nine samples. Each timed sample calls `compute_styles`, including stylesheet extraction,
selector parsing, index construction, matching and cascade. The fixture has one `.match` element at
the bottom of an ancestor chain, two indexed combinator rules, 256 distinct unused class rules and
256 sibling filler elements. Even at the shallowest depth, 258 rules by at least 267 elements is
above the 65,536 index threshold; the `.match` bucket has two rule references and remains selective.
The table reports matching subjects, not selector-reference counts.

The no-sibling ancestor path was measured at baseline `c0f4c54` and twice after the adjacent-sibling
change, using the same synthetic fixture and a 10–15 iteration sampling floor. Recorded on arm64
macOS 14.7.1 with Rust 1.87.0 using
`CARGO_NET_OFFLINE=true cargo +1.87.0 bench --locked -p acro-style --bench style_matching`:

| Ancestor depth | Elements | Matching elements | Baseline median µs/pass | After run 1 µs/pass | After run 2 µs/pass |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 267 | 1 | 168.345 | 172.673 | 172.336 |
| 16 | 279 | 1 | 167.481 | 177.038 | 175.474 |
| 64 | 327 | 1 | 173.818 | 175.830 | 184.045 |
| 256 | 519 | 1 | 195.067 | 199.121 | 198.408 |
| 1,024 | 1,287 | 1 | 288.758 | 290.379 | 292.679 |

These synthetic runs do not define a performance threshold. The unchanged ancestor path measured
0.6–5.9% above its baseline in the five depth comparisons; the run spread is not enough to claim a
speedup or establish a controlled no-regression bound. Ancestry work remains proportional to
ancestor depth times selector-chain length for a subject that passes the rightmost-compound
precheck. No allocator or peak-memory conclusion follows from these timings.

## Adjacent-sibling setup and pass-time observation

The new pair-count fixture compares the same sibling tree and matching subjects with `.target` and
`.before + .target`; every target has a preceding `.before` separated by text nodes. Each sample runs
64 style passes, with nine samples per row. The reported map bytes are `document.len() *
size_of::<Option<NodeId>>()`; the map is only retained for the duration of each style pass.

| Sibling pairs | Elements | Class-only median µs/pass | Final-`+` median µs/pass | Previous-element map bytes |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 133 | 17.965 | 19.809 | 1,052 |
| 512 | 1,029 | 137.567 | 154.113 | 8,220 |
| 2,048 | 4,101 | 547.953 | 614.748 | 32,796 |

The feature adds about 10–13% to this deliberately matched synthetic style-pass workload, including
the one-time sibling-index build. This is a cost observation for one host and fixture, not a broad
page-performance estimate. The full 65,536-node document limit bounds the vector payload to 256 KiB
on the measured target; allocator metadata and style-pass latency on larger/deeper real pages were
not measured.

## First-child pseudo-class cost

This fixture compares `.target` with `.target:first-child` on the same tree. Every target is the
first element child of a distinct parent, with text and a comment before it. Each sample runs 64 style
passes and each row is the median of nine samples. Two benchmark executions on macOS 14.7.1 arm64
with Rust 1.87.0 measured:

| Parent count | Elements | Class-only run 1 µs/pass | `:first-child` run 1 µs/pass | Class-only run 2 µs/pass | `:first-child` run 2 µs/pass | Sibling-map bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 196 | 22.641 | 24.167 | 22.095 | 23.275 | 1,304 |
| 512 | 1,540 | 172.332 | 184.962 | 171.970 | 184.788 | 10,264 |
| 2,048 | 6,148 | 693.912 | 752.786 | 690.389 | 750.682 | 40,984 |

This adds about 5–9% on the measured synthetic workload, including the lazy sibling-map build and
element-parent check.
The class-only baseline does not build the map. This is one host and fixture, not a broad page
estimate; the full document limit bounds the map payload to 256 KiB on the measured target.

## Verification and limits

- `cargo fmt --all -- --check` — passed after the implementation edits.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-engine` — 80 style tests and 22 engine tests passed, including adjacent and `:first-child` selector and render-command regressions.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 bench --locked -p acro-style --bench style_matching` — two after-change executions measured the adjacent and first-child workloads with the element-parent check; one detached baseline execution measured the ancestor workload. The tables above summarize those runs.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed workspace tests, strict Clippy, formatting and the no-hosted-CI gate.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed; the existing render trace matched its fixture.
- `git diff --check` and `./scripts/assert-no-ci.sh` — passed on the implementation diff. Both selector fixtures pass the bundled strict lexical scanner; lexical status is `OK`, grammar status is `UNKNOWN`, and neither has nesting errors.
- No native pixel or interaction result is claimed for this CPU-side selector slice.
- Hosted CI remains prohibited by the repository contract.
