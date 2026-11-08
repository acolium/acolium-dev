# Acro-ECMA PR #19 — Test262 ES2026 gap inventory (2026-11-08)

This is a **baseline gap inventory**, not an ES2026 conformance certificate. Browser integration is excluded. The baseline is from the user-provided `Archive.zip`, pinned Test262 revision `d53ebc8b1931d9f1541e43d59650776e4b766248`, against PR branch head `b6bbfc5a12612f0baaa314a332d157825d553938`. The follow-up source commits listed below **have not been benchmarked or rerun against Test262**; do not subtract expected improvements from these measured counts.

## User-verified post-fix evidence — commit `b027dee` (2026-11-08)

The attached `Archive(1).zip` and shell transcript are pinned to PR branch `b027dee85be2bef417cc1b829bf550027d7c8ae8`. Formatting, all-target compilation/tests, Clippy with warnings denied, and the local `--no-test262` gate were green. The corrected TypedArray locale/resize suite passed 6/6.

| Measured item | Pre-fix baseline | Verified after `b027dee` | Delta |
| --- | ---: | ---: | ---: |
| Test262 pass | 26,805 | 26,857 | +52 |
| Test262 fail | 2,874 | 2,822 | -52 |
| Test262 skip | 817 | 817 | 0 |
| Test262 missing subset directories | 0 | 0 | 0 |
| TypedArray prototype failures | 185 | 140 | -45 |
| TypedArray prototype parity failures | 55 | 10 | -45 |

All 52 changes in the two ledgers were fail-to-pass, with **zero regressions**: Map IteratorClose (1), TypedArray.from (6), and TypedArray.prototype (45). The 433 failures mentioning `$262` are unchanged; they are harness evidence, not grounds for silent suppression.

The fresh-runtime A39 differential report passed all 183/183 correctness comparisons (170 differential and 13 workloads). Recomputed geometric means from its displayed *QJS/Acro* row ratios are **0.807× for 170 fresh-runtime differential cases** and **1.069× for the 13 workload cases**. Ratios include rounding to two decimals in HTML, so these aggregates are approximations. Managed heap statistics are not equivalent to peak RSS; A39 does not establish complete replacement readiness.

A subsequent unverified source change targets the two `DataView/custom-proto-access-resizes-buffer-invalid-*` failures by observing `newTarget.prototype`, revalidating bounds after the getter, and rooting allocations during construction. These **are not counted as passes** until a new user-run ledger confirms them.

---

## Exact baseline

| Metric | Count | Meaning |
| --- | ---: | --- |
| Total Test262 entries | 30,496 | Selected mandatory ECMA source gate subsets |
| Acro passes | 26,805 | 87.90% of entries; includes 8 cases the oracle fails |
| Acro failures | 2,874 | Includes engine, language-model, harness, and future-proposal cases |
| Acro skips | 817 | Cannot count as conformance; principally module/host coverage |
| Oracle passes / Acro fails | 1,819 | Highest-signal differential failures |
| Both fail | 1,055 | Not evidence of correctness in either engine |
| Oracle fails / Acro passes | 8 | Preserve as separate differential evidence |
| Failures mentioning `$262` | 433 | Host-harness signal; all 433 also fail under the oracle |
| Missing Test262 subset directories | 0 | Source runner no longer references nonexistent Float16Array root |

The 433 `$262` references are not automatically waived; a harness is needed to distinguish legitimate supported host functionality and unimplemented agents/detachment/realm helpers.

## High-priority gap areas (all counts measured **before** the new commits)

| Priority | Area | Acro failures | Oracle-pass / Acro-fail | Engineering requirement |
| --- | --- | ---: | ---: | --- |
| P0 | Dynamic `import()` / module execution | 966 | 531 | Module graph lifecycle, async evaluation, host resolution, linkage, promise-job ordering, error propagation; no browser integration required |
| P0 | Direct `eval` semantics | 177 | 177 | Correct lexical/variable environment, strictness, declarations, dynamic code compilation and scope invalidation |
| P0 | Class statements and expressions | 290 | 256 | Verify constructor/super, private names, brand checks, static blocks, field ordering, and abrupt-completion propagation |
| P0 | General object-expression semantics | 73 | 72 | Property evaluation ordering, accessors, spread/computed keys and exclusions; profile nested object creation |
| P0 | TypedArray prototype + constructor internals | 257 | 69 | Resize/detach revalidation, species and slot rules, observable callbacks, allocation/GC rooting, abstract constructor semantics |
| P0 | `for-of` and `for-await-of` | 80 | 80 | Iterator close precedence, abrupt completion and async iterator behavior |
| P0 | Atomics wait/waitAsync/notify | 177 | 1 | `$262.agent` and shared-memory harness needed to make results meaningful; do not synthesize passes |
| P1 | DataView prototype | 88 | 11 | 2026 view semantics, resize revalidation, exception ordering; many tests concern stage-2.7 immutable buffers |
| P1 | RegExp UnicodeSets | 39 | 39 | String properties, Unicode set parsing and matching; memory-budgeted compilation and deterministic fallback |
| P1 | Function/closure/arrow/generator families | 100+ | Most | Parent environment resolution, completion state, nested calls, reentrancy, strict/async grammar |
| P1 | Error prototype | 34 | 32 | Observable stack/cause/error prototype rules and cross-realm behavior |
| P1 | `TypedArray.from` | 9 | 6 | Abstract %TypedArray% has [[Construct]], but direct construction throws (now patched; needs rerun) |

