# Next Agent Plan

## Repository state

- Continue in place on `codex/product-readiness-css-js-2026-10-23`. Current code head: `c0a28a574575b0227ca87080efd82f000f36bbf9`, accepted by exact-SHA GPT-6 Luna High review with no findings.
- Existing PR status was not rechecked in this follow-up; no remote operation was performed.
- `a718abbe8f95b97d92ed56a47867f614548e38bf` had one P2 from review; c0a28a57 adds the prefixed joined/split geometry case and bounded first-fragment token preflight that closes it.
- Preserve the user-owned `.gitignore` modification, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` is absent. Do not push or open a PR without authorization.
- The prior handover is preserved byte-for-byte in [the pre-token-preflight snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-normal-token-preflight.md); the archive ledger retains review, verification, and rerun history.

## Target pursued

Make `word-break:normal` place a split token on the same line as joined text when the token follows a valid soft break and cannot fit in the remaining line. The implementation is limited to matching normal wrapping styles, untransformed text, zero letter/word spacing, inline boundaries without layout effects, and at most 64 nodes/512 UTF-8 bytes. It abstains outside these bounds.

## Completed and review dispositions

- Finding 1: focus transitions use bounded FIFO storage across window, pointer, radio, and keyboard producers, with saturation, stale-result, deactivation, and failed-submission tests in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs) and [deferred_input.rs](../../crates/acro-platform-macos/src/deferred_input.rs).
- Findings 2–6: shaped-range failures use safe original-source fallback; `TextTransformComponents` preserves public enum compatibility; the 16 MiB identity fallback is deterministic and counted; final-sigma context has bounded adjacent-node coverage and a documented replaced-atomic boundary; collapsed gaps use numeric equality with signed-zero/one-ULP tests. Details are in [the archive ledger](NEXT_AGENT_PLAN.archive.md) and [CSS text-transform evidence](../evidence/css-text-transform.md).
- Finding 7: the focus-replay synchronization defect is fixed. In this batch the test passed in two full `interactive_demo` suites (304/304 each) and one focused run (1/1); earlier executions are enumerated in the archive.
- Findings 8–9: handovers are snapshotted and archived; focus/deferred-input queues and tests are outside `interactive_demo.rs`.
- Finding 10: `./scripts/package-preview-macos.sh` succeeded from c0a28a57, but CUA attachment timed out after 60 seconds. No source-bound window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. See [native accessibility evidence](../evidence/native-accessibility.md).
- The exact-SHA P2 on a718abbe is fixed by c0a28a57. The broader CSS 3.0, ES2026, and user-interactivity readiness goal remains active and is not complete.

## Commits created

- `c0a28a574575b0227ca87080efd82f000f36bbf9` — `layout: preflight split normal-wrap tokens`; exact-SHA GPT-6 Luna High review accepted with no findings.

## Verification performed

- The prefixed split-token regression reproduced the review failure before implementation and passed after the fix. Focused tests passed: `word_break` 10/10, `overflow_wrap` 2/2, grapheme 11/11, CSS line-break iterator 1/1, and the focus-replay filter 1/1.
- Final `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0. Formatting, workspace all-target check, workspace tests/doc-tests, example tests, no-hosted-CI guard, and strict workspace Clippy passed; `acro-layout` was 344/344, `interactive_demo` 304/304, and `native_render` 2/2. The first captured gate passed tests/examples but failed strict Clippy on the helper signature; the private input struct fixed it. A prior yielded gate had no captured exit and is not counted as passing.
- The seven-sample/24-layout benchmark measured cross-node normal wrapping at 408.449 and 411.901 µs/layout before the ASCII fast path and 350.826 afterward; the previous narrowed-tracking reading was 332.982. Current mixed-inline/keep-all/break-all readings were 932.710/396.095/216.152 µs/layout. This synthetic benchmark has no allocation/RSS profile and supports no performance claim.
- The preview bundle was validated at c0a28a57; executable SHA-256 is recorded in [native evidence](../evidence/native-accessibility.md). Native pointer, keyboard, accessibility latency, physical-device, VoiceOver, clipboard, IME, and Windows/Linux acceptance remain unavailable or unverified. No performance claim is made.

## Stop reason and next bounded target

The reviewed P2 target is complete. Native GUI acceptance remains unavailable through this CUA bridge; no other static-review item lacks a code or documented disposition. Continue the active readiness goal by auditing joined-versus-split `word-break:normal` behavior beyond the 512-byte/64-node preflight cap. First inspect [the roadmap](../roadmap/00-roadmap.md), [keep-all evidence](../evidence/word-break-keep-all.md), and `crates/acro-layout/src/lib.rs`; add a deterministic over-cap geometry test before changing behavior. Preserve bounded CPU/memory, matching-style boundaries, source ranges, shaped-cluster/grapheme atomicity, and public API compatibility. Run the relevant benchmark and full local gate before a performance claim or stopping the next substantive batch. Keep `.github/workflows/` absent; do not push or open a PR; review every local commit by exact SHA before the next commit.
