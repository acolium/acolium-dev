# Acro-ECMA memory allocation strategy: deep static review and design options

Date: 2026-11-07. Target: existing PR #19, `acro-ecma/engine-2026-11`.
This is a **design/review document**, not an implemented GC rewrite or benchmark result.
It incorporates the user-supplied `base.js` (~2.6 MB) and Kevlar (~9.7 MB)
bundles without redistributing their contents. All occurrence counts below are
lexical searches, not AST counts or dynamic execution profiles.

## Executive decision

**Keep the existing handle-based, compact object-record architecture for now.**
Its 8-byte `Value`, 32-bit relocating object handles, shared hidden classes,
contiguous slot/element arenas and exact, fallible mark-compact plan are good
foundations. First fix concrete retention and uncharged-allocation defects,
then instrument the runtime, and only then decide whether free-run recycling,
specialized packed collections or a generational collector justify their
complexity. A moving/generational rewrite without measurements would threaten
the engine's strongest invariants.

### Evidence from the attached scripts

| Lexical pattern | base.js | Kevlar bundle | Combined |
| --- | ---: | ---: | ---: |
| `.push(` | 1,171 | 1,595 | 2,766 |
| `.slice(` | 85 | 358 | 443 |
| `.map(` | 94 | 356 | 450 |
| `.filter(` | 82 | 224 | 306 |
| `.splice(` | 40 | 138 | 178 |
| `.shift(` | 31 | 59 | 90 |
| `.unshift(` | 27 | 28 | 55 |
| `Object.keys(` | 105 | 208 | 313 |
| `Object.assign(` | 69 | 94 | 163 |
| `new Map(` / `new Set(` | 44 / 65 | 65 / 131 | 109 / 196 |
| `await ` / `.then(` | 233 / 213 | 1,430 / 508 | 1,663 / 721 |

Large minified scope bodies, short-lived callback functions, object graphs,
dynamic property updates and array/collection workloads coexist. Optimizing
only a microbenchmark loop would miss major allocation and retention costs.

## Current allocation architecture (verified in code)

- `heap.rs`: `Heap` keeps object records, property slots, indexed elements,
  strings, shapes and dictionaries in distinct `Vec` arenas. Object/array
  growth can leave abandoned runs until collection. Ordinary growth is
  geometric, with an exact-size fallback near the configured heap limit.
- `heap.rs::Heap::try_collect`: exact mark-compact; roots, weak/ephemeron edges,
  forwarding maps and new arenas are planned before an allocation-free commit.
  GC is therefore a relatively expensive full-heap operation and temporarily
  needs *additional* process memory for scratch and destination arenas.
- `heap.rs::AtomTable`: name/symbol maps own retained `Rc<JsStr>` blocks;
  script-created atoms are charged but do not participate in GC. The shape
  arena and transition graph are likewise not reclaimed in `try_collect`.
- `compiler.rs`: captured bindings use environment slots; noncaptures use
  frame registers. The recent wide-scope name index improves compilation
  lookups, but name-based capture selection remains conservative.
- `vm.rs`: compiled code and feedback are charged as external memory and
  unreferenced code slots are recycled during GC. Temporary compiler/parser
  allocations and some other Rust-side caches are not in this accounting path.
- `promise.rs`: the recent lazy reaction-list change avoids two empty array
  objects for an unobserved pending Promise, and two temporary allocations for
  a Promise that settles without registered handlers. Individual reaction/job
  records still allocate arrays.
- `collections.rs`: a Map/Set/WeakMap/WeakSet store uses three private arrays
  (entries, buckets and metadata) plus the owning JS object. Entries are
  triples; deleted entries are tombstones for iterator-index stability.

## Confirmed issues: address before architectural speculation

### M01 — `Map.clear` and `Set.clear` retain references (P0, patched; testing pending)

**2026-11-07 update:** `703aee0` implements the two-slot clear and adds
`collection_clear_retention.rs` (nested WeakRef graph, Set member and live
iterators with clear/add). Static re-review found no index renumbering and no
new allocation in the clear loop. Rust execution and fault injection remain
pending by user request; the evidence below describes the previous defect.

