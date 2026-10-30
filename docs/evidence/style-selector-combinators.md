# CSS selector combinator and structural pseudo-class evidence

## Scope and behavior

Before the original ancestry change, each selector-list entry could contain only one type/class/id
compound. The current matcher supports chains joined by whitespace for a descendant relationship or
`>` for a direct-child relationship, followed optionally by a final `+` adjacent-sibling or `~`
general-sibling relationship. Existing descendant/child chains may precede either; one final `+`
may also appear immediately before `~` as part of its left prefix. Other later combinators are
rejected as unsupported. At most 64 general-sibling selector entries are accepted per style pass;
a selector-group rule that would exceed this cap is discarded as a whole. The supported structural pseudo-classes are `:root`, child-position selectors (`:first-child`, `:last-child`, `:only-child`, `:nth-child()` and `:nth-last-child()`), same-type sibling selectors (`:first-of-type`, `:last-of-type`, `:only-of-type`, `:nth-of-type()` and `:nth-last-of-type()`), and `:empty`; each may appear in any compound. Optional CSS whitespace
around `>`, `+` and `~` is accepted. Specificity sums IDs, classes, pseudo-classes and type selectors
across all compounds; each repeated pseudo-class occurrence increases the pseudo-class component.
The selector index continues to key each selector by its rightmost type/class/id, while every
indexed candidate is checked against the complete selector before declarations are applied.

