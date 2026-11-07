# Acro-ECMA: real-world JavaScript pattern and retention review

Date: 2026-11-07. Source inputs: the two user-supplied JavaScript bundles
`base.js` and `m=kevlar_base_module,kevlar_main_module,kevlar_base_sync_mod_chunk`.
The bundles were reviewed locally as evidence of workload shapes and **were not
committed** to this repository. No browser execution or standalone benchmark
was performed in the restricted review environment.

## Workload profile (approximate lexical occurrence counts)

The following are `rg -o` token counts, **not AST-level or dynamic invocation
frequencies**. Comments, strings, transpiler output and minification can
affect them. They establish what to prioritize, not a performance result.

| Token pattern | base.js | Kevlar bundle |
| --- | ---: | ---: |
| `await ` | 233 | 1,430 |
| `.then(` | 213 | 508 |
| `new Promise(` | 26 | 100 |
| `Promise.resolve` | 38 | 150 |
| `Promise.reject` | 43 | 63 |
| `async function` | 103 | 441 |
| `setTimeout` | 43 | 176 |
| `WeakMap` | 2 | 59 |

The bundles contain extensive Promise/async execution, callback registration,
nested lexical functions and object graphs. A successful microbenchmark on
short numeric loops alone says little about their memory and latency needs.

## Low-risk improvements implemented

### Lazy Promise reactions

Previously `new_promise` unconditionally created two empty array objects for
the fulfill and reject reaction lists. An unobserved **pending** Promise
therefore retained three objects instead of one after collection; a Promise
settled without handlers already released those arrays, but still incurred
their two temporary allocations. The new internal `undefined` sentinel
represents an empty list. `perform_then` allocates a list when a pending
Promise first registers reactions; settlement visits zero reactions without
allocating a list, and releases any lists that were actually created.

Correctness requirements:

- Both handlers of a pending `.then` are registered together or the first is
  rolled back on failure; no phantom handler may remain after OOM.
- A settled Promise still schedules later `.then` handlers as jobs in order.
- Fulfillment/rejection semantics and held values remain unchanged.
- No new permanent root is introduced; a Promise with no observers owns no
  reaction arrays, and losing handlers are released on settlement.

Tests: `crates/acro-ecma/tests/promise_lazy_reactions.rs` covers retained heap
object count, unobserved pending and immediately-settled Promises, late
registration, both outcomes and FIFO ordering. Existing
`promise_retention.rs` and `weak_gc.rs` cover release of nested captures and
WeakRef lifetimes after settlement.

### Adaptive free-name analysis

Previously `FreeNames::bound` searched every declaration in every active
lexical scope on every identifier reference. In wide minified functions this
can approach **O(references × declarations per scope × depth)**.

An indexed `BoundScope` now builds a `HashSet` only above the existing
eight-binding threshold. For a wide scope with *k* declarations and *r*
lookups, construction is expected O(k), and membership O(r) expected, with
O(k) temporary extra memory. Small scopes stay on the allocation-free linear
path. Searching from the innermost scope first also makes common local
references short-circuit earlier. This changes no lexical binding or capture
placement semantics; it changes only membership lookup during compilation.

Test: `large_nested_scopes_resolve_shadowed_capture_names` exercises nested
wide scopes, shadowed names, closure retention and compaction.

## Important remaining investigations

1. Compile and execute all new tests on Rust 1.87+; none was run here.
2. Compare actual startup, compilation throughput, microtask latency, retained
   heap and peak RSS against frozen QuickJS-NG on representative, executable
   reductions of the supplied scripts. A lexical occurrence count is not a
   substitute for profiling.
3. Investigate per-reaction job array allocation and long-running job queues
   under sustained microtask chains. Any queue refactor must preserve roots
   during compacting GC and avoid replaying side-effecting handlers after OOM.
4. Profile wide-scope analysis separately for small and large source inputs;
   hashing has a memory cost and need not help ordinary small functions.
5. Exercise nested closures held by native browser events, timers, navigations
   and `FinalizationRegistry` cleanup tasks through a genuine Acro-ECMA host
   adapter, not only the QuickJS-NG-backed `acro-script` integration.
6. Recheck the strict replacement gate, Test262 module coverage and evidence
   provenance before making any production runtime-switch claim.

Source semantics: ECMA-262 Promise abstract operations (`PerformPromiseThen`,
`FulfillPromise`, `RejectPromise` and `PromiseReaction` records). The internal
lazy-list sentinel is invisible to JavaScript and must not change their
observable scheduling and settlement behavior.
