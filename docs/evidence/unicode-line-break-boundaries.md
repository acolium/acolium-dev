# Unicode line-break boundary contract

`acro-text::line_break_opportunities` exposes permitted and mandatory line-break positions as
UTF-8 byte offsets into the original string. The API is independent of `ShapedRun` boundaries and
does not split, copy or reshape text. `plan_text_lines` is a pure planning helper that consumes
complete shaped-cluster ranges plus their advances, rejecting any opportunity crossed by a
cluster from any supplied run. A crossed mandatory break rejects the input because satisfying it
would require splitting a cluster. It returns logical source ranges; callers must reorder visual
bidi runs within each selected line afterward.

Each call currently allocates sorted cluster, prefix-width, cluster-boundary, opportunity and
output vectors. This helper is not on the layout hot path and has no allocation benchmark; future
integration should reuse bounded scratch storage or measure its per-call cost before adoption.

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

Layout does not consume the planner yet. Wrapping remains whitespace-only, so the helper does not
change selected layout lines, fragment geometry, shaping boundaries or rendered pixels. In
particular, source ranges are tested here before integration with per-line bidi visual ordering and
the shared-baseline line-flow contract.

Verification performed:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu
```

The command passed all 63 unit tests on the current branch. The pre-change targeted run passed all
50 tests across the same packages. `render-smoke.sh` matched the fixture on fresh main and on this
branch. Native capture failed on both fresh main and this branch before image output with
LaunchServices `NSOSStatusErrorDomain -10822`, so no renderer geometry comparison is claimed.
