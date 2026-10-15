# Autonomous agent protocol

## Before editing
- Read `AGENTS.md` and the nearest architecture/component notes.
- Inspect call sites and tests before changing a public contract.
- Identify whether the change affects hot paths, retained memory, invalidation, platform boundaries, or source-reference/licensing concerns.

## Delivery loop
- Implement one coherent slice.
- Add deterministic verification.
- Run every available local check; do not claim unavailable checks passed.
- Inspect the diff for accidental dependencies, allocations, broad visibility, unsafe code, CI files, and unrelated formatting.
- Commit the green slice and continue.

## Rendering investigations
Preserve the input fixture, viewport, device scale, expected pipeline stage, and observed mismatch. Prefer inspecting DOM/style/layout/display-list state before patching pixel symptoms.

## Cross-platform rule
Only macOS can initially be marked verified. Keep Windows/Linux behind equivalent contracts and explicitly label source-only work unverified until run on those systems.
