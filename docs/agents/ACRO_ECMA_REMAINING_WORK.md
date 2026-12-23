# Acro-ECMA remaining work: durable release and allocation plan

Updated: 2026-11-07. Scope: PR #19, branch `acro-ecma/engine-2026-11`.
This is the **current forward-looking backlog**, not a statement that all
historical findings still reproduce on HEAD. Preserve the existing NEXT_AGENT_PLAN
history. Start by confirming branch SHA, file status, and whether other agents
have made intervening commits; never overwrite concurrent work.

## Target, invariants and stop policy

**Target:** qualify Acro-ECMA to replace QuickJS-NG in Acrolium's browser for
the declared product/API scope, while achieving the repository's performance,
memory and robustness gates without introducing GC/OOM or semantic regressions.

Non-negotiable invariants:

1. `#![forbid(unsafe_code)]`; pure Rust and no production QuickJS-NG dependency
   introduced by development/oracle tooling. Preserve 8-byte `Value` and stable
   semantic identity through moving collection unless a separately verified
   replacement proves more effective.
2. Script input cannot panic, corrupt an index, allocate past a verified budget
   without an explicit exception, or exhaust native stack through unbounded
   recursive control flow. Compilation and native built-in work remain
   cancellable; resource exhaustion follows the engine's explicit error path.
3. Every allocation/GC mutation is exception-safe: on OOM the rooted object
   graph remains valid, no live callback is dropped or double-run, and no
   Promise is stranded without a documented termination/recovery policy.
4. WeakMap uses ephemeron tracing, WeakSet membership is weak, WeakRef targets
   obey agent-kept-alive rules, and FinalizationRegistry cleanup happens only
   in deduplicated, deferred host tasks. Nested closures survive precisely
   while a real strong owner exists—including timer, event listener and
   microtask queues—and are released when ownership ends.
5. Match ECMA-262 observables for property order, prototypes, proxies,
   getters/setters, array species, iteration, modules, TDZ, async scheduling
   and errors. A fast path must have a correct guarded fallback.
6. One bounded change and verification per commit, with before/after tests and
   performance snapshots. No unrequested new PR, no silent engine switch,
   no broad refactor justified by hypothetical speed alone. Continue all
   phases without seeking approval unless a genuine blocker changes authority.

## Evidence and existing work

- Architecture and earlier Test262 ledger:
  `docs/architecture/07-acro-ecma-engine.md` and
  `docs/evidence/acro-ecma-engine.md`. The published gap counts are **older
  snapshots** (mostly 2026-11-05), not a verified current-head score.
- Detailed present allocation inspection:
  `docs/evidence/acro-ecma-memory-allocation-strategy.md` (M01–M11).
- Supplied modern-JavaScript profile and recent targeted improvements:
  `docs/evidence/acro-ecma-real-world-pattern-review.md`. The source bundles
  were used for structural/token analysis only; their copyrighted contents
  were not vendored or committed.
- User-facing parity benchmark and conditional release gate:
  `docs/evidence/acro-ecma-parity-matrix.md` and
  `crates/acro-ecma/examples/parity_bench.rs`.
- Last review was static: there was **no local Rust compiler/toolchain** and
  no executed Test262, browser, fuzz or memory measurements. Tests already
  added in PR #19 are not equivalent to tests that actually passed.

## Prioritized work register

`Confirmed` means a specific source path establishes the described behavior;
it does not imply a working patch was tested. `Candidate` means further
measurement/design proof is needed. Rows with a historical Test262 gap require
a fresh pinned-corpus remeasurement before implementation.

