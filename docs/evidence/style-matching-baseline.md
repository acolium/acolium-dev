# Author-rule matching crossover

## Method

`crates/acro-style/benches/style_matching.rs` generates one compound class rule per bucket and
documents with 128–4,096 `div` elements. It times the public `compute_styles` path in the optimized
Cargo bench profile. Parsing the HTML document is outside the timer; stylesheet extraction and
parsing, style matching/cascade, and style output are inside it. Each sample repeats until it
covers about one million estimated rule/element checks, uses nine samples, and reports the median
time per style pass. Four wrapper/style elements are included in the reported check count.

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
| 64 × 4,096 | 262,272 | 3,179.792 | 382.028 | −88.0% |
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

## Memory and correctness boundary

The index is created only for one style computation and dropped before `compute_styles` returns.
It stores one `usize` rule reference for each parsed selector plus cloned distinct bucket keys; its
space is linear in selector count and selector-key bytes. No global or per-document index cache is
retained. Reusable candidate IDs are bounded by the candidate-density check and are cleared before
the scan fallback. The unit test counts the bucket entries and confirms one reference per selector.
Allocator bytes and peak resident memory were not measured.

Candidate rule IDs are deduplicated and ordered before matching. Every candidate rule still checks
all selectors to take the highest matching specificity, and declarations retain source and
declaration order. Tests cover compound and selector-list buckets, universal rules, case-insensitive
tag matching, dense fallback and the large-corpus cascade result.

Verification performed:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo bench -p acro-style --bench style_matching
```

The crate passed all 20 unit tests. The complete benchmark output is reproducible with the harness;
no memory or allocator threshold is inferred from these timing observations.
