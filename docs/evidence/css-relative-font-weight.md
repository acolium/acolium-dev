# CSS relative font-weight evidence

## Supported subset

The trusted style path accepts numeric `font-weight` values from 100 through 900 in 100-unit steps, `normal`, `bold`, `bolder` and `lighter`, plus exact case-insensitive CSS-wide `initial`, `inherit` and `unset`. `initial` selects the initial `normal` weight (400). `inherit` and `unset` copy the parent’s computed numeric weight; when the root has no parent element, they use `normal` (400). `normal` and `bold` resolve to 400 and 700. Relative keywords resolve from the inherited parent computed weight using the CSS Fonts Level 3 table:

| Inherited weight | `bolder` | `lighter` |
| ---: | ---: | ---: |
| 100 | 400 | 100 |
| 200 | 400 | 100 |
| 300 | 400 | 100 |
| 400 | 700 | 100 |
| 500 | 700 | 100 |
| 600 | 900 | 400 |
| 700 | 900 | 400 |
| 800 | 900 | 700 |
| 900 | 900 | 700 |

The mapping follows [CSS Fonts Level 3, `font-weight`](https://www.w3.org/TR/css-fonts-3/#font-weight-prop). Relative resolution uses the parent computed weight even when the same element has several declarations; normal cascade order and `!important` select the winning declaration.

The explicit `inherit` and `unset` values follow [CSS Cascading and Inheritance Level 3 §7.3](https://www.w3.org/TR/css-cascade-3/#defaulting).

## Implementation and coverage

The parser stores relative values as a small enum alongside the existing numeric values. Cascade application resolves them against the inherited `u16` weight. Explicit `inherit` and `unset` reuse the inherited-weight value already passed to candidate application; `initial` uses the existing numeric 400 candidate. No computed-style field or per-node sidecar was added. The resolved value continues through the existing element text measurement, fragment and paint paths. The separate bounded `::placeholder` target retains its current color/text-decoration-only behavior; font-weight and other font-metric overrides do not reach placeholder text.

Deterministic style tests cover exact case-insensitive `initial`/`inherit`/`unset`, root fallback, unchanged numeric/`normal`/`bold` parsing, rejected values, every relative mapping row, nested weights, source order and stylesheet/inline `!important` precedence. Layout tests verify reset, inherited and relative weights reach text measurement and fragment width.

## Scope limits

This does not implement font-family selection, variable-font weights, numeric weights outside 100–900, or general CSS Fonts conformance. The mapping test verifies computed metrics, not native pixel output. No parser/style latency, allocation or RSS benchmark is claimed.

## Verification

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed, including workspace and example tests, all 206 interactive-demo tests, strict Clippy and local policy gates.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 check --workspace --all-targets` passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; the checked-in CPU render traces matched their fixtures. Those fixtures do not specifically exercise relative font weights.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` could not launch because macOS Launch Services reported that its server process was unavailable. No new native capture was produced, so native pixel output for `bolder`/`lighter` remains unverified.
- On 2026-10-31, `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-layout font_weight_inherit -- --nocapture` passed two style tests and one layout test for explicit inheritance.
- On the same source state, `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed, including workspace/example tests, strict Clippy, formatting and local policy checks; one live HTTPS test was ignored because it requires external network access. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the render fixtures, and `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- No native pixel capture or performance benchmark specifically exercised `font-weight:inherit`.

### CSS-wide values verification — 2026-10-31

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout font_weight -- --nocapture` passed: 6 style/parser tests and 3 layout tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0, including workspace and example tests, doc tests, strict Clippy and all-target checks.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; all seven recorded layout traces matched their fixtures. These traces do not specifically exercise font weight.
- No native pixel capture or performance benchmark was run for `initial` or `unset`; neither is claimed as verified here.
