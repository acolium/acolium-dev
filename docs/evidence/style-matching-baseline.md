# Author-rule matching crossover

## Method

`crates/acro-style/benches/style_matching.rs` generates one compound class rule per bucket and
documents with 128–4,096 `div` elements. It also covers dense universal/tag sheets, a text-heavy
document, and selector-list candidates with overlapping buckets. It times the public
`compute_styles` path in the optimized Cargo bench profile. Parsing the HTML document is outside the
timer; stylesheet extraction and parsing, style matching/cascade, and style output are inside it.
Each sample repeats until it covers about one million rule/element pairs, uses nine samples, and
reports the median time per style pass. The expanded CSV reports actual element/text counts and the
legacy `rule_count * Document::len()` estimate separately.

The before run used a temporary detached worktree at commit `d460ab1` on an Apple M1 Pro, arm64,
macOS 14.7.1. The after run used the same harness and machine with thresholded buckets. Values are
single-run observations, not performance thresholds.

## Sparse class-rule results

| Rules × elements | Estimated checks | Before (µs) | After (µs) | Change |
| --- | ---: | ---: | ---: | ---: |
| 16 × 128 | 2,112 | 36.899 | 38.112 | +3.3% |
| 16 × 512 | 8,256 | 127.783 | 132.897 | +4.0% |
| 16 × 2,048 | 32,832 | 494.587 | 507.732 | +2.7% |
| 16 × 4,096 | 65,600 | 981.589 | 365.672 | −62.7% |
| 64 × 128 | 8,448 | 126.006 | 125.067 | −0.7% |
| 64 × 512 | 33,024 | 420.201 | 429.072 | +2.1% |
| 64 × 2,048 | 131,328 | 1,608.804 | 218.012 | −86.4% |
| 64 × 4,096 | 262,400 | 3,179.792 | 382.028 | −88.0% |
| 256 × 128 | 33,792 | 491.580 | 473.828 | −3.6% |
| 256 × 512 | 132,096 | 1,779.619 | 171.387 | −90.4% |
| 256 × 2,048 | 525,312 | 6,506.666 | 317.792 | −95.1% |
| 256 × 4,096 | 1,049,600 | 12,304.208 | 518.291 | −95.8% |
| 512 × 128 | 67,584 | 972.860 | 272.958 | −71.9% |
| 512 × 512 | 264,192 | 3,551.403 | 312.042 | −91.2% |
| 512 × 2,048 | 1,050,624 | 13,335.333 | 443.250 | −96.7% |
| 512 × 4,096 | 2,099,200 | 25,545.500 | 634.334 | −97.5% |

These results support the 65,536 estimated rule-by-node threshold: smaller measured cases remain on
the scan path, while the first measured case above the threshold improves from about 0.98 ms to
0.37 ms. Sparse workloads with larger rule and element counts improve more as direct-scan work
grows.

Dense checks were also run with 512 universal rules and 512 `div` rules over 4,096 elements. The
before/after medians were 21.056/19.969 ms and 26.261/26.729 ms, respectively. These results show
no sparse-bucket speedup for dense selectors; universal-heavy or single-bucket sheets stay on the
direct scan path. Their single-run differences are small enough that no timing claim is made.

## Stage 1 follow-up — activation and temporary index behavior

The follow-up used the same Apple M1 Pro, arm64, macOS 14.7.1 and optimized Cargo bench profile.
Both runs used the expanded harness in `crates/acro-style/benches/style_matching.rs`, with parsing
outside the timer and nine-sample medians. The before run was on merged `main` at `8cbeb3c`, before
the activation/index changes below. The after run was on the follow-up branch. These are single-run
observations rather than timing thresholds.

The activation threshold remains 65,536 rule-by-element pairs. The estimator now counts element
nodes during the existing stylesheet traversal, so it does not visit the DOM a second time. The
threshold was not retuned: the sparse matrix retains its prior crossover behavior, while the
text-heavy case below no longer builds an index based on text nodes that never receive selectors.

### Sparse class matrix

