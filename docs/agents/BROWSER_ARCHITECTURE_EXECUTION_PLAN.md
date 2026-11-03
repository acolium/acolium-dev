# Acrolium production architecture: local agent execution plan

Date: 2026-10-29. Target branch:
`codex/product-readiness-css-js-2026-10-23`.

This is a **standalone new workstream**, not a replacement for
`docs/agents/MASTER_AGENT_PLAN.md` or `docs/agents/NEXT_AGENT_PLAN.md`. Read
those documents and `AGENTS.md` in full first. A different agent is actively
committing CSS/JS work to the same branch; preserve it. The patch accompanying
this plan intentionally only creates new files.

## 0. Source provenance and outcome of static review

- Input: attached archive `latest_source_20261029a.zip` (also supplied as
  `(1).zip`; observed SHA256 match). **The archive has no `.git` directory.**
- This workstream has not checked out or modified the remote branch and cannot
  prove that the current moving branch matches the input archive. Revalidate
  against its *current* HEAD before applying anything.
- No Rust compiler/Cargo executable was available in the analysis workspace;
  no Rust build, tests, browser execution or performance benchmarks have been
  run as part of this review.
- The patch changes only docs, a deterministic standard-library Python
  fixture generator, a conservative metrics comparator, and regression tests.
  It makes **no production behavior
  change**. It is not a security audit or a production-readiness claim.

### Important inspected current-state facts

| Area | Inspected path | Evidence and risk |
| --- | --- | --- |
| Multi-tab lifecycle | `crates/acro-profile/src/lib.rs` | Ledger reports accounted state, not actual page/process reclamation |
| Execution | `crates/acro-browser/src/page_worker.rs` | Per-page worker thread with a 2 MiB configured stack; not a shared browser-wide scheduler |
| Snapshots | `crates/acro-browser/src/document_snapshot.rs` | Coalesced pending snapshot does not erase full-document clone cost |
| Layout/paint | `crates/acro-engine/src/lib.rs` | Existing category instrumentation does not equal total process footprint |
| Long text | `docs/evidence/display-text-retention.md`, `docs/evidence/shaped-text-retention.md` | Significant retained fragment/display memory and pathological input amplification; use as profiling clues, not generalized production benchmarks |
| Platform | `crates/acro-gpu-wgpu/src/lib.rs`, platform examples | Practical GPU/browser path currently macOS-centered; other desktop targets need end-to-end validation |

User-facing goal: a **small, cross-platform, responsive and memory-efficient
production browser under multi-tab/window/iframe/worker workloads**. Do not
assume that same-origin tabs share mutable DOM or a JS heap, nor that a service
worker is owned by one tab. Do not trade away web semantics or origin isolation.

## 1. Global target, invariants and definition of done

**Bounded target for this handoff:** Land the additive architecture/measurement
scaffold from the patch, then implement the maximum number of *individually
proven* architectural slices from Sections 4–8 with current source evidence.
Stop a slice if its correctness or performance cannot be verified; continue
other safe slices. The full production-browser objective is the long-term
direction, not an assertion that this task can finish it in one session.

Invariants across every commit:

1. Current CSS/JS work remains intact. No lost, overwritten or silently
   rebased changes from the other agent. One writer to an index/worktree at a
   time; same-branch Git history **does not prevent filesystem/index races**.
2. Existing supported HTML/CSS/DOM/JS, rendering and input behavior remains
   unchanged unless an explicitly tested correctness fix is in scope.
3. No global sharing of mutable `Document`, DOM nodes, JS objects or per-page
   event loops. Respect browsing-context groups, agent clusters and storage
   partition boundaries. Cross-origin data isolation is mandatory.
4. No new unbounded queues, allocations, caches, recursion, callbacks, worker
   lifetimes or background CPU. Every sharing mechanism has release/eviction.
5. No new unsafe engine Rust; no sandbox reduction to improve performance.
6. Do not claim process RSS improvement from a ledger, counter, queue length,
   heap estimate, or synthetic fixture. Measure actual process/OS memory.
7. No new PR, hosted CI workflow, force push, commit-history rewrite, or
   independent publication. Keep `.github/workflows/` absent.
