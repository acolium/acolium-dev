# `acro-ecma` engine evidence

## 2026-11-08 v8 baseline and prototype-aware IC / dense-array static changes

The user supplied `acro-parity-after-isnan-bootstrap_v8.html`: **179/179 selected PASS**, **167/170** short differential cases slower than QuickJS-NG, median short ratio **0.81×** (v7 **0.82×**, also 167 slower). Synthetic workload ratios: recursive Fibonacci **0.64×**, arithmetic loop **1.04×**, property access **1.19×**, constructors **1.27×**, array push/sum **0.94×**, closures **0.78×**, one-shot closure **1.11×**, RegExp churn **0.78×**, string build **1.67×**. Timing drift is not attributable to these subsequent source changes.

This pass reviewed hidden-class transition nodes, IC slot and holder guards, array element storage, fast Number bytecodes, fused instructions and 8-byte NaN-boxed values. It added four code commits:
- `66f07c7`: share the already captured post-bootstrap `Object.prototype` shape snapshot within the crate, without extra state.
- `e067ccd`: prevent a shape-matching `ADD_TRANSITION` from bypassing a custom/changed prototype's inherited setter, read-only data property or Proxy. It remains fast only for null prototype or unchanged standard Object.prototype chain; other cases take the existing complete `put_named` path. Added same-shape/custom-prototype and Object.prototype mutation regressions. **A possible constructor-throughput cost for custom prototypes is acknowledged; this is a correctness guard, not a measured speed optimization.**
- `536fddb`: present dense slots in ordinary objects and Arrays return directly from `Heap::element`, without the irrelevant mapped-arguments redirection branch. Arguments-object aliasing and holes continue unchanged. Added sparse-hole and present-value heap regression.
- `efc6e63`: one shared `cached_add_prototype_stable` predicate now controls both publication and hits of add-property IC entries, avoiding repeated publication of never-applicable feedback at custom-prototype sites. No additional runtime state, IC field or native allocation.

Current static evidence does **not** justify invasive polymorphic shape maps, rewritable bytecodes, new superinstructions, or an alternative Value representation: their native memory budget, GC forwarding, exception ordering, interrupt safepoints and deoptimization need executable proof. Final code files matched GitHub readback, but no Rust toolchain/compile/tests or new measured performance/peak-RSS data were available. Pinned Test262, browser/DOM host integration, deterministic OOM and application workloads remain open; production still uses QuickJS-NG.

## 2026-11-07 v7 baseline and shape/IC/dense-index static pass

The user-supplied `acro-parity-after-isnan-bootstrap_v7.html` reports **179/179 selected PASS**, **167/170** short differential cases slower than QuickJS-NG, median speed ratio **0.82×** (v6 0.79×, 168 slower). Synthetic results: property access **1.17×**, object constructors **1.27×**, loop arithmetic **0.99×**, array push/sum **0.93×**, recursive Fibonacci **0.64×**, closures **0.79×** and RegExp churn **0.76×**. None is a post-commit v7 measurement of the changes below.

Static inspection found shared hidden-class transitions keyed by atom/attributes with dictionary fallback at 64 named properties, shape-guarded monomorphic read/write caches, guarded dense-array indexed reads and overwrites, bytecode fusion (`JumpUnlessCompare`, `IncReg`/`DecReg`, `CallUndefined`) and 8-byte NaN-boxed values already implemented. The two bounded commits were:
- `74e89a5`: cached named writes now inspect a receiver's object record once, index classification uses an exact bounded float-to-u32 roundtrip rather than `fract()`, and cached add transitions refuse a non-extensible receiver even when its shape matches a previously extensible peer. Pure index-boundary and JS Object.preventExtensions regression tests added.
- `04f52d4`: `GetKeyed` and `SetKeyed` bytecodes reuse that exact numeric-key check, preserving existing hole, array/ordinary-kind, prototype and fallback guards.

The findings are **static reductions in repeated lookups and numeric classification work**, not measured speedups. The new tests were not compiled or run: no `cargo`, `rustc` or `rustfmt` exists in this environment. A significant correctness/invalidation boundary remains for cached property-add transitions across same-shaped objects with differing/mutated prototypes and inherited setters/non-writable properties; a full safe guard must be designed before broader quickening. Extra shape hash indexes, adaptive opcode rewrites, larger IC records and new superinstructions were deliberately not introduced without verified memory/GC/error/interrupt contracts. Full Test262, browser integration, deterministic allocation failures and independent peak RSS remain open; QuickJS-NG stays shipped.