| Rules × elements | Actual selector checks | Before (µs) | After (µs) |
| --- | ---: | ---: | ---: |
| 16 × 132 | 2,112 | 39.706 | 39.848 |
| 16 × 516 | 8,256 | 137.248 | 137.704 |
| 16 × 2,052 | 32,832 | 532.087 | 530.182 |
| 16 × 4,100 | 65,600 | 366.253 | 375.956 |
| 64 × 132 | 8,448 | 130.196 | 130.907 |
| 64 × 516 | 33,024 | 446.400 | 448.117 |
| 64 × 2,052 | 131,328 | 206.012 | 212.071 |
| 64 × 4,100 | 262,400 | 377.208 | 390.278 |
| 256 × 132 | 33,792 | 477.371 | 484.033 |
| 256 × 516 | 132,096 | 169.244 | 170.137 |
| 256 × 2,052 | 525,312 | 314.542 | 316.750 |
| 256 × 4,100 | 1,049,600 | 510.583 | 510.542 |
| 512 × 132 | 67,584 | 275.083 | 265.946 |
| 512 × 516 | 264,192 | 304.069 | 296.667 |
| 512 × 2,052 | 1,050,624 | 458.709 | 443.792 |
| 512 × 4,100 | 2,099,200 | 650.625 | 633.708 |

No material sparse-matrix shift supports changing the threshold. Small cases remain scan-bound; the
cases above the threshold continue to use selective buckets. The 16-rule, 4,100-element case is
near the crossover and varied from 366 to 376 µs in this pair of observations.

### Text-heavy, dense, and duplicate-candidate cases

| Pattern | Rules | Elements | Text nodes | Actual checks | Old node-count estimate | Before (µs) | After (µs) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Text-heavy | 512 | 5 | 257 | 2,560 | 134,656 | 267.364 | 216.631 |
| Universal | 512 | 4,100 | 1 | 2,099,200 | 2,100,224 | 20,336.708 | 20,477.125 |
| Tag | 512 | 4,100 | 1 | 2,099,200 | 2,100,224 | 25,385.375 | 25,665.791 |
| Duplicate candidates | 512 | 134 | 1 | 68,608 | 69,632 | 55,493.042 | 20,653.318 |

The text-heavy fixture has only five elements but 257 text nodes. The old `rules × document.len()`
estimate crossed the threshold at 134,656; the actual selector work is 2,560 pairs and remains on
the scan path. The duplicate-candidate fixture uses selector lists whose id, tag, and many class
buckets repeatedly yield the same 200 rule IDs. Deduplicating when the raw candidate count reaches
the density cap avoids the prior full-scan fallback and improves this fixture's median. Its class
token volume still makes it much slower than sparse class workloads, so this is not a general
selector-list performance claim.

## Memory and correctness boundary

The index is created only for one style computation and dropped before `compute_styles` returns.
It stores one `usize` rule reference for each parsed selector and borrows distinct bucket keys from
the rules; its space remains linear in selector count plus hash-table and vector overhead. No global
or per-document index cache is retained. For a selective index, each bucket is below half the rule
count; the candidate merge buffer's logical length stays below one rule count before deduplication
or fallback. `Vec` capacity, hash-table nodes, bucket vectors, allocator bytes and peak resident
memory were not measured. `xcrun xctrace list templates` could not find the `xctrace` utility, and
`/usr/bin/time -l true` was denied with `sysctl kern.clockrate: Operation not permitted`; process
RSS is not used as a substitute for allocator accounting.

Candidate rule IDs are deduplicated and ordered before matching. Every candidate rule still checks
all selectors to take the highest matching specificity, and declarations retain source and
declaration order. Tests cover compound and selector-list buckets, overlapping selector-list
candidates, universal rules, case-insensitive tag matching, dense fallback and the large-corpus
cascade result.

Verification performed:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching
```

The style crate passed all 22 unit tests after Stage 1. The complete benchmark output is
reproducible with the harness; no memory or allocator threshold is inferred from these timing
observations.
