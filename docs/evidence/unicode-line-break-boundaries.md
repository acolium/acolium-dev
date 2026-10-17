# Unicode line-break boundary contract

`acro-text::line_break_opportunities` exposes permitted and mandatory line-break positions as
UTF-8 byte offsets into the original string. The API is independent of `ShapedRun` boundaries and
does not split, copy or reshape text. `plan_text_lines` is a pure planning helper that consumes
complete shaped-cluster ranges plus their advances, rejecting any opportunity crossed by a
cluster from any supplied run. A crossed mandatory break rejects the input because satisfying it
would require splitting a cluster. It returns logical source ranges; callers must reorder visual
bidi runs within each selected line afterward.

The convenience `plan_text_lines` call allocates sorted-cluster, prefix-width, cluster-boundary
and output vectors. Break opportunities are consumed as a monotonic iterator rather than
collected into a fifth vector. `plan_text_lines_with_scratch` accepts caller-owned reusable
storage; `TextLinePlanScratch::retained_capacity_bytes` reports its Rust vector-buffer capacity,
and `trim_to_fit` drops unused capacity. Scratch retains capacity for the largest input until
trimmed or dropped. Neither API is consumed by layout yet.

The implementation uses `unicode-linebreak` 0.1.5, whose generated property data targets Unicode
15.0. It implements the default Unicode Line Breaking Algorithm described by [Unicode Standard
Annex #14](https://www.unicode.org/reports/tr14/); language-specific tailoring and dictionary
breaking are not provided. The dependency always includes the end-of-text mandatory opportunity.

The planner chooses the last fitting allowed break, honors mandatory breaks even when they
overflow, and reports overflow when no allowed break fits. If a line has no fitting allowed
opportunity, it takes the first legal allowed opportunity to guarantee progress; an unbreakable
Latin token with no internal opportunity remains intact and overflows. Cluster metrics must cover
all source bytes, may overlap across shaping runs, and must have finite non-negative advances.
Leading/trailing Unicode whitespace stays in output source ranges but is excluded from fit width,
matching this renderer's collapsed-whitespace subset without losing source bytes.

Deterministic tests cover CJK wrapping, opening/closing punctuation prohibitions, combining-mark
and emoji ZWJ clusters, a long URL, an unbreakable Latin token, mixed-direction source ordering,
mandatory newlines, repeated narrow breaks, line-edge whitespace, overlapping clusters from
multiple runs, overflow reporting and exact once-only byte-range coverage.

Layout does not consume the planner yet. Wrapping remains whitespace-only, so the planner does not
change selected layout lines or source fragments. Layout now consumes the separate shared-baseline
line-flow contract; its measured native pixel change is recorded in
[inline baseline evidence](inline-baseline-contract.md). Planner source ranges are still tested
before integration with per-line bidi visual ordering.

## Planner benchmark

`crates/acro-text/benches/line_planner.rs` measures synthetic shaped-cluster inputs for Latin
prose, CJK, mixed bidi, combining/emoji clusters, and a long URL/token at approximately 4 KiB
and 64 KiB. Advances are deterministic synthetic widths, not platform font measurements. Each
case uses seven samples and reports the median; the harness uses 24 iterations per sample for
small inputs and 2 for large inputs. It compares the pre-change convenience implementation, the
current convenience API, and the current reused-scratch API on the same machine and optimized
Cargo bench profile. The 4 KiB CJK and combining/emoji inputs are slightly larger because the
harness keeps complete UTF-8 clusters.

Host: MacBookPro18,3, macOS 14.7.1 (Darwin 23.6.0), arm64, Rust 1.95.0. Results are descriptive
for this host and fixture only; individual sample dispersion was not recorded, and the small
per-case timing differences do not establish a general speedup.

| Workload | Bytes | Baseline median µs | Current convenience µs | Reused scratch µs | Baseline workspace lower bound B | Reused scratch retained B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Latin prose | 4,096 | 105.552 | 105.026 | 103.878 | 156,512 | 99,072 |
| CJK | 4,098 | 124.741 | 116.779 | 114.510 | 70,280 | 35,896 |
| Mixed bidi | 4,096 | 81.250 | 72.993 | 72.061 | 107,068 | 71,388 |
| Combining/emoji | 4,096 | 54.549 | 52.571 | 51.762 | 38,412 | 20,028 |
| Long URL/token | 4,096 | 94.181 | 94.839 | 93.901 | 154,688 | 99,072 |
| Latin prose | 65,536 | 2,286.729 | 2,170.771 | 2,176.438 | 2,503,632 | 1,585,152 |
| CJK | 65,538 | 2,853.771 | 2,667.146 | 2,687.500 | 1,123,944 | 574,136 |
| Mixed bidi | 65,536 | 1,710.917 | 1,581.521 | 1,534.979 | 1,712,736 | 1,142,128 |
| Combining/emoji | 65,542 | 1,254.479 | 1,174.104 | 1,172.896 | 615,036 | 320,668 |
| Long URL/token | 65,536 | 2,078.458 | 1,932.479 | 1,896.771 | 2,474,688 | 1,585,152 |

The baseline workspace number is a source-derived lower bound for the old sorted-cluster,
prefix-width, cluster-boundary and collected-opportunity vectors; it excludes the returned line
vector, vector headers and allocator overhead. The reused-scratch number is the measured sum of
`Vec::capacity() * size_of::<T>()` for all scratch vectors, including line output, and likewise
excludes allocator overhead. The after-change working lower bound is 24 bytes per supplied
cluster because validated source offsets use `u32` and opportunities are streamed. The benchmark
does not measure allocation counts, allocator usable bytes, peak RSS or font-shaping cost.
Reusable scratch retains its measured capacity until trimmed or dropped, so its intended future
owner is a bounded layout pass rather than a process-global cache.

Benchmark command run at the pre-change and after-change heads:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-text --bench line_planner
```

Current correctness commands:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-text
```

## Correctness verification

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu
```

After the streaming-only change, the existing 14 planner tests passed. After adding reusable
scratch and a pending mandatory-break regression, all 16 planner tests pass, including
scratch-output equivalence/capacity reuse and streaming after line backtracking. `render-smoke.sh`
remains unchanged because the planner is still unconsumed by layout. Native capture passed before
and after the separate shared-baseline integration; that geometry comparison is documented in
[inline baseline evidence](inline-baseline-contract.md).