## 2026-11-07 v6 operator baseline and subsequent static dispatch/conversion fixes

The user-supplied `acro-parity-after-isnan-bootstrap_v6.html` reports **179/179 selected PASS**, with **168/170** short differential cases below QuickJS-NG, short-case median speed ratio **0.79×** (v5: approximately 0.825×, also 168 below parity). Synthetic workload speed ratios were recursive Fibonacci **0.64×**, closures **0.82×**, RegExp churn **0.78×**, loop arithmetic **0.98×**, array push/sum **0.94×**, property access **1.16×**, constructors **1.25×**, string building **1.82×** and one-shot closures **1.05×**. Both engines' setup and sample medians drift across runs; do not assign v5→v6 variation to a code change.

This operator-focused pass then committed `a90cdde` (Number fast paths in equality/inequality and bitwise-NOT bytecodes, without bypassing non-Number `ToPrimitive`, `ToNumeric`, BigInt or callback paths), `f7fdaf7` (Latin-1 StringToNumber parsing directly from an existing byte slice, eliminating two temporary Vec allocations on common numeric text while preserving Unicode whitespace trimming), and `7d849f6` (bounded Number ToUint32 fast paths avoiding floating-point remainder for common positive and negative values; all other values keep the previous calculation). Pure numeric equality follows IEEE-754 NaN and signed-zero rules. The new regression tests include a JS evaluation of mixed equality and `valueOf` side-effect count, string storage/Unicode/numeric edge cases, and an 8,193-case arithmetic reference comparison of the new ToUint32 shortcut with the previous formula.

Source inspection covered the bytecode interpreter, operators, numeric/BigInt conversion helpers and NaN-boxed Value representation. Final changed-file GitHub readback matched the submitted contents. These changes are **static deductions about removed dispatch/copy/modulo work**, not compiled results or measured speedups; the current workspace does not expose `cargo`, `rustc` or `rustfmt`. Full conformance (including side effects, proxies, Symbols and BigInt), browser integration, OOM/fault injection and peak RSS remain unverified, and the production engine stays QuickJS-NG.

## 2026-11-07 v5 supplied baseline and subsequent static JSON optimizations (not benchmarked)

The user-provided `acro-parity-after-isnan-bootstrap_v5.html` passed all **179/179** selected rows, yet **168 of 170** short differential cases were slower than QuickJS-NG. The short-case median QuickJS/Acro ratio was approximately **0.825×** (v4: 0.82×, 166 slower). Paired setup medians were **0.103 ms Acro / 0.085 ms QuickJS**, with Acro realm/bootstrap diagnostic **0.09855 ms**, compile **0.00285 ms** and bytecode dispatch **0.0017 ms**. Synthetic workloads: recursive Fibonacci **0.65×**, closures **0.75×**, RegExp churn **0.78×**, array push/sum **0.97×**, constructors **1.27×**, property access **1.16×**, string build **1.84×**, closure one-shot **1.12×** and arithmetic loop **1.02×**. V4-v5 changes include environmental and sample variation and do **not** establish causal improvements.

After that measurement, three PR #19 branch commits updated `crates/acro-ecma/src/json.rs`:
- `9ae707d`: direct `JsStr` JSON quoting avoids a temporary UTF-16 vector, and direct hexadecimal `\\u` emission avoids a temporary Rust formatted string for each escaped control code unit.
- `0769597`: object keys are emitted directly from `AtomTable::name` and callback keys cloned as `JsStr`, removing lossy UTF-16→Rust String→UTF-16 round trips. The old path could replace lone-surrogate property keys; a JS regression explicitly checks a `String.fromCharCode(0xD800)` object property.
- `3f621b9`: JSON objects stream completed member values immediately and arrays write elements directly, eliminating retained `Vec<Vec<u16>>` member buffers and redundant final concatenation; indentation is restored with length bookmarks rather than cloned at each depth. JS regression checks skipped object properties, array `undefined`→`null`, and pretty printing.

The performance/memory improvements are **static allocation/copy-count deductions**, not measurements. The four new regression tests were not compiled or executed. Final source readback matched the submitted replacement. Remaining suspected superlinear JSON paths are cycle stack checks, replacer-array key deduplication, and reviver source-member lookup; none was changed here without sufficient GC/OOM/callback proofs. No independent RSS, full pinned Test262, browser integration, framework workload, or deterministic allocation-failure evidence was obtained. QuickJS-NG remains production default, and PR #19 remains open.

