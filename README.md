# Acrolium

Acrolium is a from-scratch Rust browser project focused on excellent runtime performance, disciplined memory use, and a responsive native experience.

The project grows one permanent pipeline rather than replacing prototypes:

`HTML → DOM → style → layout → paint → retained scene → GPU → native surface`

CSS, JavaScript/Web APIs, networking, storage, accessibility, browser chrome, tabs, history, bookmarks and devtools are added around that pipeline as independent modules.

## Current implementation

The repository now contains a macOS-verified native rendering vertical slice, not only the original CPU bootstrap. Current implemented subsets include:

- compact document-owned DOM identities and iterative tree/layout traversal;
- a growing HTML tokenizer/tree builder with named/numeric references, RCDATA/raw-text/script-data handling, exact HTML ASCII-whitespace classification and bounded table recovery/foster insertion;
- basic user-agent and embedded author CSS with descendant/child selectors, selector specificity, inherited left/center/right text alignment, block-level relative positioning with pixel offsets, inline style, logical-pixel box properties, min/max content sizing, visible overflow extents, sibling/parent-child/empty-block margin collapse, a bounded structured-table row/column layout subset and measured temporary selector indexing for selective large stylesheets;
- backend-neutral layout/paint resources, link hit regions and decoded-image fragments;
- HarfRust text shaping, system-font fallback, Unicode bidi run segmentation, aggregate and primary-face font metrics, shared line baselines consumed through GPU text commands, Unicode 15.0 line-break opportunities with a pure cluster-safe planner, and bounded shaping/glyph caches;
- bounded PNG/JPEG decoding with intrinsic sizing, aspect-ratio preservation and failed-image alternate text;
- retained scenes and a WGPU Metal renderer with reusable vertex storage, retained glyph/image resources, dirty glyph-atlas uploads, transform-only scrolling and explicit resource accounting;
- deterministic CPU trace tests plus macOS native capture of nine checked-in exact-pixel baselines.

This remains intentionally **far from a standards-complete browser**. HTML tree construction, CSS/layout, broader CSS Text white-space behavior, editing, networking/navigation, JavaScript/Web APIs, browser chrome/process isolation, accessibility and non-macOS backends are all incomplete or not yet implemented. Windows/Linux runtime behavior must not be claimed until verified on those platforms.

The current min/max sizing subset and its visible-overflow limits are recorded in [block min/max sizing evidence](docs/evidence/block-minmax-sizing.md). Text alignment, block-relative positioning, structured table layout and selector-combinator limits are recorded in [text alignment evidence](docs/evidence/text-alignment.md), [relative-positioning evidence](docs/evidence/relative-positioning.md), [HTML table layout evidence](docs/evidence/html-table-layout.md) and [selector evidence](docs/evidence/style-selector-combinators.md).

## Local verification

Hosted CI is intentionally disabled unless the user explicitly authorizes it. Run the platform-neutral checks locally:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
```

On a macOS development machine with the native renderer available, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

The native smoke writes generated captures under `target/native-captures/`, compares decoded RGB pixels with the checked-in baselines, and exercises renderer upload/resource invariants. Checked-in evidence under `docs/evidence/native-render/` is refreshed only for intentional reviewed visual changes. A LaunchServices `.app` launch failure does not imply the direct example binary was verified for the same head; keep launcher and direct-binary evidence explicitly distinguished.

## Agent workflow

Read `AGENTS.md`, `docs/agents/MASTER_AGENT_PLAN.md`, the current `docs/agents/NEXT_AGENT_PLAN.md`, relevant `docs/architecture/`, `docs/performance/00-performance-charter.md`, `docs/testing/00-testing-strategy.md`, and `docs/roadmap/00-roadmap.md` before broad changes. GPUI and egui may be studied as architectural references only; they are not Acrolium dependencies and their implementation must not be copied.
