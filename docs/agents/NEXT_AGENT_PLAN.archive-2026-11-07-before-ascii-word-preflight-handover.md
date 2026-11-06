# Next Agent Plan

## Repository and goal

- Continue on `codex/product-readiness-css-js-2026-10-23`. Current source head: `e1d8d731e746b80b813a485cf5f10c169164faaf` (`layout: extend bounded normal-wrap context`). The immediately preceding handover is preserved byte-for-byte in [the pre-2-KiB documentation-correction snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-2k-normal-wrap-follow-up.md); detailed history is in [the archive ledger](NEXT_AGENT_PLAN.archive.md).
- Preserve the user-owned `.gitignore` modification, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` is absent. Do not push or open a PR without authorization.
- The CSS 3.0, ES2026 JavaScript and user-interactivity readiness goal remains active. No overall readiness claim is supported.

## Static-review findings

Findings 1–9 are addressed in the committed tree by bounded queues and deterministic tests, safe original-text fallback for unmappable shaped ranges, composable transform components behind the compatible public enum, counted deterministic identity fallback at the resource cap, bounded Final_Sigma context with a documented replaced-atomic boundary, numeric collapsed-gap comparison with one-ULP coverage, the focus replay synchronization fix, archived handovers, and production-module queue extraction. Source locations and regression details are in [the archive ledger](NEXT_AGENT_PLAN.archive.md) and [text-transform evidence](../evidence/css-text-transform.md).

Finding 10 remains unavailable through CUA. The e1 preview package validated with executable SHA-256 `a68108be0e3685bb94bb910f1f064f853e3e7f54ce6a788ce06a227f2d8ce2a9`. The inventory listed the app as running, but attachment timed out after 65 seconds and reset the kernel. No source-bound window, screenshot, accessibility tree, pointer action or keyboard action was obtained. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux and accessibility performance remain unverified. See [native accessibility evidence](../evidence/native-accessibility.md).

## Completed bounded target

The compatible `word-break:normal` preflight and boundary query now share a 2,048-byte source limit, 64-node bound and 64 cumulative inline-ancestor steps. Joined/split geometry regressions cover 520- and 1,948-byte tokens. The exact-cap ASCII query accepts 2,048 bytes; over-cap ASCII and multibyte contexts abstain. The e1 exact-SHA review found no source issue and flagged only the evidence wording corrected in this documentation follow-up. The complete verification, benchmark provenance, reviewer rerun and CUA result are in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Next bounded target

Add a deterministic joined-versus-split `word-break:normal` geometry case just beyond the 2,048-byte context limit. First establish the current fallback result and compare it with CSS Text Level 3 §5.5, which says inline box boundaries do not themselves add soft-wrap opportunities while leaving differing-property boundary behavior undefined. If same-style content diverges, investigate a repair that preserves the 64-node and 64-ancestor bounds; do not raise the byte cap without a correctness case and measured cost. Keep source ranges and shaped clusters intact, and run a relevant benchmark before making any performance claim. If no safe bounded repair is supportable, record the tested limit and move to a separate roadmap target. Keep native acceptance marked unavailable unless CUA can bind a window to the current package. Continue one coherent local commit at a time, with exact-SHA GPT-6 Luna High review before the next commit. Do not push or create a PR without authorization.