8. Before/after correctness and cost evidence for every behavior change, with
   p95/p99 foreground response where applicable. Do not assert gains without
   measurements; label unknowns.
9. Commit one green, reviewable concern at a time; maintain a committed
   `docs/agents/NEXT_AGENT_PLAN.md` for the next agent on *every session*.

For each candidate change write in a short evidence note:
`Target / Scope / Invariants / Baseline / Change / Tests / Before-after /
Non-goals / Residual risk / Stop condition`. Keep tests and data in the repo
when small and relevant. Prevent benchmarking workloads from escaping into
the production binary.

## 2. Apply the supplied additive patch safely

The ZIP's `PATCH.diff` uses Git's `a/`/`b/` paths rooted at the repository
root. An overlay copy is also included for inspection and manual fallback.

1. Coordinate with the CSS/JS agent for a momentary **exclusive commit/index
   window**. If the same worktree is in use, wait for its commit to finish; do
   not move its files. An independent clone with a known serial integration
   window is also acceptable.
2. Confirm `git branch --show-current` is the exact target branch and inspect
   `git status --short`, `git log -5 --oneline`. Record the actual HEAD and
   compare with the snapshot; do **not** check out an older commit or reset.
3. Read `AGENTS.md`, both mandatory agent plans and subsystem docs. Inspect
   every file named by `PATCH.diff`; if any target already exists, compare
   contents and resolve manually rather than overwriting it.
4. From repository root, run `git apply --check /path/to/PATCH.diff`. If it
   fails, inspect `git apply --stat` and the live tree. Do not pass `--reject`,
   `--3way`, `--force`, or use blind path overwrite.
5. When clean, run `git apply /path/to/PATCH.diff`. Immediately inspect
   `git status --short`, `git diff --check`, and the content of the seven new
   files. The patch should create exactly the paths listed in Section 3.
6. Commit separately as Section 3 directs. `git add` only named files;
   inspect `git diff --cached` before each commit. Refresh the branch state
   after each commit, especially if the other agent resumed.

The commands are illustrative; never copy a placeholder path blindly. In a
shared worktree, `git commit` must be serialized even if files do not overlap.
If a file already exists and is identical, it can be skipped with an evidence
note; if different, stop only this integration and seek a semantic merge.

## 3. Five proposed initial commits (from supplied patch)

| Order | Commit message | Exact staged paths | Required verification |
| --- | --- | --- | --- |
| A | `architecture: specify browsing context and agent isolation` | `docs/architecture/06-browsing-contexts-and-agents.md` | Read contract against live code and standards; `git diff --check` |
| B | `performance: define multitab measurement contract` | `docs/performance/01-multitab-memory-and-latency-methodology.md` | Cross-check OS metric semantics; `git diff --check` |
| C | `testing: add deterministic multitab fixture generator` | `scripts/generate_multitab_fixtures.py`, `scripts/test_generate_multitab_fixtures.py` | Python tests, two identical-output runs, manifest hashes, no network |
| D | `performance: add conservative multitab metric comparison` | `scripts/compare_multitab_metrics.py`, `scripts/test_compare_multitab_metrics.py` | Python comparator tests, reject mismatched units, sparse p99 suppression |
| E | `agents: hand over browser architecture execution plan` | `docs/agents/BROWSER_ARCHITECTURE_EXECUTION_PLAN.md` | Verify references and live branch assumptions; `git diff --check` |

Run:

```sh
python3 -B -m unittest scripts/test_generate_multitab_fixtures.py scripts/test_compare_multitab_metrics.py -v
python3 scripts/generate_multitab_fixtures.py --out /tmp/acrolium-fixtures-unique --tab-counts 1,10,50
```

Choose a new temporary output directory on every execution: the generator
intentionally refuses to overwrite any existing directory. The generated
HTML/JS is an **input corpus**, not a browser pass. The scenario's two test
origins must be mapped to isolated local test servers before any iframe test.
It is fine for local agent to re-scope a doc after checking current code; do
not commit an inaccurate contract mechanically.