## 2026-11-07 v4 baseline and subsequently committed source optimizations

The user-supplied `acro-parity-after-isnan-bootstrap_v4.html` passed **179/179 selected rows**. Of the 170 short differential cases, **166 were slower than QuickJS-NG** and the median QuickJS/Acro ratio was **0.82×** (v3: 0.82× and 167 slower). Median paired setup was **0.109 ms Acro / 0.090 ms QuickJS** (v3: 0.100 / 0.083 ms); the separate Acro realm diagnostic median was **0.1078 ms** (v3: 0.0960 ms). Recursive Fibonacci was **0.63×**, closures **0.82×**, RegExp churn **0.78×**, array push/sum **0.97×**. Both engines' timing drift prohibits attributing changes to individual code commits; these are not full conformance or RSS results.

After v4 intake, the PR #19 branch received `6857671` (fixed-size bootstrap string-name cache now reuses the seven `get [Symbol.species]` getters in place of a three-use entry), `6b7847a` (large object-rest exclusion vectors sorted/deduplicated in place and binary-searched, reducing O(M·K) scans to O(K log K + M log K), with checked temporary vector reservations), and `9e873dc` (one lazily interned `toJSON` atom per JSON.stringify serializer instead of allocating a JS String for every nested object; each actual [[Get]] and callback remains). The latter two commits include regression tests for large rest exclusion semantics and repeated `toJSON` calls. All four modified source files matched GitHub readback at the final code commit. **No new code has been compiled, benchmarked, fuzzed or OOM/peak-RSS tested in this workspace.**

Further static candidates remain JSON circular-reference lookup on deep acyclic graphs and replacer-list deduplication, which are potentially superlinear but need proof of GC and native scratch-accounting behavior before changing. Do not claim QuickJS-NG replacement readiness; full Test262, browser integration, deterministic OOM, representative application workloads and independent peak RSS remain open.


## 2026-11-07 v3 selected baseline and static property-arena reductions

The latest supplied `acro-parity-after-isnan-bootstrap_v3.html` shows **179/179 selected PASS**, **167/170** short differential cases slower than QuickJS-NG, a **0.82×** short-case median ratio (previous v2: **0.79×**), and paired startup/setup medians **0.100 ms Acro / 0.083 ms QuickJS** (v2: 0.105 / 0.083 ms). The separately instrumented realm/bootstrap median was **0.0960 ms** (v2: 0.1008 ms). The workload ratios were fib_recursive **0.64×**, closures **0.85×**, RegExp churn **0.77×**, property access **1.18×** and constructors **1.25×**. Report-to-report variance and absent commit fingerprints prohibit causal attribution; neither report establishes replacement readiness.

Additional static fixes committed *after* report intake: `23f6b0d` extends a property slot run in place when it already occupies the heap slot arena tail, avoiding a copied/abandoned run while preserving offset references, capacity charges and interleaved-object semantics; `76a2b89` skips redundant native reservation checks for already-capacious environment/element slabs and heap-string tables, with checked `u32` slab ends and unchanged payload charging. Added heap tests cover tail/interleaved property growth, retained values, GC and accounting. GitHub readback of the final code file matched exactly; the changes are **not compiled or performance-tested here**.

A sweep fetched and keyword-scanned 37 non-generated engine Rust source files. Relevant unresolved superlinear candidates include JSON.stringify deep-stack cycle checks and replacer deduplication, plus object-rest key exclusion against large lists. Those need explicit scratch memory/OOM and GC-callback safety proofs before replacing linear scans with indexes. Full Test262, browser/host integration, adverse OOM, independent RSS, repeated workloads and other release gates remain open; the active production engine stays QuickJS-NG.


## 2026-11-07 v2 benchmark and subsequent static call/heap/compiler changes (not remeasured)

The uploaded `acro-parity-after-isnan-bootstrap_v2.html` reports **179/179 selected parity rows PASS**, a **0.79×** median QuickJS/Acro ratio across 170 short differential cases (167 below 1.0×), and **0.105 ms** paired Acro setup versus **0.083 ms** QuickJS. Separately instrumented Acro startup was **0.0030 ms heap**, **0.1008 ms realm**, **0.0003 ms VM**. Recursive Fibonacci was **0.61×**, closures **0.76×**, RegExp churn **0.76×**. The preceding non-v2 report's short-case median was **0.76×**, with **0.110 ms** paired Acro setup, but cross-report timing variation must not be assigned causally to a specific change. These figures predate the following edits.