**Evidence:** `collections.rs::clear` writes `HOLE` to entry `3*i` (the key)
and resets bucket heads, but does not clear entry `3*i+1` (the value). Ordinary
collection arrays are traced strongly through all live elements in
`heap.rs::try_collect`. Thus a `Map` whose cleared value referenced a large
tree can continue retaining that tree; `Set` stores its element in both key
and value slots and has the same issue. By contrast `collections.rs::remove`
already writes `UNDEFINED` to the value slot.

**Specification:** ECMA-262 `Map.prototype.clear` sets *both* key and value to
empty but keeps existing entry positions for suspended iterators. See
https://tc39.es/ecma262/2026/multipage/keyed-collections.html .

**Smallest safe candidate:** For each existing entry, write `HOLE` to its key
and `UNDEFINED` to its value; optionally reset its bucket link. This should
not change any observable entry order, while allowing nested values to become
unreachable as soon as the next successful GC runs. It is still O(n), as the
current clear already is. Review failure atomicity of writes into existing
array capacity before committing.

**Validation:** Retain a Map or Set across explicit collection, insert a
nested object, record a WeakRef to it, call `clear`, release other roots,
collect, and verify the referent is gone. Repeat with live iterators and
`clear` followed by `set/add` (iterators must see subsequent additions), and
with fault injection. Test262 Map/Set and held-value GC suites must agree.

### M02 — dynamic RegExp cache growth escapes the engine budget (P0, confirmed)

**2026-11-07 partial update:** `1609d3c` moves the source/flag lookup pair
into the index on a cache miss, avoiding a redundant copy of both vectors,
and adds fallible cache-table reservations before mutation.
`0b1c94b` adds a fallible exact UTF-16 buffer reservation before copying
source/flags. The `regexp_cache_reuse.rs` regressions are unexecuted.
These changes **do not** bound the compiled AST or `Rc` allocations, prevent
cache lifetime accumulation, account its persistent bytes or avoid lookup
key clones on cache hits. M02 remains unresolved; no hard-RSS claim follows.

**Evidence:** `regexp_builtins.rs::create` uses `vm.regexp_lookup` and
`vm.regexp_entries`, compiled patterns stored in `Rc<Compiled>`. A new
pattern performs ordinary `Vec::push` and `HashMap::insert`; there is no
`try_reserve`/`charge_external` or cache eviction in this path. Both tables
live on `Vm` and are absent from `VmRoots`/heap forwarding and the external
code-charge recount. Repeated distinct `new RegExp(dynamicText)` can grow
native allocations even after all RegExp objects become unreachable. The
compiled AST in `regexp.rs` contains nested `Box`/`Vec` allocations.

**Design requirement:** First put a *hard bound* on unique compiled patterns
and compiled payload bytes, with checked/fallible reservation and deterministic
`OutOfMemory`. Record the true charge of source/flags/index/compiled AST and
cache table capacity, without double counting. Then implement reachability-
aware reclamation or a bounded cache: `Kind::RegExp { index }` currently
references a stable index, so any eviction/reuse must keep live RegExp objects
valid across moving GC. Preserve sharing of identical source+flags and avoid
recompilation churn for hot patterns. Do not leave the index map pointing at a
reclaimed or reused entry. Never make OOM a Rust allocation abort.

**Validation:** Thousands of unique patterns under a low memory limit, GC
with no live regexp and with one held regexp, live regexps across compaction,
duplicate reuse, compile failure and OOM injection. Check compiler/parser
nesting and RegExp Test262 parity. Measure peak RSS, not only heap counters.

### M03 — atoms/shapes permanently grow within a realm (P0 investigation)

