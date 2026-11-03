# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`.
- Source HEAD before this handover commit: `4cb15d8fca52f29859d942ec249880c43beadc85`.
- The archive/current-handover commit is `98127674bb362ec30dfdd241a81d8300edabb10e`; its exact review found the missing existing-PR status below. Correction commit `6b619f0e6c8c96a91b637a492a8e9a6675717de5` records that status and passed exact review. Record the final handover commit's own SHA/review in the next handover.
- Existing PR: no PR found for `acolium:codex/product-readiness-css-js-2026-10-23` in a read-only search on 2026-11-03.
- No upstream is configured for this branch. This session did not push or create a PR.
- Preserve the user-owned `.gitignore` modification and untracked `latest_code_20261030a.zip` and `reference/`.
- `.github/workflows/` remains absent. The superseded handover history is preserved in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md); verify its historical statements against current source before relying on them.

## Target pursued

Investigate and address the ten remaining third-party static-review items against the committed tree, continue the bounded CSS text-transform work, repair the intermittent focus/input tests, and leave exact evidence without claiming overall product readiness.

## Completed

- Replaced the single pending owner-focus transition slot with bounded FIFO transition and deferred-input queues. Extracted queue logic from the large example into a production platform module. Tests cover window, pointer, radio and keyboard producers, order, saturation, stale results, and deactivation while work is pending.
- Made shaped-range mapping failure-safe. Empty, mid-codepoint, out-of-range and otherwise unmappable shaper ranges use deterministic original-text identity rendering; valid ligature expansion mappings remain supported.
- Preserved the existing public `TextTransform` enum variants and represented case/width/kana combinations in a compact sidecar. Transform phase order is case, full-width, then full-size-kana; supported permutations do not create one enum variant per combination.
- Kept the 16 MiB rendered-collection cap. Changed resources that exceed any transform budget deterministically use original text; `transform_budget_fallback_count()` reports a bounded count, excluding unchanged resources.
- Audited Final_Sigma context. It is deliberately scoped to one DOM text resource to keep source, rendered text and crosswalk ownership local and bounded. Split-node versus joined-node tests pin the boundary. CSS Text requires inline box boundaries to be ignored, so this remains an explicit conformance limit, not a spec-conformance claim. The rationale and next extension point are in [CSS text-transform evidence](../evidence/css-text-transform.md).
- Replaced bit-pattern adjacency checks for collapsed gaps with numeric exact coordinate equality. Signed zero compares equal; the deterministic ULP test preserves non-equal neighboring coordinates without an epsilon.
- Investigated the intermittent focus/replay failures. Added a FIFO dispatch-result barrier and corrected test-side assumptions about early/coalesced wakes, worker snapshot publication order, owner-focus completion and temporary queue contention. Every failed attempt and subsequent rerun is recorded below.
- Archived superseded handover sections in [NEXT_AGENT_PLAN.archive.md](NEXT_AGENT_PLAN.archive.md), fixed stale self-navigation text, retained the history in the same directory, and made this current handover concise.
- Tried the native preview acceptance path. The app could not be bound or launched through the available UI surface; exact remaining gaps are recorded under “Verification not performed.”

## Commits created or reviewed for this target

The implementation commits below received exact-SHA GPT-6 Luna High reviews with ACCEPT before the next commit. The first archive review found the existing-PR handover gap recorded in the following correction; the correction review accepted it.

- `36754fbf33e8cc74563fdfe2f9d6aad2162155c2` — `platform: queue owner focus transitions`.
- `7000267e6493d3705495d0caa508903dbc9f0c68` — `layout: fall back on unmappable shaped ranges`.
- `7892929a74a94b1591c2dfa6850e51787e8e1696` — `text: report transform budget fallbacks`.
- `f8977550dc6152fafd33b546df35cde9467bf9c6` — `text: document final sigma node boundary`.
- `81b674b7b8ea9dc57fa03418c2a5501faf12c0ec` — `layout: compare inline positions numerically`.
- `ed984703aea1074aa16cb183a894320f1b0f6f11` — `style: preserve text transform enum compatibility`.
- `bff3baf8c9c2e2a908e977b3c52950910d1009e5` — `browser: stabilize capacity wake regression`.
- `f84a6bd08b1e561ebd518dc705246a22c8340bb1` — `test: await owner focus before injecting events`.
- `a41d80c01d56e6f7f28eeaf2a3f205cb363da200` — `test: drain page updates before snapshot assertions`.
- `540bdabaa11d850c4a4a92260145aa2326b1742c` — `test: honor page worker admission and wake ordering`.
- `4cb15d8fca52f29859d942ec249880c43beadc85` — `docs: sync text transform readiness evidence`; exact review accepted it before this handover commit.
- `98127674bb362ec30dfdd241a81d8300edabb10e` — `docs: archive superseded handovers`; exact review found one medium handover gap, corrected by the next commit.
- `6b619f0e6c8c96a91b637a492a8e9a6675717de5` — `docs: record branch pull request status`; exact review accepted the correction.