Source-level optimizations applied to PR #19 afterward: `91f1659` skips redundant fallible reservations of already-capacious VM register-stack windows; `c5c0b0b` avoids redundant object-arena growth checks and initializes the two own properties of built-in/closure functions directly in their charged slot arena; `f24bf0d` shares `arguments` analysis and computes three hidden function-binding needs in one AST traversal rather than three. The function-slot regression tests also check exact slot growth and arena-accounting reconciliation. The code of all four modified files was fetched and matched byte-for-byte at final code commit `f24bf0d7fde4fd814ef8a2e90a1a8f51c64f5598`.

These edits are **not compiled, benchmarked or dynamically validated in this cloud environment**. GitHub returned no checks on the code commit at inspection time. The user explicitly declined further test-command handoffs. A claimed performance improvement or QuickJS-NG substitution would still require independent compiler/build, full Test262, browser-host behavior, malicious-input/OOM stress, parallel-order benchmark repeats and peak RSS. The engine remains non-replacement-ready, and this source review covered the identified hot paths, not every Acrolium subsystem.


## 2026-11-07 one-pass static review after `isNaN` (not a replacement gate)

The attached `acro-parity-after-isnan-bootstrap.html` selected 179 cases and reported 179 PASS using 11 alternating-order samples. The 170 short cases' median total QuickJS/Acro ratio remained **0.76×**; median paired setup was **0.110 ms Acro versus 0.084 ms QuickJS**. The separate opt-in Acro startup diagnostic was **0.0032 ms heap / 0.10525 ms realm / 0.0003 ms VM**. Recursive Fibonacci was 0.64×, closures 0.83× and RegExp churn 0.77×. These results apply to the starting head `464cc08`, not to later performance commits.

Static follow-up found quadratic Unicode RegExp `v`-set string operations, replaced for large sets with sorting and binary search in `dd0463f` (formatted in `179aa92`), with internal large/small-set tests. The fixed-size built-in function-name reuse cache was adjusted in `4769c63` to cache four occurrences of `set` instead of two of `parse`, with unchanged cache capacity. Neither edit has new runtime timing, conformance, compiler or peak-RSS evidence in this cloud workspace. Full Test262, browser host integration and native allocation budget remain open.

## 2026-11-07 verified Date-bootstrap run (selected-case evidence)

At PR #19 commit `acaccdb`, the Mac host reported clean `cargo fmt -p acro-ecma -- --check` and successful all-target `cargo check` (six dead-code warnings in the standalone Test262 example). The 78 library, 2 RegExp-cache, 6 weak-GC, 5 closure-retention and 13 benchmark-example tests **all passed (104 total)**. The 11-sample balanced-order release report `acro-parity-after-date-bootstrap.html` passed **179/179 selected rows**, with no full Test262 corpus.

The Acro realm/bootstrap median from separate phase diagnostics was **0.10765 ms** versus **0.1044 ms** in the preceding balanced-order run. This is not evidence of a measurable latency win from eliminating the three redundant Date methods, although that removal reduces unnecessary object creation by construction. Median short-case QuickJS/Acro ratio remained about **0.76×**. Runtime performance and memory are still subject to multi-run timing noise; the RegExp retained-payload charge continues to be reclaimed after completed GC but is not process peak RSS.

After this verified run, `af879c3` removed an additional overridden global `isNaN` native-function registration and added a regression distinguishing global coercive `isNaN` from `Number.isNaN`. That follow-up is **not compiled or benchmarked in the provided host evidence**. Full Test262, browser host integration, injected OOM and independent peak RSS remain open gates.

## 2026-11-07 balanced-order startup-phase report (selected, not replacement evidence)

The Mac report `acro-parity-after-startup-phases.html` at commit `e02ea7a` passed 179/179 selected parity rows with 11 alternating-order samples. The associated host commands passed 103 targeted tests and `cargo check --all-targets`. Engine-only rustfmt found two benchmark-only differences subsequently corrected in `4d4176d`.

Median short-case QuickJS/Acro total ratio was 0.76×; median paired setup was Acro 0.109 ms, QuickJS-NG 0.083 ms. The **separate opt-in Acro startup diagnostic** showed heap 0.0032 ms, realm/bootstrap 0.1044 ms, VM 0.0003 ms, making built-in realm construction about 96.7% of these measured startup phases. These figures are one diagnostic run per case and must not be added to the independently sampled benchmark medians. The GC diagnostic retained 235 RegExp entries / 100,580 charged bytes before a completed GC and zero after, not peak RSS. Full Test262 and browser integration were not exercised.