**Evidence:** `AtomTable::names/map/symbols/registry` and `Heap::shapes`
are retained independently of object liveness. The collector forwards
objects/strings/dictionaries but does not mark and compact shapes or atoms.
Churn in dynamic property names or unique property insertion orders therefore
can make `HeapStats.used_bytes` grow with historical names/shapes, even after
the objects using them are collected. Symbols in `Symbol.for` must remain
registered according to realm semantics; private names and compiled-code
references also impose lifetime constraints.

**Recommended path:** First add stress/retention measurements with dynamically
created names and shape paths. If significant, co-trace live shapes and keys
from objects, dictionaries, live compiled code, prototype caches, host roots
and symbol registries. Rebuild transitions and indexes, forward atom/shape
IDs, and invalidate affected inline caches only after the entire plan has
succeeded. Distinguish immortal realm/well-known/registered symbols from
reclaimable names. A generation-numbered atom handle or a stable side table
may be safer than bare ID reuse. This is architectural and high-risk: stage it
after M01/M02 and exhaustive GC/OOM testing.

### M04 — `Map/Set` tombstones and empty-store cost (P1, confirmed structure)

**Evidence:** `collections.rs::new_store` eagerly allocates entry, bucket and
metadata arrays and initializes eight bucket slots for even an empty Map/Set.
`clear` and `delete` leave entry indices stable for live iterators; `COUNT`
does not reset on `clear`. Repeated `clear`/insert cycles keep appending to
the entries slab, while rehashing is triggered by the **historical COUNT**
rather than just LIVE. Bucket growth and chain traversal can therefore follow
past churn rather than present size; old entry slots remain allocated until a
safe structural compaction.

**Potential fixes, in safe order:**

1. Clear all dead keys *and values* (M01) regardless of iterator state.
2. Track tombstone ratio and scan/probe cost. Rebuild bucket links without
   renumbering observable entries whenever possible.
3. Compact entry storage only when no live iterators can observe historical
   positions, or use generation-aware iterator cursor translation and prove
   additions after clear remain visible.
4. Explore lazy buckets and a compact small-collection representation for
   empty/1–4-entry collections. Preserve WeakMap ephemeron and WeakSet weak
   membership tracing; avoid making a weak key a GC root.

**Validation:** Iterator interleavings (delete/re-add/clear/add during walk),
weak collections with GC between operations, Set-like mutation during calls,
high-churn steady-state RSS and worst-case lookup complexity.

### M05 — native allocation coverage and GC peak memory (P1, confirmed gaps)

**Evidence:** `Heap::used_bytes` is a careful arena-capacity plus atom plus
external-code calculation. It does **not** claim to include compiler AST
scratch, GC scratch/destination arenas, the RegExp cache, or all temporary
`Vec`/`HashMap` allocations in built-ins. Collection reserves a second copy
of the live arenas before committing, so process RSS may be materially above
`heap_bytes` even when the tracked heap is within limit.

**Design:** Define two distinct budgets: (a) charged persistent engine heap,
and (b) process/host peak memory including transient scratch. Add fallible
allocation accounting for long-lived native caches first. Bound temporary
allocator demand using source limits, explicit work ceilings, and measured
peak headroom. Consider a per-evaluation fallible scratch arena with lifetime
cleared at compile/eval completion; do not simply run GC inside arbitrary
native code while `gc_inhibit` protects unforwarded locals. Reserve emergency
collector scratch or conservative peak allowance so a low-memory GC remains
possible. No claim of a hard RSS cap is valid without OS-level measurement.

## High-value measured candidates, not yet proven wins

### M06 — packed array and array-like fast paths (P1)

`heap.rs` stores dense elements in contiguous runs. Reallocation doubles a
run and leaves its old copy in the slab until GC. `builtins.rs` implements
generic `shift`, `unshift`, `splice`, `map`, `filter` and related operations
through per-index property access, writes and deletion. That is correct for
generic objects/proxies/prototype getters but expensive for verified packed
ordinary arrays. Repeated front removal is inherently quadratic with an
array layout that always shifts remaining elements.

