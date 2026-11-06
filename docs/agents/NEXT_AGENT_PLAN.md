# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`; source head: `8a6f8bb1038d3bca838dd03681ea5feb7d09fa0d`; exact evidence revision reviewed before this plan refresh: `6748ed043160ffb2e7e09d60095fbc8e20a116b6` (parent of this handover commit).
- The branch has no configured upstream in `git branch -vv`; no PR lookup was performed. Do not push or open a PR without authorization.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent.
- The superseded handover is preserved verbatim in [the archived snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-turkic-lowercase.md). Earlier run history remains in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target pursued

Reconcile all ten third-party static-review items against the current committed tree, complete bounded Turkish/Azerbaijani lowercase context, verify the intermittent interaction-test failure, and retry native acceptance from a current-source preview.

## Completed

- Findings 1–6 are covered in the current tree: focus transitions use a bounded FIFO with mixed-producer, saturation, stale/reordered-result and deactivation tests; invalid shaped ranges take the original-text fallback; `TextTransformComponents` composes case/width/kana while preserving the public enum; the 16 MiB identity fallback is deterministic and counted; Final_Sigma scans adjacent visible inline text with tested reset boundaries; collapsed-gap coordinates use numeric `f32` equality with signed-zero and one-ULP tests.
- Finding 7: the focus-transition test waits for its correlated worker result before teardown. The separate implicit-Enter test flake was a coalesced update wake before dispatch completion; `85bffbd` waits for the exact result ID.
- Findings 8–9: the stale handover is archived and the production `OwnerFocusQueue` owns bounded queue state; app-level event replay still remains in the large demo.
- Finding 10 is only partly verified. The current-source preview packaged and signed successfully. CUA attachment by bundle ID and bundle path each timed out after 60 seconds; the app inventory listed it as running, but no window, AX tree, screenshot or native interaction was returned. The executable hash and exact outcomes are in [the source-bound CUA record](../evidence/native-accessibility.md#current-source-preview-attach-attempt-bounded-turkic-lowercase-2026-11-06).
- `8a6f8bb` adds bounded Unicode 17 `tr`/`az` lowercase `Not_Before_Dot`, `Before_Dot` and `After_I` context across adjacent inline text resources. The CSS Text evidence and roadmap now reflect the implementation and its editable-value/placeholder limit.
- Cap decision: deterministic identity rendering at the 16 MiB collection cap is accepted as bounded degraded behavior; the public fallback counter is the diagnostic. There is no user-visible warning today.

## Commits created

- `85bffbd76857a56e8c12c721cffa2194f6487960` — `test: wait for correlated form click result`.
- `8a6f8bb1038d3bca838dd03681ea5feb7d09fa0d` — `text: support bounded Turkic lowercase context`; exact-SHA review found no actionable findings. The reviewer could not independently regenerate the combining-class table because its pinned extracted input file is absent.
- `fb6b14a3d483985344ae0be26139b2baf2d63e5a` — `docs: reconcile Turkic text transform handover`; exact-SHA review identified a missing source-bound native evidence record, corrected in this follow-up.
- `6748ed043160ffb2e7e09d60095fbc8e20a116b6` — `docs: record current-source preview attach result`; exact-SHA review confirmed its source-bound evidence and found the handover revision field needed an exact OID.
- This plan refresh is committed as the current branch tip, a child of `6748ed043160ffb2e7e09d60095fbc8e20a116b6`. Its own OID is the containing Git commit and cannot be embedded in its tree.

## Verification actually performed

- Four `./scripts/check-local.sh` attempts in the locale batch ran `pointer_focus_waits_for_transition_result_before_replaying_input`; it passed in all four. Run 1 had 304/304 demo tests, then Clippy failed on an `acro-text` collapsible-if. Run 2 had 303/304 because `external_get_forms_submit_through_implicit_enter_once` failed; pointer-focus passed. Run 3 had 304/304, then Clippy failed on four `acro-layout` lints. Run 4 had 304/304 and the full local gate exited 0. The complete per-run record is in [the archive ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation-2026-11-06-locale-context-batch).
- The implicit-Enter test passed once focused and 10 direct repetitions. The two focused locale-context regressions passed; the four Unicode combining-class generator tests passed.
- `cargo +1.95.0 fmt --all -- --check`, generator `rustfmt --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 bench --locked -p acro-layout --bench text_transform_locale` recorded `tr`/`en` lowercase output at 1,280/1,600 rendered bytes, context capacities 6,439/5,399 bytes and medians 777.812/779.850 µs per layout. This is workload characterization only; no performance improvement is claimed.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` rebuilt and validated `target/AcroliumPreview.app` from `8a6f8bb`; the executable SHA-256 was `97d4629a07ed6b2867cc91f4bd22e9ceb012fd934fcd6e118f3f6c21e0a8d14e`. Both CUA route outcomes are recorded in the linked source-bound evidence.
- All changed Markdown local-link targets were checked; the complete documentation diff and `git diff --check` passed before commit.

## Verification not performed

- CUA `getApp("dev.acrolium.preview")` and `getApp("/Users/cyfung/Documents/GitHub/acolium-dev/target/AcroliumPreview.app")` each timed out after 60 seconds. `cua.computer.launch_app` was unavailable in the initialized API. No native pointer, keyboard, AX, VoiceOver, clipboard, IME/composition or current-source GUI acceptance was observed; Windows/Linux runtime acceptance is also absent.
- The Unicode combining-class table could not be independently regenerated from the pinned `DerivedCombiningClass.txt`, which is not checked into this repository. The reviewer verified checked-in lookup/parser behavior and regressions.
- No allocator/RSS measurement or accessibility performance benchmark was run. Full CSS 3.0, ES2026, cross-platform behavior and general-browser readiness remain unproven.

## Before/after observations

- Turkish/Azerbaijani lowercase now removes the dot above in `I` sequences that satisfy the bounded Unicode context, including across adjacent text resources; English/default mapping and source text/copy remain unchanged. The synthetic locale benchmark records the changed `tr` rendered-byte count, not a speed claim.
- The implicit-Enter flake now waits for the exact correlated result instead of treating any worker wake as completion. Four full-suite focus-test executions all passed in this batch.
- The current-source bundle is valid, but the CUA bridge did not expose its window or accessibility tree. Native acceptance is therefore still open.

## Known limitations / risks

- Locale casing recognizes only the bounded supported `tr`/`az` tags and Latin-script rules; locale-aware editable values/placeholders remain unsupported. CCC provenance cannot be independently regenerated without the pinned extracted input.
- Final_Sigma and Turkic context cross supported adjacent inline text resources and reset at documented block/flex-item, break and atomic-inline boundaries; this is a bounded subset, not general CSS Text conformance.
- The identity fallback at the 16 MiB transform cap preserves determinism and memory bounds but can visibly omit a requested transform; callers must inspect the bounded diagnostic counter.
- Native pointer, keyboard and accessibility acceptance remains unverified because app attachment failed. No performance claim follows from the available benchmark.

## Why this agent stopped

The static findings are reconciled against source and tests, and the locale slice is committed and reviewed. The provenance finding on `fb6b14a3` is corrected in `6748ed04`; this plan refresh addresses that review's exact-OID handover request. Current-source packaging succeeded; native acceptance is blocked by the CUA attachment timeout. Continue with the next bounded CSS/user-interactivity gap while keeping the broad CSS 3.0 / ES2026 readiness goal active.

## Next bounded target

Resolve the `text-transform` contract for supported input/textarea display text, beginning with placeholder hints and live values. Reconcile CSS Text and placeholder pseudo-element requirements against the existing negative regression `full_width_text_transform_does_not_change_input_placeholder`; implement only the supported display mapping while preserving the underlying value, UTF-8 caret/selection offsets, copy contents, placeholder source-less hit mapping and the 4,096-byte render bound. Add deterministic style/layout/paint/interaction regressions. If the specs exclude the behavior for these control surfaces, document that boundary with a source-backed explanation instead of changing output.

## Invariants to preserve

- Keep `TextTransform` and `TextTransformComponents` compatible; preserve case → full-width → full-size-kana order, original source/copy semantics, and bounded context/resource/crosswalk storage.
- Keep queue behavior correlated and FIFO; do not move unbounded app coordination into engine code.
- Review every commit's exact SHA with GPT-6 Luna High before making the next commit. Keep `.github/workflows/` absent; do not push or create a PR without explicit authorization.
- Preserve `.gitignore`, `latest_code_20261030a.zip` and `reference/`. Do not claim full CSS 3.0, ES2026, native, cross-platform or performance readiness without evidence.

## Recommended first actions

1. Read [CSS text-transform evidence](../evidence/css-text-transform.md), [placeholder evidence](../evidence/css-placeholder.md), and [text-input render bounds](../evidence/text-input-render-bounds.md).
2. Inspect `full_width_text_transform_does_not_change_input_placeholder` and the style/layout path for live control values before editing.
3. Establish the exact specification support and baseline source/value/caret/copy/paint behavior; add one focused regression before implementation.
4. Run affected crate tests and the applicable local gate for the completed code batch; update this handover with each actual pointer-focus test rerun.

## PR / CI constraints

- Do not create a new PR without explicit human instruction.
- Do not add hosted CI; `.github/workflows/` must remain absent.
- Do not push without explicit authorization.
