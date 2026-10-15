# Contributing

Acrolium is optimized for small, reviewable, benchmark-aware changes.

1. Work on a branch from the current default branch.
2. Keep module boundaries in `docs/architecture/` intact unless an ADR explains a deliberate change.
3. Add deterministic tests with behavior.
4. Run `./scripts/check-local.sh` before requesting review when a Rust toolchain is available.
5. Rendering changes should add/update a fixture and, once native capture exists, its visual reference.
6. Performance-motivated changes should include measurements when the required runtime environment exists.
7. Commit one concern at a time with `<area>: <imperative summary>`.
8. Do not add `.github/workflows/` or another hosted CI service without explicit user permission.

Unsafe code is reserved for narrowly audited FFI/platform/GPU boundaries. Engine crates forbid it.
