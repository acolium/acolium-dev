# CSS Values and Units Level 3 element-relative spacing evidence

Physical `margin-top`, `margin-right`, `margin-bottom`, `margin-left`, `padding-top`, `padding-right`, `padding-bottom` and `padding-left` accept standalone ASCII-case-insensitive `em` lengths. The `margin` and `padding` shorthands accept them in the existing one-to-four-value expansion grammar. For these spacing properties, `em` resolves against the computed font size of the element where the declaration applies, including the document element. The `em` rule for `font-size` itself remains its existing parent-size behavior.

The parser carries the finite multiplier in the transient cascade property until style computation. Winning `font-size` declarations are applied before candidates for other properties while cascade ordering within each property remains unchanged. This makes `em` spacing independent of declaration order without a second candidate scan or retained per-node state. Margins preserve signed values; padding rejects negative nonzero values. A resolved value outside the finite `f32` geometry range leaves an earlier valid declaration in place. The `ComputedStyle` representation remains unchanged.

## Verification

- Before implementation, the root `margin-top:1em` regression computed `0px` instead of the expected `32px`.
- Parser coverage checks all eight physical longhands, ASCII case handling, one-to-four-value expansion for both shorthands, negative margins, rejected negative padding, malformed values and overflowing multipliers.
- Style coverage checks root and descendant computed-font bases, spacing declared before `font-size`, source order, `!important` and retaining an earlier margin when `em` resolution overflows.
- Layout coverage checks root and descendant positions and the descendant outer box size. The `em-spacing.html` trace records deterministic box geometry and border/background paint commands; it is not native pixel output.
- The existing `style_matching --active-only` benchmark was run once against parent commit `0bf84c68a0c8b7ca08323b5700f2d4563c6c9e78` and once against this change on arm64 with Rust 1.95.0. Each benchmark case uses nine samples and reports median microseconds per style pass. The command was `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 bench --locked -p acro-style --bench style_matching -- --active-only`:

  | Target elements | Class only before / after (µs) | Active selector before / after (µs) |
  | ---: | ---: | ---: |
  | 64 | 17.048 / 17.030 | 16.965 / 17.464 |
  | 512 | 122.025 / 124.235 | 124.426 / 128.463 |
  | 2,048 | 490.516 / 494.527 | 504.238 / 487.472 |

  The changes vary in direction across sizes. These are workload observations from one paired run, not evidence of a general speedup or regression; allocator/RSS and native style latency were not measured.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout em_spacing -- --nocapture` passed four style tests and two layout tests. `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style em_margin_and_padding_resolve_from_each_elements_computed_font_size -- --nocapture` passed the separate computed-font order test.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched all trace fixtures.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0: all-target workspace checks, workspace tests and doctests, example tests and strict Clippy passed. The interactive-demo example passed 292 tests and the native-render example passed two. The live HTTPS test is ignored with network access disabled.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

## Limits

This slice excludes `em` on other properties, percentages, logical spacing properties and `em` or `rem` inside `calc()`. It does not establish native pixel output, external-browser equivalence or full CSS Values conformance. The unit definition follows [CSS Values and Units Level 3 §5.1.1](https://www.w3.org/TR/css-values-3/#font-relative-lengths).