| ID | Priority | Area and current evidence | Deliverable / acceptance criterion |
| --- | --- | --- | --- |
| V00 | **P0** | New code/tests unexecuted; full checkout needed | `cargo fmt`, compile, targeted and full tests, smoke HTML/report; record exact HEAD and results |
| M01 | **Patched, validation pending** | `703aee0` clears Map/Set key and value slots; adds nested-WeakRef and iterator tests | Execute the new tests with rustc, inject OOM, verify GC forwarding and Test262 |
| M02 | **P0 partially patched** | `1609d3c` removes extra RegExp key copies and makes cache-table reservations fallible; `0b1c94b` makes UTF-16 conversion reservation fallible | Charge/cache-cap compiled AST and native table capacity, GC-aware reclamation and low-cap OOM tests; no Rust allocation abort |
| M03 | **P0 investigate** | `AtomTable` and shape-transition graph outlive dead objects | Instrument and quantify property-key/shape churn; GC-aware reclaim design only if justified |
| V01 | **P0** | Strict replacement gate cannot substantiate modules/host/peak-memory/fuzz today | Genuine independent evidence producers and fail-closed verifier; no self-attested fake green |
| C01 | **P1** | Promise job dequeued before a fallible completion | Fault-injected phase/settlement policy that cannot replay user effects or leave unexplained pending Promises |
| M04 | **P1** | Map/Set tombstones, historical COUNT, eager empty-store arrays | Iterator-safe compaction, bounded steady-state storage and optional small-map representation |
| M05 | **P1** | Managed-heap accounting omits GC/compile scratch and RegExp native cache | Per-category charged bytes + process peak measurements and exact soft/hard resource semantics |
| M06 | **P1 candidate** | Frequent `push/slice/map/filter/splice/shift`; generic indexed loops | Profile and guarded packed-array bulk paths, species/proxy fallback, bounded RSS/latency |
| M07 | **P1/P2 candidate** | Many object/class inits and nested closures; conservative capture names | Shape/capacity and closure-retention profile; only measured escape/capture precision improvements |
| M08 | **P1 candidate** | Per-reaction and per-job helper arrays and long-lived job queues | Proof-preserving compact queue prototype, GC roots and OOM non-replay, p95 microtask latency |
| M09 | **P2 candidate** | Hidden object hash property added for Map/WeakMap keys | Measure overhead; safe weak side identity table only if net win |
| M10 | **P2 candidate** | Rope flattening, repeated Map string hashing, parser scratch | Allocator/latency profiles and bounded, cancelable cache/scratch design |
| M11 | **P2 architecture** | Full mark-compact copies live arenas, scratch inflates RSS | Compare adaptive GC/recycling first; generational only with proven barriers/weak semantics |
| S01 | **P0 release** | Test262 module tests skipped; dynamic-import gap | Complete module loader/harness and pinned Test262 module parity |
| S02 | **P1 release** | Historical direct-eval/`using`/Annex B/loop-head grammar gaps | Reproduce against pinned oracle and close with focused semantics tests |
| S03 | **P1 release** | Historical RegExp, TypedArray, Function, Atomics and other built-ins gaps | Fresh per-directory gap ledger and one-by-one fixes with no oracle regression |
| B01 | **P0 release** | `acro-script` still uses QuickJS-NG | Genuine Acro host adapter plus DOM/native callbacks/host object integration |
| B02 | **P0 release** | Timers/tasks/microtasks/finalization require browser scheduler | Deduplicated task scheduling, cleanup fairness, microtask checkpoints and cancellation tests |
| P01 | **P0 release** | Throughput/peak-heap/latency gate unmeasured | Reproducible QuickJS comparison: >=1.3x geomean, no workload <1x, peak heap <= QuickJS |
| R01 | **P0 release** | Robustness not demonstrated under hostile source and OOM | Differential/property fuzz, low-budget fault injection, sanitizer/memory and long-run tests |
| X01 | **Final** | Production still QuickJS-NG | Separately reviewed switch, staged rollout and rollback; no change before all gates pass |

## Work phases and checkpoints

### Phase 0 — verification baseline and allocation visibility

1. On a Rust 1.87+ full checkout, record `git rev-parse HEAD` and diff status.
   Run `cargo fmt --all -- --check`, `cargo check -p acro-ecma --all-targets`,
   `cargo test -p acro-ecma`, and targeted tests for Promise reaction
   retention, closure environment retention, weak GC, async-generator
   completion and parity CLI. Fix failed code in isolated commits first.
2. Run the CLI's small `--no-open` smoke and inspect escaping, timings, status,
   exit codes; then default-open on a desktop. Test invalid replacement-gate
   evidence and partial Test262 explicitly fail closed.
3. Add an opt-in stats/profiling interface separating *live*, *committed*,
   *abandoned*, *native/cache*, *scratch*, and *RSS peak* bytes; allocations,
   GC pauses and copies, code lifetime, Promise-job high-water, Map tombstones,
   and atom/shape/RegExp counts. Minimal overhead when disabled; collectors
   must remain fault-safe. Verify account-vs-recount after compacting GC.
4. Establish frozen QuickJS-NG and Acro baselines for the seven shared
   workloads and executable reductions of the supplied JS patterns. Save
   exact source SHA, OS/CPU/Rust build, heap limit, sample count, source scripts
   and raw samples; no performance conclusion from one run.