Before each coherent commit, run focused checks appropriate to its changes.
Run the applicable broader local gate at the end of a substantive code batch,
or earlier when its risk requires it, as specified by the master plan.
Never claim a test passed if it was not run. Only the nine Python fixture and
comparison tests were run in the analysis environment.

## 4. Phase I — Measure the actual 1/10/50-tab cost

**Target:** Explain and bound retained CPU/GPU memory and foreground tail
latency as the number and diversity of live browsing contexts grow.

**Scope:** Instrumentation and benchmark harness first, with no behavioral
changes. Add coherent typed counters for live `Document`, snapshot clones,
styles, layout fragments, display lists, scene, decoded resources, JS heaps,
worker stack reservations, compositor surfaces, and cache allocations.

**Execution:**

1. Snapshot baseline `cargo test --workspace` and available platform smoke
   tests. Record toolchain and build profile. Compare current `memory_stats()`
   categories to allocator and OS measurements; explicitly label estimates.
2. Build a harness that opens multiple top-level tabs/windows **only as far
   as current browser functionality truly supports**; use fixtures for future
   cases and mark them pending. Add deterministic open/switch/background/close
   sequences. No synthetic tabs presented as live tabs.
3. Separate allocation ownership from resource sharing: avoid double-counting
   `Arc` backing allocations while still measuring retained capacity. Record
   per-instance and browser-wide totals.
4. Add process-tree memory sampling as platform-specific backends, expose
   comparable named metrics but never equate Windows working set with Linux
   PSS. For macOS use official task/footprint interfaces; for Windows private
   commit/working set; for Linux `/proc/*/smaps_rollup` and memory PSI where
   available. Account for child renderer/GPU processes.
5. Capture event-to-paint latency distribution, tab switch latency, CPU and
   page faults. Sample warm/cold, foreground/background, after-close and
   after-pressure. Include idle baseline and overhead from instrumentation.
6. Record repeatable source HEAD/fixture hashes, OS/hardware, logs and raw
   samples. Benchmark 1/10/50 on supported configurations. Compare only
   matched before/after conditions; use medians and robust tail data.

**Accept:** observation-only changes pass existing tests, instrumentation
doesn't materially degrade latency, metrics agree with allocator/OS sanity
checks and include all relevant children. **Stop/defer:** unsupported browser
features or OS counters without faithful interpretation. **Non-goal:** promise
superiority over Chrome/Firefox from these synthetic cases.

Suggested separate commits: render memory-accounting correction; browser
workload harness; each OS sampling backend; measurement evidence. Preserve
existing public struct/API semantics unless migration tests prove equivalence.

## 5. Phase II — Remove provable copy and retention costs

**Target:** Reduce retained byte growth and transient allocation churn with
identical output and lifecycle semantics.

Candidate A — snapshot copies:

- Trace `acro-browser/src/document_snapshot.rs`, worker publication and UI
  consumption. Measure clone frequency, bytes, write lock duration, dropped
  queued snapshots, navigation generation and peak heap. A bounded one-slot
  queue only caps *count*, not clone allocations or retained previous scene.
- Prefer immutable versioned render input/structural sharing **only after**
  confirming ownership and mutation isolation, with an explicit consumed
  version and stale-generation guard. Never let UI see partly mutated DOM.
- Compare complete scene output, dispatch ordering, undo/reload behavior and
  1/10/50 memory and tail latency. If cloning is already negligible in measured
  workloads or design complicates correctness, leave it alone.

Candidate B — long text:

- Reproduce `display-text-retention` and `shaped-text-retention` cases with
  accurate allocations, text wrapping, scroll and scene comparisons. Distinguish
  retained full-page layout, viewport culled render commands and visible
  rendering. Preserve accessibility/selection/search geometry.
- Introduce bounded visible-fragment rendering, virtualized indexing or
  carefully scoped on-demand shaping in an isolated experiment. Preserve
  line-break and glyph positioning invariants; measure CPU cost of repeated
  scrolling and worst-case p99, not memory alone.

Candidate C — incremental updates:

- Map selectors/style dependencies, mutation categories, frame scheduling
  and invalidation. Use fast paths only for changes whose affected range is
  proven (e.g. local visual property). Protect descendant/sibling selectors,
  layout inheritance, focus, pseudo-classes, overflow, text selection and
  iframes. Require differential scene/DOM tests against full recompute.

