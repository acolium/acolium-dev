# AGENTS.md — Acrolium Autonomous Development Contract

## Mandatory reading order

Before modifying the repository, every agent must read:

1. this file;
2. `/docs/agents/MASTER_AGENT_PLAN.md` in full;
3. `/docs/agents/NEXT_AGENT_PLAN.md` when present;
4. the relevant architecture, testing and performance documents for the target subsystem.

The master plan is the detailed operational contract. The handover records the current branch state, verified/unverified work, stop reason and next bounded target. Never execute a handover mechanically without confirming that its assumptions still match the repository.

## Mission
Build Acrolium into a production browser in small, verified increments. Runtime performance, bounded memory growth, data locality, and predictable latency are correctness properties.

## Autonomous execution loop
1. Bound the work with a clear Target, Scope, Invariants, Evidence, Non-goals and Stop condition.
2. Read the nearest component contract, architecture notes, tests and current handover.
3. Inspect current code and establish the relevant before state before changing APIs or behavior.
4. Implement the smallest coherent vertical slice.
5. Add deterministic tests with the behavior.
6. Compare before and after; investigate every unexpected difference before committing.
7. For rendering changes, keep output capturable and comparable.
8. For performance-sensitive work, benchmark the smallest relevant path and record results when runtime tooling is available.
9. Inspect ownership, allocation churn, cache growth, retained buffers, and background work; prefer Pareto improvements that reduce cost without harming another project property.
10. Run checks proportionate to the change: use focused checks before each commit, and run the applicable broader local gate at the end of a substantive code batch or sooner when risk requires it. Do not repeat unchanged checks for documentation-only commits. Never claim checks that were not actually performed.
11. Inspect the complete diff and commit each green, reviewable concern separately.
12. Continue through reachable batches/phases autonomously unless a genuine blocker is reached or the bounded target is complete.
13. Before stopping for any reason, update and commit `/docs/agents/NEXT_AGENT_PLAN.md`.

## Stop only for genuine blockers
Ask the user only for inaccessible credentials/resources, irreversible product choices not covered by policy, unavailable platform verification that cannot be isolated behind a contract, unresolved legal/licensing ambiguity, destructive operations affecting user data/published history, contradictory authoritative requirements, or missing repository permissions.

Do all safe independent work before declaring a blocker. Record the blocker, attempted work, required unblocking evidence/decision and exact continuation point in `NEXT_AGENT_PLAN.md`.

Do not stop for naming, internal API shape, ordinary test design, refactoring, benchmark design, implementation details, or merely reaching the end of a roadmap phase.

## Proof rule
Only make changes whose correctness/benefit can be robustly justified without introducing a known material drawback such as runtime instability. A claimed optimization requires evidence appropriate to the claim. If runtime evidence is necessary but unavailable, isolate the work to statically provable contracts/scaffolding or defer that behavior-changing portion and document it for the next agent.

## Git discipline
- One coherent concern per commit; keep commits reviewable and reversible.
- Establish before state, implement, verify, inspect the complete diff, then commit.
- Do not mix formatting sweeps with behavior changes.
- Do not leave a knowingly broken intermediate commit merely because a later commit will repair it.
- Commit messages use `<area>: <imperative summary>`.
- Never force-push shared history unless explicitly instructed.

## Pull-request rule
Without explicit human instruction, do **not** create a new pull request. Continuing to commit to an already-authorized PR branch is allowed when it is part of the assigned task. Do not infer permission for a new PR from instructions to continue development, implement a phase, fix code or commit changes.

## CI prohibition
Hosted CI is intentionally disabled. `.github/workflows/` must remain absent unless the user explicitly authorizes CI. Use local scripts and future `xtask` commands instead.

## Source-reference rule
GPUI and egui are architectural references only. Do not copy, lightly rewrite, or mechanically translate their code, comments, shaders, tests, or private naming. Prefer standards/specifications for browser behavior and implement Acrolium-owned abstractions.

## Performance rule
Treat allocations and cache retention as API design. Hot paths should avoid per-frame heap churn. Prefer compact IDs, contiguous storage, reusable scratch buffers, bounded caches, and explicit ownership. In addition to the immediate feature target, look for Pareto improvements to runtime and memory efficiency that do not worsen correctness, stability, maintainability, portability, security or compatibility.

## Unsafe code
Unsafe Rust is forbidden in engine crates. It may appear only in tightly scoped platform/FFI/GPU boundary modules with `// SAFETY:` justification, safe wrapper APIs, documented invariants, and tests where possible.

## Mandatory handover
Every work session must leave `/docs/agents/NEXT_AGENT_PLAN.md` current and committed, including when the target completed successfully. It must state what changed, commits created, verification actually performed, verification not performed, before/after observations, known risks, why work stopped, the next bounded target and its invariants, and the PR/CI constraints the next agent must preserve.