**Exit:** Every baseline test runs, failures are recorded, and memory profiles
can identify where bytes and time actually go. If the toolchain is unavailable,
stop implementation here, leave a static-review handover, and do not assert wins.

### Phase 1 — correctness and leaks with strong source evidence

**M01 (first):** Update `Map/Set.clear` to clear both entry key and value.
Test a retained map with a weakly referenced nested value, trigger explicit
GC in another job, and verify no target remains. Keep iteration semantics
across `clear` and add. This is likely the smallest high-value fix; do not
combine it with the larger tombstone redesign.

**2026-11-07 progress:** The source and regression tests are committed as
`703aee0`. Static inspection confirms both slots are cleared and existing
iterator positions remain stable. The Rust tests and fault injection are
**not yet executed** at the user's request; do not mark M01 fully verified.

**M02 (next):** Account, cap, and safely reclaim RegExp native compiled
entries. First add a budget/fallible reservation to prevent unbounded native
memory, then design index liveness and cache reuse across object movement;
avoid a one-shot cache/GC refactor. Exercise unique patterns and regexps
retained by closures across compaction, and injection at each reservation.

**2026-11-07 progress:** `1609d3c` reserves `regexp_entries` and
`regexp_lookup` fallibly before publishing an index and reuses the temporary
lookup key on cache misses. `0b1c94b` reserves `units_of` UTF-16 storage
fallibly. `regexp_cache_reuse.rs` has two unexecuted regression cases.
**Still unresolved:** compiled AST / `Rc` allocations are not fully fallible,
the entire native cache is uncharged, no byte cap or reachability-aware
eviction exists, and current cache hits copy both key buffers. M02 remains P0.

**M03:** Only after profiling, prototype atom/shape reclamation behind a
feature or diagnostic build. Preserve compiled-code constants, shape and
inline-cache IDs, private names and permanent `Symbol.for` registrations.
Validate exact atom/shape forwarding and no stale keys across full GC.

**Exit:** Weakly observable retention is correct, allocations stay within
declared budgets, and Test262/QuickJS parity and long-run RSS do not regress.

### Phase 2 — array, map, object, closure and async throughput

- **Arrays:** Record dense/sparse and length histograms before optimizing.
  Implement guarded in-place/bulk operations for verified packed arrays,
  preserving indexed getters, proxy traps, species constructors and holes;
  compare `push/pop/shift/unshift/splice/map/filter/slice` on both engines.
- **Collections:** Preserve suspended-iterator index semantics while shrinking
  high-tombstone backing arrays and using compact storage for tiny maps if
  a measured benefit exists. WeakMap/WeakSet must not become strong roots.
- **Objects/closures:** Profile shape transitions and slot waste for repeated
  constructors/class initializations; consider preallocation hints. Profile
  transitive capture and callback ownership before precise scope-ID capture
  analysis. Test nested objects with multiple live aliases, not only arrays.
- **Async:** Document side-effect/settlement phases around OOM, preserve the
  currently running job's roots, and evaluate packed reaction/job records.
  Validate microtask order, no stale closure roots and fair event-loop tasks.
- **GC:** Compare adaptive collection triggers and bounded run reuse before
  any generation/compaction rewrite. Report the additional peak memory cost
  of GC planning separately from post-GC heap usage.

**Exit:** On predeclared scripts and workloads, show a reproducible Pareto
gain or reject each proposal. No new correctness, memory-limit or p95/p99
latency regressions, including adversarial sparse or proxy-backed cases.

### Phase 3 — complete ECMAScript semantic parity

Re-run the exact pinned Test262 checkout
`1ad4043dde692c50c4fe9da7501784ff1526f403` against frozen QuickJS-NG
`6d46d07d04041b40f4f49eaa7fdebe44c314c699`. The architecture's
2026-11-05 counts are **historical**, not the current gate result. Target
all QuickJS-passing variants without treating QuickJS failures as required
Acro passes, and report every skipped/unprepared/module case explicitly.

Known work to re-evaluate from that ledger:

- ECMAScript module execution, static/dynamic import, linking, cyclic module
  environments, top-level await, host resolution and failed-module caching;
- direct `eval` with caller lexical/variable environments, `super`, `new.target`
  and private names; `using`/`await using` parsing and disposal control flow;
- Annex B block function behavior, `for-in/of` TDZ and fresh iteration
  binding, cover grammar errors, classes/private async-generator methods;
- RegExp property-of-strings `v` mode, inline modifiers, generic symbol
  protocols, `RegExp.escape`, named groups and deep repeat correctness;