Static code review then identified `b.method(date_ctor, "now"/"parse"/"UTC", ...)` redundantly repeated twice in immediate succession; `41b4117` removes the second triplet and adds a Date public-property regression test. That commit has not been compiled or benchmarked locally and should not be credited with a numerical speedup until an equivalent balanced-order host run is supplied. Profiling of individual bootstrap allocations, native scratch memory, independent peak RSS, full Test262 and host integration remain outstanding.

## 2026-11-07 host-provided 11-sample parity evidence (selected cases only)

The contributor supplied `acro-parity-after-rustfmt.html` and matching Mac terminal output for PR #19 at `aa97f95`. The commands produced **101 passed / 0 failed** tests among the selected library, RegExp-cache, weak-GC, closure-retention and benchmark-example targets; `cargo check -p acro-ecma --all-targets` passed (six standalone Test262-example dead-code warnings). `cargo fmt -p acro-ecma -- --check` failed solely for one terminal blank line in `src/promise.rs`, subsequently removed in `b2fc428`. The change has not yet been rechecked by the host.

The release differential/workload report with **11 samples** and opt-in phase diagnostics produced **179/179 selected PASS**, not a full Test262 result. The 170 short differential cases had median total QuickJS/Acro ratio 0.78× (168 slower than QuickJS); median paired setup was Acro 0.102 ms versus QuickJS 0.079 ms, while median evaluate/conversion was Acro 0.011 ms versus QuickJS 0.008 ms. Separately instrumented Acro median parse, compile, registration and dispatch phases were approximately 7.2, 3.3, 1.4 and 2.0 µs. Workload speed ratios included recursive Fibonacci 0.64×, closures 0.80×, RegExp churn 0.75×, property access 1.16×, constructors 1.25× and string building 1.80×. A large unstable outlier in differential #126 makes individual row attribution unreliable without isolated reruns.

The RegExp churn diagnostic charged 100,580 bytes for 235 retained matcher entries before completed GC and 0 bytes / 0 entries after. This verifies reclamation in that run but does **not** establish exact native peak-RSS budgeting. Opt-in startup-phase instrumentation was subsequently committed at `2a21ba2`, and alternating Acro/QuickJS benchmark sampling at `1029145`; neither was compiled or measured on the supplied host. Because sample order changed, future ratios should be treated as a new measurement series rather than direct evidence of a runtime speedup. Full Test262, host integration, injected OOM, external RSS, and QuickJS-NG replacement gates remain open.

The throughput, memory and binary-size numbers below were measured on 2026-11-03 on an Apple M1 Pro (16 GiB) running macOS 14.7.1, with `rustc 1.95.0`. They were not re-measured on this branch, and the engine has changed since, so they describe the commits named in the tables and not the current code. The baseline is the frozen QuickJS-NG 0.17.0 in `vendor/rquickjs`, evaluated in sloppy mode like classic browser scripts. The bench profile is the workspace release profile: thin LTO, one codegen unit, `panic = "abort"`.