Candidate D — immutable resources:

- Before deduplication, measure duplicate decoded images, text backing and
  font shaping across unrelated documents; evaluate partition-keyed immutable
  caches with byte caps, eviction, lock contention and origin tests. Do not
  create a globally shared mutable CSSOM/QuickJS runtime.

For each candidate: baseline, one small change, unit/property/differential
tests, one-platform benchmark, inspect all changed output and regressions,
commit only if Pareto-safe. Keep feature-flag rollback until evidence is broad.
**Deferred:** aggressive text virtualization or concurrent DOM work until
input-to-paint behavior and semantics are testable.

## 6. Phase III — Real browsing contexts, frames, agents and workers

**Target:** Make 1/10/50 *real* tabs/windows viable with correct HTML/worker
event loops and origin isolation, not fake ledger entries.

1. Extract `BrowsingContextId`/`DocumentId`/`AgentClusterId` with generation
   tags and a registry, initially preserving single-page behavior exactly.
   Tests: open/close/reopen, navigation races, stale callback rejection.
2. Introduce browser-owned context trees, history, focus, window ownership,
   navigation epoch and per-context lifecycle. Establish correct same-origin
   relationships and distinct `Document`/`Window` identity. Multiple tabs
   may share immutable resources but not automatically DOM/JS heaps.
3. Model tasks/microtasks, worker events and relevant agent clusters using
   WHATWG HTML/Workers rules. Decide thread vs process placement *after*
   agent grouping constraints, telemetry and platform tests. A fixed 2 MiB
   stack per page is an architectural cost to measure, not proof of physical
   commitment or an instruction to remove thread safety.
4. Enforce out-of-process/isolated cross-site frame placement as required by
   threat model and standards. Browser-side remote-frame tree, authenticated
   origin/partition-aware IPC, timeouts, resource ceilings, generation checks,
   crash recovery. Site isolation cannot be postponed to a post-launch tweak.
5. Add dedicated/shared/service worker semantics, registration/lifetime,
   storage partition and document-client relationships. Service workers have
   no DOM. Add origin, scope, suspend/restart and stale-event tests.
6. End-to-end mixed tab/frame/worker benchmark with CPU/GPU and OS page faults.

**Hard gate:** no untrusted public web execution before sandbox, isolation,
network and permission-broker threat model passes. This phase is **not patch
ready** from the static analysis; the local agent must design it from the
current code and tests. Split into small commits, no giant process rewrite.

## 7. Phase IV — Memory pressure and actual reclamation

**Target:** return significant idle/background memory to the OS without
breaking foreground responsiveness, user state, active activity or isolation.

1. Add cross-platform advisory pressure signals; keep metric collection
   platform-specific. Implement bounded and measured cache eviction first.
2. Define policy/eligibility for background throttling, freezing, BFCache,
   discarding and renderer shutdown. Preserve audio, capture, communication,
   downloads, active workers, form/session data, opener/frame relationships.
3. Join lifecycle changes to real resource ownership: release snapshot/scene,
   runtime, caches, GPU textures, OS surfaces only when no owner remains.
4. Measure before/after private memory and p95/p99 switch/reload latency;
   verify restoration or permitted reload without hidden data loss.
5. Reproduce memory-pressure tests on macOS, Windows, Linux with stress and
   crash/recovery. Defer any platform lacking reliable notifications and
   process isolation, rather than inventing equivalent behavior.

**Accept:** repeated runs demonstrate actual reclaimed pages and no correctness
or foreground tail-latency regression outside a predeclared tolerance.
**Reject:** reclaim by killing tabs with active observable activity or
decrementing ledger entries without freeing allocations.

## 8. Phase V — Cross-platform security and production validation

**Target:** explicitly qualify each supported platform and web capability.

- Mac: macOS rendering, event/input, sandbox, GPU loss/recovery, signing and
  distribution packaging verified on representative Intel/Apple Silicon.
- Windows: real native/window/compositor path or documented fallback;
  AppContainer/broker and permission interfaces; test on low-RAM systems.
