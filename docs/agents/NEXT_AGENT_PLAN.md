# Next agent plan

Date: 2026-10-17

## Handover state

The post-PR #8 branch is `codex/next-agent-plan-2026-10-17-after-pr8`, based on the latest fetched `origin/main` at `a946a2325d57b9ffdd1df417b0cfe425b484b7e2`. It is clean and 11 implementation commits ahead. No remote branch or pull request exists yet. The user explicitly authorized submitting this branch for reviewer inspection; publish only after this handover commit, verify the resulting PR head, then stop implementation until that PR is merged. The user requires future work to start from a new branch at the then-latest `main` and to read this plan again.

## Target completed

Complete the remaining Stage 5 static-page layout slice from the prior handover, then add a bounded Stage 6 malformed-table invariant corpus. The table layout and corpus work are committed separately. The table subset is deterministic and intentionally does not claim full CSS table conformance. The parser corpus checks structural invariants only and is not a coverage-guided fuzzer.

## Commits since `origin/main`

1. `fcb5cb4c5f10f4e11f13aba67c1c854f460b78ad` — `html: handle tag-open invalid transitions`
2. `0d634a1363f0bab34f9a4a2f1f3eac12e8b5eb1f` — `text: stream breaks and reuse planner scratch`
3. `67f891b18d6552421449edc1d855fcd2106beb9f` — `layout: integrate shared inline baselines`
4. `744e4ca66766c9323140e807ec0823a9d04e78a2` — `layout: consume cluster-safe Unicode line planning`
5. `c6ef31c58d47cd15c5203f68a8c6d65ea1c1d62f` — `layout: collapse parent and empty block margins`
6. `f2fc2b704147fb1f91eabec48a9b6df9185fc7f2` — `layout: add min-max sizing and visible overflow`
7. `f020bf2f0757d467701fe304179337a46e02d672` — `style: support descendant and child selectors`
8. `e1e63de69afca2e1a56c46b407b9a29ae58fdce0` — `layout: align inline content within blocks`
9. `3a96b1c359b102791f3f69e031b193870a7a3c58` — `layout: support block relative positioning`
10. `c7525b2aee076f2acc5552b00adcef432f168fd9` — `layout: add structured HTML table rows`
11. `ab8ac6d2ac522ef2e9daa9fd8efe0fad1e8a6061` — `test: expand malformed table invariant corpus`

The current handover is a separate documentation commit after these implementation commits.

## What changed

- Added block-level relative positioning with pixel and `auto` offsets. Output fragments move while normal-flow slots remain unchanged. Nested output offsets are accumulated and applied once when fragments are finalized.
- Added a structured HTML table row/column layout path. The largest visible row's direct cell count sets equally divided columns; each row uses its tallest cell; cells reuse existing text/image flow. The fixture covers headers, hidden cells, fewer cells in a later row, wrapping, nested tables and following content.
- Added `table_layout` synthetic measurements for 16–1,024 cells and documented their single-machine limits in `docs/evidence/html-table-layout.md`.
- Added 12 fixed malformed-table strings and 64 deterministic generated 32-token sequences. The test checks DOM reachability, parent/sibling consistency, and table section/row/cell/column ancestry.
- Updated parser, rendering, performance, testing, roadmap and handover evidence. `.github/workflows/` remains absent.

