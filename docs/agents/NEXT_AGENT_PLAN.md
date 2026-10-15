# Next Agent Plan

## Repository state

- Repository: `acolium/acolium-dev`
- Branch: `codex/next-agent-plan-phase1`, created from fetched `origin/main` at `849c092`.
- Existing PR: PR #1 is merged into `main`; this branch has no PR and remains local.
- Implementation head before this handover update: `82d26e6`.
- The prior local `agent/bootstrap-acrolium-core` branch was left unchanged; its pre-correction `16e0010` verification commit was cherry-picked here as `19dd017`.
- Untracked `reference/` content was preserved and is not part of this work.

## Target pursued

Establish a passing local Rust baseline, then improve Phase 1 DOM/HTML/render observability and cover verified safety and parsing defects with deterministic tests.

## Completed

- Restored workspace formatting and clippy cleanliness; changed only rustfmt output and replaced a needless HTML tag-name reference.
- Made DOM mutation reject self-parenting and children beneath text nodes before changing links.
- Corrected unquoted HTML attribute parsing so `/` remains part of the value; non-void HTML elements also remain open when their start tag has a trailing solidus.
- Added a shared HTML fixture for path-like unquoted attributes and regression tests for both parser behaviors.
- Added a 20,000-level nested inline document test through parsing, style computation, and layout.
- Added `trace_html --dump`, a checked-in complete DOM/style/layout/paint trace, and a smoke script that compares the output exactly.
- Recorded the trace and testing contract in the architecture and testing documents.
- Kept all work on the new branch based on the fetched latest `origin/main`; no push, new PR, or hosted CI was created.

## Commits created

- `19dd017` — `tooling: restore local Rust verification`
- `467ecac` — `dom: reject invalid child relationships`
- `d1092ab` — `html: preserve slashes in unquoted attributes`
- `48edd18` — `layout: test deeply nested traversal`
- `82d26e6` — `test: snapshot the full CPU render pipeline`
- This handover update is committed separately as the final local commit.

## Verification actually performed

- Baseline `cargo check --workspace --all-targets` — passed.
- Baseline `cargo test --workspace` — passed, 12 tests.
- Baseline `cargo clippy --workspace --all-targets -- -D warnings` — failed on `clippy::op_ref` in `crates/acro-html/src/lib.rs`; corrected in `19dd017`.
- Baseline `./scripts/check-local.sh` — stopped at `cargo fmt --check` and reported rustfmt differences in eight Rust files; corrected in `19dd017`.
- Baseline `./scripts/render-smoke.sh` — passed with `nodes=24`, `style_records=24`, `box_fragments=5`, `text_fragments=17`, `content_height=112.8`, `paint_commands=18`.
- Reproducer tests for invalid DOM parents and HTML slash parsing — each failed before its implementation fix and passed afterward.
- `cargo test -p acro-dom` and `cargo clippy -p acro-dom --all-targets -- -D warnings` — passed after the DOM fix.
- `cargo test -p acro-html` and `cargo clippy -p acro-html --all-targets -- -D warnings` — passed after the parser fix.
- `cargo test -p acro-layout deeply_nested_inline_tree_uses_iterative_traversals` and targeted layout clippy — passed at depth 20,000.
- `./scripts/check-local.sh` after all implementation changes — passed: formatting, workspace check, 17 tests, clippy, and the no-CI guard.
- `./scripts/render-smoke.sh` — matched `tests/fixtures/basic.trace` twice consecutively and once in final verification.
- `git diff --check` — passed before commits.
- Confirmed current `origin/main` is `849c092`; the new branch was created from that fetched ref.

## Verification not performed

- No screenshot, native window, or Metal verification; this work exercises the CPU pipeline only.
- No WHATWG conformance suite or broad browser compatibility suite; the HTML parser remains intentionally incomplete.
- No benchmark or allocation measurement; no performance improvement is claimed.
- No Windows or Linux runtime verification.

## Before/after observations

- Before: workspace compilation and the existing 12 tests passed, but the prescribed script stopped on formatting and clippy rejected the HTML tag-name comparison. The renderer smoke command reported the six baseline counts above.
- After: the full local script passes with 17 tests; the renderer still reports those same six summary values, and the complete DOM/style/layout/paint trace matches its checked-in fixture.
- The two new HTML inputs now preserve slash characters in unquoted attribute values and keep non-void elements open. Invalid DOM parent attempts return an error without changing links.

## Known limitations / risks

- HTML parsing is still a small initial subset: named references, insertion modes, implied elements, tables, foreign content, and scripting behavior remain incomplete.
- Layout, style, and text measurement retain their documented initial limitations.
- The trace uses Rust `Debug` formatting, so a toolchain or debug representation change may require reviewing the snapshot diff.
- `reference/` is pre-existing untracked content and was not inspected, changed, or staged.

## Why this agent stopped

**Completed bounded target.** The local baseline is clean, deterministic pipeline evidence is checked in, and the reproduced Phase 1 DOM/HTML defects and deep-traversal risk have regression coverage. The next parser behavior is an independent, testable increment recorded below.

## Next bounded target

Implement HTML numeric character references in text and attribute values with deterministic fixtures for decimal and hexadecimal forms, missing semicolons, invalid scalar values, and the HTML C1 replacement mapping. Keep the parser’s decode pass non-recursive so generated output is not decoded a second time. Compare the full pipeline trace before and after. Then continue Phase 1 tree-construction behavior in small, fixture-backed increments.

## Invariants to preserve

- Start each task from a new local branch based on a freshly fetched `origin/main`.
- Keep DOM ownership compact and reject invalid links before mutating either node.
- Keep HTML parsing separate from DOM ownership; malformed input recovery remains deterministic.
- Keep style/layout traversal iterative for untrusted nesting depth.
- Keep rendering output inspectable and the checked-in trace meaningful; investigate every unexpected change.
- Make one coherent concern per local commit; do not push or create a new PR.
- Do not add hosted CI. Do not use the `ai-dev-loop` skill.
- Preserve untracked `reference/` content unless a future task explicitly targets it.

## Recommended first actions

1. Confirm the active branch, status, `origin/main`, and the full handover before editing.
2. Read `crates/acro-html/src/lib.rs`, `tests/fixtures/basic.trace`, and `scripts/render-smoke.sh`.
3. Check the current WHATWG HTML numeric character reference end-state rules.
4. Add text and attribute fixtures that fail on the current decoder, then implement the smallest complete numeric-reference slice.
5. Run the targeted parser tests, `./scripts/render-smoke.sh`, and `./scripts/check-local.sh`; inspect all trace differences before committing.

## Do not assume

- Do not assume HTML parsing is WHATWG-complete or that the current small named-reference set is sufficient.
- Do not infer native rendering, screenshot, cross-platform, or performance results from CPU trace output.
- Do not treat changes to the trace fixture as acceptable without explaining each changed node, style, fragment, or paint command.
- Do not stage the untracked `reference/` directory.

## PR / CI constraints

- PR #1 is already merged. Do not create a new PR without explicit human instruction.
- Do not push; this task is local-only.
- Do not add hosted CI or `.github/workflows/` without explicit human authorization.