- Linux: X11/Wayland if in scope, namespace/seccomp sandbox and GPU/software
  fallback; verify low-memory cgroups/PSI and distribution constraints.
- All: untrusted input fuzzing at parser/script/network/IPC boundaries,
  multiprocess crash recovery, origin isolation, TLS/storage/privacy, Web
  Platform Tests and test262 coverage as support grows; offline/poor-network
  behavior; accessible rendering; lifecycle under 50+ mixed tabs.

Do not mark product-ready until common modern websites and web standards are
correct and the risk review passes. The present patch adds **zero** of these
runtime capabilities and must not be treated as a shipping milestone.

## 9. Prioritization, stop rules, and next handover

Priority formula: first stop correctness/security blockers; then rank by
*measured redundant bytes × frequency*, foreground p99 harm, bounded
implementation risk, and cross-platform applicability. Prefer resource
deduplication, lazy work, eviction and copy elimination over speculative
concurrency. Maintain an optimization registry: baseline, experiment, result,
known drawback, decision and revert path.

Continue all independent safe tasks without asking for routine design
approval. Stop and ask only if branch ownership conflicts cannot be isolated,
permissions/credentials are missing, a production security choice needs owner
authorization, a platform is unavailable for required runtime proof, or a
destructive operation would affect user data. Treat an unavailable toolchain
as a blocker **for runtime claims**, not for independent docs/tests.

The last commit of *every session* must refresh
`docs/agents/NEXT_AGENT_PLAN.md` with:

1. Exact active branch/HEAD, other concurrent work assumptions, and commits
   made (one by one).
2. Target/invariants and completed vs deferred scope.
3. Commands actually run with results and environment; explicitly list tests
   not run. Store meaningful before/after raw metrics and visual evidence.
4. Unexpected changes and how they were resolved, regressions, risks,
   rollback instructions, and why work stopped.
5. The next **bounded** target with scope, invariants, tests, stop conditions,
   and the next single action the receiving agent should take.
6. Reminder: no new PR or hosted CI, no force push, no unstated assumptions
   about same-origin shared DOM or service worker lifetimes.

Do not overwrite the active other agent's handover mid-session. Coordinate
an exclusive edit/commit window, incorporate its latest records, and append a
compact architecture workstream entry. Git tracks history but cannot itself
resolve simultaneous writes to the same file and index.

## 10. Verification left to the local agent

The static review cannot verify:

- Rust compile, unit/integration tests, platform packaging, runtime crash
  behavior, native memory return, JS/DOM compatibility, performance or
  scaling, because Cargo and a running native build were unavailable.
- Whether the moving target branch changed after the archived snapshot.
- Windows/Linux user-visible browser readiness, cross-origin frame security,
  real worker semantics or production threat model.
- True comparative advantage over Chrome/Firefox on matched workloads.

All these are explicit follow-on evidence requirements, not silently passed
checks. The fastest safe continuation is to integrate the additive patch,
measure the actual bottlenecks, then implement only those improvements that
survive repeatable correctness and resource tests.

## 11. Local execution record — 2026-10-29

This section records work in the shared checkout after the static review above.
Section 0 remains an accurate description of the original archive-analysis
environment; it does not describe the later local verification environment.

### Integration and review state

- The package checksum file passed from the package directory. Repository
  preflight and `git apply --check` passed at target branch HEAD
  `77e5f0f0d3fa553256cc16ef0feb10ca037b72cc`; all seven patch paths were absent
  and the patch created exactly seven new files (1,111 lines before local
  hardening).
- Commit `916fed028f759a7a75c1883641322df554a0668d` added the proposed
  browsing-context architecture. Its fresh exact review found no architecture
  or specification issue and identified a stale shared handover.
- Concurrent handover clarifications changed the SharedWorker registry row in
  `f128a59d` and `a9e50ff5`. The exact review chain identified missing
  non-closing-scope and secure-context checks in the summary. `a9e50ff5` added
  both and passed fresh exact review with no actionable finding. These commits
  were made by the parallel CSS-opacity workstream on the same branch. The
  current shared handover must list the final branch head and preserve both
  workstreams.
