# Next Agent Plan

Date: 2026-10-17

## Repository state

- Repository: `acolium/acolium-dev`.
- Base: `origin/main` at `d88bf97cb762a25e61393c8535906b871d230efa` (PR #9 merge). A fresh fetch before handover confirmed remote `main` is still this commit.
- Branch: `codex/next-agent-plan-2026-10-17-after-pr9`, created from that `main` commit.
- Head: this handover commit, directly after `ce37748` (`docs: record tab lifecycle memory accounting`).
- PR state at handover commit: no remote branch or PR exists yet. The user explicitly authorized a PR for this work; create it from this branch after this handover commit, then stop implementation and wait for reviewer review and merge. Do not start another phase while it is unmerged.
- Hosted CI is prohibited. `.github/workflows/` remains absent.

## Target pursued

Continue the post-PR #9 static-rendering plan through parser recovery (Stage 6), bounded page resources (Stage 7), and profile/tab memory accounting (Stage 8), while retaining the completed table, border, inline-formatting and percentage-sizing slices already on this branch. Keep all work on a fresh branch from latest `main`, provide reproducible evidence, commit locally, submit the authorized PR, and wait for its merge.

## Completed

- Bounded HTML table `colspan` placement, solid box borders, inline box fragments/image alignment, and definite percentage widths.
- Active-formatting reconstruction subset with token attributes, Noah’s Ark duplicate limiting, formatting-scope markers, and malformed-table regressions. Full adoption-agency recovery and full HTML5 conformance remain unsupported.
- Immutable incremental image snapshots and `PageResourceOwner` with navigation generations, byte/request/concurrency bounds, cancellation, stale-result rejection, and invalidation reporting. It does not fetch URLs or run a production worker pool.
- DOM/style/layout/text/image/display-list/scene memory snapshots and a cold-path `RenderOutput::memory_stats()` API.
- New `acro-profile` ledger with Active, Background, Suspended and Discarded retention categories; shared font CPU and renderer-accounted GPU bytes are kept at profile scope. The ledger accounts caller-supplied snapshots; it does not own tabs or enact eviction.
- Added a deterministic 1/10/50-tab fixture example and lifecycle/accounting tests. Detailed definitions and limits are in [tab lifecycle memory evidence](../evidence/tab-lifecycle-memory.md).

## Commits on this branch since the base

- `eca0fd7` — `layout: support bounded table colspans`
- `d331d4f` — `docs: record bounded table span behavior`
- `654bd73` — `render: support solid box borders`
- `c4e22ab` — `docs: record solid border box behavior`
- `8459610` — `layout: support inline box fragments and image alignment`
- `832e02a` — `layout: resolve definite percentage widths`
- `1b1e936` — `html: reconstruct active formatting subset`
- `594c10e` — `docs: record active formatting parser subset`
- `0d350a4` — `image: support immutable incremental resource snapshots`
- `27afc05` — `engine: add bounded page image resource owner`
- `a2af5d8` — `docs: record page resource bounds and ownership`
- `96654b1` — `profile: account tab lifecycle memory`
- `ce37748` — `docs: record tab lifecycle memory accounting`
- The commit containing this handover is `HEAD`, immediately after `ce37748`.

## Verification actually performed

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` — passed on the final implementation/docs head: formatting, no-CI assertion, workspace all-target check, workspace tests, and Clippy with warnings denied.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — passed; deterministic trace matches `tests/fixtures/basic.trace`.
- `CARGO_NET_OFFLINE=true cargo run -p acro-profile --example memory_scenarios` — passed. Fixture accounting: 11,549 CPU bytes active, 1,967 suspended, zero discarded when session bytes are zero. Identical active-page totals: 11,549 / 115,490 / 577,450 bytes for 1 / 10 / 50 tabs. Illustrative shared-font input stayed at 65,536 bytes and renderer-GPU input at 8,388,608 bytes in each scenario; the example does not instantiate the native renderer.
- `git diff --check` and `./scripts/assert-no-ci.sh` — passed.
- `git fetch origin main` — fetched `d88bf97`; `FETCH_HEAD` and `origin/main` matched before handover.

## Verification not performed

- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` could not complete. `/usr/bin/open` returned LaunchServices `-10822` (`kLSServerCommunicationErr`). Direct execution then logged a failed `com.apple.hiservices-xpcservice` connection and did not finish the nine-capture loop; it was interrupted. No current-head native-pixel result is claimed.
- No allocator/RSS measurement, real multi-tab runtime, or actual tab-resource eviction was performed. The 64 KiB font and 8 MiB GPU example inputs are illustrative, not measured renderer values.

## Before/after observations

- Before Stage 8, the repository had component-specific capacities but no aggregate per-page snapshot or tab lifecycle profile ledger.
- After Stage 8, the fixed fixture exposes these accounted categories: DOM 1,967; style 3,360; layout fragments 2,688; text resources 414; display-list buffers 2,400; scene buffers 720; image resources 0 bytes. The active sum is 11,549 bytes. Suspension keeps DOM/session; discard keeps session only.
- These are structural owned-capacity/payload estimates. They exclude allocator metadata, hash-map bucket/control storage, RSS, unreported driver/GPU memory, shared link-target payloads, and caller-owned resource/snapshot allocations not supplied to the ledger.

## Known limitations and risks

- The lifecycle ledger changes reported retention by state; application code must drop the resources represented as excluded. Background pressure selection and memory-pressure callbacks are not wired.
- `resource_owner_bytes`, pending encoded bytes, session bytes, and global font/GPU values are caller supplied. Additional snapshots or owner tables must be included by the application when retained.
- The shaped-text and image-pixel accounting diagnostics use temporary pointer sets; call them off hot paths.
- Image source-map storage is a lower-bound estimate. Allocator, hash bucket/control, `Arc`/`Box` header and RSS overhead are excluded.
- The native renderer and capture loop were unavailable on this head due to the host HIServices/LaunchServices failure.
- No hosted CI was added; keep `.github/workflows/` absent.

## Why work stops

The reachable post-PR #9 plan through Stage 8 is implemented and passed all available platform-neutral gates. Work stops at the user-requested publication boundary: submit the authorized PR now, then wait for reviewer review and merge. Do not continue implementation while the PR is unmerged.

## Next bounded target after merge

After the PR merges, fetch the newest `origin/main`, create a fresh branch from it, and reread `AGENTS.md`, `MASTER_AGENT_PLAN.md`, this plan, and current architecture/testing/performance docs. Start the first platform-neutral Phase 9 browser-shell slice: a deterministic tab/session model that owns lifecycle state and connects to `acro-profile`, with browser chrome state separate from document DOM. Keep UI, networking, persistence and real resource eviction outside that first slice unless its tests show they are required.

## Invariants to preserve

- Engine and DOM/style/layout/paint stay platform-independent; no unsafe code in engine crates.
- Browser chrome and tab/session ownership stay above the document engine.
- Resource IDs stay scoped to immutable owners; shared text/image resources must not be double-counted across layout, paint and scene.
- Distinguish caller-accounted CPU capacities, renderer-accounted GPU bytes, allocator/RSS, and driver memory.
- Active/background retain all page categories; suspended retains DOM/session; discarded retains session metadata. Actual release must accompany application wiring.
- Preserve iterative handling of untrusted DOM depth, bounded resource work, and immutable image publication.
- Do not add hosted CI or claim native rendering verification without a successful fresh capture.

## Recommended first actions after merge

1. Verify the PR is merged; fetch `origin/main` and check the working tree is clean.
2. Create a new branch from that exact `origin/main` head; do not continue on this review branch.
3. Reread the mandatory repository plans and inspect `acro-profile` plus the current architecture for an existing browser/session owner.
4. Define tab identity, lifecycle transitions and session-data ownership in a small deterministic model; test state changes and profile accounting before adding UI/persistence.

## PR / CI constraints

- This branch has explicit user authorization for one PR. Submit it, verify the remote head/base/body, then stop and wait for review/merge.
- Do not continue work or create follow-up commits while this PR is unmerged.
- Do not merge the PR on the user's behalf.
- Do not add hosted CI without explicit human authorization.
