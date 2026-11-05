# Superseded active handover snapshot — 2026-11-05

Copied from `NEXT_AGENT_PLAN.md` immediately before its rewrite, at source HEAD `9081544b956efe02c7f41a4121b84a6080ed9bfd`. The target, verification and next steps below describe the earlier checkpoint. The current handover is [NEXT_AGENT_PLAN.md](NEXT_AGENT_PLAN.md).

---

# Next Agent Plan

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`. Runtime source head: `da9948b986c71f9478c8b4899cdf68780556349b`; documentation commits `5de8d084` and `63a39343` follow it. This handover refresh is the current branch tip.
- Existing PR: GitHub search for the exact branch head returned no PR. No PR was created in this work.
- Preserve the user's `.gitignore` modification, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` remains absent.
- The previous active handover is archived [here](NEXT_AGENT_PLAN.archive-2026-11-05-before-handover-contract-refresh.md); earlier handovers and focus-test reruns are preserved in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target pursued

Investigate and close the ten remaining third-party static-review items against the committed tree, add the missing deterministic native accessibility dispatch-to-queue regression, and verify available native preview interaction through CUA. Preserve the broader CSS 3.0 / ES2026 JavaScript / user-interactivity readiness goal.

## Completed

- Findings 1–9 were verified against current production code and deterministic tests: bounded FIFO focus ownership; safe original-text fallback for invalid shaped ranges; composable `TextTransformComponents`; deterministic 16 MiB identity fallback with a bounded counter; bounded cross-inline final-sigma context with documented boundaries; numeric collapsed-gap comparison; the pointer-focus worker-shutdown fix; archived handovers; and focus/task queue extraction from the large demo.
- Finding 10: the running packaged macOS preview accepted a coordinate checkbox click, Tab/arrow radio selection, keyboard text entry, and native accessibility `SetValue`. The final CUA tree confirmed the checkbox, radio, text input, and textarea were restored after probing. Physical-device behavior and VoiceOver remain separate unverified checks.
- `da9948b` adds a Rust regression from native `SetValue` dispatch through current-tree/payload validation into the production browser queue. Exact-SHA reviews found no actionable findings on `da9948b`, `5de8d084`, and `63a39343`.
- Superseded handovers are archived; current and historical relative links were checked. The new active plan follows the mandatory handover structure.

## Commits created

- `da9948b986c71f9478c8b4899cdf68780556349b` — test native accessibility value submission through the production queue; exact review: no findings.
- `5de8d084823cda000a318fb675ce48aa11631680` — record current native CUA acceptance and refresh the handover; exact review: no findings.
- `63a393433f1b01688c63ad293f3873075a6eb13d` — refine the next CSS justification target from the current W3C draft; exact review: no findings.
- This contract-complete handover refresh is committed as the current branch tip.

## Verification actually performed

- `cargo +1.95.0 fmt --all --check` — passed.
- Focused native queue regression `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --lib native_set_value_action_submits_ordered_value_chunks_to_the_page_queue -- --nocapture` — passed 1/1.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --all-targets` — passed 71 library, 304 `interactive_demo`, and 2 `native_render` tests; one live HTTPS test was ignored.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` — exited 0, including workspace checks/tests/doctests/examples, strict Clippy, and the no-hosted-CI guard.
- `git diff --check`, `./scripts/assert-no-ci.sh`, and local Markdown target checks — passed; `.github/workflows/` is absent.
- CUA on the running preview verified pointer, keyboard, text-entry, and native AX `SetValue` paths. Details and restored values are in [native accessibility evidence](../evidence/native-accessibility.md).
- All three actual pointer-focus regression executions in the native queue batch passed; the exact rerun record is in [the archive ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation--2026-11-05-native-setvalue-regression).

## Verification not performed

- Exact-SHA review agents did not run tests; local test results above were run separately.
- No physical-device pointer/keyboard session, VoiceOver session, outbound clipboard acceptance, IME/composition acceptance, Windows/Linux run, or accessibility-path performance benchmark was available or performed.
- The running preview was built from source `34799812`. `da9948b` changes only a Rust test and documentation, so its runtime source matches the preview; no new bundle was built during this handover update.

## Before/after observations

- Before `da9948b`, native payload validation, queueing, and worker application were tested at separate seams. After it, one Rust test verifies native action dispatch through the production queue; the demo `PageWorker` path remains covered by source-bound CUA rather than one Rust end-to-end test.
- CUA toggled the checkbox, radio, and input values during the probe, then restored them. The full final accessibility tree showed the original states and values.
- No runtime behavior changed in commits `5de8d084` or `63a39343`; both are documentation-only.

## Known limitations / risks

- The macOS accessibility tree is flat and has incomplete ARIA mapping, accessible-name computation, text selection, and hierarchy.
- Physical hardware, VoiceOver, outbound clipboard, IME, and Windows/Linux runtime behavior remain unverified. No accessibility performance result is available, so no performance claim is made.
- Acrolium remains a limited preview, not a production-ready general browser or a fully conformant CSS 3.0 / ES2026 implementation.

## Why this agent stopped

- Completed target: all ten static-review items have a current-tree disposition, the available packaged-preview CUA acceptance ran, the native queue regression is committed, and the handover is current.
- The broader readiness objective remains active; this is a bounded stop, not a product-completion claim.

## Next bounded target

Investigate a bounded CSS Text Level 3 `text-justify: inter-character` implementation together with the required `distribute` alias. The [current W3C draft](https://www.w3.org/TR/css-text-3/#text-justify-property) marks the property at-risk, requires `distribute` to compute as `inter-character`, and requires justification to preserve required shaping ligatures. Implement only opportunities that can be tied to proven shaped-cluster boundaries while preserving source, hit, selection, and copy geometry and existing `auto|none|inter-word` output. Begin with deterministic same-text-segment style/layout tests; document cross-node and script-specific exclusions. If bounded cluster geometry cannot be proven, record the concrete reason and choose another supported CSS or JavaScript slice. Measure the changed planner/layout path before making any performance claim; do not claim full CSS Text conformance.

## Invariants to preserve

- Keep focus/input queues, transform resources, Unicode context, justification scratch, and stored accessibility values bounded and deterministic.
- Preserve public APIs, source ranges, copy order, grapheme/shaping clusters, cancellation/event ordering, and the current `auto|none|inter-word` justification behavior.
- Make one coherent verified local commit at a time. GPT-6 Luna High must review each exact commit SHA before the next commit.

## Recommended first actions

1. Recheck `git status`, branch, and current `TextJustify` parsing/style tests before coding.
2. Inspect `Flow::note_justify_opportunity`, `Flow::distribute_justified_line`, shaped cluster metrics, and [text alignment evidence](../evidence/text-alignment.md) to establish whether line-local cluster spacing can preserve paint/hit/selection geometry without unbounded retained shapes.
3. Add focused `inter-character`/`distribute` parser and layout regressions, then implement only the proven subset. Run the planner benchmark if the hot path changes, the relevant package suite, the local integration gate, and an exact-SHA Luna High review before the next commit.

## Do not assume

- CUA uses synthesized input; it does not prove physical-device behavior or VoiceOver acceptance.
- The single Rust native-value test does not execute the demo `PageWorker`.
- No accessibility benchmark, full CSS Text conformance, full ES2026 conformance, production-browser readiness, or Windows/Linux support is established.
- The current active branch has no PR association returned by the exact-head search; no push was made.

## PR / CI constraints

- Do not push or create a pull request without explicit human authorization.
- Keep `.github/workflows/` absent.
- Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`.
