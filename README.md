# Acrolium

Acrolium is a from-scratch Rust browser project focused on excellent runtime performance, disciplined memory use, and a responsive native experience.

The project starts with a tiny renderer but does **not** use throwaway architecture. The permanent growth path is:

`HTML → DOM → style → layout → paint → retained scene → GPU → native surface`

CSS, JavaScript/Web APIs, networking, storage, accessibility, browser chrome, tabs, history, bookmarks and devtools are added around that pipeline as independent modules.

## Current bootstrap

The repository currently contains the first platform-neutral CPU vertical slice:

- compact 32-bit niche-optimized DOM identities;
- document-owned contiguous DOM arena;
- initial HTML tokenizer/tree builder for structural markup;
- basic user-agent computed styles;
- non-recursive block/inline text flow with injected text measurement;
- backend-neutral rectangle/text display commands;
- end-to-end `acro-engine::render_html` orchestration;
- deterministic unit tests and a local smoke example.

This is intentionally **not yet standards complete**. Each small implementation is placed behind the boundary intended to survive as standards coverage grows.

## Local verification

Hosted CI is intentionally disabled unless the user explicitly authorizes it.

```sh
./scripts/check-local.sh
./scripts/render-smoke.sh
```

The smoke command prints a summary of the HTML→layout→paint pipeline. Native GPU/window integration and screenshot capture are the next platform phase; macOS is the first platform that may be claimed as runtime-verified.

## Agent workflow

Read `AGENTS.md`, `docs/architecture/`, `docs/performance/00-performance-charter.md`, `docs/testing/00-testing-strategy.md`, and `docs/roadmap/00-roadmap.md` before making broad changes. GPUI and egui may be studied as architectural references only; they are not Acrolium dependencies and their implementation must not be copied.
