# Descendant and child selector evidence

## Scope and behavior

Before this change, each selector-list entry could contain only one type/class/id compound. A
descendant or child chain could not be represented by the parser and was discarded as unsupported.
The style matcher now supports chains of the existing compound subset joined by whitespace for a
descendant relationship or `>` for a direct-child relationship. Optional whitespace around `>` is
accepted. Specificity sums the IDs, classes and type selectors across all compounds. The selector
index continues to key each selector by its rightmost compound, while every indexed candidate is
checked against the complete selector before declarations are applied.

Matching first checks the rightmost compound. Single-compound selectors return at that point and do
not walk the DOM ancestry. For a chain, the matcher iteratively collects element ancestors and uses
top-down dynamic-programming state for child and descendant relationships. It does not recurse or
add ancestry fields to `ElementData`. One scratch value is reused throughout a style pass. Its
vectors grow to the maximum matched element depth and selector-chain length encountered in that
pass, then are dropped with the style computation. This avoids per-match allocation after those
capacities have been established; allocator bytes and peak retained capacities were not measured.

The implemented syntax is intentionally bounded: sibling combinators (`+`, `~`), pseudo selectors,
attribute selectors, namespaces, escaped identifiers and full CSS tokenization remain unsupported.
The combinator meaning follows the CSS Selectors relationship model: whitespace denotes an
arbitrary ancestor relationship and `>` denotes a parent relationship. See the [W3C Selectors Level
4 specification, section 14](https://www.w3.org/TR/selectors/#combinators).

## Correctness evidence

`CARGO_NET_OFFLINE=true cargo test -p acro-style -- --nocapture` passes all 27 unit tests. New
coverage checks parsing and malformed-chain rejection; descendant matching through multiple levels;
direct-child exclusion of grandchildren; specificity; mixed child/descendant chains with nested
repeated classes; and the indexed candidate path. The indexed test asserts that its rule index is
selective before computing styles, so it exercises ancestry matching after rightmost-compound
candidate selection rather than only the direct scan.

The `compute_styles` API continues to compute the same properties and cascade order. This change
only extends which author selector entries can contribute rules. The tracked rendering fixture has
no new combinator selectors, so its trace baseline does not change.

## Depth benchmark

The optimized `style_matching` benchmark parses each generated DOM before timing and reports the
median of nine samples. Each timed sample calls `compute_styles`, including stylesheet extraction,
selector parsing, index construction, matching and cascade. The fixture has one `.match` element at
the bottom of an ancestor chain, two indexed combinator rules, 256 distinct unused class rules and
256 sibling filler elements. Even at the shallowest depth, 258 rules by at least 267 elements is
above the 65,536 index threshold; the `.match` bucket has two rule references and remains selective.
The table reports matching subjects, not selector-reference counts.

Recorded on arm64 macOS 14.7.1 with Rust 1.95.0 using
`CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching`:

| Ancestor depth | Elements | Matching elements | Iterations per sample | Median µs per style pass |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 267 | 1 | 14 | 150.262 |
| 16 | 279 | 1 | 13 | 153.978 |
| 64 | 327 | 1 | 11 | 151.212 |
| 256 | 519 | 1 | 7 | 170.458 |
| 1,024 | 1,287 | 1 | 3 | 227.722 |

This is one synthetic run, not a performance threshold or a before/after comparison. The supported
combinator matcher performs work proportional to ancestor depth times selector-chain length for a
subject that passes the rightmost-compound precheck. The single matching subject and repeated style
pass setup dominate some of the shallow observations. No claim is made that deep selectors are
cheap, and no allocator or peak-memory conclusion follows from these timings.

## Verification and limits

- `cargo fmt --all -- --check` — passed after the final implementation and benchmark edits.
- `CARGO_NET_OFFLINE=true cargo test -p acro-style -- --nocapture` — 27 tests passed.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching` — completed; depth measurements above.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed after selector and text-alignment edits, including workspace tests, doc tests, Clippy and no-hosted-CI assertion.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed after the trace baseline gained only the new default `text_align: Left` style field; non-style trace lines were unchanged.
- `git diff --check` — passed at selector commit review; the mandatory handover records the combined branch state.
- Native pixels are not needed to establish style matching; the previously attempted native smoke in this work session failed before capture because LaunchServices returned `NSOSStatusErrorDomain -10822`.
- Hosted CI remains prohibited by the repository contract.
