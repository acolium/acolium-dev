# Next Agent Plan

## Repository state

- Repository: `acolium/acolium-dev`
- Branch: `agent/bootstrap-acrolium-core`
- Existing PR: #1 — `Bootstrap Acrolium modular browser core`
- Base branch: `main`
- Head immediately before this final handover update: `a90818003c182541038769d8617d90e3d618d00c`

This branch already belongs to an explicitly authorized existing PR. Continue on this branch when the assigned work belongs to that PR. **Do not create a new PR unless the user explicitly instructs you to do so.**

## Target pursued

Add the full autonomous execution contract requested by the project owner so future agents can execute Acrolium continuously and safely without repeatedly asking for implementation guidance.

The contract had to encode:

- only changes whose benefit/correctness can be robustly justified;
- mandatory before/after checking for unexpected changes;
- one coherent concern per commit;
- roadmap batches/phases treated as one continuous task rather than approval checkpoints;
- a clear target and invariants before work begins;
- active search for Pareto performance/memory improvements without stability/correctness drawbacks;
- prohibition on autonomous creation of new PRs;
- mandatory handover planning for the next agent, including why work stopped.

## Completed

- Added `/docs/agents/MASTER_AGENT_PLAN.md` as the detailed autonomous development contract.
- Defined permanent mission, proof levels, regression-shield procedure, atomic commit protocol, blocker taxonomy and completion criteria.
- Defined architecture invariants from HTML/DOM through style/layout/paint/scene/GPU/platform, networking, JavaScript/WebIDL and browser UI.
- Defined performance/memory decision rules and Pareto-improvement criteria.
- Defined rendering, testing, dependency, unsafe-code, CI and PR policies.
- Expanded the implementation roadmap into detailed phase targets, invariants and exit evidence.
- Defined parallel-agent coordination rules.
- Added this mandatory handover path and handover format.
- Updated `/AGENTS.md` so agents are required to read the master plan and current handover before modifying the repository.

## Commits created

- `23416a7b328d75c25218fc36759d5ae02f6bb0f8` — `docs: add master autonomous agent execution plan`
- `ce033dbcebd4f229f504e474f3e5495a0e24f4a7` — `docs: add initial next-agent handover plan`
- `a90818003c182541038769d8617d90e3d618d00c` — `docs: require master plan and handover review`
- the commit containing this final handover update follows those commits on the same branch.

## Verification actually performed

- Read the existing root `/AGENTS.md` before writing the master plan.
- Read the existing `/docs/roadmap/00-roadmap.md` and preserved its architecture/phase intent while expanding execution detail.
- Read `/docs/performance/00-performance-charter.md` and kept the new plan consistent with its bounded-cache, hot-path and measurement rules.
- Confirmed this task changes documentation/process only; no Rust implementation, dependency or runtime behavior was changed by these commits.
- Made the master plan, first handover and root-entry update as separate sequential commits rather than one mixed batch.
- Kept work on the already-authorized PR branch; no new PR was created.
- No hosted CI was introduced.

## Verification not performed

- Rust compilation/tests/clippy/format were not needed to prove this documentation-only change and were not rerun for these commits.
- macOS runtime/Metal verification was not relevant to this documentation-only change.

Previous branch history already documents that the earlier bootstrap implementation was not compiled in the original execution environment because a Rust toolchain was unavailable there. **Do not infer that the Rust workspace is green merely because these documentation commits are valid.**

## Before/after observations

Before:

- root agent guidance existed but was concise;
- the roadmap described capability phases but did not encode the owner’s full continuous-execution/proof/handover requirements in one authoritative operational document;
- no mandatory `NEXT_AGENT_PLAN.md` existed;
- root instructions did not explicitly force agents to read a full master execution contract and current handover before work.

After:

- future agents have a single detailed execution contract at `/docs/agents/MASTER_AGENT_PLAN.md`;
- the mandatory handover path exists and is populated;
- `/AGENTS.md` requires reading both documents before modifying the repository;
- no executable code, dependency, CI configuration or platform behavior changed.

