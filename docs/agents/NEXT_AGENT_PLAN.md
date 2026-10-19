# Next Agent Plan — Interaction Foundation Continuation

Date: 2026-10-20

## Repository state

- Repository: `acolium/acolium-dev`.
- Branch: `codex/interaction-followthrough-2026-10-20`, created from the latest `origin/main` after PR #14 merged.
- Base: `3df3b096fd6281359ffe88dbdc12224e98f75949` (`Merge pull request #14 ...`).
- Code head before this handover: `2b6db3e` (`interaction: extend input workload coverage`).
- This branch contains three local implementation commits plus the handover commit. No hosted CI configuration was added.
- The user explicitly authorized a PR for review. After submitting it, wait for the reviewer and merge; do not start another implementation phase or branch while it remains unmerged. Do not merge it or add hosted CI.

## Target pursued

Continue the merged interaction plan in one uninterrupted pass: strengthen deterministic text/image gesture coverage, expose a backend-neutral semantic snapshot, advance the input workload evidence, and proceed toward visible overflow clipping only when its required rendered evidence can be produced.

Preserved invariants include scene-generation safety, DOM-order text copy, grapheme/shaped-cluster caret boundaries, redraw-on-visible-overlay changes, no HTML/style/layout work on pointer-only events, bounded retained buffers, and separation of fixture navigation from production URL/network policy.

## Completed

- Extended the interactive demo replay with linked-image click/drag behavior, allowlisted fixture navigation, Back to a scrolled fragment, post-focus-loss and 2× coordinate clicks, and mixed-direction selection across nested inline wrappers. The added linked-image replay verifies selection/copy without unintended navigation or pipeline rebuild.
- Added an on-demand `InteractionSemantics` snapshot with fragment text/image roles, borrowed visible-text/alt labels, associated link node, focus and selection flags. It builds only when queried, is outside the input event path, and does not claim complete accessible names, a semantic tree or VoiceOver.
- Extended `input_workload` to 1k/10k/100k one-character regions, p50/p95/p99 output, pointer hit testing at varying scroll transforms, full-fixture drag/copy, and a deterministic 10k-grapheme mixed LTR/RTL shaped-cluster line. The change is benchmark coverage only; no runtime optimization was justified by these synthetic measurements.
- Recorded benchmark environment, commands, two final runs, capacities, workload limits and native evidence boundaries in `docs/evidence/interactive-demo.md` and the performance/testing documents.
- Stage 3 overflow clipping was not implemented. Its correctness spans draw commands, link/text/image hits and selection overlays; required native pixel evidence is unavailable on this host. Deferring that behavior change follows the proof rule.
- No production URL resolver or network capability was added. The current demo retains its bounded offline fixture resolver and history. The plan's conditional network work remains gated on explicit authorization.

## Commits created

- `7e9a5cd` — `test: cover linked image and mixed text selection`
- `c35133c` — `interaction: expose semantic selection snapshot`
- `2b6db3e` — `interaction: extend input workload coverage`
- The final handover commit updates this plan.

## Verification actually performed

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed on the implementation and evidence state before the handover-only edit; workspace tests and local checks completed, with no hosted CI configuration.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo` — 17 passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-interaction` — 28 passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-engine -p acro-paint -p acro-scene` — 18 engine, 7 paint and 8 scene tests passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — deterministic trace matched its fixture.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload` — passed twice on macOS 14.7.1 arm64, Rust 1.95.0. At 100k regions, pointer-miss p50 was 225.083/226.625 µs; first ArrowDown p50 was 157.084/157.000 µs; warmed 16-key vertical batch p50 was 10.584/10.625 µs; pointer-after-scroll p50 was 95.834/96.333 µs. Caret-index capacity was 800,000 bytes and text-selection rectangle capacity 2,097,152 bytes. The 10k-cluster mixed-bidi shaped line measured first ArrowRight p50 at 189.250/189.292 µs and 16-key batch p50 at 3,056.375/3,065.666 µs. Exact p50/p95/p99 records and caveats are in `docs/evidence/interactive-demo.md`.
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` — passed.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — failed before capture. LaunchServices returned `NSOSStatusErrorDomain Code=-10822 (kLSServerCommunicationErr)`. No native pixels were captured or baselines changed.

## Verification not performed

- Native rendered clipping/overlay behavior, native demo input, clipboard delivery and macOS accessibility bridge; the current host cannot launch the capture application through LaunchServices.
- Real system shaping, process RSS/allocator bytes, OS scroll dispatch, representative website input latency, and Windows/Linux runtime behavior. Current input workloads are synthetic and do not support a general browser-performance claim.
- Production URL/network behavior; no such capability exists in this scope.

## Before/after observations

- The merged baseline had 16 interactive-demo replay tests and 27 interaction tests; this branch has 17 and 28 respectively. The engine integration suite remains at 18 passing tests.
- The semantics API adds a requested fragment-level query surface while leaving event-time behavior unchanged. Selection annotation builds one temporary node-order map only for a non-collapsed selection; no complete accessibility model is claimed.
- Tenfold increase from 10k to 100k synthetic hit regions increased pointer-miss median from about 20.5 µs to about 225 µs. The two final 100k runs had close medians; p99 values are sample-sensitive. A per-fragment index retains 8 bytes per region on this 64-bit host. No spatial index was added because the evidence is synthetic and does not establish a representative workload or acceptable retained-memory tradeoff.
- The scroll-transform measurement samples fixture link hit testing at multiple document offsets; it is not native scroll handling. The overlap fixture resolves the topmost last-painted hit and does not measure scanning through a dense overlapping stack.

## Known limitations / risks

- Overflow clipping remains unimplemented. A visually clipped item must not stay clickable, and its selection overlay must obey the same clip as its text/image. Do not change this behavior without CPU regressions and native rendered evidence.
- The semantic snapshot is per paint fragment and may repeat labels for fragments; it does not group nodes or compute accessible names.
- The long-line workload uses deterministic synthetic glyph clusters, not HarfRust/system shaping. Current measurements omit allocator/RSS and platform dispatch.
- The fixture resolver's restrictive scheme/path/fragment allowlist is not a general URL parser or production navigation policy. Do not add network loading, redirects or OS URL-handler calls without explicit authorization and the typed negative-tested policy required by the master plan.
- `.github/workflows/` must remain absent unless the user explicitly authorizes hosted CI.

## Why this agent stopped

- Status: genuine blocker for the next behavior-changing phase.
- Details: Stage 3 requires exact rendered evidence, but the native capture command fails before opening the application with LaunchServices `-10822`. Safe CPU-side interaction, semantics and benchmark work has been completed and committed. No further rendering change can be justified until a working capture/window environment is available.

## Next bounded target

After this branch's PR is merged, verify the merge and latest `origin/main`, create a fresh branch from that latest `main`, then reread the latest `NEXT_AGENT_PLAN.md` and relevant architecture/testing/performance docs. The next target is the smallest CSS `overflow: hidden` block-clipping slice: first pin paint/hit/selection boundaries in deterministic CPU tests, then carry the same bounded clip through draw commands and the macOS renderer. Preserve output outside intentional fixtures and compare exact pixels; a clipped target must not receive hits or paint selection outside its clip. If the native capture path is still unavailable, defer the behavior change and document the blocker while doing only safe independent work. Keep network capability gated on explicit authorization, keep hosted CI disabled, and wait for reviewer merge before starting another implementation branch.
