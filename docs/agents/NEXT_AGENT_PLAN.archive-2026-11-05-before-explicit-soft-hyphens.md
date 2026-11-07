# Superseded active handover snapshot — 2026-11-05 before explicit soft hyphens

Archived from `docs/agents/NEXT_AGENT_PLAN.md` at source HEAD `890d40a8d316078ec1134d8e14db0761b58e8ea4`, before the current-source native recheck and handover update. The current handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md); the earlier provenance and focus-test history remain in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md).

---

# Next Agent Plan (snapshot)

## Repository state

- Stay on branch `codex/product-readiness-css-js-2026-10-23`. The source code revision is `14e2e83ff8555aa508ce0a2934a73b99a7b03947`; its parent `1ae473e99e9d5c942093adc3fc47293102f2dbaf` is the CJK line-break source commit. The source-bound evidence handover is `c9e8e9c3d47e7ce9c394a6b129f537c74310b566`, following the archived handover `deed428479adaa5e0f1126dd87e77475e4400f6b`. GPT-6 Luna High statically accepted both source exact SHAs; reviewers did not run tests.
- The requested commit `1f053dc985636e457e49e3639caa1a5738faa5fe` was read earlier in this thread. This branch's broader CSS 3.0, ES2026 JavaScript and user-interactivity readiness goal remains active.
- Preserve the user-modified `.gitignore`, untracked `latest_code_20261030a.zip` and `reference/`. `.github/workflows/` remains absent. Do not push or open a PR.
- The pre-change handover is archived in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md#superseded-active-handover-snapshot-2026-11-05-before-cjk-language-conditioned-line-breaking).
- The immediately superseded handover is summarized in [the dated archive](NEXT_AGENT_PLAN.archive-2026-11-05-before-current-source-ui.md).

## Third-party review disposition

1. The bounded FIFO `OwnerFocusQueue` in [`owner_focus.rs`](../../crates/acro-platform-macos/src/owner_focus.rs) has capacity 65: at most 64 result-backed pending defaults can each add one transition, plus one native transition before further native input is deferred. The bound matches current producers. Mixed producers, stale/reordered results, saturation, deferred input and deactivation while pending have deterministic coverage. Revisit this proof if a producer bypasses the shared default limit or event gate; the full-queue branch is a defensive fail-stop.
2. `merge_case_expansion_clusters` falls back to original-source shaping for unmappable ranges; empty, malformed, mid-scalar, out-of-range and ligature-shaped cases are covered in [`acro-layout`](../../crates/acro-layout/src/lib.rs).
3. The public `TextTransform` enum remains compatible. `TextTransformComponents` composes case, width and kana operations without a variant per combination; lowercase/full-size-kana is covered.
4. The 16 MiB rendered-resource cap uses deterministic identity fallback and exposes a bounded `transform_budget_fallback_count()` diagnostic.
5. Final_Sigma scans cross adjacent inline DOM text nodes within document limits. Block/flex, `<br>` and replaced-inline reset boundaries remain the documented narrow subset with regression coverage.
6. Collapsed-gap adjacency uses numeric `f32` equality; signed zero merges and a one-ULP difference remains separate.
7. The intermittent pointer-focus test's shutdown race is addressed by a test-only dispatch-result completion barrier. All current full-suite executions passed that test; the complete rerun ledger is archived below.
8. Superseded handovers and rerun histories are archived; this active handover is concise and links were checked.
9. Focus/input queue ownership and tests are extracted to production `owner_focus.rs`; the 38k-line example keeps event orchestration.
10. Source-bound CUA verified current macOS pointer, text-entry, Tab/Enter, checkbox Space, radio-arrow and AX-node radio actions; the AX tree exposes page controls. The text field does not expose AX value/selection or SetValue. VoiceOver itself, physical input, outbound clipboard, IME and Windows/Linux runtime remain unverified. See [native accessibility evidence](../evidence/native-accessibility.md).

## This work batch