- TypedArrays/constructors, ArrayBuffer/DataView Float16 and Uint8Array
  base64, Function.prototype.toString source retention, Set mutation cases,
  Atomics.waitAsync and `$262.agent` tests, plus remaining BigInt/other gaps.

**Exit:** Complete pinned corpus, no unexplained skips, no QuickJS-passing
regressions; robust differential fuzz/oracle observations and no unsupported
syntax silently executing with wrong semantics.

### Phase 4 — browser-host integration and long-running lifetime tests

Build an Acro-ECMA-backed `acro-script` adapter behind a reversible feature,
keeping QuickJS-NG live during the test period. Do not claim an Acro test from
an adapter still executing QuickJS. Cover:

- DOM wrappers and callback identity, native methods/proxies, property
  descriptors and host exceptions; document navigation/disposal of realms;
- timers, intervals, microtasks, Promise reactions, async generators,
  observers, event listener registration/removal, mutation queues and
  handling of queued callbacks when a document detaches;
- WeakRef kept-alive roots through one job+microtask checkpoint, ephemerons,
  FinalizationRegistry cleanup scheduled as browser tasks (not microtasks),
  deduplicated and batched with fairness and cancellation;
- compilation/memory budgets per realm/document, native host graphs, cycles,
  memory pressure, long-running components, SPA mount/unmount loops, and
  nested closures that execute only on later tasks.

**Exit:** Browser integration tests with genuine Acro engine execution,
stable event ordering, no unexpected retained DOM graphs or unresolved
Promises, and a tested QuickJS fallback path.

### Phase 5 — independent release gate, then switch

Run `parity_bench --replacement-gate` with complete pinned Test262 and real
machine-produced evidence, not a manually asserted `pass` file. The current
evidence format checks claimed fields/revisions but does not authenticate
the runner or validate its coverage; improve provenance and direct execution
before trusting its PASS. Gate requires:

- complete QuickJS-passing Test262 parity, no module/unsupported skips;
- exact differential and realistic framework/browser regression suites;
- >=1.3× QuickJS geometric-mean throughput and no workload below 1.0×;
- peak managed heap <= QuickJS on comparable workloads/measurement basis;
- no fuzz/GC-compaction/OOM/host-event-loop failures or unacceptable browser
  p95/p99 latency/RSS regressions; complete source/pin/run logs;
- browser host correct, including cleanup scheduling and rollback capability.

An audited PASS supports an operational replacement decision **within the
declared compatibility scope**; it is not a mathematical proof of every
possible JS/Web program. Make the actual switch in a separately reviewed
change, canary/staged deployment, telemetry, and tested rollback. Do not
remove the QuickJS path before that phase.

## Testing and failure-matrix requirements

Every affected primitive must have four categories of evidence:

1. **Semantic**: ECMA-262/Test262 and differential oracle outputs, including
   complex nested references, proxy/getter interference and iteration order.
2. **Lifetime**: explicit GC, WeakRef/FinalizationRegistry probes, retained
   callback owners, queued task removal and correct weak/ephemeron reachability.
3. **Fault**: all fallible allocation boundaries, low heap, cancellation,
   compacting GC and no panic/double settlement/dangling handles.
4. **Cost**: before/after retained, committed, transient, RSS and latency with
   confidence intervals on a fixed test machine, including worst-case growth.

Do not use a post-GC `HeapStats.used_bytes` figure as proof of process peak
memory, and do not count a queued finalizer as having run unless the host
actually scheduled and drained a separate cleanup task.

## Revisit order and handover contract

Recommended first three concrete engineering batches:

1. **V00/M01:** compile and run `collection_clear_retention.rs` alongside the
   existing weak-GC and collection tests; fault-inject the clear path.
2. **M02/M05:** finish native RegExp cache byte cap/reclamation/accounting;
   collect peak-memory data before designing cache collection.
3. **M03/M04:** profile atom/shape and Map tombstone growth, then prototype
   one reclamation approach with forwarded-handle/OOM tests.

For every batch: read requirements; record baseline SHA and metrics; list
invariants; make only the change justified by confirmed evidence; run tests;
compare before/after; commit once; reread the design and tests; push to the
existing branch; append a dated handover at the top of NEXT_AGENT_PLAN with
commit, tests, measurements, regressions, stop reason and next actions. If
the Rust toolchain or attached browser host is unavailable, stop at a clearly
marked static review rather than declaring verification complete.