First implement *guarded* packed-array fast paths for known-own elements,
compatible species, no relevant holes/accessors/proxy/prototype-index effects,
and writable length. Use bulk `copy_within`/pre-reservation and correct
hole/length updates; side effects must not be skipped or reordered. If a
guard fails, use the existing observable generic path. Never infer from a
mere `Kind::Array` that indexed prototype accessors are absent. For sustained
front operations, consider a per-array start offset/ring or segmented deque
only if it improves real browser workloads without penalizing random access,
sparse arrays, GC forwarding or species semantics.

Separately test small-Array capacity classes and pre-sizing of `slice/map`
results. Beware that inline slots grow every object header even for objects
without elements: benchmark before changing the 48-byte record.

### M07 — class/object construction and capture retention (P1/P2)

Shared shapes and monomorphic inline caches are already present. Verify their
hit rates for property-heavy constructors, `Object.assign`, spread, dynamic
keys and nested class instances. Consider shape/slot-capacity reservation from
object-literal or class-init bytecode when the exact property set is statically
known; avoid arbitrary eager backing arrays. Explore per-call escape analysis
only after robust proof that no value reaches a closure, Proxy, `eval`, host
callback, WeakRef, `arguments`, or async suspension. Captured names are
currently conservative across same-name shadowed scopes; precise scope-ID
capture analysis could avoid unnecessary long-lived environments, but its
correctness risk is higher than a lookup optimization.

Tests must cover closures created in loop iterations, nested shadowing,
function self-bindings, `with`, arrow `this`/`arguments`, generator suspension,
and callbacks retained by timers/event listeners. An executing callback must
stay rooted; once consumed, references should be released only when no other
strong owner exists.

### M08 — Promise/async job record density and OOM atomicity (P1)

The recent lazy Promise reaction change saved empty lists. However each
registered reaction and each queued job still creates helper arrays; the
job queue holds completed jobs until cleared in `drain_jobs`, with periodic
prefix compaction. A flat or structured job queue could remove per-job
object allocations, but the GC must trace pending/calling handlers and
derived promises precisely, and preserve FIFO and reentrant checkpoint rules.

`promise.rs::drain_jobs` advances `job_head` before invoking `run_job` and
clears that slot even when execution fails. An OOM after side effects but
before settling a derived Promise may leave it pending. **Never blindly
replay** a partially executed handler. Specify an explicit completion phase
and recoverable error path before touching the queue representation.

### M09 — weak collections and object identity storage (P2)

`collections.rs::identity` adds a private hash property to every object first
used as a collection key; this consumes a property slot and may create a
non-default descriptor/dictionary representation. Measure this overhead for
the many weak maps/sets in modern framework-style code. A GC-forwarded,
weak side identity table might reduce per-object overhead, but its lookup,
forwarding, ephemeron and OOM costs could negate the gain. Use stable key
identity and never keep an unreachable WeakMap key alive through the table.

### M10 — strings, parser scratch, and code caches (P2)

`heap.rs` uses Latin-1/UTF-16 and ropes, with depth-based flattening. Profile
repeated append/slice, JSON/string serialization, large property names and
Map keys: `collections.rs::key_hash` flattens/re-hashes strings on lookup.
Hash memoization needs correctly forwarded, charged storage. Inspect
temporary parser/compiler AST vectors and RegExp syntax-tree construction;
all attacker-controlled growth must be bounded and non-panicking. Compiled
code slots are already recycled and charged; preserve those properties.

### M11 — GC strategy evolution (P2, only after profiling)

Full compacting GC moves all live arenas, with scratch memory potentially
comparable to the heap. Evaluate GC time, bytes copied, survival fraction,
collection frequency and peak RSS. Start with adaptive triggers, bounded
run reuse/shrink policy and idle-time collection. A generational collector
requires remembered sets, write barriers, correct ephemeron fixed points,
WeakRef kept-alive semantics, finalization task ordering and safe handle
forwarding; none is justified merely because V8 uses generations. Protect
the `#![forbid(unsafe_code)]` rule, fallible collection, native-root safety
and no per-script native-stack recursion.

