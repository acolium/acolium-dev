# AGENTS.md — Acrolium Autonomous Development Contract

## Mission
Build Acrolium into a production browser in small, verified increments. Runtime performance, bounded memory growth, data locality, and predictable latency are correctness properties.

## Autonomous execution loop
1. Read the nearest component contract, architecture notes, and tests.
2. Inspect current code before changing APIs.
3. Implement the smallest coherent vertical slice.
4. Add deterministic tests with the behavior.
5. For rendering changes, keep output capturable and compareable.
6. For performance-sensitive work, benchmark the smallest relevant path and record results when runtime tooling is available.
7. Inspect ownership, allocation churn, cache growth, retained buffers, and background work.
8. Run all local checks available in the current environment.
9. Commit each green, reviewable concern separately.
10. Continue autonomously unless a genuine blocker is reached.

## Stop only for genuine blockers
Ask the user only for inaccessible credentials/resources, irreversible product choices not covered by policy, unavailable platform verification that cannot be isolated behind a contract, unresolved legal/licensing ambiguity, or destructive operations affecting user data/published history.

Do not stop for naming, internal API shape, ordinary test design, refactoring, benchmark design, or implementation details.

## Git discipline
- One concern per commit; keep commits reviewable and reversible.
- Do not mix formatting sweeps with behavior changes.
- Commit messages use `<area>: <imperative summary>`.
- Never force-push shared history unless explicitly instructed.

## CI prohibition
Hosted CI is intentionally disabled. `.github/workflows/` must remain absent unless the user explicitly authorizes CI. Use local scripts and future `xtask` commands instead.

## Source-reference rule
GPUI and egui are architectural references only. Do not copy, lightly rewrite, or mechanically translate their code, comments, shaders, tests, or private naming. Prefer standards/specifications for browser behavior and implement Acrolium-owned abstractions.

## Performance rule
Treat allocations and cache retention as API design. Hot paths should avoid per-frame heap churn. Prefer compact IDs, contiguous storage, reusable scratch buffers, bounded caches, and explicit ownership.

## Unsafe code
Unsafe Rust is forbidden in engine crates. It may appear only in tightly scoped platform/FFI/GPU boundary modules with `// SAFETY:` justification, safe wrapper APIs, documented invariants, and tests where possible.
