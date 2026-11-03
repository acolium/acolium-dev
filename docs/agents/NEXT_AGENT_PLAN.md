# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source commit: `88cfda41c9d7e438287489953cbdfe8ca22bf035` (`layout: extend final sigma across inline text`), accepted by GPT-6 Luna High with no actionable findings. The prior handover commit `666c3acf5a319f3a490827feacb195047fd580d8` was reviewed with two documentation findings; this revision records the PR search and concrete next-target inspection steps. Record this correction commit's SHA and review in the next handover update.
- Read-only search on 2026-11-03 found no existing PR for `acolium:codex/product-readiness-css-js-2026-10-23`. This session created no PR and did not push.
- Preserve the user-owned `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`.
- `.github/workflows/` remains absent. Prior handover sections and their rerun chronology are preserved in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md).

## Target and disposition

Investigated all ten third-party static-review items against the committed tree, reconciled the existing work, and completed the remaining Final_Sigma context slice. Items 1–9 are implemented and covered; item 10's live native acceptance remains unavailable in this environment. This does not establish overall CSS 3.0, ES2026 or browser readiness.

1. Focus transitions use bounded production FIFO queues in `crates/acro-platform-macos/src/owner_focus.rs`. Tests cover mixed producers, saturation, stale results and window deactivation while pointer work is pending. The queue no longer lives in the large example.
2. Shaped-range mapping falls back to original-text identity before flow output changes. Tests cover malformed, empty, mid-codepoint, out-of-range and ligature-expanded ranges.
3. The six public `TextTransform` variants remain intact; `TextTransformComponents` composes case, width and full-size-kana without a variant per combination. Lowercase/full-size-kana uses the shared pipeline.
4. Changed resources that exceed the 16 MiB rendered-resource collection or other transform budgets deterministically use original text. `transform_budget_fallback_count()` exposes a bounded diagnostic.
5. Commit `88cfda41` adds bounded Unicode 17 Final_Sigma edge context across inline DOM text resources. The iterative pass skips `display:none` and out-of-flow subtrees, resets at block/flex-item and supported atomic-inline boundaries, counts source text even when its own transform is `none`, and preserves per-resource source/rendered/crosswalk ownership. Tests cover split/joined resources, both context directions, overlapping `Cased`/`Case_Ignorable`, hidden/out-of-flow text, `<br>`, and flow boundaries. Atomic handling follows the currently supported tag set; update it with future replaced-element support. See [CSS text-transform evidence](../evidence/css-text-transform.md).
6. Collapsed-gap adjacency uses numeric exact coordinate equality; signed zero merges and a one-ULP boundary remains distinct under deterministic tests.
7. The earlier `pointer_focus_waits_for_transition_result_before_replaying_input` failure was traced to treating a wake as task completion. A FIFO dispatch-result barrier now waits for the correlated result; after the change the test passed 50/50 repetitions. The complete prior failure/rerun chronology is in the archive.
8. Superseded handovers are archived with provenance and links; this current plan is the concise active checkpoint.
9. Queue and deferred-input logic is extracted to the production owner-focus module with deterministic saturation/reordering/deactivation coverage.
10. No live native pointer, keyboard, accessibility-tree, VoiceOver or clipboard acceptance was obtained. Earlier attempts to bind `Acrolium Preview` (`dev.acrolium.preview`) timed out twice; name lookup was invalid, selecting `target/AcroliumPreview.app` timed out, and LaunchServices `open -n` failed with `-10822`. Command-line interaction verification does not expose a native window or accessibility tree. Windows/Linux verification also remains open.

## Commits and verification

- `88cfda41c9d7e438287489953cbdfe8ca22bf035` — `layout: extend final sigma across inline text`; exact-SHA GPT-6 Luna High review: ACCEPT, no actionable findings.
- `666c3acf5a319f3a490827feacb195047fd580d8` — `docs: record static review remediation handover`; exact review requested the dated existing-PR search and concrete first-inspection guidance, corrected here.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` initially failed once in `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint` after 301/302 example tests, timing out at the synthetic “worker snapshot wakes the owner” wait. An initial `--exact` filter selected zero tests. The corrected focused test passed 1/1; the complete example suite then passed 302/302. A second full local gate exited 0 in 5m46s: workspace check, unit/doc tests, 302 interactive-demo tests, 2 native-render tests and strict all-target Clippy all passed. The timeout was not reproduced; no test workaround was added.
- The existing pointer-focus failure chronology and all earlier queue/snapshot reruns remain recorded in the archive. Do not infer that one later passing run erased an earlier failure.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo bench -p acro-layout --bench final_sigma_context` measured a 295.347 µs median per layout on a 2,649-byte, 394-node split-inline workload; reported context capacity was 2,458 bytes. This is a single synthetic characterization with no matched baseline, allocation profile or RSS measurement; no performance improvement is claimed.
- `cargo fmt --all`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. The no-CI guard reported no hosted CI configuration.
- No native window/input or accessibility acceptance was performed. Prior evidence has ten native-render pixel baselines and render-smoke traces; they do not replace live input checks.

## Before/after and limits

- Split inline text resources now choose Final_Sigma the same as the joined source stream for the covered CSS-visible inline boundaries, while source offsets, selection and copy remain resource-local.
- Transform budget fallback is observable and deterministic; the public transform enum remains source-compatible.
- The context benchmark is not a before/after comparison. Full Unicode casing, `capitalize`, complete CSS Text conformance, an accessibility tree/platform bridge, physical macOS input and Windows/Linux behavior remain open.

## Why this checkpoint stops

The static-review remediation is implemented, exact-reviewed, and green under the full local gate. The native application acceptance route remains inaccessible here. The broader CSS 3.0 / ES2026 / user-interactivity objective stays active; do not mark Acrolium ready.

## Next bounded target

Extend the existing on-demand fragment semantics toward a bounded accessibility tree for supported links and form controls. Start by reading `interaction_semantics` and `semantic_snapshot_exposes_fragment_roles_labels_focus_and_selection` in `crates/acro-interaction/src/lib.rs`, hit-test structures in `crates/acro-scene/src/lib.rs`, text/image labels in `crates/acro-paint/src/lib.rs`, and label/control relations in `crates/acro-dom/src/lib.rs`. Run `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-interaction semantic_snapshot_exposes_fragment_roles_labels_focus_and_selection` before changing behavior. Then add generation-scoped role/name/focus/selection coverage for the bounded link/control subset without putting tree construction on the input hot path. Keep platform-bridge and VoiceOver claims pending until native Preview can be reached.

## Invariants and release constraints

- Keep original DOM text as the source for script access, selection and copy; preserve malformed-shaper identity fallback and deterministic transform budgets.
- Keep transform, context, focus-transition and deferred-input storage bounded; preserve FIFO ordering and reject stale results.
- Do not add unsafe Rust or hosted CI. Do not push or open a PR without explicit authorization.
- Preserve `.gitignore`, `latest_code_20261030a.zip` and `reference/`.
- Do not infer CSS 3.0, ES2026, native accessibility or full browser readiness from package tests, the local gate, synthetic benchmarks or render pixels.
