# Next Agent Plan — Interaction and Runtime Cost

Date: 2026-10-18

## Current branch and review state

- `main` includes merged PR #11 at `9cb248d` (`Merge pull request #11 from acolium/codex/next-agent-plan-2026-10-17-after-pr10`).
- This work is on `codex/interaction-next-2026-10-18`, created from the then-latest `origin/main` at `9cb248dd5052b98aa88599b7a7289d14f5862868`.
- The ten commits listed below are the implementation commit set; final evidence and handover commits are added during closeout. The user has authorized submission of this branch as a PR immediately after the handover commit. Once the PR is open, stop work and wait for reviewer feedback and merge; do not start the next target while that PR is unmerged.
- Hosted CI is prohibited. Keep `.github/workflows/` absent and use the local checks listed below.

## Completed work and commits

All work below is on the fresh branch from merged `main`:

1. `1803350 style: format interaction regression cases`
2. `56003f1 interaction: add link activation foundation`
3. `896a2fd interaction: add text selection and copy`
4. `adbbbb0 interaction: add image selection`
5. `d1ad033 interaction: add keyboard caret navigation`
6. `fda524f interaction: align paint and hit ordering`
7. `c8b27de layout: skip nested empty inline whitespace`
8. `86a88ae image: share source names across snapshots`
9. `736b473 interaction: preserve inline link hit areas`
10. `47cd62f html: benchmark active-formatting entry cost`

The final evidence refresh is committed separately as `31832fd docs: refresh interaction and memory evidence`; this handover is the following documentation commit.

The interaction stages add typed link activation, pointer coordinate/gesture handling, grapheme-aware text selection and copy, image selection, keyboard caret/link navigation, and scene-generation/focus-loss invalidation. Deterministic controller and engine fixtures cover these paths. Native cursor, key and clipboard adapter mappings compile and have tests, but native-window interaction and clipboard behavior have not passed the current-host runtime gate.

Paint and hit order now follow stable DOM tree order across emitted box, image and text items. The implementation is a tree-order subset; CSS stacking contexts and `z-index` remain unsupported. It does not yet implement CSS overflow clipping or nested scroll containers. Two integration fixes preserve link hits across inline whitespace gaps and keep generated broken-image alt text within the atomic image hit.

Nested whitespace-only inline subtree lookahead skips irrelevant subtrees without allocation and still recognizes visible nested descendants and layout-affecting edges. Image snapshots share decoded pixels and source-name `Arc<str>` payloads. Snapshot index/hash-table allocations remain separate per snapshot. An adversarial active-formatting test, benchmark and evidence note expose the current list-scan cost without making a broad page-performance claim.

## Evidence recorded

### Full local validation

On implementation commit `47cd62f`, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` completed successfully. This script ran the no-CI assertion, formatting check, workspace all-target check, workspace tests and Clippy with warnings denied. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed with a matching trace fixture. Relevant focused suites also passed: HTML 52 tests, engine 17, interaction 23, image 9, paint 7 and scene 8; scene and engine integration tests include the inline-link-gap and linked broken-image drag regressions. After the evidence documentation commit `31832fd`, `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. The remaining handover-only documentation change receives the same final checks before submission; the full Rust suite is not rerun for documentation-only changes.

`CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` failed before app launch: LaunchServices returned `NSOSStatusErrorDomain -10822` (`kLSServerCommunicationErr`). No current-head native pixel result, actual window interaction, or native clipboard result is claimed. No Windows/Linux runtime verification was performed.

### Layout, image and parser measurements

