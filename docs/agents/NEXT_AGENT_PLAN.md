# Next Agent Plan

## Current checkpoint — 2026-11-05

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- `3dd4598e8a226830abd42a5242c802c1569ad899` adds the bounded macOS AccessKit bridge. Its exact-SHA GPT-6 Luna High review requested a correction: IDs for removed nodes were retained until a 65,536-node exhaustion cliff.
- `12cab6ff7cae1a1ef997fde1b2e1079f3856eda8` prunes ID mappings absent from the current snapshot while keeping native IDs monotonic and non-reused. Exact-SHA GPT-6 Luna High follow-up review accepted it. A 65,536-entry regression covers slot release and next-ID assignment.
- The user-requested commit `1f053dc985636e457e49e3639caa1a5738faa5fe` was read; findings 1–9 remain addressed in the descendant tree.
- Earlier checkpoints and review provenance remain archived in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-native-acceptance-checkpoint-2026-11-04).
- Preserve the user-modified `.gitignore` and untracked `latest_code_20261030a.zip` and `reference/`; none was staged or changed. `.github/workflows/` is absent. No push or PR was created. Existing PR association was not checked.

## Third-party review disposition

Findings 1–9 remain addressed in the committed tree, with deterministic regression tests for behavior-bearing items: bounded FIFO focus transitions; source-text shaping fallback for invalid transformed ranges; composable text-transform components without public enum expansion; counted deterministic identity fallback at the 16 MiB resource cap; bounded final-sigma context with documented atomic/flow boundaries; numeric collapsed-gap equality with rounding-boundary coverage; repaired pointer/listbox worker wake regressions; archived superseded handovers; and production-module extraction of focus/input queues.

Finding 10 now has a source implementation: the macOS adapter maps the bounded semantic snapshot to a flat AccessKit `RootWebArea`, derives clipped physical-pixel bounds, and routes only handler-supported Focus/Click actions after refreshing the current mapping. The snapshot/adapter remains incomplete: no hierarchy or listbox option children, text-control value/selection or SetValue action, complete ARIA mapping, or complete Accessible Name behavior.

## Verification and rerun record

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh`: first run passed its test suites but failed strict Clippy on a test-only `unnecessary_get_then_check`; after correction, the second run exited 0, including 304/304 `interactive_demo`, 2/2 `native_render`, workspace checks/tests/doctests, formatting, strict Clippy and the no-hosted-CI guard. This full gate preceded the final pre-dispatch accessibility refresh and node-ID pruning; those later changes received focused tests and package Clippy.
- Final focused checks after ID pruning: `native_accessibility::tests` 5/5; `accessibility_bounds_follow_viewport_transform_and_backing_scale` 1/1; `interactive_demo --no-run` passed; `cargo clippy --locked -p acro-platform-macos --all-targets -- -D warnings` exited 0; `cargo fmt --all` and `git diff --check` passed. `accessibility_bounds_follow_viewport_transform_and_backing_scale` initially failed with a button fixture that produced no hit target; after using a rendered link, it passed four explicit focused runs.
- Pointer-focus reruns on this checkpoint: `pointer_focus_waits_for_transition_result_before_replaying_input` passed in three explicit focused runs and in both full-gate example suites. The first full-gate run failed later at Clippy; the second exited 0. There was no pointer-focus rerun after the accessibility-only ID-pruning correction. Older stress and listbox rerun history is preserved in the archive.
- Native UI acceptance could not be run: the computer-use surface reported no available apps because the Mac was locked and automatic unlock could not unlock it. No source-bound AX tree, VoiceOver, native accessibility action, physical pointer/keyboard, IME or clipboard behavior was observed. See [native accessibility evidence](../evidence/native-accessibility.md).
- No accessibility benchmark was run and no performance claim is made. The earlier final-sigma benchmark is workload characterization only, without a matched baseline. Full CSS 3.0, ES2026 and production-browser readiness remain unproven.

## Stop reason and next bounded target

The static-review items are implemented or, for native acceptance, documented with the exact environment limit. The current bounded source target is complete; native runtime acceptance remains unavailable until an unlocked Mac with an inspectable source-bound preview can be used. Continue the broader CSS 3.0, ES2026 and user-interactivity readiness goal in independent verified slices while carrying this native acceptance gap forward. Do not claim the browser ready.

Next target: implement CSS Text Level 3 `text-indent: each-line` for the existing supported block containers and table cells, with soft-wrap and forced-break coverage and inherited-value checks. Preserve first-line behavior when `each-line` is absent and keep `hanging`, unsupported writing modes and flex-container text outside the slice. When the Mac is available, separately build the current source and inspect the native AX tree, then exercise supported link/control navigation and Focus/Click actions; record VoiceOver, listbox, editable text, physical input, IME, clipboard and cross-platform gaps.

## Invariants and constraints

- Preserve the bounded 2,048-item/name snapshot, clipped view bounds, current-snapshot ID retention, monotonically increasing non-reused native IDs, and dispatch-time action validation.
- Keep external-page scripts disabled and `.github/workflows/` absent. Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`.
- Keep commits separate, verified and reviewable; GPT-6 Luna High must review each exact commit SHA before the next commit. Do not push or create a pull request without explicit authorization.