The areas overlap conceptually; **do not add these rows to obtain a unique failure total**. Individual categories are reproducibly ranked by `scripts/acro-ecma-test262-gaps.sh`, which reads the unmodified TSV ledger.

## Deliberately separated future-proposal tests

- **Explicit Resource Management**: 110 baseline failures under `language/statements/using` (46) and `await-using` (64), listed by TC39 with expected publication **2027**, not ECMA-262 2026.
- **Immutable ArrayBuffer**: 28 failures with `immutable-buffer` in their paths. The separate `transferToImmutable` proposal is **stage 2.7** as of this analysis; it is not an ES2026 requirement.
- Future-proposal cases remain visible in the *raw* ledger and strict gate. A future edition-specific allowlist must be pinned to feature metadata, reviewed, and displayed separately; it must not silently convert failures to passes.

Primary standards references: [TC39 finished proposals](https://github.com/tc39/proposals/blob/main/finished-proposals.md), [ECMA-262 2026](https://tc39.es/ecma262/2026/), [Immutable ArrayBuffer proposal status](https://github.com/tc39/proposal-immutable-arraybuffer).

## Targeted source commits after the baseline

| Commit | Root cause and correction | Added Rust integration suite |
| --- | --- | --- |
| `c2927ae` | Preserve original IteratorClose throw against failing `return` getter/callback; moving-GC/reentrant native roots; OOM/interrupt priority | `iterator_close_throw` |
| `3ad95ec` | Per-element TypedArray `toLocaleString` calls and callback exception propagation; resize-aware `join`, `indexOf`, `lastIndexOf` | `typed_array_resize_locale` |
| `07b749a` | Abstract %TypedArray% constructor classification; `.with` index validation after value coercion while retaining original result length | `typed_array_abstract_with` |
| `038a93d` | Validate TypedArray receivers and buffer bounds for `entries`/`keys`/`values` before generic Array iterator creation | `typed_array_iterator_validation` |

These are **source fixes awaiting local compilation and full Test262 confirmation**, not a reduction already measured in the ledger. The target PR branch remains `acro-ecma/engine-2026-11`; no branch checkout or merge was performed.

## Production readiness and handoff

Run on the existing PR branch, with a checkout at the pinned Test262 SHA:

```bash
git pull --ff-only
bash scripts/acro-ecma-es2026.sh --no-test262
bash scripts/acro-ecma-es2026.sh --test262 target/test262
bash scripts/acro-ecma-test262-gaps.sh target/acro-es2026-gate/test262-ledger.tsv
bash scripts/acro-ecma-es2026.sh --no-test262 --with-benchmark
```

The gate checks formatting, all targets, targeted integration suites, Clippy, and the no-hosted-CI requirement. It fails on any Test262 fail/skip and records the full evidence. Benchmark evidence should include the A39 release HTML, phase timings, geometric mean against QuickJS-NG, managed heap, allocator/native memory, peak RSS, and fault/OOM behavior. Prior 0.46× debug aggregate is **not** a release performance result.

### Explicit remaining blockers

1. Full script/module semantics (especially direct eval, dynamic import and class behavior) require compiler/interpreter changes not justified by unverified micro-patches.
2. A correct `$262` agent/realm/detachment host test environment and module loader are required for valid agent/module conformance evidence.
3. RegExp Unicode string properties, advanced typed-array resize/species cases, and remaining object/function ordering rules require focused test-driven implementation.
4. Peak RSS and native allocations (compiled RegExp trees, caches, compiler scratch, closure frames), OOM fault injection, interrupt safety, and release A39 performance parity are unproven.

**Release state:** not ES2026-ready by the strict full source gate. Preserve the raw ledger, rerun on the new source commits, and use the new ledger to prioritize root causes. Browser integration is intentionally out of scope.