- Inline formatting on `47cd62f`: 768 text fragments, 243 box fragments, 96 image fragments, 1,107 paint-order items, 17,712 bytes paint-order capacity and 6,980 bytes selected node-order scratch; median 674.159 microseconds/layout. An earlier pre-ordering observation was 668.463 microseconds; other post-ordering observations ranged from 668.597 to 718.177 microseconds. This spread is one synthetic workload and supports no speed claim. Instrumentation excludes text-planning/event stacks, allocator metadata and RSS.
- Image snapshot history benchmark: 64 snapshots with 64 unique 4,096-byte source names. Logical source-name byte sum remained 8,519,680, while unique source-name payload fell from 8,519,680 to 262,144 bytes (64 shared allocations, 97.0% lower). Source-index entry capacity remained 71,784 bytes and image-record tables remained 49,920 bytes. Median build time changed from 1,310.375 to 444.041 microseconds on macOS 14.7.1 arm64. A pointer-identity test confirms payload sharing. This synthetic result excludes hash-bucket allocator metadata, RSS and broad page behavior.
- Active formatting benchmark on macOS 14.7.1 arm64, source generation outside the timed parse, two warmups and seven samples: 64 distinct entries, 1,210 source bytes, 70 nodes, 48.243 microseconds; 128, 2,454 bytes, 134 nodes, 146.167 microseconds; 256, 5,014 bytes, 262 nodes, 483.838 microseconds; 512, 10,134 bytes, 518 nodes, 1,905.781 microseconds; 1,024, 20,398 bytes, 1,030 nodes, 7,499.323 microseconds; 2,048, 41,902 bytes, 2,054 nodes, 24,223.771 microseconds. This exposes scaling risk in a synthetic distinct-entry case; it is not a proof of asymptotic complexity or a broad-site latency estimate.

The active-formatting work preserves distinct entries and pins existing bounded reconstruction semantics. The equivalent-entry limit of three is a Noah's Ark compatibility rule, not a total list-length bound. Existing markers still delimit scope. Attribute ordering must remain irrelevant to entry equivalence.

## Next bounded implementation target

Investigate and reduce repeated active-formatting signature lookup cost while preserving the current parser contract. First add/extend deterministic benchmark coverage for repeated equivalent entries and marker churn, then implement the smallest incremental signature index that removes repeated list-wide comparisons. Keep the authoritative list and marker behavior intact; an index is auxiliary and must be invalidated/updated at every append, remove, reconstruction and marker boundary.

Invariants:

- Preserve the current parse tree for all existing parser fixtures and the distinct-entry preservation test.
- Preserve attribute-order-insensitive equivalence and the three-equivalent-entry reconstruction limit.
- Preserve marker-scoped searches and clearing; signatures from before a marker must not participate in reconstruction after it.
- Do not add a global active-formatting list cap or silently discard distinct formatting entries.
- Benchmark input generation outside the timed parser path. Report warmup/sample counts and host. Do not claim a general speedup from the synthetic corpus alone.
- Inspect retained index capacity and churn costs so the optimization does not trade scan time for unbounded or duplicated memory.

Start with the parser's active-formatting representation and evidence in `docs/evidence/active-formatting-cost.md`, `docs/architecture/02-html-css-text.md`, and `docs/performance/00-performance-charter.md`. Establish exact before measurements, add the repeated-equivalent and marker-churn cases, implement, then rerun targeted and workspace checks. If a stronger data structure would change parser semantics or cannot be bounded, document the finding and leave the behavior unchanged.

## Known risks and evidence limits

- Current native-render smoke is blocked before app launch by LaunchServices `-10822`; native pixels, real window gestures and clipboard effects remain unverified.
- Paint ordering is DOM/tree order only, not full CSS stacking. Overflow clipping and nested scroll containers are not implemented.
- Active-formatting distinct-entry benchmark shows a material synthetic cost that the next target must investigate. No complexity or general-page claim is established.
- Image memory evidence proves source payload pointer sharing across a bounded synthetic retained history; it does not establish allocator-exact memory, process RSS, or production multi-navigation retention.
- Layout scratch counters cover only documented selected vectors, not all transient allocations.
- Browser URL resolution, networking, response policy, production image executor, bitmap clipboard copy and VoiceOver remain unimplemented.

## Stop and publication rules

Continue the target through all feasible local batches without milestone approval. Each coherent concern gets a separate local commit, with the verification and before/after evidence recorded here or in the relevant evidence document. Before stopping, rerun the applicable local no-CI checks, inspect the complete diff, confirm `.github/workflows/` is absent, and commit this handover with the work.

The user authorized submission of a PR for review. Push only after all intended work and the current handover are committed and the remote repository, account, base and exact head are verified. After opening and verifying the PR, report its URL and state, then stop. Do not continue implementation, publish additional commits, or start the next target until the user reports the PR merged.
