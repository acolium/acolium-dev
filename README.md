# Acrolium

Acrolium is a from-scratch Rust browser project focused on excellent runtime performance, disciplined memory use, and a responsive native experience.

The project grows one permanent pipeline rather than replacing prototypes:

`HTML → DOM → style → layout → paint → retained scene → GPU → native surface`

CSS, JavaScript/Web APIs, networking, storage, accessibility, browser chrome, tabs, history, bookmarks and devtools are added around that pipeline as independent modules.

## Current implementation

The repository contains a macOS-verified native rendering vertical slice plus growing platform-neutral page-engine capabilities. Current implemented subsets include:

- compact document-owned DOM identities and iterative tree/layout traversal;
- a growing HTML tokenizer/tree builder with named/numeric references, RCDATA/raw-text/script-data handling, exact HTML ASCII-whitespace classification, bounded table recovery/foster insertion, and a deliberately incomplete active-formatting reconstruction subset;
- basic user-agent and embedded author CSS with descendant/child selectors, a bounded final adjacent-sibling selector (`+`), the structural `:first-child` pseudo-class, selector specificity, inherited left/center/right text alignment, block-level relative positioning with pixel offsets, inline style, solid borders, logical-pixel box properties, definite width percentages, min/max content sizing, visible overflow extents, sibling/parent-child/empty-block margin collapse, and block/flex `overflow:hidden|clip` clipping;
- iterative normal flow with shared text/image baselines, supported inline box fragments, horizontal inline-image margins/padding/borders, `vertical-align: baseline|top|bottom` for replaced inline images, and a bounded structured-table algorithm with sparse `colspan` placement;
- backend-neutral layout/paint resources, DOM-preorder box/text/image paint and hit regions, and decoded-image fragments;
- an `acro-interaction` foundation for pointer/scroll-aware link requests, hover and keyboard focus, grapheme/shaped-cluster-safe text caret and selection, logical-order text copy, atomic image selection and alt-text copy; a lazy generation-scoped caret-region index bounds retained metadata to one region index per text fragment;
- a persistent, opt-in macOS `interactive_demo` with two compiled-in fixture pages, fixture-only Back/Forward/Reload, link/text/image interactions and clipboard adapter; `scripts/package-preview-macos.sh` builds an ad-hoc signed local `.app`, while real native gestures and clipboard effects remain unverified;
- a platform-neutral `acro-browser` controller with bounded one-tab history, redirect replacement, loading/Stop state and owner-scoped generation tokens. It is not yet an address bar, URL loader or JavaScript runtime;
- an on-demand, scene-generation-checked fragment semantic snapshot with text/image labels, link associations, focus and selection; it is not a complete accessibility tree or VoiceOver implementation;
- HarfRust text shaping, system-font fallback, Unicode bidi run segmentation, aggregate and primary-face font metrics, Unicode 15.0 cluster-safe line planning, and bounded shaping/glyph caches;
- bounded PNG/JPEG decoding with intrinsic sizing, immutable incremental CPU image snapshots, and a per-navigation `PageResourceOwner` that bounds accepted requests, encoded bytes and decode leases while rejecting stale results; URL fetching and production worker/executor integration are not implemented;
- retained scenes and a WGPU Metal renderer with reusable vertex storage, retained glyph/image resources, dirty glyph-atlas uploads, transform-only scrolling and explicit resource accounting;
- cold-path owned-capacity snapshots plus an `acro-profile` lifecycle accounting ledger for active/background/suspended/discarded page categories; it does not yet own browser tabs or enact pressure-driven eviction;
- deterministic CPU trace/tests plus nine checked-in macOS exact-pixel baselines from earlier verified renderer heads.

This remains intentionally **far from a standards-complete browser**. HTML tree construction, CSS/layout, broader CSS Text white-space behavior, editing, URL/network navigation, JavaScript/Web APIs, browser chrome/process isolation, accessibility and non-macOS backends are incomplete or not yet implemented. Windows/Linux runtime behavior must not be claimed until verified on those platforms.

PR #17 fixes stale Shift/Command-Control state after native window focus loss and retains the existing bounded fixture-navigation foundation. The author's Rust 1.95 local workspace gate passed on code head `08e4e80`; the nine-frame native RGB smoke was separately reconfirmed on unchanged renderer base `dc5cdff` with normal macOS GUI access. Neither result proves actual touchpad clicking or text drag-selection, which remain unverified because the UI automation bridge timed out. External stylesheet fetching, general URL navigation, JavaScript/DOM execution and an installable public browser preview remain absent.

Detailed current scope is recorded under `docs/evidence/`, including [interactive fixture and input-cost evidence](docs/evidence/interactive-demo.md), table layout, inline formatting, percentage sizing, borders, page resources and tab-lifecycle memory accounting.

## Local verification

For a faster edit loop, check and test the package being changed first. For example,
for `acro-style`:

```sh
cargo check -p acro-style --all-targets --locked
cargo test -p acro-style --locked
```

Replace `acro-style` with the affected package, and run relevant dependent-package
or example tests when the change crosses their boundaries. These focused commands
do not replace the workspace and rendering checks below. Keep Cargo's existing
`target/` directory between runs so it can reuse compiled artifacts.

On Apple silicon macOS, if GPU tests take a long time before printing their test
names, AppKit may be scanning a large Cargo `target/debug/deps` directory. Run
workspace tests with the optional runner below to launch the GPU test binary from
a temporary directory; other test binaries run normally. This changes the GPU
test executable's path and falls back to its original path if isolation fails.

```sh
CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" cargo test --workspace --locked
```

Hosted CI is intentionally disabled unless the user explicitly authorizes it. Run the platform-neutral checks locally:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
```

On macOS, build and launch the limited fixture preview with:

```sh
CARGO_NET_OFFLINE=true ./scripts/package-preview-macos.sh
/usr/bin/open -n "$PWD/target/AcroliumPreview.app"
```

This bundle uses an ad-hoc signature bound to its unique local application identity; it is not developer-signed, notarized or a public release. It remains a two-page offline fixture, not a general URL browser.

On a macOS development machine with the native renderer available, also run:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

The native smoke writes generated captures under `target/native-captures/`, compares decoded RGB pixels with the checked-in baselines, and exercises renderer upload/resource invariants. Checked-in evidence under `docs/evidence/native-render/` is refreshed only for intentional reviewed visual changes. A LaunchServices `.app` launch failure does not imply the direct example binary was verified for the same head; keep launcher and direct-binary evidence explicitly distinguished.

## Agent workflow

Read `AGENTS.md`, `docs/agents/MASTER_AGENT_PLAN.md`, the current `docs/agents/NEXT_AGENT_PLAN.md`, relevant `docs/architecture/`, `docs/performance/00-performance-charter.md`, `docs/testing/00-testing-strategy.md`, and `docs/roadmap/00-roadmap.md` before broad changes. GPUI and egui may be studied as architectural references only; they are not Acrolium dependencies and their implementation must not be copied.
