# Testing strategy

Every behavior should be reachable through deterministic tests below the platform layer whenever the contract permits it.

- **Unit tests:** tokenizer/tree recovery, DOM mutation, selector/style rules, geometry, layout algorithms, text/resource identity, image decoding and renderer-planning helpers.
- **Pipeline tests:** HTML input to normalized DOM/style/layout/paint snapshots. `./scripts/render-smoke.sh` compares the full deterministic trace with a checked-in fixture.
- **Visual tests:** the macOS renderer has a deterministic surface-capture path. Canonical frames are compared by decoded RGB pixels rather than compressed PNG bytes so compressor/version differences do not masquerade as rendering changes.
- **Native macOS rendering:** `./scripts/native-render-smoke.sh` produces nine PPM/PNG frames and JSON metadata under `target/native-captures/`, checks unchanged redraw/scroll/reload/trim resource invariants, and compares ordinary runs with checked-in baselines. Tracked evidence under `docs/evidence/native-render/` is immutable during ordinary verification; intentional baseline regeneration requires the explicit update mode and manual diff inspection.
- **Fuzzing/property testing:** parsers, URL handling, CSS syntax, JS syntax/VM, image decoders and protocol parsers as those components exist. The current HTML parser still needs broader corpus/fuzz coverage, especially malformed table insertion and exact tokenizer state/classification edges.
- **Performance tests:** stable microbenchmarks plus representative document/tab-scale scenarios. One instrumented native run is an observation, not a performance threshold or distribution.
- **Memory tests:** distinguish logical used bytes, retained Rust capacities, renderer-accounted GPU bytes and process/RSS/driver memory. Per-renderer bounds must eventually be exercised under multi-tab lifecycle pressure.
- **Platform tests:** macOS locally; other platforms remain unverified until corresponding environments exist.

Hosted CI is intentionally prohibited unless the user explicitly authorizes it. Scripts must run locally and produce artifacts suitable for agent inspection. Agents must state which checks were actually executed at the current head; historical evidence from an earlier commit is not verification of later review commits.