The earlier composition commits `f3c228b934ba5d9803df89958ab66ad7749d28bd` and `02f3a25769f7836c1b6b275b4ed5e0cde0c65d25`, and the focus completion barrier `baf5da6d3919bc4d6e60f31fc0ca62f37bdeda00`, were also reviewed in the preceding work. Commit `1f053dc985636e457e49e3639caa1a5738faa5fe` was read as requested; it requires focused checks per commit and the applicable broader gate once per substantive code batch, without repeating unchanged expensive checks for documentation-only commits.

## Verification actually performed

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed after the final code commit. It passed formatting, workspace all-target check, workspace unit and doc tests, all workspace examples, and strict all-target Clippy. Example results: `interactive_demo` 302 passed; `native_render` 2 passed. Code did not change after this gate; later commits only updated documentation.
- The final focused PageWorker package run passed 194 unit tests and its integration groups (7 image-reference, 18 navigation URL, 13 stylesheet-reference, 1 snapshot test), plus doc tests.
- Focused corrections passed for `pointer_focus_waits_for_transition_result_before_replaying_input`, `queue_full_submission_wakes_the_owner_after_ingress_capacity_returns`, the five focus/default-control tests listed below, `retained_fixture_document_starts_a_worker_that_wakes_and_runs_delegated_action`, `space_submits_keyup_before_its_default_click`, and `worker_snapshot_preserves_generic_tabindex_focus_and_key_dispatch`.
- `./scripts/assert-no-ci.sh` passed. The transform documentation links were checked; the handover/archive link audit is still required after this file is added. `git diff --check` passed for the reviewed transform-doc commit and must be rerun on the final handover diff.
- The applicable transform evidence already records successful `render-smoke.sh` and ten native-render pixel baselines. Those establish the captured render cases only, not live input or performance.

### Intermittent-test attempts and reruns

- `pointer_focus_waits_for_transition_result_before_replaying_input` passed once, then a 20-run stress loop failed on iteration 4 at shutdown while the worker still owned the task. The event callback was not a completion signal. After the test-only FIFO dispatch-result barrier (`baf5da6d`), it passed 50/50 repetitions.
- The first broad gate failed `queue_full_submission_wakes_the_owner_after_ingress_capacity_returns`. An initial `--exact` filter selected zero tests and is not a pass. The correctly qualified focused test passed 1/1 and then 50/50 repetitions; the complete `acro-browser` package passed afterward.
- A later example run passed 297/302 and timed out in five tests: `external_checkable_controls_support_pointer_and_keyboard_defaults_without_scripts`, `external_reset_controls_support_pointer_enter_and_space_without_scripts`, `external_single_select_pointer_and_keyboard_defaults_are_bounded_and_script_free`, `external_text_controls_edit_without_fixture_scripts_and_keep_resources`, and `text_input_label_focuses_control_and_routes_committed_text`. The first targeted batch passed checkable and reset, then the single-select test still failed because the test pump did not drain the pending owner-focus transition. After the update helpers waited for that barrier, all five focused tests passed and the full examples passed 302 + 2.
- A subsequent broad run exposed `retained_fixture_document_starts_a_worker_that_wakes_and_runs_delegated_action`: a dispatch-result wake could precede snapshot publication. The test now consumes updates until the expected status appears; the focused rerun and full example suite passed.
- The next example run exposed `space_submits_keyup_before_its_default_click` (one-wake snapshot assumption) and `worker_snapshot_preserves_generic_tabindex_focus_and_key_dispatch` (temporary `Contended` admission treated as terminal). The Space test now uses the normal update consumer; the worker test retries only `Contended` with a bounded deadline and still requires `Queued`. Both focused reruns passed; the full examples passed 302 + 2, and the final complete local gate passed.

## Verification not performed

