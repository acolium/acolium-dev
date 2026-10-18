# Next Agent Plan — Interaction Verification Follow-through

Date: 2026-10-18

## Repository state

- Repository: `acolium/acolium-dev`.
- Base: latest `origin/main` at merged PR #13, `1584d309f5c8cf74260fd5593bde19810e8529be`.
- Branch: `codex/interactive-followthrough-2026-10-18`.
- Head: `7b51f876e726edeb9aca3480f9ec94199470236c`.
- PR: none exists at this handover commit. The user explicitly authorized a PR for this branch; submit it after the handover commit, then stop implementation until review and merge.
- Hosted CI remains prohibited; `.github/workflows/` is absent.

## Target pursued

Follow the latest merged handover's Phase 1 immediate target: expand deterministic fixture-demo interaction replay and provide a separate native macOS verification path with observable event, overlay and rebuild state.

## Completed

- Corrected the formatting-only issue in the merged image-drag redraw assertion so the required local gate runs.
- Expanded `interactive_demo` replay coverage for image drag while hovering a link, overlay invalidation after scroll and Back, pending link/image gestures across scene replacement, pointer-leave and focus-loss cancellation, 2× scale changes, and Shift-click text extension.
- Added a 16 KiB image-alt copy test in `acro-interaction`.
- Added opt-in `--verify-interactions` mode. It prints fixture hit-target coordinates and event/redraw/selection/overlay/generation/rebuild counters; normal demo mode does not log each event.
- Updated the interactive-demo evidence and macOS platform instructions with the diagnostic command, coverage, current measurements and verification limits.

## Commits created

- `26f3125ee6b575002a14568760ef6d007cded47d` — `test: format image drag redraw assertion`
- `7b51f876e726edeb9aca3480f9ec94199470236c` — `platform: add fixture interaction diagnostics`

## Verification actually performed

- Initial `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` failed only because rustfmt wanted the merged assertion split across lines. After the formatting-only commit, it passed on the merged baseline.
- Final `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed workspace check, tests, formatting, strict Clippy and no-CI assertion.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo` — 15 passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-interaction` — 27 passed, including the 16 KiB alt-text copy case.
- `CARGO_NET_OFFLINE=true cargo test -p acro-engine -p acro-paint -p acro-scene` — 32 passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — deterministic trace matched.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — all nine decoded-RGB baselines matched; tracked capture evidence was unchanged.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload` — at 10k regions: pointer miss 20.584/20.667 µs p50/p95, full drag 13.334/13.375 µs, first ArrowDown 16.292/16.375 µs, warmed 16-move ArrowDown 9.375/9.458 µs; caret index capacity 80,000 bytes. These are consistent with earlier synthetic measurements and support no new performance claim.
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` — passed.

## Verification not performed

- Real native hover, click, text/image drag, Command+C, clipboard write and Back were not exercised. Direct launch emitted LaunchServices/HIServices connection errors before a fixture event log was observed. A temporary `.app` launch registered as running, but `getAXStateAndScreenshot` timed out; the test process was closed.
- The diagnostic mode compiled and its counter classification is unit-tested, but its printed target map and live event counters were not manually observed.
- Double-click word selection is not represented by the current platform event contract.
- Windows/Linux behavior remains unverified.

## Before/after observations

- Before: the merged head's only local-check failure was a rustfmt difference in the reviewer-added redraw assertion. Formatting it changed no behavior; all workspace checks then passed.
- After: the expanded fixture replay and long-alt test pass. Pointer/scroll cases retain the same scene generation and rebuild count unless a resize/navigation intentionally replaces the scene. The native renderer's nine pixels remain identical.
- The new terminal diagnostics run only when `--verify-interactions` is passed. No benchmark result is claimed for the opt-in logging path.

## Known limitations / risks

- Native UI and clipboard acceptance remain unverified because the custom window could not be inspected through the available CUA bridge. The current diagnostic mode makes a human-run session observable but does not automate gestures.
- The demo has one window and no tabs; inactive-tab routing was not tested. Focus-loss cancellation is covered.
- Double-click word selection remains unsupported; do not infer it from Shift-click coverage.
- No hosted CI or non-macOS runtime verification was added.

## Why this agent stopped

- The bounded deterministic interaction-replay and native-observability work is complete and locally verified.
- The user requested PR submission and explicitly requires waiting for review/merge. After submitting this branch, do not continue implementation until that PR is merged.
- Live native gestures remain an unverified manual gate, not a failure in the deterministic CPU model.

## Next bounded target

After this branch's PR is merged, start a fresh branch from the latest `origin/main`, reread the then-current agent plan, and continue with Phase 2 input/accessibility foundations. Begin by checking demo-level keyboard event coverage for Tab/Shift+Tab, Escape, caret arrows/Home/End, image-link activation and focus-loss behavior; add only missing replay cases. Then define a small backend-neutral role/label/selection metadata contract if it can be verified without claiming a VoiceOver bridge. Revisit double-click only after defining an explicit click-count/timing contract at the platform boundary.

## Invariants to preserve

- Fixture routing remains explicitly allowlisted; no external URL loading, filesystem access or script execution.
- Scene/node identities remain generation-scoped; stale requests and gestures are cancelled after scene replacement.
- Pointer motion and scroll update hover/overlay/transform state without parsing, styling, laying out or rebuilding page vertices.
- Image selection stays atomic; alt text is copied only for explicit Copy and bitmap clipboard export is not claimed.
- Preserve shaped-cluster/grapheme caret boundaries, logical copy order, paint order, bounded history and demand-driven redraw.
- Keep diagnostic counters/logging opt-in and avoid unbounded retained state.

## Recommended first actions

1. Confirm this PR has merged; do not build on its unmerged branch.
2. Fetch `origin/main`, create a fresh branch from its current head, and reread `AGENTS.md`, `MASTER_AGENT_PLAN.md`, and `NEXT_AGENT_PLAN.md`.
3. Revalidate current test status and inspect the `interactive_demo` event mapping before adding Phase 2 behavior.
4. Use `CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions` for a human-run native session when the CUA bridge is available.

## Do not assume

- CPU replay proves native event delivery or `pbcopy` success.
- Native pixel smoke proves the interactive demo's live gestures.
- A benchmark p50 is end-to-end keyboard latency or RSS.
- The existing interaction controller tests imply all corresponding demo/platform event paths are covered.

## PR / CI constraints

- The user explicitly authorized a PR for this branch. Submit the completed evidence and wait for reviewer review and merge before any further implementation.
- Do not add hosted CI or `.github/workflows/` without explicit user authorization.