## Known limitations / risks

- The current Rust workspace still requires actual compile/test/lint verification in an environment with an appropriate Rust toolchain.
- The initial HTML/style/layout/paint implementation is intentionally small and not standards-complete.
- Platform/GPU contracts are scaffolding; macOS Metal/window behavior must not be claimed until locally implemented and verified.
- The repository has no chosen license; do not invent one without owner instruction.

## Why this agent stopped

**Completed bounded documentation target.**

The requested detailed agent plan, mandatory reading path and handover mechanism are now present. Continuing into unrelated implementation work would exceed the user’s current request rather than represent an approval checkpoint inside an already assigned development target.

## Next bounded target

Establish a trustworthy executable baseline for the existing Rust workspace, then strengthen Phase 1 deterministic rendering behavior without widening scope prematurely.

The next agent should treat this as one continuous target:

1. inspect current branch/history and read the master plan;
2. if Rust tooling is available, run the repository local verification scripts and direct Cargo checks;
3. fix each verified compile/test/lint defect as a separate atomic commit;
4. establish deterministic dumps/fixtures for DOM → style → layout → paint where missing;
5. compare before/after output for every fix;
6. expand the smallest standards-relevant Phase 1 behaviors that can be proven correct with deterministic tests;
7. continue autonomously through reachable Phase 1 work until genuinely blocked or the bounded target is complete;
8. update this handover before stopping.

If Rust tooling remains unavailable, do not invent runtime success. Restrict executable changes to those whose correctness can be robustly established without runtime execution, and prioritize fixtures/contracts/specification-shaped tests that can later be executed.

## Invariants to preserve

- Runtime performance and memory efficiency remain first-class correctness concerns.
- Only adopt changes whose benefit/correctness can be robustly justified without a known material stability/correctness drawback.
- Establish before state and compare after state for behavior/performance-sensitive work.
- No unbounded cache or hidden long-lived memory growth.
- DOM/high-cardinality ownership should remain compact and explicit.
- Untrusted document depth must not casually map to native recursive depth.
- Browser-engine layers remain modular and backend/platform details remain isolated.
- GPUI/egui remain architectural references only; do not copy implementation code or introduce runtime dependencies on them.
- No hosted CI without explicit user authorization.
- No new PR without explicit user authorization.
- Do not claim macOS/Windows/Linux runtime behavior that was not actually verified.
- Every coherent concern gets its own reviewable commit.
- Roadmap phases are continuous capability gates, not approval gates.
- Every stop leaves an updated `NEXT_AGENT_PLAN.md`.

## Recommended first actions

1. Read `/AGENTS.md`.
2. Read `/docs/agents/MASTER_AGENT_PLAN.md` completely.
3. Read this file and confirm its repository assumptions against current Git history.
4. Inspect `/scripts/check-local.sh` and `/scripts/render-smoke.sh` before running them.
5. If Rust is available, capture the exact baseline results before editing.
6. Inspect `crates/acro-foundation`, `acro-dom`, `acro-html`, `acro-style`, `acro-layout`, `acro-paint` and `acro-engine` in pipeline order.
7. Use current failures or missing deterministic coverage to define the first atomic commit.

## Do not assume

- Do not assume the workspace compiles merely because manifests/code were reviewed statically.
- Do not assume the existing basic HTML parser follows full WHATWG tree construction.
- Do not assume style/layout behavior is CSS-compatible beyond explicitly tested behavior.
- Do not assume GPU/platform contracts have native implementations.
- Do not assume performance claims without actual measurement.
- Do not assume updating a golden/snapshot is acceptable when output changed unexpectedly.

## PR / CI constraints

- Continue using existing PR #1 only when the user’s assigned work belongs on its branch.
- **Do not create a new PR without explicit human instruction.**
- **Do not add hosted CI without explicit human instruction.**
