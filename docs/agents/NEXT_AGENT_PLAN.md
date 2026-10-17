# Next Agent Plan — inline planning and tokenizer recovery

## Repository and review state

- Repository: `acolium/acolium-dev`.
- Work began on new branch `codex/next-agent-plan-2026-10-17-after-pr7` from freshly fetched `origin/main` at `fe707254b0109ce4a784d3d2a37fce1424b1b567` (PR #7 merge).
- PR #7 was confirmed closed and merged at `c3df1d570cf423b0ad07f98b64fce2e04099c078`.
- This batch's implementation and evidence commits are listed below. The handover is committed separately after them.
- The human explicitly authorized submitting this work as a PR. After opening it, record its URL and status here, then wait for merge. Do not continue code work while that PR is unmerged. After merge, fetch the newest `origin/main`, create a new branch, and reread this plan and the required subsystem documents.
- Hosted CI is prohibited. Keep `.github/workflows/` absent and use local checks. Do not use the `ai-dev-loop` skill.

## Work completed

### Shared inline-baseline data contract

`ShapedText` now retains primary-face ascent/descent in addition to aggregate fallback-face extents. `acro-layout` exposes `InlineMetrics`, `LineBoxMetrics`, half-leading distribution, a shared line baseline calculation, and a replaced-inline bottom-edge baseline rule. Tests cover 12px/16px/24px metrics, regular/bold/italic fragments, a primary plus installed fallback font, explicit line heights, combining marks, inline images, and bidi runs.

The layout flow and GPU renderer do not consume these helpers. Existing per-fragment vertical centering and per-font renderer baseline behavior remain in place. The `ShapedText` record is 48 bytes on the current 64-bit target: this batch adds 8 bytes per record over fresh main (32 KiB at the 4,096-record cache limit). The existing cache byte statistic excludes record metadata.

### Unicode line-break planning contract

`acro-text::plan_text_lines` selects logical UTF-8 source ranges from Unicode 15.0 line-break opportunities while preserving complete shaped clusters across all supplied runs. It handles mandatory breaks, allowed-break fit selection, whitespace edge accounting, unbreakable overflow, invalid metrics, and deterministic progress. Tests cover CJK, punctuation, combining marks, emoji ZWJ sequences, URLs, mixed-direction source order, mandatory breaks, overlapping run clusters, and exact byte coverage. A mandatory break crossed by a cluster rejects the input.

Layout does not call the planner. Bidi visual ordering remains the caller's responsibility. Each planner call currently allocates sorted-cluster, prefix-width, cluster-boundary, opportunity and output vectors. No allocation benchmark is claimed; integration should reuse bounded scratch or measure this cost before putting it on the layout path.

### HTML tokenizer edge recovery

The comment scanner now recognizes `<!-->`, `<!--->`, and `--!>` termination, so following markup is not consumed through EOF. The new fixture verifies three following paragraphs remain in source order. The end-tag-open EOF case now emits literal `</` through the shared text insertion path, preserving normal table foster handling. The relevant tokenizer behavior follows the [WHATWG HTML parsing standard](https://html.spec.whatwg.org/multipage/parsing.html).

## Commits

- `317fc652f8b65c87e70ac5b38921b48291cb97a0` — `layout: add baseline and cluster-safe line planning contracts`.
- `9450082867499962128ec00eaa8bc42a1af793c5` — `docs: record inline planning contracts and evidence`.
- `2a87b5f5491905efefe64c8cc9693f9790adfcd3` — `html: honor abrupt comment closures`.
- `bed8df9d3fb059db4f2b49c9eef9d56c807c2c5e` — `docs: record comment termination evidence`.
- `c33690b654e42b8d18d27a1edf7bc34406431a1a` — `html: preserve end-tag opener at EOF`.
- `2a0268235e9854a906d2c6aabe8517fc064ed54e` — `docs: record HTML EOF token recovery`.
- `b279f64c4d923eafdf2aa44ea3adf35c324b854e` — initial `docs: hand over inline planning and parser recovery`; superseded by this PR-state handover update.

## Verification and before/after evidence

Before changes, fresh main's targeted text/layout/GPU suite passed 50 tests and its deterministic render trace matched. No tracked native baseline was modified.

At the current code head:

- `CARGO_NET_OFFLINE=true cargo test -p acro-html` — 41 tests passed.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — all workspace tests (including the 63 text/layout/GPU tests), Clippy and the no-hosted-CI assertion passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — deterministic trace matched its fixture.
- `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` — passed.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — did not produce captures. At fresh main and again at the current head, `/usr/bin/open` failed with `NSOSStatusErrorDomain -10822`: `kLSServerCommunicationErr: The server process (registration and recent items) is not available`.

Before the parser-only follow-ups, `CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu` passed all 63 targeted tests separately.

No actual layout/GPU geometry changed, so the unchanged render trace is expected. The parser fixtures show the corrected source-preservation behavior. Native pixels remain unobserved and no screenshot comparison or baseline update is claimed. No benchmark or fuzz target was run; no existing fuzz target was found during the PR #7 review.

## Invariants and known risks

1. Do not wire shared baselines into layout/GPU or change accepted geometry until native capture can produce reviewable images. Compare every changed canonical capture; never regenerate a baseline just to pass.
2. Preserve glyph IDs, clusters, source byte ranges, face identity, run direction and bidi visual ordering when integrating Unicode line ranges.
3. A chosen break must be a UTF-8 boundary and not split any shaped cluster. Keep caret/grapheme editing semantics separate.
4. The new planner is not measured for allocation cost and is not on a hot path yet. Keep scratch bounded/reused or benchmark before adoption.
5. The tokenizer remains a bounded HTML subset, not full WHATWG conformance. These two EOF/comment cases do not establish broad malformed-input coverage.
6. Keep `unsafe` out of engine crates, preserve compact DOM ownership, and do not add hosted CI.

## Stop reason and next bounded target

The requested review PR is the immediate stop boundary: after it is submitted, wait for reviewer feedback and merge before any further code work. Separately, native capture is the blocker for behavior-changing baseline and Unicode-wrap integration; repeated `-10822` failure occurs before pixels exist.

After merge, start from a new branch at the latest main. First recheck whether native capture works. If it does, integrate the shared baseline and cluster-safe planner into the layout/GPU line contract, add mixed-font/image/bidi fixtures, and explain every trace/pixel delta. If capture still fails, keep rendered geometry unchanged and continue the next standards-backed parser/corpus slice independently; update this handover with the exact target and evidence.

## PR state

PR #8: https://github.com/acolium/acolium-dev/pull/8. It was opened against `main` from head `b279f64c4d923eafdf2aa44ea3adf35c324b854e`; this PR-state handover update is included in its latest head. At creation the PR was open, merge state was `CLEAN`, no review decision had been recorded, and the checks list was empty because hosted CI is prohibited. No feature work is authorized until this PR is merged. After pushing this update, refresh the PR state once and wait for review/merge.