Comma-separated selector groups are parsed atomically: if any member is malformed or unsupported,
the entire CSS rule is discarded, as required by [Selectors Level 3, §5](https://www.w3.org/TR/selectors-3/#grouping)
and [§12](https://www.w3.org/TR/selectors-3/#conformance).

Matching first checks the rightmost compound. Single-compound selectors return at that point and do
not walk the DOM ancestry. For a chain, the matcher iteratively collects element ancestors and uses
top-down dynamic-programming state for child and descendant relationships. For a final `+`, the
rightmost target uses the immediately preceding element sibling, then the existing ancestry matcher
checks the left-hand prefix against that sibling. For a final `~`, style traversal reads a bit from
its parent's prefix-match mask for an earlier sibling before updating the current element's left-
prefix matches; that order prevents self-matches and preserves sibling order across nested subtrees.
Prefix candidates are filtered by the prefix's rightmost id, class, type or universal key. The mask
is allocated only after the first left-prefix match, then has one `u64` per DOM node, at most
512 KiB for the 65,536-node cap; it is dropped after style computation and adds no retained DOM
state. `:first-child` matches when the previous-element
lookup is empty, including for the document root element. `:last-child` matches when the
pass-scoped bitset marks the element as its parent's last element child; `:nth-child()` and
`:nth-last-child()` use one-based element-child ordinals from the start and end. The `:first-of-type`,
`:last-of-type`, `:only-of-type`, `:nth-of-type()` and `:nth-last-of-type()` forms apply the same
position rules only among siblings whose tag names compare ASCII-case-insensitively. `:empty` matches when no element child or non-empty
text child exists; zero-length text and comments do not make an element non-empty. The HTML parser
discards comments before style matching. The document node is also
scanned as a possible parent. Text and comment nodes do not affect these results, per [W3C
Selectors Level 3, structural pseudo-classes and specificity](https://www.w3.org/TR/selectors-3/#structural-pseudos).
The previous-element index is a pass-scoped vector keyed by arena `NodeId`, lazily built at most once
when a candidate reaches an adjacent or first-child predicate. The last-element-child index is a
pass-scoped bitset built at most once when a candidate reaches a last-child predicate. The
element-child-ordinal and reverse-ordinal indices are pass-scoped `Vec<u16>` values built at most
once when a candidate reaches `:nth-child()` or `:nth-last-child()`, respectively. Of-type predicates
lazily build separate forward and/or reverse `Vec<u16>` indices, using a pass-local map keyed by
borrowed ASCII-insensitive tag names; its capacity is reused across parents. `:empty` checks
direct children with short-circuiting and adds no pass scratch. None of these indices add ancestry
fields to `ElementData`. The document's
65,536-node maximum bounds the previous-element
vector to `document.len() * size_of::<Option<NodeId>>()`; `Option<NodeId>` measured 4 bytes on macOS
arm64 with Rust 1.87.0, for a maximum of 256 KiB. The last-child bitset is at most
`ceil(document.len()/64) * 8` bytes, or 8 KiB. If both indices are needed in one style pass, their
combined payload is at most 264 KiB on that measured target. Each of the four ordinal vectors adds
at most 128 KiB; with the previous-element vector and last-child bitset, all six selector-position
indices have a combined maximum payload of 776 KiB. The tag-count map is bounded by the greatest
number of distinct sibling tag names and is not included in that payload; allocator metadata and
vector spare capacity are also excluded. All pass scratch is dropped after style computation.

The implemented syntax is intentionally bounded: `~` is supported only as the selector's final
combinator, with at most 64 accepted selectors per style pass; `+` is final unless immediately
before that `~`. Child-position and of-type nth selectors accept odd/even and signed 64-bit An+B
coefficients; out-of-range coefficients, other pseudo-classes, pseudo-elements except the supported terminal `::placeholder` subset, namespaces, CSS escapes and full CSS tokenization remain unsupported.
Adjacent-sibling semantics follow [W3C
Selectors Level 3, §8.3.1](https://www.w3.org/TR/selectors-3/#adjacent-sibling-combinators): the two
elements share a parent and the left element immediately precedes the right. General-sibling
semantics follow [Selectors Level 3, §8.3.2](https://www.w3.org/TR/selectors-3/#general-sibling-combinators):
the elements share a parent and the left element precedes the right, not necessarily immediately.
Both combinators ignore non-element siblings. `:first-child` follows
§6.6.5.6, and `:last-child` follows §6.6.5.7; both count element siblings and can match an element
without a parent. `:nth-child()` follows §6.6.5.2; `:nth-last-child()` follows §6.6.5.3 and counts
one-based element-sibling ordinals from the end. Both use the same bounded An+B forms. Descendant
and child meaning follows the same specification. `:empty` follows [Selectors Level 3,
§6.6.5.12](https://www.w3.org/TR/selectors-3/#empty-pseudo): element children and non-empty text
content prevent a match, while comments and zero-length text do not.

## Focus-within pseudo-class evidence

Selectors Level 4 defines `:focus-within` for an element that has focus or has a descendant in the
flat tree that has focus ([Selectors Level 4, §9.5](https://www.w3.org/TR/selectors/#the-focus-within-pseudo)).
Acrolium currently supplies one explicit focused `NodeId` to each style pass. The selector matches
that validated element and its DOM element ancestors, including the document element when present;
non-element nodes are skipped. `:focus` continues to match only the explicit target. Shadow DOM,
flat-tree ancestry and the rules for which elements can acquire focus remain outside this slice.

The parser accepts the ASCII-case-insensitive `:focus-within` pseudo-class and one
`:not(:focus-within)` argument, with one pseudo-class specificity for each occurrence. A lazy,
pass-local bitset marks the focused target and its element ancestors only when a candidate reaches a
`:focus-within` check. The bitset uses `ceil(document.len()/64) * 8` bytes of logical payload, at most
8 KiB at the 65,536-node document limit, and is dropped with the style pass. A page that uses only
`:focus` does not allocate the additional ancestor bitset.

Parser tests cover case handling, repeated pseudo-class specificity, negation specificity and
unsupported functional/extended names. Interaction tests cover the focused element, nested element
ancestors, focus movement, cleared focus and `:not()` behavior. A selective rule-index test confirms
an ancestor selector still matches after rightmost-compound indexing. An engine test verifies the
ancestor's inherited text color reaches a full draw-text command. These CPU tests do not establish
native focus delivery or flat-tree conformance.

## Focus-visible pseudo-class evidence

Selectors Level 4 defines `:focus-visible` from the user agent's focus-indication heuristic
([Selectors Level 4, §9.4](https://www.w3.org/TR/selectors/#the-focus-visible-pseudo)). Acrolium
supplies it as a separate exact-element target that must equal `focus_target`; it never propagates
to ancestors. The case-insensitive parser accepts it in compounds and as the supported single
`:not()` argument, with one pseudo-class specificity point per occurrence.

The macOS fixture uses a bounded modality heuristic: keyboard input enables the pseudo-class for
the focused page element, primary pointer input suppresses it for non-text controls, and focused
text-entry controls remain eligible after pointer input. The selector does not change focus
arbitration or tab order. Tests cover keyboard versus pointer focus, text-input focus, mismatch
rejection, exact-target matching, case handling, specificity and negation. These model tests do not
establish physical-device behavior or the complete heuristic of any browser user agent. An engine
test verifies the selected focus-visible color reaches a draw-text command.

## Placeholder-shown pseudo-class evidence

Selectors Level 4 `:placeholder-shown` matches a control currently showing placeholder text
([Selectors Level 4, §12.1.3](https://www.w3.org/TR/selectors/#placeholder)). The bounded
matcher supports rendered text `<input>` elements (missing, invalid or `text` `type`) and
`<textarea>` when the live value is empty and a `placeholder` attribute is present. A zero-byte
DOM render-state lookup borrows input state and checks a textarea's descendant text in place; it
does not materialize normalized value text, retain placeholder text or add selector scratch or a DOM
field. The state follows the next full style pass after live value or placeholder-attribute changes.

UA-implied hints, other input states and the broader HTML placeholder model remain unsupported.
Tests cover case-insensitive parsing, repeated and `:not()` specificity, empty and filled input and
textarea values, absent/present (including empty) placeholder attributes, supported and unsupported
controls, and updated computed color after value and attribute changes. The WPT invalidation case
also confirms that an empty placeholder attribute still matches while its input value is empty
([WPT](https://github.com/web-platform-tests/wpt/blob/master/css/selectors/invalidation/placeholder-shown.html)).

## Correctness evidence

The original descendant/child slice passed 27 `acro-style` unit tests. Current coverage checks
parsing and malformed-chain rejection; descendant matching through multiple levels; direct-child
exclusion of grandchildren; specificity; mixed child/descendant chains with nested repeated classes;
adjacent/general-sibling matching across text and comments; exclusion of intervening elements,
self/first-child and different-parent misses; adjacent prefixes before `~`; the 64-selector cap and
atomic rule overflow; high-fanout hit and miss cases; equal-specificity source order and
higher-specificity precedence; and the selective rule-index path. Structural pseudo-class cases cover case-insensitive parsing, repeated
pseudo-class specificity, rejection of unsupported pseudo syntax, document-root matching,
text/comment skipping, matching in rightmost and ancestor compounds, and exclusion of later siblings.
The nth-child cases additionally cover integer, odd/even and An+B parsing; positive, negative and
zero coefficients; separator whitespace; malformed and out-of-range arguments; root and one-based
element positions; repeated pseudo-class specificity; and a selective indexed candidate. The
nth-last-child cases cover the same formula forms and limits, positions counted from the end, root
matching, element-only ordering, simultaneous forward/reverse predicates, ancestor compounds and a
selective indexed candidate. Of-type tests cover parsing, invalid arguments, specificity,
ASCII-case-insensitive interleaved siblings, forward/reverse positions, `:not()`, cascade styles and
an engine render command. The `:empty` cases cover case-insensitive parsing, specificity,
malformed function syntax, empty versus non-empty text, element children, comments, ancestor and
rightmost compounds, atomic selector-group rejection, selective indexed candidates and rendered
box paint. The index
test asserts that its rule index is selective before computing styles, so it exercises matching
after rightmost-compound candidate selection rather than only the direct scan. Engine fixtures
verify that winning adjacent and structural pseudo-class colors reach rendered text commands, and
that `:empty` background color reaches the rendered box command. Cascade regressions check that a
malformed selector-group member discards its valid sibling selector and declaration too.

The `compute_styles` API continues to compute the same properties and cascade order. These selector
changes add the documented structural matching support and discard a whole rule when any member of
its selector group is invalid. The basic trace fixture does not change; the separate selector engine
fixtures check computed style through layout and paint-command generation.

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

## General-sibling streaming state and pass-time observation

The general-sibling fixture places one `.marker` before 64, 512 or 2,048 `.target` siblings,
separated by text nodes. The hit selector is `.marker ~ .target`; the miss selector is
`.missing ~ .target`; the control is `.target`. Each timed sample runs 64 style passes, each row
inside an invocation is the median of nine samples, and five invocations were recorded on macOS
14.7.1 arm64 with Rust 1.87.0. The values below are the median and range across those five
invocation medians.

| Targets | Elements | Class-only µs/pass median (range) | Hit µs/pass median (range) | Miss µs/pass median (range) | Hit-mask bytes | Miss-mask bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 70 | 13.613 (13.570–13.754) | 15.227 (14.976–15.583) | 14.553 (14.475–15.098) | 1,600 | 0 |
| 512 | 518 | 102.504 (99.764–102.848) | 110.967 (109.607–112.788) | 108.148 (106.151–109.289) | 12,352 | 0 |
| 2,048 | 2,054 | 402.164 (400.945–404.733) | 434.425 (426.081–438.119) | 422.268 (416.777–440.885) | 49,216 | 0 |

At 512 and 2,048 targets, matching prefixes add about 8% and missing prefixes add about 5–6% on this
synthetic workload; the 64-target case has enough run spread that it does not support a stable
delta. The implementation does not rescan prior siblings: each right-hand candidate reads one
parent mask, and each potential left-prefix node is tested only in its indexed candidate bucket. A document with no matching left
prefix allocates no mask. The reported bytes count only the
logical `u64` mask vector, not the small candidate index, vector capacity rounding or allocator
metadata. The 64-selector cap bounds that vector to 512 KiB at 65,536 DOM nodes. These runs are a
cost observation for one host and fixture, not a broad page-performance estimate or an allocator
measurement.

## First-child pseudo-class cost

This fixture compares `.target` with `.target:first-child` on the same tree. Every target is the
first element child of a distinct parent, with text and a comment before it. Each sample runs 64 style
passes and each row is the median of nine samples. Two benchmark executions on macOS 14.7.1 arm64
with Rust 1.87.0 measured:

| Parent count | Elements | Class-only run 1 µs/pass | `:first-child` run 1 µs/pass | Class-only run 2 µs/pass | `:first-child` run 2 µs/pass | Sibling-map bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 196 | 22.071 | 23.698 | 22.109 | 23.168 | 1,304 |
| 512 | 1,540 | 173.010 | 183.109 | 171.459 | 185.335 | 10,264 |
| 2,048 | 6,148 | 695.654 | 746.833 | 692.638 | 741.174 | 40,984 |

This adds about 5–8% on the measured synthetic workload, including the lazy sibling-map build. The
class-only baseline does not build the map. This is one host and fixture, not a broad page estimate;
the full document limit bounds the map payload to 256 KiB on the measured target.

## Last-child pseudo-class cost

This fixture compares `.target` with `.target:last-child` on the same tree. Each target is the last
element child of a distinct parent, with trailing text and a comment after it. Each sample runs 64
style passes and each row is the median of nine samples. Two benchmark executions on macOS 14.7.1
arm64 with Rust 1.87.0 measured:

| Parent count | Elements | Class-only run 1 µs/pass | `:last-child` run 1 µs/pass | Class-only run 2 µs/pass | `:last-child` run 2 µs/pass | Last-child bitset bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 196 | 22.850 | 23.113 | 22.410 | 23.542 | 48 |
| 512 | 1,540 | 173.526 | 182.322 | 174.465 | 184.268 | 328 |
| 2,048 | 6,148 | 693.306 | 727.707 | 696.523 | 737.895 | 1,288 |

This adds about 1–6% on the measured synthetic workload, including the lazy last-child bitset
build. The class-only baseline does not build the bitset. This is one host and fixture, not a broad
page estimate; the full document limit bounds the bitset payload to 8 KiB.

## Nth-child pseudo-class cost

The bounded `:nth-child()` parser accepts Selectors Level 3 integer, odd/even and An+B forms with
signed 64-bit coefficients. Its matcher counts one-based element siblings, including an element
root among the Document node's children. The ordinal vector is built lazily once per style pass and
is keyed by arena `NodeId`; `u16` entries cover every possible ordinal in the 65,536-node document
limit. See [Selectors Level 3, §6.6.5.2](https://www.w3.org/TR/selectors-3/#nth-child-pseudo).

This fixture compares `.target` with `.target:nth-child(odd)` on the same tree. Each target is the
first element child of a distinct parent. Each sample runs 64 style passes, and each row is the
median of nine samples. Two benchmark executions on macOS 14.7.1 arm64 with Rust 1.87.0 measured:

| Parent count | Elements | Class-only run 1 µs/pass | `:nth-child(odd)` run 1 µs/pass | Class-only run 2 µs/pass | `:nth-child(odd)` run 2 µs/pass | Ordinal-map bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 196 | 19.480 | 21.162 | 19.520 | 20.654 | 524 |
| 512 | 1,540 | 152.031 | 163.891 | 151.631 | 164.184 | 4,108 |
| 2,048 | 6,148 | 606.303 | 650.310 | 604.702 | 650.951 | 16,396 |

The measured `:nth-child` pass is about 5.8–8.6% slower on this synthetic workload, including
ordinal-map construction. At the full node cap, its vector payload is at most 128 KiB. Including the
later of-type vectors, the current six selector-position indices have a combined maximum
vector/bitset payload of 776 KiB on the measured target. The of-type tag-count map is separately
bounded and excluded; allocator metadata and vector spare capacity are also excluded.

The class-only benchmark cases were also compared against commit `eeca08c`, before the functional
pseudo-class scanner change. Their measurements varied from 3.9% below to 4.6% above that single
baseline across the workload matrix. This spread does not establish a broad parser no-regression
claim.

## Nth-last-child pseudo-class cost

This fixture keeps the same two-element sibling shape as the nth-child benchmark. The target is the
first element child, so `:nth-last-child(even)` and the combined
`:nth-child(odd):nth-last-child(even)` both match. Each sample runs 64 style passes, each row is the
median of nine samples, and two executions were recorded on macOS 14.7.1 arm64 with Rust 1.87.0.
The reverse-ordinal map is built with two bounded sibling traversals per parent and one `u16` entry
per document node.

| Parent count | Elements | Class-only run 1 µs/pass | `:nth-last-child(even)` run 1 µs/pass | Class-only run 2 µs/pass | `:nth-last-child(even)` run 2 µs/pass | Reverse-ordinal bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 196 | 19.833 | 21.649 | 19.557 | 21.232 | 524 |
| 512 | 1,540 | 151.545 | 167.003 | 151.324 | 164.794 | 4,108 |
| 2,048 | 6,148 | 606.102 | 678.201 | 606.200 | 678.809 | 16,396 |

The measured reverse-ordinal pass is about 8.5–12% slower on this synthetic workload, including
the two-pass index build. The class-only case does not allocate the map. This is one host and
fixture, not a broad page estimate.

The same runs measured both positional maps together:

| Parent count | Class-only run 1 µs/pass | Both predicates run 1 µs/pass | Class-only run 2 µs/pass | Both predicates run 2 µs/pass | Two-map bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 19.833 | 23.226 | 19.557 | 23.333 | 1,048 |
| 512 | 151.545 | 178.193 | 151.324 | 177.589 | 8,216 |
| 2,048 | 606.102 | 727.194 | 606.200 | 730.410 | 32,792 |

The combined pass is about 17–20.5% slower on this fixture. At the full document node cap, the two
ordinal vectors add at most 256 KiB. Together with the previous-element vector and last-child
bitset, the current six selector-position indices add at most 776 KiB of vector/bitset payload on
the measured target; the of-type tag-count map, allocator metadata and vector spare capacity are excluded.

## Selectors Level 3 of-type matching

`:first-of-type`, `:last-of-type`, `:only-of-type`, `:nth-of-type()` and `:nth-last-of-type()` use
one-based positions among siblings whose tag names compare ASCII-case-insensitively. Forward and
reverse `u16` ordinal vectors are built lazily and independently for one style pass. A borrowed-key
hash map holds sibling-tag counts while building the indices; the map is cleared and reused for each
parent. Its capacity is bounded by the greatest number of distinct element tag names among one
parent's children and the map's table allocation is not included in the vector payload below.

The benchmark generates one parent with repeated `span`, `i`, `span`, `em` groups. Every `span` is a
`.target`; each case runs 64 style passes per sample and reports the median of nine samples. Two
consecutive runs used `CARGO_NET_OFFLINE=true cargo +1.87.0 bench --locked -p acro-style --bench
style_matching -- --of-type-only` on macOS 14.7.1 arm64:

| Sibling groups | Elements | Class-only run 1 / 2 µs/pass | `:nth-of-type(odd)` run 1 / 2 µs/pass | `:nth-last-of-type(even)` run 1 / 2 µs/pass | Both directions run 1 / 2 µs/pass | Added ordinal-vector bytes, one / both |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 261 | 29.498 / 29.260 | 35.642 / 35.548 | 40.527 / 40.237 | 46.542 / 46.530 | 782 / 1,564 |
| 512 | 2,053 | 227.039 / 227.066 | 273.953 / 273.176 | 309.523 / 310.917 | 356.600 / 357.361 | 6,158 / 12,316 |
| 2,048 | 8,197 | 1,027.779 / 1,030.050 | 1,213.859 / 1,216.662 | 1,352.215 / 1,372.618 | 1,545.756 / 1,565.147 | 24,590 / 49,180 |

Forward matching measured 18–22% added time, reverse matching 31–38%, and both directions 51–59%
over the class-only control on these trees. These runs establish cost for this synthetic fixture,
not real-page latency or a performance threshold. At the 65,536-node cap, one `u16` ordinal vector
adds at most 128 KiB and both add at most 256 KiB.

## Empty pseudo-class matching cost

This fixture compares `.target` and `.target:empty` on one target per parent. The first variant has
no children; the second has one non-empty text child. Each sample runs 64 style passes, each row is
the median of nine samples, and two executions were recorded on macOS 14.7.1 arm64 with Rust
1.87.0. Matching scans direct children and stops at the first element or non-empty text child; it
adds no per-pass storage.

| Parent count | Elements | Empty class run 1 µs/pass | Empty pseudo run 1 µs/pass | Empty class run 2 µs/pass | Empty pseudo run 2 µs/pass |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 132 | 12.333 | 12.349 | 12.293 | 11.917 |
| 512 | 1,028 | 89.324 | 89.508 | 88.301 | 88.275 |
| 2,048 | 4,100 | 354.640 | 353.019 | 353.197 | 354.479 |

The non-empty-text targets produced these observations:

| Parent count | Elements | Text class run 1 µs/pass | Rejected empty pseudo run 1 µs/pass | Text class run 2 µs/pass | Rejected empty pseudo run 2 µs/pass |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 132 | 14.850 | 14.432 | 15.360 | 14.929 |
| 512 | 1,028 | 112.609 | 110.089 | 113.825 | 109.448 |
| 2,048 | 4,100 | 450.466 | 440.732 | 450.441 | 438.453 |

The runs show no consistent timing delta above measurement variation and do not establish broad
page performance. The matcher adds no scratch bytes or retained document state.

## Verification and limits

- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-engine` — 88 style tests and 26 engine tests passed, including empty-pseudo parsing, matching, specificity, indexed candidates, atomic group rejection and rendered box paint.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 bench --locked -p acro-style --bench style_matching` — two current executions measured nth-child, nth-last-child, both position predicates together, empty and non-empty `:empty` targets, first/last-child, adjacent-sibling and general selector workloads; one detached run at `eeca08c` provided the earlier class-only baseline.
- The full workspace local gate, render smoke and formatting check are recorded in the branch's agent handover.
- The strict CSS lexical scanner result for `selector-empty.html` is recorded with this slice; it is a lexical sanity check, not a selector grammar oracle. The strict scanner was not run on the nth-child fixtures.
- The earlier `:empty` slice did not claim native pixels or input. The later attribute-selector slice ran the native render smoke below, which verifies renderer pixels only, not live interaction.
- Hosted CI remains prohibited by the repository contract.

## Attribute selector matching

Attribute selector matching supports presence, exact value, whitespace-token (`~=`), language
prefix (`|=`), prefix (`^=`), suffix (`$=`) and substring (`*=`) operations. Values are exact by
default; the Selectors Level 4 `i` and `s` flags opt into ASCII-insensitive and explicitly sensitive
matching. HTML attribute names compare ASCII-insensitively. CSS escapes and namespaces are rejected;
the HTML enumerated-attribute default case rules are not yet modeled. Attribute names and unquoted
values are limited to ASCII letters, digits, underscores and hyphens. Quoted UTF-8 values are
supported, while unescaped line feed, carriage return and form feed are rejected. Quoted selector
values keep commas, braces and comment markers intact during stylesheet comment removal, list
splitting and rule boundary discovery. The strict lexical scanner on CSS extracted from `selector-attributes.html`
reported `lexical_status=OK`, `grammar_status=UNKNOWN`, 435 bytes, 33 nonempty tokens, 11 opening
braces, maximum depth 1, and balanced delimiters. The Rust parser and tests remain the grammar
oracle.

The benchmark uses one `.target` class rule or one attribute prefix rule over identical trees with
64, 512 or 2,048 parents and one matching candidate per parent. The attribute-miss variant checks a
prefix that matches no candidate. Each result is the median of nine samples; each sample runs up to
64 full style passes. Two runs were recorded on macOS 14.7.1 arm64 with Rust 1.87.0. A style pass
includes stylesheet parsing, selector matching and cascade. No per-pass selector scratch is added,
but parsing attribute selectors allocates their owned selector records.

| Parent count | Elements | Class-only run 1 µs/pass | Attribute hit run 1 µs/pass | Attribute miss run 1 µs/pass | Class-only run 2 µs/pass | Attribute hit run 2 µs/pass | Attribute miss run 2 µs/pass |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 132 | 12.501 | 13.245 | 12.175 | 12.563 | 13.405 | 12.191 |
| 512 | 1,028 | 90.252 | 95.569 | 91.242 | 91.794 | 96.294 | 89.031 |
| 2,048 | 4,100 | 358.376 | 374.951 | 357.188 | 358.231 | 377.417 | 356.775 |

The hit path was about 4.6–6.7% slower than the class-only path in this synthetic workload. Miss-path
results stayed within run-to-run variation. These measurements do not establish real-page latency,
allocator totals or a general performance bound.


## Negation pseudo-class matching

Selectors Level 3 `:not()` accepts one simple-selector argument. This implementation supports type,
universal, class, ID, attribute and already-supported structural pseudo-class arguments. The argument
must contain exactly one simple selector: compounds, selector lists, combinators, nested `:not()` and
pseudo-elements are rejected. `:not()` contributes the argument's specificity and no additional
pseudo-class point. `:not()` itself adds no DOM field or pass-scoped storage; positional arguments use the existing
lazy sibling-position indices. Parsing owns a boxed argument slice with compact simple-selector records. Rightmost indexing uses positive type/class/ID keys only, so a selector with
no positive key stays in the universal bucket. See [Selectors Level 3, §6.6.7](https://www.w3.org/TR/2011/REC-css3-selectors-20110929/#negation).

The benchmark compares `.target` with `.target:not(.disabled)` on identical parent/target trees at
64, 512 and 2,048 parents. The hit case gives all targets class `target`; the miss case gives all
targets class `target disabled`. Each row is the median of nine samples, each sample runs up to 64
complete style passes, and the reported times include stylesheet parsing, candidate indexing,
matching and cascade. Two runs on macOS 14.7.1 arm64 with Rust 1.87.0 measured:

| Parent count | Elements | Class-only run 1 µs/pass | Negation hit run 1 µs/pass | Negation miss run 1 µs/pass | Class-only run 2 µs/pass | Negation hit run 2 µs/pass | Negation miss run 2 µs/pass |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 132 | 12.301 | 12.734 | 13.154 | 12.585 | 12.740 | 13.264 |
| 512 | 1,028 | 90.589 | 93.616 | 97.911 | 90.574 | 94.068 | 98.355 |
| 2,048 | 4,100 | 356.977 | 370.442 | 381.795 | 356.823 | 369.555 | 383.538 |

The hit path was about 1–4% slower and the miss path about 5–9% slower in this synthetic workload.
Parsing owns compact selector argument records; matching adds no scratch for class arguments. These measurements
do not establish real-page latency, allocator totals or a general performance bound. Structural
arguments can use the existing lazily built sibling-position scratch, which this class-only benchmark
does not measure.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-engine` passed 94 style tests and 28 engine tests. The engine fixture verifies that a negation match and its argument-derived specificity affect rendered text colors. The benchmark ran twice using `CARGO_NET_OFFLINE=true cargo +1.87.0 bench --locked -p acro-style --bench style_matching`.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-engine` passed 92 style tests and 27 engine tests. `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, `./scripts/render-smoke.sh` and `./scripts/native-render-smoke.sh` passed; the native smoke matched nine visual baselines and left tracked evidence unchanged. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. No live pointer, keyboard, scroll or selection result is established by this slice.


## `:only-child` structural matching

Selectors Level 3 `:only-child` represents an element that has a parent element and whose parent has no other element children. It has pseudo-class specificity, lower than the equivalent `:first-child:last-child` pair, and ignores non-element siblings. Since Acrolium's root element has a `Document` parent, it does not match `:only-child`. See [Selectors Level 3 §6.6.5.10](https://www.w3.org/TR/2011/REC-css3-selectors-20110929/#only-child).

The parser accepts the case-insensitive `:only-child` spelling in compounds and as the single argument to the supported `:not()` form. Repeated occurrences each contribute specificity. Matching checks the element parent, then reuses the existing lazy previous-element-sibling index and last-element-child bitset. It adds no per-element field or additional scratch. A pure `:only-child` selector stays in the universal candidate bucket; positive type/class/ID keys continue to select narrower buckets.

The benchmark compares `.target` and `.target:only-child` over single-child and multiple-child parent trees at 64, 512 and 2,048 parents. Each sample runs up to 64 full style passes and reports the median of nine samples. A pass includes stylesheet parsing, candidate indexing, matching and cascade. Two runs on macOS 14.7.1 arm64 with Rust 1.87.0 measured:

| Parent count | Elements (single / multiple) | Single-child class-only runs 1/2 µs/pass | Hit runs 1/2 µs/pass | Multiple-child class-only runs 1/2 µs/pass | Miss runs 1/2 µs/pass |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 132 / 196 | 12.551 / 12.059 | 13.758 / 13.409 | 17.592 / 16.879 | 18.379 / 18.375 |
| 512 | 1,028 / 1,540 | 90.575 / 91.621 | 100.347 / 101.972 | 130.158 / 129.185 | 140.178 / 139.692 |
| 2,048 | 4,100 / 6,148 | 358.462 / 357.160 | 397.278 / 396.574 | 521.057 / 517.883 | 556.135 / 550.145 |

On these synthetic trees, hit paths added about 9.6–11.3% over the matching single-child class-only control; miss paths added about 4.5–8.9% over the multiple-child class-only control. The miss workload contains one additional element sibling per parent in both compared cases. At 2,048 parents, the hit path lazily used a 16,408-byte previous-sibling map and a 520-byte last-child bitset; the miss path used 24,600 and 776 bytes for its larger tree. These are pass-scoped payload sizes, not total allocator or process memory. The timings include parse/index/cascade work and do not establish real-page latency or a general performance bound.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-engine` passed 95 style tests and 29 engine tests. The tests cover element-parent/root boundaries, text siblings, distinct element sibling types, parser rejection, repeated specificity, use inside `:not()`, universal candidate indexing, specificity order, and rendered text colors. The full local gate, render trace and native pixel smoke are recorded in the current handover; native pixels do not establish live input behavior.

## `:root` structural matching

Selectors Level 3 `:root` matches the root element of the document tree and contributes pseudo-class specificity. In Acrolium's DOM, this is the first element child of the `Document` node, even if text or other non-element children precede it. A later direct element child does not match, and the selector does not require a hard-coded `html` tag. See [Selectors Level 3 §6.6.5.1](https://www.w3.org/TR/2011/REC-css3-selectors-20110929/#root-pseudo).

The case-insensitive `:root` spelling is accepted in compounds and as the single argument to `:not()`. Repeated occurrences each contribute pseudo-class specificity. Matching performs one parent lookup and node-kind check; it adds no DOM field or pass-scoped scratch. A pure `:root` selector remains in the universal candidate bucket, while a positive type, class or ID in the rightmost compound keeps its existing indexed bucket.

The benchmark pairs `.target` with `.target:root, .target` on the same target classes, both when the document root has that class and when only descendants do. It also pairs `*` with `:root, *` so every element receives the same style in both cases while the root predicate is evaluated across the universal bucket. Each value is a median of nine samples over up to 64 style passes. Two macOS 14.7.1 arm64 / Rust 1.87.0 runs measured microseconds per pass:

| Parent count | Elements | Class root control runs 1/2 | Root hit runs 1/2 | Class descendant control runs 1/2 | Root miss runs 1/2 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 132 | 12.154 / 12.171 | 13.970 / 13.988 | 12.578 / 12.165 | 13.958 / 13.935 |
| 512 | 1,028 | 92.231 / 92.385 | 105.474 / 104.626 | 92.299 / 91.987 | 104.150 / 103.996 |
| 2,048 | 4,100 | 360.514 / 361.270 | 410.865 / 408.860 | 359.697 / 358.407 | 408.865 / 410.510 |

| Parent count | Elements | Universal control runs 1/2 | Root plus universal runs 1/2 |
| ---: | ---: | ---: | ---: |
| 64 | 132 | 12.634 / 12.204 | 13.571 / 13.159 |
| 512 | 1,028 | 89.708 / 90.347 | 98.767 / 98.061 |
| 2,048 | 4,100 | 358.011 / 359.723 | 388.781 / 387.857 |

At 2,048 parents, the added class-keyed root selector-list member measured 13.2–14.5% above its class-only control; the added universal root member measured 7.8–8.6% above the universal control. These full-pass comparisons include stylesheet parsing, candidate indexing, matching and cascade. They measure the cost of adding a selector-list member on these synthetic trees, not a standalone latency or real-page bound.

The style tests cover the first element child of `Document`, a later direct element child, non-root matches, preceding text, `:not(:root)`, repeated specificity, invalid pseudo spellings, universal and tag-index candidates, and empty selector scratch. The engine fixture [selector-root.html](../../tests/fixtures/selector-root.html) applies `:root` before a later lower-specificity `html` rule and checks that `body:root` is excluded while `body:not(:root)` reaches rendered text.

**Verification:** `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-engine` passed 97 style tests and 30 engine tests. `CARGO_NET_OFFLINE=true cargo +1.87.0 bench --locked -p acro-style --bench style_matching` was run twice for the measurements above. The full workspace gate and render/native pixel smokes for this source revision are recorded in the current handover.

## Selectors Level 3 `:lang()`

`:lang(C)` follows [Selectors Level 3, §6.6.3](https://www.w3.org/TR/selectors-3/#lang-pseudo) over the nearest HTML `lang` attribute on the element or its ancestors, using the [HTML language inheritance rules](https://html.spec.whatwg.org/multipage/dom.html#the-lang-and-xml:lang-attributes). A present empty value is explicitly unknown and blocks inherited values; `xml:lang`, pragma/default language and protocol language are outside this HTML-only implementation. The identifier `C` may be any supported unescaped CSS 2.1 identifier; it need not be a valid BCP 47 tag. Matching is ASCII case-insensitive, for exact equality or when the value begins with `C` followed immediately by `-`. The selector contributes one pseudo-class specificity point per occurrence and works as the one simple-selector argument to `:not()`.

A pass-local memo stores the nearest language-source `NodeId` for each node reached by a language selector, including a readiness bitset to distinguish a cached “no language” result. It fills each uncached path once, so repeated candidates share ancestor results without retaining data in the DOM or re-scanning a deep chain for every element. On the measured target, the maximum logical payload at the 65,536-node document limit is 256 KiB for the source map plus 8 KiB for the readiness bitset. Allocator metadata and vector spare capacity are excluded.

Correctness coverage includes inherited language, nearest-ancestor override, empty override and descendant inheritance, no language, HTML `xml:lang` exclusion, unknown-code exact matching rules, ASCII case-insensitivity, exact and hyphen-prefix matching, rejection of a non-boundary prefix, class-indexed candidate selection, repeated style passes after `lang` mutation, parser rejection cases, specificity/cascade, negation, and text color reaching an engine paint command. Focused tests were run before implementation and failed because `:lang()` was unsupported; after implementation, all targeted style and engine regressions passed.

The optimized benchmark compares `.target:lang(en)` with `.target` on identical nested target documents, including stylesheet parsing, candidate indexing, matching and cascade. Two optimized runs on macOS 14.7.1 (23H222), Apple M1 Pro arm64, Rust 1.87.0, with nine samples per case measured these medians:

| Targets | Class only (µs/pass) | Class + `:lang()` (µs/pass) | Added time | Language scratch payload |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 15.309 / 15.294 | 16.484 / 16.486 | 7.7–7.8% | 828 bytes |
| 512 | 116.956 / 115.671 | 124.626 / 122.943 | 6.3–6.6% | 6,372 bytes |
| 2,048 | 459.664 / 461.990 | 492.363 / 492.495 | 6.6–7.1% | 25,380 bytes |

These are full style-pass synthetic measurements, not isolated selector latency, allocation counts, RSS, or representative-site bounds. No speed improvement is claimed; the observation records the cost of language matching and its temporary state.

## Selectors active state

`:active` matches the explicit element target and its element ancestors. Ancestor propagation follows
the Selectors Level 4 flat-tree rule; Selectors Level 3 leaves parent behavior undefined ([Selectors
Level 3](https://www.w3.org/TR/selectors-3/#useraction-pseudos), [Selectors Level
4](https://www.w3.org/TR/selectors/#active-pseudo)). The style pass builds an ancestor bitset lazily
only when an active selector is evaluated. At the 65,536-node document limit, the bitset has at most
8 KiB of logical payload; allocator metadata and vector spare capacity are excluded. No active state
is retained in the DOM. The interactive demo captures primary pointer-down before the active-style rerender and preserves its same-document gesture state; text and image anchors are retagged only when their original target survives, preventing reflow from redirecting the initial press. It clears active state on release, pointer leave,
window deactivation and full scene replacement; deterministic model tests cover those transitions. Parser specificity, negation, target-and-ancestor matching and a rendered text command are
covered by deterministic style and engine tests. The opt-in synthetic benchmark compares full style
passes on identical sibling fixtures with a shared `.target` rule and an extra conditional color
rule: the control uses an absent `.placeholder:active` class, while the measured case uses
`.target:active`. It does not represent isolated selector latency or real-page performance.

Two optimized runs on macOS 14.7.1 / Apple M1 Pro arm64 / Rust 1.87.0 measured 11.933–11.943 µs
versus 12.445–12.803 µs per pass for 64 targets, 81.421–85.248 µs versus 85.796–87.911 µs for
512 targets, and 321.359–327.503 µs versus 337.424–347.533 µs for 2,048 targets (control versus
`:active`). The observed added full-pass time was 4.2–7.3%, 3.1–5.4% and 5.0–6.1% respectively.
The active bitset's logical payload was 24, 136 and 520 bytes for those fixtures. These two-run
synthetic observations establish neither real-page latency nor a general performance guarantee;
allocator metadata and vector spare capacity are excluded.

## Selectors Level 3 link state

The selector parser accepts `:link` and `:visited` in compounds and as the existing single-simple-selector `:not()` argument. Each occurrence contributes one pseudo-class specificity point. The matching subset follows the privacy-permitted all-unvisited behavior in [Selectors Level 3 §6.6.1.1](https://www.w3.org/TR/2011/REC-css3-selectors-20110929/#link): `:link` matches an HTML `<a>` element when an `href` attribute is present, even when its value is empty, and `:visited` matches no element because this runtime has no visit-history state. Other hyperlink element types remain unsupported.

Style tests cover case-insensitive parsing, specificity, negation, empty `href`, non-anchor exclusion, `:visited` not overriding `:link`, and the cascade against a class selector. An engine test verifies the selected link color reaches the rendered text command. Matching adds no pass-local storage or retained document state. The tests establish this bounded state contract, not persistent browser history or full CSS3 conformance.

## Enabled and disabled control state

The [HTML Standard's `:enabled` definition](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-enabled) and [`:disabled` definition](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-disabled) cover `button`, `input`, `select`, `textarea`, `fieldset`, `optgroup` and `option`. Acrolium recognizes those seven HTML tag names case-insensitively. The pseudo-classes do not match other elements. Form-associated custom elements are not implemented.

The `disabled` attribute is treated as a boolean by presence, regardless of its value. Button, input, select, textarea and fieldset state includes disabled-fieldset ancestry, except through the first `legend` element child of that fieldset. Optgroups are disabled by their own attribute or their nearest ancestor select. Options are disabled by their own attribute, a disabled nearest ancestor select, or the nearest ancestor optgroup's `disabled` attribute. These rules follow the [HTML Standard's selector definitions](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-enabled), [disabled form-control algorithms](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#attr-fe-disabled) and [option element rules](https://html.spec.whatwg.org/multipage/form-elements.html#the-option-element). This does not add control activation, form submission, validation, focusability policy or mutable checked/selected state.

The parser accepts ASCII-case-insensitive `:enabled` and `:disabled` in compounds and as the existing one-simple-selector `:not()` argument. Each occurrence contributes one pseudo-class specificity point. Selective indexing continues to use the rightmost positive tag/class/id, with a control's tag providing the key for state-only selectors. A lazy, pass-local traversal derives three bitsets for disabled-fieldset, nearest-disabled-select and nearest-disabled-optgroup ancestry. Their logical payload is `3 × ceil(document.len()/64) × 8` bytes, at most 24 KiB at the 65,536-node limit. Its explicit node-ID stack contains at most one entry per document node, at most 256 KiB of logical entries with current 32-bit IDs. Both are discarded with selector scratch; allocator metadata and vector spare capacity are excluded.

Tests cover each eligible element, non-control exclusion, boolean attribute presence, disabled-fieldset propagation and nested first-legend behavior, nearest-select and nearest-optgroup inheritance (including malformed nested-control trees), `:not()`, specificity, selective candidates, lazy state construction and disabled color reaching an engine text draw command. These deterministic CPU tests establish this subset, not full HTML form behavior or full CSS conformance. No latency or allocator benchmark is recorded.

## Required control state

The CSS3 UI optionality pseudo-class [`:required`](https://www.w3.org/TR/selectors-4/#opt-pseudos) is mapped to HTML control applicability by the [HTML Standard](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-required). It matches `select` and `textarea` elements with a `required` attribute, and `input` elements whose type state allows that attribute. Hidden, range, color, submit, image, reset and button input states exclude it; missing and invalid `type` values use the text state. A present attribute counts regardless of its value, and names are matched ASCII-case-insensitively.

The parser accepts `:required` in selector compounds and in the existing one-simple-selector `:not()` form. Each occurrence contributes one pseudo-class specificity point. Matching checks the current element attributes directly; it adds no style-pass scratch or retained DOM state. Selective indexing continues to use the rightmost positive tag/class/id, so `input:required` can use the input tag bucket.

The complementary [`:optional`](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-optional) predicate matches supported inputs only when the `required` attribute applies to their type and is absent. A `select` or `textarea` matches when it lacks the attribute. Inputs whose type excludes `required` match neither pseudo-class. The same default-type, case-insensitive attribute and direct-matching rules apply.

Tests cover applicable and excluded input states, absent and invalid `type`, boolean attribute presence, `select`/`textarea`, type changes, `:not()`, specificity, selective candidates and engine fixtures that paint adjacent label text. These predicates do not implement constraint validation, form submission, form ownership or a required JavaScript property. The benchmarks below characterize synthetic style-pass workloads.

The optimized `style_matching --required-only` benchmark compares `input` with `input:required` over the same documents, with every input marked required. It parses each DOM before timing and reports each run's median of nine samples, with 64 style passes per sample. The values below are the median of three serial benchmark-process medians on macOS 14.7.1 arm64 with Rust 1.87.0:

| Inputs | Elements | `input` µs/pass | `input:required` µs/pass | Added synthetic time |
| ---: | ---: | ---: | ---: | ---: |
| 128 | 133 | 18.973 | 19.908 | 4.9% |
| 512 | 517 | 73.270 | 76.579 | 4.5% |
| 2,048 | 2,053 | 288.872 | 300.231 | 3.9% |
| 4,096 | 4,101 | 571.829 | 602.223 | 5.3% |

Each style pass includes stylesheet extraction, selector parsing/indexing, matching and cascade. The benchmark excludes DOM parsing, layout/paint, allocator calls, RSS and real-page behavior. These synthetic measurements characterize the added predicate on this fixture and do not establish a general page-performance bound.

### Optional selector pass-time observation

The optimized `style_matching --optional-only` benchmark compares `input` with `input:optional` over the same documents, where no input has a `required` attribute. It uses the same nine-sample median per process and 64 style passes per sample; values below are the median of three serial benchmark-process medians on macOS 14.7.1 arm64 with Rust 1.87.0:

| Inputs | Elements | `input` µs/pass | `input:optional` µs/pass | Added synthetic time |
| ---: | ---: | ---: | ---: | ---: |
| 128 | 133 | 18.827 | 19.365 | 2.9% |
| 512 | 517 | 73.621 | 74.652 | 1.4% |
| 2,048 | 2,053 | 283.792 | 293.134 | 3.3% |
| 4,096 | 4,101 | 569.566 | 585.273 | 2.8% |

As with the required-selector comparison, each pass includes stylesheet extraction, selector parsing/indexing, matching and cascade, and excludes DOM parsing, layout/paint, allocator calls, RSS and real-page behavior. These values characterize only this synthetic fixture.

## Text-input mutability

Selectors Level 4 [`:read-write`](https://www.w3.org/TR/selectors-4/#rw-pseudos) applies to Acrolium's bounded mutable input state: `<input>` whose effective type is text, or `<textarea>`, when it has no `readonly` attribute and no direct or disabled-fieldset disabled state. The first `legend` element child and its descendants remain enabled for this predicate. An absent or invalid input `type` uses the text state; recognized non-text input states are outside the mutable subset. `:read-only` is the complement for current document elements, including disabled controls and unsupported editing hosts. Attribute names and type values compare ASCII-case-insensitively, and `readonly` is boolean by presence. The definitions are bounded against the [HTML Standard](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-read-write); content-editing behavior is not implemented.

The parser accepts both pseudo-classes in compounds and in the existing one-simple-selector `:not()` form. Each occurrence contributes one pseudo-class specificity point. Selective indexing continues to use the rightmost positive tag/class/id. `:read-write` checks effective text-input mutability through the same lazy disabled-fieldset ancestry scratch as `:enabled`; `:read-only` complements that result. The three bitsets have a logical payload of `3 × ceil(document.len()/64) × 8` bytes (at most 24 KiB at 65,536 nodes), and the explicit `NodeId` traversal stack is at most 256 KiB on the measured target. Both are pass-local; the new predicate adds no DOM sidecar or retained cache.

Style tests cover parser case handling, applicability, disabled and read-only inputs, first-legend descendants, non-input elements, `:not()`, specificity, selective candidates and engine paint reaching adjacent label text. Browser tests cover user text commit and Backspace/Delete suppression without edit events, retained keydown/caret/selection behavior, and script `.value` assignment on a read-only input. These tests establish the bounded fixture behavior, not full CSS or HTML editability conformance.

The optimized `style_matching --mutability-only` benchmark compares `input` with `input:read-write` over identical documents in which every input is editable. Each process reports the median of nine samples with 64 style passes per sample; the table records the median of three serial process medians on macOS 14.7.1 arm64, Apple M1 Pro, Rust 1.95.0:

| Inputs | Elements | `input` µs/pass | `input:read-write` µs/pass | Added synthetic time |
| ---: | ---: | ---: | ---: | ---: |
| 128 | 133 | 18.134 | 20.924 | 15.4% |
| 512 | 517 | 70.701 | 79.246 | 12.1% |
| 2,048 | 2,053 | 276.049 | 310.149 | 12.4% |
| 4,096 | 4,101 | 548.133 | 616.779 | 12.5% |

Each pass includes stylesheet extraction, selector parsing/indexing, matching and cascade. The benchmark excludes DOM parsing, layout/paint, allocator calls, RSS and real-page behavior; one 2,048-input baseline process had a high outlier, and the reported median uses the three process medians. These results characterize only the synthetic editable-input fixture and do not establish a general page-performance bound.

## Checked control state

[Selectors Level 3](https://www.w3.org/TR/2011/REC-css3-selectors-20110929/#checked) defines `:checked` for checked checkboxes, checked radio buttons and selected `option` elements. The [HTML Standard](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-checked) defines those matches in terms of checkedness and selectedness state. Checkbox/radio inputs use live DOM checkedness: before interaction it reflects the `checked` boolean attribute when the first `type` attribute identifies `checkbox` or `radio`; attribute values are ignored. Fixture checkbox clicks toggle checkedness; checking a named radio clears checked peers in the same tree with the same resolved form owner. Without a `form` attribute, the nearest ancestor form owns the radio. A connected explicit reference resolves the first exact-ID match in tree order when it is a form; an empty, unresolved or wrong-kind reference has no owner and does not fall back to an ancestor. A disconnected explicit radio uses its nearest ancestor form. Both checkbox and radio interactions keep the content attribute unchanged. Clean option selectedness is derived in lazy style-pass scratch. The [HTML select algorithms](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element) keep only the last explicitly selected option in a single-select; with none explicit, a select whose display size is 1 selects the first enabled option. Multiple selects preserve all explicitly selected options and do not get an implicit default. Supported single-select lists then use live document-owned selectedness after a property write or user selection. A present invalid `size` falls back to the default display size; `size=0` and values greater than 1 do not get an implicit default.

The option-list traversal follows the HTML list boundary rules: it stops at nested selects, `hr`, datalist and option descendants, and nested optgroup subtrees. It also treats direct disabled options and options under disabled optgroups as ineligible for the implicit first-enabled default; a disabled select alone does not disable that option for this algorithm, consistent with the [HTML option disabled definition](https://html.spec.whatwg.org/multipage/form-elements.html#the-option-element). Options outside a select's option list retain their initial `selected` attribute state. This option calculation changes no DOM state and is recomputed on each style pass. Live input checkedness uses a separate compact document sidecar and is cloned with snapshots. The fixture runner pre-activates checkbox and radio controls before click listeners and restores checkedness when the click outcome is canceled. The trusted-fixture bridge exposes `input.checked` for checkbox and radio wrappers over the same dirty state. Connected explicit radio owners and normalization after checked, name, type, ID, form-reference and tree-order changes use the DOM's shared group key; this style and radio-state slice does not implement submission or reset defaults. User option interaction is limited to the trusted single-select listbox subset described in [listbox interaction evidence](select-listbox-interaction.md). The parser accepts `:checked` and `:indeterminate` in compounds and as single-simple-selector `:not()` arguments. Each pseudo-class occurrence contributes one specificity point; an explicit `option` or `input` type remains a selective-index key.

Tests cover case-insensitive names and type values, input type exclusion, boolean attribute presence, live checkbox and explicit-owner radio selection with unchanged content attributes, single/multiple selections, default and explicit selection, disabled-option/group rules, display-size behavior, options outside select lists, malformed nested option trees, `:not()`, specificity, selective rule candidates and engine paint for toggled adjacent labels and option text. The separate [indeterminate style evidence](style-indeterminate.md) covers checkbox/radio/progress pseudo-state and paint propagation. Worker/demo tests cover click pre-activation, snapshot propagation, pointer and Space activation routing, and visible checked paint. Physical native input and full form behavior remain unverified.

The lazy option bitset uses `ceil(document.len()/64) * 8` bytes, at most 8 KiB at the 65,536-node document limit. Its explicit option-list stack is bounded by document depth and stores `(NodeId, bool, bool)` entries; the measured entry size is 8 bytes, giving a 512 KiB logical upper bound at that node limit. Both are pass-local. Allocator metadata, spare vector capacity and total style-pass memory are excluded.

Live checkbox/radio checkedness uses a compact two-bit-per-node `Document` sidecar, allocated only on the first checkable activation or checked-property write. Its logical state payload is `ceil(document.len()/4)` bytes, at most 16 KiB at the 65,536-node limit. The first click or property write zero-initializes the current document-sized payload; later toggles or writes update one packed entry. Snapshot cloning includes the sidecar. This logical bound excludes allocator metadata and vector spare capacity. Radio group setter timings and index capacity are recorded in [radio interaction evidence](radio-control-interaction.md).

The `style_matching --checked-only` synthetic benchmark compares `option` with `option:checked` over 64, 512, 2,048 and 4,096 options in implicit-default, explicit-selected and no-selection trees. Two optimized runs on macOS 14.7.1 arm64, Apple M1 Pro, Rust 1.87.0 measured 4.3–6.1% additional style-pass time for the checked selector over the 512–4,096-option cases. At 4,096 options, plain `option` measured 606.055–609.497 µs/pass and `option:checked` measured 640.406–642.706 µs/pass across the three states and two runs. At 4,096 options the scratch formulas reported 1,032 bitset bytes and a 65,592-byte stack upper bound for the 8,199-node document. This synthetic style-only comparison does not include layout/paint, allocator calls, RSS or real-page behavior.
