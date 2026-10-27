# CSS relative font-size evidence

The bounded `font-size` subset accepts pixel lengths, unitless zero, non-negative percentages and `em`. Percentages and `em` resolve against the inherited parent computed font size during the existing parent-first style pass. Resolved values stay in the existing finite `ComputedStyle::font_size` field. CSS font-size keywords, `rem`, other relative units and non-finite `f32` results remain unsupported.

Parser and style tests cover accepted units, nested parent-relative values, zero, rejected negative and non-finite declarations, overflow fallback, source order and `!important`. A layout test verifies a 150% child of a 20px parent reaches the text fragment as 30px and produces the expected 120px width for eight characters under the fixed measurer.

The slice adds no per-node fields, cache or scratch buffer. Parser and style resolution costs were not benchmarked, so this evidence makes no performance claim. The existing render fixtures do not specifically exercise relative font sizes.

`CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed, including workspace tests, example tests, strict Clippy, formatting and the no-hosted-CI guard. `./scripts/render-smoke.sh` matched all three trace fixtures. `./scripts/native-render-smoke.sh` could not launch its app because macOS LaunchServices returned `NSOSStatusErrorDomain -10822` (server unavailable). Running the native renderer executable directly produced `com.apple.hiservices-xpcservice` connection errors and no fresh capture; native visual output is unverified for this slice.

The supported units follow [CSS Fonts Level 3, `font-size`](https://www.w3.org/TR/css-fonts-3/#font-size-prop).