- Handover commit `a983865b` recorded the `916fed0` architecture commit but
  preceded those concurrent clarifications. Its fresh review found the source
  head and review history stale; record all later commits in the final shared
  handover instead of treating `a983865b` as the final state.
- Commit `b9e47529d9af3b15e1f472e6058a685b92ed193a` added the OS-specific
  measurement contract. Its fresh exact review found no actionable issue.
- Commit `7ad3fe0014a174789016b2c788275d40f4adffe9` added the offline fixture
  generator and its tests. The four tests passed and a fresh exact review found
  no actionable issue.
- Commit `46d1c238e93b62884f1ab1274c0c55531cc02ccb` added the metric
  comparator. Its fresh exact review found that negative latency durations
  were accepted. Commit `1028e682e9bb106633abc586699ac39c87b3da62` corrected
  that case and added coverage for negative `ms`, `us`, and `ns`; its fresh
  exact review found no actionable issue.
- No Rust source, tests, or runtime behavior has been changed by this
  architecture workstream. The project still has no live multi-tab/window
  runtime; the `acro-profile` tab ledger is accounting, not resource
  ownership or reclamation.

### Local verification performed

- Environment observed: macOS arm64, Python 3.13.2, Rust 1.95.0 and Cargo
  1.95.0 as the default toolchain. Recheck the exact toolchain before any
  future Rust benchmark or platform claim.
- `python3 -B -m unittest scripts/test_generate_multitab_fixtures.py scripts/test_compare_multitab_metrics.py -v`
  passed all 11 tests, including unit mismatch, sparse tail suppression,
  negative latency rejection, nonfinite/overflowing values, nonnumeric values,
  and strict schema version validation.
- A temporary one-observation JSONL baseline/candidate pair passed through the
  comparator CLI; it reported the descriptive median delta and suppressed
  p95/p99 as required for sparse samples. A mismatched-unit CLI run returned a
  controlled argparse error (exit 2) without a traceback.
- Two independent runs of the fixture generator, each directed to a distinct
  temporary output directory and passed `--tab-counts 1,10,50`, wrote 15
  fixture payload files each. The generated payloads and manifest matched
  byte-for-byte across 16 files; manifest SHA256:
  `a5cf858bf1447c5eebefd124098c46f9035c503581fb7fa37d7fc7a3e8cd75f5`.
- The generator has no networking code; its origin URLs are fixture content.
  These outputs remain test inputs, not evidence that a browser opened tabs,
  frames, or workers.
- Each measurement, generator, and comparator commit passed staged-diff
  whitespace validation. The seven-patch target list and package checksum
  were rechecked before application.

### Evidence still absent and bounded next action

The architecture workstream has not itself run `scripts/check-local.sh`, Rust
tests, or the `document_snapshots` and `shaped_text_retention` benchmarks. The
parallel CSS-opacity workstream reports that its complete local gate passed,
including workspace tests, interactive-demo tests, native-render tests and
strict Clippy. Its render smoke passed after five trace snapshots were updated
for the newly printed default `opacity: 1.0`; geometry and paint output matched
the previous traces. Its native RGB smoke passed all nine visual baselines,
zoomed-overlay and block-scroll probes, with tracked RGB evidence unchanged.
These checks verify the opacity increment, not multi-tab runtime behavior.
This architecture workstream has not measured a live browser process tree, OS
memory reclamation, multi-tab latency, or Windows/Linux behavior. Do not claim
that fixture scenarios are runtime support or that counters in the memory
ledger predict RSS.

The measurement, fixture-generator, and comparator concerns are committed.
After the CSS-opacity exact review and shared handover are released, record its
final commit and gate results in `NEXT_AGENT_PLAN.md` in a coordinated exclusive
edit/commit window. The next bounded architecture target remains a matched
single-page macOS process-tree and input-to-paint baseline using the existing
demo, worker and snapshot paths. Keep it observational. Do not build a fake
tab-count harness or make a runtime optimization until the browser has real tab
lifecycle support and matched correctness, memory, and latency evidence.
Preserve the shared CSS-opacity target in `NEXT_AGENT_PLAN.md`, the local-only
branch, and the prohibition on hosted CI and unapproved PRs.