The commit hashes in the tables are from the source branch `claude/acro-ecma-engine-2026-11-03`. This branch replays those commits with the same messages under new hashes, so the hashes do not resolve here. Test262 results for the current code are in [the 2026-11-05 status](../architecture/07-acro-ecma-engine.md#status-2026-11-05).

## Correctness evidence

On 2026-11-05, on this branch, `cargo test -p acro-ecma` passes all 264 tests across its seven test targets: 34 unit tests, 213 in `tests/language.rs`, and 17 in the other test targets. `CARGO_NET_OFFLINE=true cargo test -p acro-ecma` runs:

- **34 unit tests:** values, numbers and strings, lexer, parser, shapes, dictionaries, ropes, collection, accounting and limits.
- **213 language tests:**
  - Closures, per-iteration `let`, the temporal dead zone, prototypes and exceptions.
  - Labels, coercion, built-ins and cross-evaluation globals.
  - Budget, deadline and termination limits; stack depth; heap limits and reachable-graph preservation.
  - Logarithmic collection counts while arrays and dictionaries grow.
- **A differential test** that runs 63 programs on both engines. It compares `String()` completions, or thrown error names, against QuickJS-NG. The programs include evaluation-order hazards (`x + (x = 5)`, `a[i] = i++`, a member receiver reassigned inside its own assignment), remainder edge cases and long-string operations.
- **A workload smoke test** that runs every benchmark workload at a small size under a tick budget and checks its checksum against QuickJS-NG.

`cargo clippy -p acro-ecma --all-targets -- -D warnings` and `cargo fmt -p acro-ecma -- --check` pass.

### Regression proven by reproduction

Compaction used to shrink element runs to their exact length. Each later append then copied the whole run, and that garbage pushed the heap straight past the collection threshold. With headroom disabled, 100,000 `push` calls triggered 67,231 collections and took 132 s in a debug test. With the 50% headroom, `growing_arrays_and_dictionaries_collect_logarithmically` passes, asserting fewer than 64 collections.

## Throughput against QuickJS-NG

The command is `cargo bench -p acro-ecma --bench engine_vs_quickjs`. Each cell is the speedup, QuickJS time divided by acro-ecma time, taken from the median of 5 runs. Values above 1.0 mean acro-ecma is faster.

| Workload | 4dde2169 | 6c81b174 | 4549ac4c | 22e7257c | 1b4f0e4b | df3f1bf8 |
|---|---|---|---|---|---|---|
| fib_recursive (fib 25) | 0.45 | 0.56 | 0.56 | 0.62 | 0.63 | 0.68 |
| loop_arithmetic (3M iterations) | 0.48 | 0.78 | 0.83 | 1.00 | 1.06 | 1.01 |
| property_access (1M iterations) | 0.65 | 1.07 | 1.10 | 1.29 | 1.29 | 1.30 |
| constructor_objects (300k `new`) | 0.95 | 1.50 | 1.33 | 1.36 | 1.65 | 1.61 |
| array_push_sum (300k) | 0.66 | 0.82 | 0.84 | 0.89 | 0.92 | 0.90 |
| closures (100k) | 0.74 | 0.79 | 0.79 | 0.79 | 0.90 | 0.82 |
| string_build (20k appends) | 0.08 | 0.09 | 1.55 | 1.33 | 1.08 | 1.93 |
| **Geometric mean** | **0.47** | **0.63** | **0.95** | **1.00** | **1.03** | **1.11** |

Absolute times at `df3f1bf8`:

| Workload | acro-ecma | QuickJS-NG |
|---|---|---|
| fib_recursive | 11.41 ms | 7.76 ms |
| loop_arithmetic | 78.71 ms | 79.41 ms |
| property_access | 41.29 ms | 53.52 ms |
| constructor_objects | 43.57 ms | 70.18 ms |
| array_push_sum | 23.76 ms | 21.39 ms |
| closures | 35.78 ms | 29.28 ms |
| string_build | 0.88 ms | 1.71 ms |

Each column is the commit that produced that measurement. The commit messages describe the change behind each step.

Caveats:
- `string_build` runs for about 1 ms, including compilation, so its ratio is noise-dominated; it ranged from 1.08× to 1.93× after ropes. Run-to-run variance on the other workloads is roughly ±10%.
- These seven synthetic workloads are not a general throughput claim, and the switching gate (at least 1.3× geometric mean, no workload below 1.0×) is not met. Calls (`fib`), native built-in calls (`push`) and closure-environment creation are still slower than QuickJS-NG.

## Memory

Retained heap after evaluating each workload and running a full collection, from the bench's `heap B` columns: acro-ecma about 7.9–8.3 KB, QuickJS-NG about 98–100 KB.

This is **not** a like-for-like comparison. QuickJS-NG's figure includes its complete standard library, while acro-ecma's realm holds the staged built-ins only. Peak heap during execution has not been compared yet; that is a switching gate.

## Binary size

The binaries are minimal, each evaluating one script from the command line, built with the same release settings (thin LTO, `panic = "abort"`, symbols stripped). They were built in a scratch crate outside the repository.

| Binary | Size | Net over the empty binary |
|---|---|---|
| Empty Rust binary (baseline) | 339,136 B | — |
| acro-ecma | 573,984 B | about 235 KB |
| QuickJS-NG through rquickjs | 1,373,296 B | about 1,034 KB |

This is also not like-for-like: acro-ecma implements far less of the language and library, and its size will grow as features land.

## Not measured

- Test262 results are not in this file. They are in the 2026-11-05 status of the architecture note.
- The benchmarks have not been re-run on this branch, and `cargo test --release` has not been run on it.
- No fuzzing, sanitizer or allocation-failure-injection runs.
- No peak-RSS comparison.
- No DOM or host-binding workloads: `acro-script` does not use `acro-ecma` yet.
