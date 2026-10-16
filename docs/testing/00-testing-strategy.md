# Testing strategy

Every behavior should be reachable through deterministic tests below the platform layer.

- Unit tests: tokenizer, DOM mutation, selector/style rules, geometry, layout algorithms, display-list generation.
- Pipeline tests: HTML input to normalized DOM/layout/paint snapshots. The local render smoke check compares the full DOM/style/layout/paint trace against a checked-in fixture.
- Visual tests: once a surface capture path exists, render fixtures to deterministic images and compare with explicit tolerances.
- Native macOS rendering: `./scripts/native-render-smoke.sh` produces nine PPM/PNG frames and JSON metadata under `target/native-captures/`, checks unchanged redraw/scroll counters and 16 same-size page reloads, and refreshes `docs/evidence/native-render/performance/native-run.json`; the reviewed frame set and visual-diff summaries, including before/after list markers, link styling, image sizing and author CSS, live under `docs/evidence/native-render/`.
- Fuzzing: parsers, URL handling, CSS syntax, JS syntax/VM, image decoders, protocol parsers.
- Performance tests: stable microbenchmarks plus document/tab-scale scenarios.
- Platform tests: macOS locally; other platforms remain unverified until corresponding environments exist.

Hosted CI is intentionally prohibited. Scripts must run locally and produce artifacts suitable for agent inspection.
