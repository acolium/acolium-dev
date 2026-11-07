# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; source head: `f3e9fb8194f0c540b92488b310e783ad5a02dad3` (`layout: preserve long ASCII normal-wrap words`). No upstream is configured; PR association was not checked. Do not push or open a PR without authorization.
- `.gitignore`, untracked `latest_code_20261030a.zip`, and untracked `reference/` are user-owned; preserve them. `.github/workflows/` is absent.
- The CSS 3.0, ES2026 JavaScript, and full user-interactivity readiness goal remains active. Overall readiness is not established.

## Target pursued and completed

Preserved joined/split normal-wrap geometry for a 2,049-byte same-style ASCII alphanumeric word. The general/non-ASCII lookahead and boundary query remain capped at 2,048 bytes. The ASCII continuation path is bounded by 16 MiB, 64 candidate nodes, and 64 cumulative inline-ancestor steps; its reusable probe retains one prior ASCII byte. It sums per-resource fixed measurements and does not establish cross-resource shaping quality.

Findings 1–9 from the third-party static review are addressed by committed source and regressions: bounded focus-transition/input queues; safe original-text fallback for unmappable shaped ranges; composable transform components behind the public enum; deterministic counted identity fallback at the resource cap; bounded Final_Sigma context with a documented replaced-atomic boundary; numeric collapsed-gap comparison; pointer-focus replay synchronization; archived handovers; and production-module extraction of focus/input queues. Details and source evidence are in [the archive ledger](NEXT_AGENT_PLAN.archive.md) and [text-transform evidence](../evidence/css-text-transform.md). Finding 10 remains unverified: native pointer, keyboard, and accessibility acceptance could not be reached through CUA.

## Commits

- `f3e9fb8194f0c540b92488b310e783ad5a02dad3` — `layout: preserve long ASCII normal-wrap words`.
- GPT-6 Luna High reviewed the exact f3e9 SHA and found no actionable issues. This documentation-only handover/evidence update is committed after f3e9; its SHA and review result will be recorded in the following handover.

## Verification and before/after evidence

- On the parent baseline, the 2,049-byte joined/split geometry regression failed: the joined first `c` was at `(0, 16)` and the split first `c` at `(16, 0)`. It passed after f3e9. The `word_break` selection passed 13/13; boundary/over-cap and ASCII letter/digit pair tests passed 1/1 each; the full `acro-layout` suite passed 349/349.
- `interactive_demo` passed 304/304 and `native_render` passed 2/2. `pointer_focus_waits_for_transition_result_before_replaying_input` ran once in that suite and passed; no additional reruns were made on f3e9. Formatting and `git diff --check` passed. `check-local.sh` reached its final strict-Clippy stage without reported failures, but its exit status was not surfaced; `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 clippy --locked --workspace --all-targets -- -D warnings` exited 0.
- The seven-sample/24-layout benchmark measured the 2,049-byte split-token case at 2,700.328 µs/layout before and 2,228.711 after. Controls and full provenance are in [word-break evidence](../evidence/word-break-keep-all.md). These synthetic timings have no allocation/RSS profile and support no performance claim.
- The f3e9 preview package validated; executable SHA-256 was `0a2f58e8acda2b158197f26da2757ffae52c5c7247523d78f27be6188b15e8b5`. CUA saw the app running, but attachment by bundle ID and package path each timed out after 70 seconds. No source-bound window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux, and accessibility performance remain unverified; see [native accessibility evidence](../evidence/native-accessibility.md).

## Known limits and stop reason

The ASCII path uses fixed additive per-resource measurements; ligature or other shaping across DOM text resources remains unverified. General and non-ASCII context beyond 2,048 bytes remains unsupported by this bounded lookahead. Stop reason: this specific long-ASCII target is verified; continue the broader readiness work with the next bounded target below.

## Next bounded target

Add a deterministic shaped-measurer joined/split case around an ASCII ligature or cluster boundary. Confirm the existing fallback first. Preserve cluster atomicity if a safe correction is supported; otherwise keep the narrower no-shaping claim and document the boundary. Do not broaden mixed/non-ASCII lookahead without source-range and shaping proof.

## Invariants and first actions

- Keep the 64-node and 64-ancestor bounds, preserve source ranges and shaped clusters, and do not claim system-shaping quality without evidence.
- Before code changes, read the inline-text/layout architecture contract, the relevant `acro-layout` tests and benchmark harness, then inspect current implementations of normal-wrap candidate collection and shaped measurement.
- Archive provenance is retained in [the pre-ASCII handover snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-ascii-word-preflight-handover.md), SHA-256 `808a438082ad069ce41de4162483d501b6dc2e392f6e8be75206ff2aabc3d1d1`, and [the archive ledger](NEXT_AGENT_PLAN.archive.md). The snapshot is byte-for-byte equal to the prior committed handover.
- Keep `.github/workflows/` absent. Continue one local verified concern per commit with exact-SHA GPT-6 Luna High review before the next commit. Do not push or create a PR without explicit authorization.