- `1ae473e99e9d5c942093adc3fc47293102f2dbaf` adds a bounded CSS Text Level 3 `line-break` subset for U+301C and U+30A0, conditioned on `normal|loose|strict` and inherited language/script context. It preserves the existing public planner API, uses a bounded `NodeId` style sidecar, validates supported extension structure and duplicate extension singletons, and documents the classifier's limits. The feature is not full CSS Text conformance; opportunities spanning adjacent DOM text nodes remain unsupported. The source SHA received an accepted static review.
- `14e2e83ff8555aa508ce0a2934a73b99a7b03947` changes the Enter activation test to use the shared ordered page-update consumer. Its exact-SHA static review was accepted. The failure was separate from the pointer-focus test.
- The source-bound native preview was rebuilt from the `14e2e83` worktree using `scripts/package-preview-macos.sh`; it supersedes the older-bundle observations below while preserving them as history.

## Verification

- Final source gate, exit 0: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" ./scripts/check-local.sh`. Workspace checks, tests/doctests, strict all-target Clippy and the no-hosted-CI guard passed. Notable counts: `acro-style` 404/404, `acro-layout` 319/319, `acro-text` 84/84, macOS library 69 passed/1 live-HTTPS test ignored, `interactive_demo` 304/304 and `native_render` 2/2.
- Focused `line_break_writing_system_follows_bounded_language_and_script_subtags` passed after adding incomplete/malformed extension, duplicate-singleton and private-use regressions. The first parser correction had one failed focused run for a valid private-use tag; the state bug was corrected before the passing run.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched trace fixtures. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/native-render-smoke.sh` passed ten visual baselines, zoomed overlay and block-scroll/single-axis clip probes; tracked evidence was unchanged.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The final handover/evidence edits are documentation-only; recheck Markdown links and whitespace before the docs commit.
- `cargo bench -p acro-text --bench line_planner --offline` characterized the explicit CJK planner path: 4,098 bytes/1,366 clusters measured 209.073 µs (CJK) versus 98.851 µs (unknown), both 29 lines; 65,538 bytes/21,846 clusters measured 4,248.562 versus 2,125.500 µs, with 456 versus 460 lines. These are synthetic classification-cost observations without a matched before-state; make no performance claim.
- The pointer-focus test passed in five full `interactive_demo` suites in this work batch, plus one separate focused 1/1 rerun. The earlier failure and each full-suite attempt are recorded in [the archive ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-05-readiness-review).
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 and validated the local app bundle. CUA observed the AX page tree and the pointer/keyboard actions listed above. The `setValue` attempt failed because the field is not exposed as settable; physical input and VoiceOver were not tested.
- GPT-6 Luna High's exact-SHA review of the source-bound evidence commit found a stale macOS platform note about the locked machine. The note is reconciled with the later same-day source-bound CUA recheck in `docs/platform/macos.md`.
- No tests, Clippy, render smoke or benchmark were rerun for this documentation-only pass. The in-progress `soft-hyphen` benchmark workload has baseline medians of 181.889 µs at 4 KiB and 4,582.646 µs at 64 KiB; these synthetic timings support no performance claim. The temporary font-shaping probe was removed.

## Remaining limits and next bounded target

The line-break implementation covers only two language-sensitive characters from the CSS Text Level 3 rule set. Its 2026 Candidate Recommendation Draft marks writing-system-specific adjustments at risk; the planner still uses a Unicode 15.0 baseline and this slice has no comparative performance evidence. The bounded language classifier does not validate all BCP 47 ordering, registry membership or every uniqueness rule. Do not describe the feature as complete CSS Text support.

Next target: audit CSS Text Level 3 `hyphens` and establish a deterministic `hyphens: none|manual` slice for explicit U+00AD opportunities only. The specification says `none` suppresses explicit hyphenation opportunities while `manual` honors them; automatic dictionary hyphenation requires language-specific resources and remains out of scope. First prove how the existing planner, shaping, line fragments and selection/copy path treat U+00AD. Only implement the slice if a taken break can show the conditional hyphen without mutating source text, copy order, ranges or shaping-cluster atomicity. Add width-boundary and no-break regressions; keep `auto` unsupported unless a suitable bounded language resource is available. See [CSS Text Level 3 hyphenation](https://www.w3.org/TR/css-text-3/#hyphenation).

Keep queues, text context and retained resources bounded; preserve existing source ranges, public APIs and deterministic output. Review every exact commit SHA with GPT-6 Luna High before creating the next commit. Keep the broader readiness goal active and do not claim full CSS 3.0, ES2026, native accessibility, cross-platform or production-browser readiness without evidence.