## Verification performed

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed on the final implementation/test state. It ran workspace tests, Clippy, documentation checks and `assert-no-ci.sh`. The first run stopped at Clippy's `needless_borrow` warning in the new parser test; `parse(&source)` was corrected to `parse(source)`, and the full gate then passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed; trace matches `tests/fixtures/basic.trace`.
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout html_table_rows_share_columns_and_use_the_tallest_cell_height -- --nocapture` — passed, 1 test.
- `CARGO_NET_OFFLINE=true cargo test -p acro-html malformed_table_seed_corpus_preserves_tree_links_and_table_ancestry -- --nocapture` — passed, 1 test covering 12 fixed plus 64 generated cases.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout` — completed. On this Darwin 23.6.0 arm64 host, medians were 77.062, 307.554, 1,218.618 and 4,889.584 µs/layout for 4×4, 16×4, 64×4 and 256×4 tables. The benchmark's parser/style work is outside the timed region; its fixed measurer is synthetic. CPU model lookup was denied, and these are not general performance thresholds.
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` — passed.
- `cargo fuzz --version` — unavailable (`cargo` reported no `fuzz` subcommand); no coverage-guided fuzz target was run or added.
- `./scripts/native-render-smoke.sh` — did not produce evidence. LaunchServices failed with `NSOSStatusErrorDomain -10822`; a separate direct-binary attempt logged an invalid HIServices connection and hung before capture, so it was interrupted. No native table rendering or pixel baseline is claimed.
- A final `git fetch` confirmed `origin/main` is still `a946a2325d57b9ffdd1df417b0cfe425b484b7e2`, an ancestor of this branch. The publication branch does not exist remotely and no PR is currently open for it.

## Before/after observations and limits

- Before relative positioning, block output had no relative pixel offsets. The first implementation made depth-1,024 relative nesting 28.4% slower than static nesting; accumulated offsets and one-time fragment translation reduced the latest relative case to 849.354 µs versus 843.271 µs static (about 0.72% slower) on the same synthetic harness. This is one-host evidence, not an allocator/RSS measurement.
- Before table layout, table structure had no row/column formatting path. The new subset proves equal cell widths, shared row starts/heights, nested-table placement and following-flow position through deterministic layout fragments. There is no before/after timing baseline.
- Table `rowspan`/`colspan`, intrinsic auto sizing, column sizing, borders/spacing, CSS table-display mappings, table wrapper/caption behavior, and table-specific direction/background behavior remain unsupported. See `docs/evidence/html-table-layout.md`.
- The deterministic malformed-table corpus proves only the listed DOM and ancestry invariants. It is not a standards oracle; active-formatting reconstruction, remaining insertion modes and foster-parenting edge cases remain incomplete.
- `ComputedStyle` is 108 bytes on the measured arm64 target after two relative offsets were added; this is target-specific and not a cross-platform Rust layout guarantee.

## Why work stops here

The prior handover's final Stage 5 item (table layout) and a bounded Stage 6 parser-invariant increment are complete. The remaining parser insertion-mode/active-formatting work is a separate implementation concern. More importantly, the user explicitly requires this branch to be submitted for review and all further implementation to wait until the PR is merged. This is a review handoff, not a technical blocker.

## Next bounded target after merge

Continue Stage 6 by making the supported table insertion modes explicit before expanding active-formatting reconstruction. Start with `crates/acro-html/src/lib.rs` and the fixed/generated table corpus in `malformed_table_seed_corpus_preserves_tree_links_and_table_ancestry`.

Preserve these invariants:

- fostered text and elements keep source order and the checked predecessor fast path remains validated;
- table rows/cells/sections remain under the right structural parents;
- tree construction remains iterative and the compact DOM keeps its current link representation;
- only add standards claims when paired with focused deterministic evidence;
- add/run no hosted CI; `.github/workflows/` must remain absent;
- do not start another implementation branch while the submitted PR is unmerged. After merge, fetch latest `main`, create a fresh branch, and reread `AGENTS.md`, `MASTER_AGENT_PLAN.md`, and this plan.

## PR and CI constraints

The user explicitly authorized a PR for reviewer inspection. At the time this handover is committed, the verified head has not yet been pushed and no PR exists. Publish this exact branch/head using the authorized GitHub account, verify the PR base/head and remote commit, attach its URL to the task, then wait for reviewer review and merge. Do not continue implementation, add feature commits, or create a second PR until this PR is merged. Hosted CI is prohibited; use local checks only.
