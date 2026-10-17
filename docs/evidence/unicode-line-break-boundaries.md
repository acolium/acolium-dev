# Unicode line-break boundary contract

`acro-text::line_break_opportunities` exposes permitted and mandatory line-break positions as
UTF-8 byte offsets into the original string. The API is independent of `ShapedRun` boundaries and
does not split, copy or reshape text. Callers that select a break must still ensure it fits the
line and does not split a shaped cluster.

The implementation uses `unicode-linebreak` 0.1.5, whose generated property data targets Unicode
15.0. It implements the default Unicode Line Breaking Algorithm described by [Unicode Standard
Annex #14](https://www.unicode.org/reports/tr14/); language-specific tailoring and dictionary
breaking are not provided. The dependency always includes the end-of-text mandatory opportunity.

Deterministic tests cover CJK opportunities, punctuation prohibitions, a combining-mark sequence,
an emoji ZWJ sequence, and UTF-8-valid offsets in mixed-direction source text. Existing layout tests
continue to cover bidi visual ordering and source ranges.

The layout engine does not consume these opportunities yet. Wrapping remains whitespace-only, so
this API does not change line selection, fragment geometry, shaping boundaries or rendered pixels.

Verification performed:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu
```

The command passed all 50 unit tests, including the new text-boundary and shaped-metric cases.
