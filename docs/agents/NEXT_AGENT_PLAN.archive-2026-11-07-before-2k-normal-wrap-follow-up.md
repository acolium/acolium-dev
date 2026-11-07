# Next Agent Plan

## Repository and goal

- Continue in place on `codex/product-readiness-css-js-2026-10-23`. Current code HEAD is `f6cfd988bd2c163e439152ad3765ed9ab3e19ddc`, exact-SHA reviewed by GPT-6 Luna High with no findings.
- Preserve the user-owned `.gitignore` modification, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` is absent. Do not push or open a PR without authorization.
- The previous handover is preserved byte-for-byte in [the pre-follow-up snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-normal-wrap-boundary-follow-up.md). Detailed review, rerun, and benchmark provenance remains in [the archive ledger](NEXT_AGENT_PLAN.archive.md).
- The broader CSS 3.0, ES2026 JavaScript, and user-interactivity readiness goal remains active. No overall readiness claim is supported.

## Third-party static-review status

Findings 1–9 were verified against current HEAD and are already addressed by committed code, tests, or a documented scope choice. Bounded FIFO focus transitions and deferred input cover saturation, ordering, stale results, and window deactivation; shaped-range mapping failures fall back to original text; `TextTransformComponents` composes case and width/kana operations while preserving the compatibility projection; the rendered-resource identity fallback is deterministic and counted; Final_Sigma spans bounded inline DOM text context with a documented replaced-atomic boundary; collapsed-gap checks use numeric equality with one-ULP coverage; the focus replay race has a committed synchronization fix; handovers are archived; and queue storage/tests live in production modules. Source locations and regression evidence are in [the archive ledger](NEXT_AGENT_PLAN.archive.md) and [text-transform evidence](../evidence/css-text-transform.md).

Finding 10 remains environment-limited. The f6 preview package built and validated with executable SHA-256 `45efbdbe6d424af8b80bf4b6fb7ec7b9986c07e3f8cf53232f8b983eb01ec784`. CUA listed `Acrolium Preview` as running, but `getApp("dev.acrolium.preview")` timed out after 65 seconds; the launch helper was unavailable. No source-bound window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux, and accessibility performance remain unverified. See [native accessibility evidence](../evidence/native-accessibility.md).

## Completed bounded code target

The `word-break:normal` joined/split preflight now measures compatible continuation text up to a 1,024-byte bound and uses the same cap for its boundary query. The 520-byte regression compares every visible character's normalized x/y position. It exposed and fixed a second split-token mismatch caused by the old boundary-query cap. Incompatible styles, layout-affecting boundaries, and over-cap contexts retain bounded fallback behavior. The source/evidence commit chain is recorded in the archive; f6 is the current accepted code head.

## Verification and evidence

- Focused geometry and boundary-cap tests passed; six normal-word-break cases and the shared inline-ancestor budget test passed.
- `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 at f6. Workspace all-target checking, workspace tests/doc-tests, examples, formatting, the no-hosted-CI guard, and strict workspace Clippy passed. `interactive_demo` passed 304/304 and `native_render` 2/2.
- The named `pointer_focus_waits_for_transition_result_before_replaying_input` test passed in the current full gate. The eight actual executions in the normal-preflight follow-up and their statuses are listed in the archive. No executions are inferred from unrelated focused tests.
- A seven-sample/24-layout benchmark measured `cross-node-word-break-normal-520-byte-token` at 651.638 µs/layout after the final cap change. It has no matched baseline or allocation/RSS profile and supports no performance claim. Full benchmark details are in [word-break evidence](../evidence/word-break-keep-all.md).

## Next bounded target

Characterize joined-versus-split `word-break:normal` geometry at and beyond the shared 1,024-byte abstention limit. First establish deterministic expected behavior and verify the relevant CSS Text rules; change behavior only with bounded CPU/memory, source-range, and shaped-cluster guarantees. Keep the native-acceptance limitation current if the preview becomes attachable. Continue one verified local commit at a time and obtain exact-SHA GPT-6 Luna High review before the next commit.