- No performance benchmark was run for the focus queue, text-transform composition, fallback counter or cross-node context. No performance or memory improvement is claimed.
- No live native pointer, keyboard, accessibility-tree or screen-reader acceptance was obtained. The app inventory exposed `Acrolium Preview` with bundle ID `dev.acrolium.preview`; `getApp` by bundle ID timed out twice, name lookup was invalid, selecting `target/AcroliumPreview.app` timed out, and an earlier LaunchServices `open -n` failed with `-10822`. The bundled command-line `--verify-interactions` path runs, but it does not expose a native window or accessibility tree. Physical click, drag, key delivery, focus traversal, AX semantics and clipboard acceptance remain unavailable.
- Windows and Linux native input/rendering were not verified. This work does not establish full CSS 3.0 or ES2026 conformance, and external-page JavaScript remains disabled.

## Before/after observations

- Owner focus changes formerly occupied one overwriteable slot in `interactive_demo.rs`; they now enter bounded production queues with correlated completion and ordered deferred input.
- Invalid shaper ranges formerly risked losing transformed text or aborting layout; they now fall back to original text before flow output is mutated.
- Text-transform composition now preserves the public enum and current source/copy mappings; budget fallback is observable and deterministic.
- The async regression was not reliably synchronized in tests. Worker completion, page snapshot publication and queue admission are now awaited according to their actual ordering, and the final broad gate is green.

## Known limitations / risks

- Final_Sigma context across adjacent DOM text resources remains unsupported and differs from CSS Text's inline-boundary rule; the boundary is covered and documented so Acrolium does not claim full CSS Text conformance.
- Native application acceptance could not be reached. Synthetic tests and renderer pixel checks do not replace it.
- CSS 3.0 and ES2026 are broad goals, not completed targets. The selected runtime/API checks are not a complete edition or web-platform conformance suite.
- No benchmark evidence supports performance claims.

## Why this agent stopped

The bounded static-review remediation target is addressed and reviewed, and its final local code gate passed. The application-level acceptance route is unavailable in this environment. The broader CSS 3.0 / ES2026 / user-interactivity readiness mission remains active; this handover does not declare product readiness.

## Next bounded target

Implement a bounded Final_Sigma context pass across adjacent DOM text resources in an inline text stream, so the supported lowercase subset can follow CSS Text's rule to ignore inline box boundaries. Preserve per-source selection/copy mapping and existing resource budgets; stop or use a deterministic conservative fallback if the aggregate context bound is exceeded. Treat this as a correctness change and make no performance claim without a matched benchmark.

## Invariants to preserve

- Keep the six public `TextTransform` enum variants and use the composed sidecar for supported combinations; apply case, full-width, then full-size-kana.
- Preserve original DOM text for script access, source ranges and copy; keep malformed shaping fallback deterministic and layout-safe.
- Keep transform, crosswalk, transition and deferred-input storage bounded; never overwrite focus transitions or resend stale results.
- Keep owner-focus queue behavior in production code rather than growing the large demo example.
- Do not add unsafe Rust, hosted CI, external-page scripts, a PR, or a push without authorization.

## Recommended first actions

1. Read the current transform pipeline in `crates/acro-text/src/lib.rs` and inline traversal in `crates/acro-layout/src/lib.rs`; confirm DOM node/text byte limits and where inline/out-of-flow boundaries are represented.
2. Define a bounded inline-text adjacency walk from CSS Text Level 3 §1.5 and `text-transform` §2.1, then add split-versus-joined Final_Sigma regressions before changing layout behavior.
3. Preserve resource-local source/rendered checkpoints and original-text selection/copy; test aggregate-budget exhaustion and malformed UTF-8/shaper boundaries.
4. Run focused package tests first, then the applicable broad local gate before the next handover. Benchmark only if making a performance claim.
5. If the Preview app becomes bindable, separately complete the native pointer, keyboard and accessibility acceptance matrix; record each observed action rather than inferring it from tests.

## Do not assume

- The preview app launch or CUA failure proves input behavior passes or fails.
- The fallback counter, queue length, renderer pixel baseline or synthetic benchmark is a process-RSS or latency result.
- Passing the full local gate means CSS 3.0, ES2026 or native accessibility is complete.
- The archived handover's historical branches, uncommitted files or next target still match current HEAD.

## PR / CI constraints

- Do not create a new PR or push without explicit human authorization.
- Keep `.github/workflows/` absent.
- Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`.
