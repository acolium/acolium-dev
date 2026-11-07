# Superseded handover snapshot — 2026-11-06 before CJK loose line-break work

Archived from `NEXT_AGENT_PLAN.md` while its source reference was `7af042d7e52a0e4cbbe470b36e3a59ad4f45d525`. The statements below preserve the prior handover verbatim for provenance; its source tip and next target are superseded by the current [handover](NEXT_AGENT_PLAN.md). Detailed pointer-focus rerun history is retained in the [archive ledger](NEXT_AGENT_PLAN.archive.md).

---

# Next Agent Plan

## Current branch and constraints

- Stay on `codex/product-readiness-css-js-2026-10-23`; current source tip is `7af042d7e52a0e4cbbe470b36e3a59ad4f45d525`.
- Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` is absent. Do not push or open a PR without explicit authorization.
- The preceding handover is preserved in the [dated snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-current-source-acceptance.md); earlier history and test reruns remain in the [archive ledger](NEXT_AGENT_PLAN.archive.md).

## Third-party review reconciliation

The findings were checked against committed source at `19372276cf59cf1d22e4fbc5f61fb4e76d250a03`. The only source changes after that audit are the interactive HTML fixture extraction and its one-span correction (`3e6c440c`, `7af042d7`); neither changes the reviewed queue, transform, layout, or test logic.

1. Focus changes use bounded FIFO `OwnerFocusQueue` storage. Mixed producers, result reordering, saturation, window deactivation, and reserved event capacity have deterministic tests in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs).
2. Invalid transformed shaper ranges fall back to original-text shaping. Empty, malformed, mid-scalar, out-of-range, and ligature-shaped cases are covered in [acro-layout](../../crates/acro-layout/src/lib.rs).
3. `TextTransformComponents` composes case, full-width, and full-size-kana while preserving the public `TextTransform` enum; lowercase/full-size-kana follows the shared pipeline in [acro-style](../../crates/acro-style/src/lib.rs) and [acro-text](../../crates/acro-text/src/lib.rs).
4. The 16 MiB rendered-resource cap uses deterministic identity fallback. `transform_budget_fallback_count()` supplies a bounded diagnostic; the cap-exhaustion test verifies that path without allocating a full corpus. The fallback is accepted as deterministic degradation, not as silent success.
5. Final_Sigma context crosses adjacent visible inline text resources within `DocumentLimits`. Split/joined and boundary regressions cover hidden/out-of-flow content, block/flex items, `<br>`, and supported replaced inline elements. The narrow boundaries and unsupported language-specific casing are documented in [text-transform evidence](../evidence/css-text-transform.md).
6. Collapsed-gap adjacency uses numeric `f32` equality: signed zero merges, while a deterministic one-ULP difference stays separate.
7. The intermittent pointer-focus failure was a test teardown race. A test-only FIFO dispatch-result barrier waits for worker completion before shutdown; it does not prove a production replay fix. The historical stress result and every pointer-test execution from this session are in the [rerun ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-cjk-fixture-correction).
8. The previous active handover was archived with provenance. Local Markdown links are checked after correcting stale archive fragments.
9. Bounded focus-transition and deferred-event ownership, admission bounds, ordering, and tests live in the production `owner_focus` module. `interactive_demo.rs` retains adapter-specific window/worker orchestration and replay, which owns the application and worker state; no broader extraction was justified by this bounded review.
10. Current-source macOS CUA acceptance is recorded in [native accessibility evidence](../evidence/native-accessibility.md#current-source-cua-acceptance). It covers the corrected CJK fixture, pointer selection and controls, keyboard radio navigation/editing, and native AX `SetValue`. Physical input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux, and an accessibility performance benchmark remain unverified.

## Commits and exact-SHA reviews

- `3e6c440c0c6413518b289091b82e76edfdc6fe40` extracted the interactive fixture and added the CJK sample. Exact-SHA review found the two-span sample could not demonstrate spacing across a boundary that the implementation intentionally does not cross.
- `7af042d7e52a0e4cbbe470b36e3a59ad4f45d525` changed the sample to one text run. Exact-SHA GPT-6 Luna High review found no actionable findings.
- This handover/evidence update is a documentation-only commit. Review its exact SHA before any subsequent commit.

## Verification and rerun record

- After initially placing the sample before existing coordinate-based controls, the `interactive_demo` suite ran 304 tests: 292 passed and 12 pointer-coordinate tests failed because the fixture shifted those controls. The named pointer-focus test passed in that suite. Moving the sample to the end restored the suite to 304/304.
- The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` gate passed before the one-span correction. A separate focused pointer-focus run passed 1/1. After the correction, the full `interactive_demo` suite passed 304/304 and `cargo +1.95.0 build --locked -p acro-platform-macos --example interactive_demo` exited 0. The exact invocations are listed in the [rerun ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-cjk-fixture-correction).
- The current packaged app was ad-hoc signed and validated; the unsigned example hash is `0972911c014a810eee9aded726171d91fd1a913e660b459636a3d565e5fc947b`, and the signed bundle executable hash is `7eec45a42ce4d387ce4f857a17afb7af1371d54388a331e35a3432585521d264`. CUA showed a 1600×1256 window at 100% page zoom. The screenshot was observed in the session but is not stored in the repository.
- `git diff --check` and `./scripts/assert-no-ci.sh` must pass for this documentation change. No accessibility benchmark was run and no new performance claim is made. Existing synthetic text-planner results are workload characterizations only.

## Stop point and next bounded target

The ten static-review items have current-source dispositions; native acceptance now covers the available CUA surface. The broader CSS 3.0 / ES2026 JavaScript / user-interactivity readiness goal remains active, and Acrolium is not claimed to be a fully ready or conformant browser.

Next, implement one CSS Text Level 3 `line-break:loose` language-conditioned opportunity: a break before U+30FB KATAKANA MIDDLE DOT for Chinese/Japanese writing systems. First pin that the current Unicode baseline does not already offer the boundary. Preserve `auto`, `normal`, `strict`, unknown-language behavior, mandatory breaks, nonbreaking classes, grapheme/shaping-cluster atomicity, original ranges, and bounded scratch. Add planner and layout regressions, characterize the same planner workload before and after, then run focused checks and the local gate. Keep prefix/suffix and other centered punctuation out of scope. The current [CSS Text Level 3 draft](https://www.w3.org/TR/css-text-3/#line-break-property) marks writing-system-specific adjustments at risk; do not claim full line-break or CSS conformance.

## Invariants

- Keep queues, Unicode context, rendered resources, and layout scratch bounded and deterministic. Preserve original source ranges and copy order, shaping clusters, and the public `TextTransform` API.
- Commit one coherent verified concern at a time and obtain exact-SHA GPT-6 Luna High review before the next commit.
- Keep `.github/workflows/` absent; preserve the named user-owned paths; do not push or create a PR without authorization.
- Do not claim full CSS 3.0, full ES2026, cross-platform, physical-device, VoiceOver, or production-browser readiness without matching evidence.