## Measurement contract before changing allocation architecture

Add opt-in counters to `HeapStats` (or a separate diagnostic snapshot) for:

- persistent bytes by object/slot/element/string/shape/atom/dictionary/code/
  RegExp/collection category; total allocated bytes and allocation counts;
- live vs capacity vs abandoned slot/element runs; average and percentile
  property-count/array-length distributions; tombstone and bucket ratios;
- GC collections, failures, pause p50/p95/p99, bytes copied, scratch bytes,
  live survivors, weak/ephemeron processing and compacted code slots;
- Promise/job/reaction allocations, queue high-water, retained closures,
  active timers/host roots and microtask checkpoint duration;
- per-phase parser/compile/execute time, compiler scratch peak, RegExp cache
  bytes and churn, actual process RSS peak and allocator high-water.

Separate *retained graph memory* (after a deliberate GC), *committed heap*
(capacity), *allocation throughput*, *transient peak*, and *RSS*. Do not
compare Acro's post-GC arena count to QuickJS's RSS and call it a win.

### Reproducible performance/retention scenarios

1. **Map/Set retention:** insert 10,000 nested values, retain only the map,
   clear, collect, inspect WeakRefs and post-GC bytes; then 1,000 clear/add
   cycles with suspended iterators and no iterators.
2. **Dynamic names/shapes:** create/discard objects with 10,000 distinct
   property keys and shape orders, collect each epoch, report atom/shape
   growth; compare fixed property names as a control.
3. **Dynamic RegExp:** construct/discard 10,000 unique patterns and 10,000
   repeats of one pattern with low heap cap; compare cache counts, native
   bytes, compilation time, behavior after collection, and OOM outcome.
4. **Arrays:** packed `push/map/filter/slice`, long-lived mutable arrays,
   sparse arrays, `splice/shift/unshift` churn, sort with callbacks and
   species/proxy variants; track copied bytes and GC time.
5. **Nested closures:** wide/shadowed scopes, deep captures, object graphs,
   closure factories, queued Promise/timer callbacks, discarded and retained
   listeners, async/generator suspensions; assert exact outcomes and after-GC
   retained graph counts.
6. **Event loop:** 100K+ Promise jobs with chained thenables/async generators,
   reentrant callbacks, OOM at each allocation boundary and FinalizationRegistry
   task scheduling; no duplicate execution or unsettled Promise without an
   explicit termination policy.

Warm up consistently, pin revisions/CPU/build modes, and record all samples,
not just a single ratio. Run on the same process-memory measurement basis as
frozen QuickJS-NG, with at least 5 independent samples, p50/p95 latency,
peak RSS and steady-state retained memory. Include representative reductions
of the supplied scripts and compare Test262/QuickJS parity before and after.
Use a diagnostic allocation profile to decide the next architectural change;
require repeatable wins with no meaningful regression or new OOM/GC hazard.

## Browser integration and standard conformance constraints

- HTML tasks and microtasks must own their callback references only while
  queued/executing or otherwise registered; a completed callback is not a
  root unless another owner still refers to it. Timers, event listeners,
  DOM objects, `WeakRef` kept-alive objects and FinalizationRegistry cleanup
  tasks require coordinated host roots and checkpoints.
- `Map.clear` must preserve logical entry positions for suspended iterators,
  while no longer strongly tracing cleared values. Array fast paths must
  implement observable accessor/proxy/species behavior by deoptimizing.
- The existing strict replacement gate remains **blocked** without complete
  pinned Test262 modules, genuine Acro-backed browser integration, audited
  fuzz/OOM/GC evidence, and comparable throughput/peak-memory results.

## What this document does **not** establish

No runtime/compiler toolchain or full browser environment was available to
execute these programs in this review. The findings M01–M05 follow static
source paths; quantified benefits for M06–M11 are **hypotheses** until
measured. Do not merge a radical GC or object-layout change merely because
this document suggests one. Implement small, independently tested batches,
and re-read both source invariants and ECMA-262 behavior after each batch.
