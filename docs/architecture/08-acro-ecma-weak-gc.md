# acro-ecma weak GC: implementation and acceptance contract

Status: **provisional source implementation, not compiled or runtime-verified
(2026-11-07)**. PR #19 commit `89710ee2a0b30b8ac907c6c8252ed699d6131507`
implements GC-native object weak edges, ephemeron marking, kept-alive roots,
registry held-value/callback tracing, an explicit host cleanup-task entrypoint,
and weak-collection tombstone compaction. Production `acro-script` continues
using QuickJS-NG; the source was prepared in an environment without Cargo.

## Implementation read-back against this design (2026-11-07)

| Requirement | Source state after `89710ee` | Verification / remaining gap |
|---|---|---|
| Compact `WeakRef` target, no strong private property | `Kind::WeakRef`, weak forwarding/clearing in `heap.rs` | Heap and integration tests **added, not run** |
| Kept objects until microtask checkpoint | `Vm.kept_alive` roots and hash dedup; `Runtime::eval` clears after Promise jobs | Browser/HTML checkpoint contract E0 still not connected; errors and nested host calls need runtime tests |
| Registry callback strong, target/token weak, held strong | `Kind::FinalizationRegistry`, `Kind::RegistryCells`; pending values survive until consumed | Realm identity is not explicitly stored; multi-realm and callback behavior untested |
| Cleanup is a task, never inside GC or Promise microtasks | `Runtime::has_pending_finalization_cleanup` and `run_finalization_cleanup_task` | The browser must arrange/deduplicate actual tasks; no automatic E0 scheduling or exception reporter integration |
| WeakMap ephemeron fixed point | `WeakMapEntries` and transient pending-by-key worklist; compaction forwards surviving edges | Transitive/cyclic heap tests **added, not run**; symbol-key reachability remains conservative |
| WeakSet weak members and dead-cell reclaim | `WeakSetEntries`, cleared weak handles; weak collections compact entries when rehashing | Tombstones persist until the next rehash; long-session RSS/pause cost unmeasured |
| Failure-atomic GC/OOM | All new ephemeron scratch reserved in mark before compaction; fault-injection test added | **Not executed**; host cleanup queue and hash-table allocations need accounting audits |
| Eligible symbol liveness | Object edges handled; symbols remain in permanent atom arena | **Unimplemented**; symbol-linked values can be retained conservatively |
| O(W) weak processing and bounded memory | Pending-by-key activation avoids repeated full ephemeron rescans; kept-root and cleanup batches are bounded | Queue polling scans heap; scratch/allocator/RSS and p99 benchmarks **not run** |

This table was checked against the original user-supplied design after editing
the source. It is a source-level audit, not an assertion of conformance. In
particular, task scheduling, symbol liveness, heap accounting of VM-side kept
buffers, and performance measurements remain open before production readiness.

## Async-generator queue and native stack audit (2026-11-07)

The two user-supplied bundles also include 43 textual `function*`
occurrences (20 Kevlar, 23 `base.js`) and async-iterator references.
Those counts are not runtime frequencies, but their scheduled
iterator/Promise patterns motivated a separate queue-complexity pass.

### Confirmed source findings and committed correction

Before commit `a41728f70ce1f190f781f72d6c18826ee813a6e6`,
`async_generator.rs::dequeue` shifted every remaining request one
slot left. A generator waiting on one unresolved Promise could accept
thousands of queued `next()` calls; completing them required
1 + 2 + ... + n = **O(n²)** element copies. A yielded value with
another queued request also called `resume -> run -> resume`
recursively, producing O(n) native call depth, even with bounded
JavaScript frames.

After:

- The existing twelve-byte `Kind::AsyncGenerator` carries a `u32`
  private request head in addition to state. Front lookup and ordinary
  dequeue are O(1); consumed slots immediately cease retaining
  arguments and promises.
- When at least 1,024 entries and half the backing array have been
  consumed, the unread suffix moves once in place using the existing
  GC-safe heap helper. Each move is charged against entries previously
  consumed, yielding **O(n) total copies**, no extra permanent
  hash map and no per-request allocation. Empty queues reset cursor
  and logical length.
- Consecutive yield/next requests are served by an iterative native
  loop; `return` continues to use the separate awaited-return path.
  The native stack remains O(1) for a large ordinary backlog.
- Private cursor invariants reject corrupt queue positions instead of
  treating corruption as a silently empty queue. No new fallible work
  or interruption point is inserted between a produced `yield` and
  settlement of its request. `Kind` remains at most 12 bytes by a
  static size assertion.

### Read-back to ECMAScript and HTML

ECMA-262's `AsyncGeneratorCompleteStep` consumes the oldest request
and resolves/rejects its associated Promise; `AsyncGeneratorDrainQueue`
processes the remaining requests in order until an awaited return.
Replacing a linear-shift physical queue with a head cursor changes
neither observable request order nor completion values. Ordinary
yielded requests are processed in the same order; a queued `return`
still follows the asynchronous return path.

The browser must still execute resulting Promise continuations as
HTML microtasks and use a non-reentrant checkpoint. This commit does
not touch the production QuickJS-NG event loop or E0 finalization
task scheduling.

### Verification status and remaining limits

- Independent non-engine queue model: **120,000** randomized
  enqueue/dequeue operations; 47,964 dequeues and 30,254 suffix
  element copies, all orders/lengths matched a FIFO reference. This
  demonstrates the index/copy invariant **only**, not Rust execution.
- Added `tests/async_generator_backlog.rs` for 1,400 queued
  `next()` requests after an awaited gate, and 1,300 requests
  drained after generator completion. The tests **have not run**:
  Cargo, rustc and rustfmt are unavailable in this executor.
- Still requires compilation, Test262 async-generator/oracle coverage,
  GC/compaction and interrupt/OOM tests, memory/RSS and latency
  benchmarks, and real browser microtask integration.
- The pre-existing `complete` operation removes its request before
  creating iterator-result objects and settling the Promise; an OOM
  during that later work may still leave an unsettled request Promise.
  A failure-atomic design needs proof around reentrancy and reaction
  scheduling, not merely moving the dequeue call after arbitrary
  JavaScript-capable resolution operations.

Sources: [ECMA-262 async generator queue operations](https://tc39.es/ecma262/2026/multipage/control-abstraction-objects.html)
and [WHATWG HTML microtask checkpoint](https://html.spec.whatwg.org/multipage/webappapis.html#perform-a-microtask-checkpoint).

## Closure-retention audit against attached production-style bundles (2026-11-07)

Two user-provided, compiled JavaScript bundles were inspected without executing
them: a roughly 9.7 MB Kevlar module bundle and a 2.7 MB `base.js` bundle.
These are **raw substring counts, not AST counts or measured execution
frequencies**; comments, strings, minifier output and qualified names can
affect them. The counts establish relevant *coding patterns*, not workload
weights or performance claims.

| Textual pattern | Kevlar bundle | `base.js` |
|---|---:|---:|
| Arrow syntax `=>` | 17,400 | 2,805 |
| `function(` | 11,584 | 4,952 |
| Promise `.then(` | 508 | 213 |
| `setTimeout(` | 167 | 42 |
| `addEventListener(` | 634 | 102 |
| `removeEventListener(` | 436 | 52 |
| `.unsubscribe(` / `.dispose(` | 38 / 105 | 72 / 202 |
| `function*` | 20 | 23 |

Observed patterns include nested Promise and observable continuations,
debounced callbacks retaining their invocation arguments, listener registration
paired with removal/disposal, abort-triggered callbacks, iterators, and one
FinalizationRegistry-based native-resource cleanup scheme. Nothing here
justifies eagerly destroying a callback merely because it executed once:
a pending Promise, repeating timer, subscriber, listener or another live
closure may intentionally retain it.

### New source changes grounded by this review

1. **Proven noncapturing callbacks.** Commit
   `55ed76eead844385769f95bb3898906380cc8e61` adds one
   `needs_parent_env` bit per compiled function. During static binding
   resolution, a read of an outer *heap-environment* binding marks the
   current function and every intermediate nested function as requiring
   the parent environment. Functions with no such dependency create a
   `Kind::Closure` with `env = NO_OBJECT`, even if their creator has
   sibling closures with captured objects. This avoids pinning unrelated
   lexical graphs through a stored but capture-free callback. Local
   registers, actually captured slots, `with` bindings, arrow `this`,
   and transitive grandchild captures keep their existing semantics.
   The existing 8-byte `Instr` and 12-byte `Kind` layouts remain
   unchanged; there is no per-closure allocation. The compiler adds
   O(depth) marking only on outer-bound references, which already require
   O(depth) scope resolution. Runtime closure creation adds a metadata
   check; benchmark its cost before claiming a throughput win.
2. **Terminal generator snapshots.** Commit
   `b10aedfef8406430442a14528b6dfb718e036ab7` truncates the
   *private saved frame* of a synchronous generator, async coroutine
   or async generator when it permanently reaches `DONE`. Previously
   a retained iterator could keep frame registers, arguments, the
   callee and its environment live indefinitely after completion.
   Suspended generators still retain their entire frame; the request
   queues of async generators remain independent. Truncation is O(1)
   and allocation-free, though physical arena reclamation awaits GC.
3. **Regression fixtures added, not executed.** New tests verify that
   a pending callback without outer reads does not pin a sibling
   capture; that grandchild captures, dynamic `with` and per-iteration
   bindings survive; and that terminal generator frames release weakly
   observed payloads while suspended frames preserve them.

### Requirement read-back and unimplemented boundaries

| Requirement | Source status after these commits |
|---|---|
| Live scheduled callbacks retain necessary object graphs | Preserved by Promise-job/timer owner rules; captured outer envs are marked transitively |
| Stale callbacks and completed generator frames can be collected | Consumed Promise slots and terminal generator records stop tracing old references |
| Unrelated sibling captures do not leak through capture-free callbacks | Compiler-proven parent environment elision implemented |
| A live capturing closure retains all semantically reachable bindings | Conservatively preserved; scope-level environment slots can still be shared by separate live closures |
| FinalizationRegistry executes only from the browser's deduplicated task scheduler | **Not integrated**: staged engine exposes hooks, production `acro-script` still uses QuickJS-NG |
| Compaction, fault-injection, Test262 and real RSS/latency proof | **Not executed** in this executor (Rust toolchain unavailable) |

Further optimization of *partially* capturing closures may split per-scope
environment slots into independently shared cells, but must preserve mutable
bindings, scope identity, TDZ, per-iteration `let`, `with` and transitive
capture semantics. Source-only analysis cannot establish its net benefit.
Do not alter production task scheduling or switch engines before E0 host
integration and measured correctness/performance gates.

## Deferred closure ownership and HTML event loop (2026-11-07 follow-up)

A nested closure keeps its lexical environment and all *reachable* objects only
while a live owner keeps the closure; completion of a callback is not itself an
unconditional disposal event. If the callback escapes into a listener, another
closure, a Promise reaction, an interval or an object property, that new owner
must keep it alive until the corresponding reference is released.

| Owner / state | Required strong references | Point at which captured graphs become eligible for GC |
|---|---|---|
| Pending Promise | Both registered reaction lists and derived capabilities | On either settlement, **both** lists are cleared. Only the selected reactions transfer into queued jobs. |
| Queued Promise reaction | Handler, argument and derived capability | After the job executes (including error paths), not before: the job must remain a GC root during user code and nested allocations. |
| Long, continuously replenished microtask queue | Only unread jobs and currently executing job | Clear each consumed array slot; periodically compact the private unread suffix in-place at an amortized linear cost. |
| Scheduled one-shot `setTimeout` | Callback and captured environment in the host timer registry | Cancellation removes the entry; a due task takes ownership before calling, then drops the callback when dispatch returns. Microtasks enqueued by that callback own their separate roots. |
| Registered event listener / recurring timer | Callback for as long as registration remains live | Explicit removal, once-listener completion, timer cancellation, or document/runtime teardown. Do **not** free solely because the function returned once. |
| WeakMap / WeakSet and registry | Weak keys/members/targets; live-key WeakMap values and registry holdings/callbacks retain according to their own GC policy | Fixed-point weak processing on GC; a registry's held value survives until its deferred cleanup or unregister, even after the target dies. |

The source-only engine changes in PR #19 commit
`d8b959ef85e1ead0cad01422521eb97320b75990` clear both Promise
reaction lists, retire executed job slots, rebase a long private queue after
consuming at least 1,024 entries and half its length, and suppress **recursive**
Promise-job drains. The recursion guard is important: re-entering a checkpoint
could otherwise discard the *executing* callback's only GC root while it is
still reading its captured environment. A nested `Runtime::eval` or cleanup
API call inside such a callback must not clear kept-alive roots before the
outer checkpoint ends. Reentrancy beyond the currently exposed embedding API
still requires host integration tests.

Production `acro-script` continues to use QuickJS-NG. Its
`crates/acro-script/src/timers.rs` timer registry owns
`Persistent<Function>` callbacks only while scheduled; `take_due`
removes the one-shot entry and returns a due-task owner.
`ScriptRuntime::dispatch_timeout` in `crates/acro-script/src/lib.rs`
temporarily owns the due callback and releases it after invocation (including
errors). `acro-browser/src/task_runner.rs` runs timer tasks and sliced
microtask checkpoints. This pass found no reason to change those production
paths; they **do not yet** execute the staged `acro-ecma` cleanup APIs.

### Further static findings and failure paths

Commit `5bc7724669a2b644a7318d1d2b872ce5d4272502` makes
Promise registration/settlement **allocation-failure atomic with respect to
newly appended reaction slots**: if the second half of `then()` registration
fails, the first appended handler is removed; if a settlement fails while
enqueuing many jobs, only jobs newly appended by that attempt are discarded
and the still-pending Promise retains its reaction lists. This avoids ghost
callbacks and half-scheduled nested closures under out-of-memory conditions.
It does not constitute exhaustive OOM fault-injection proof, including possible
errors in subsequent internal Promise property writes.

A *still-reachable* closure is different from an already-consumed job.
`Kind::Closure { env }` strongly traces its enclosing `Kind::Env` chain;
the current environment representation retains **all live scope slots**
while that environment is reachable. A closure that captures only one binding
may conservatively keep objects in other slots of the same environment.
Optimizing that cost requires compiler-proven capture projection, shared
mutable cell semantics, and careful treatment of `eval`, block scoping,
TDZ, generators and cross-closure writes. **Do not clear environment slots
merely because one callback ran**: the function may escape or run again.
This is an unimplemented memory optimization, not evidence of a GC leak.

### E0 scheduling contract still needed in the browser

1. Treat Promise reactions as **microtasks**: run the entire permitted
   checkpoint (or host-defined bounded continuation without resetting agent
   kept-alive roots), and suppress nested checkpoints using the event-loop
   checkpoint-running flag. Never release currently running task roots early.
2. After a **successful GC commit**, inspect pending finalization cleanup.
   Coalesce/deduplicate host-scheduled cleanup tasks per live runtime/registry
   (one per registry at most) and track the appropriate realm and document
   generation. Collection may occur inside a timer callback or microtask, but
   GC must never directly run JavaScript cleanup or synchronously dispatch
   cleanup during that checkpoint.
3. Dispatch cleanup through a later JavaScript-engine **task**, not a Promise
   microtask. Use a finite batch (the current staged API caps work at 64
   callbacks), perform the normal microtask checkpoint afterward, report
   cleanup exceptions through host diagnostics, and requeue only if eligible
   holdings remain. Cleanup timing is nondeterministic and not guaranteed.
4. On navigation, realm/runtime destruction, or registration cancellation,
   invalidate generation-bound queued tasks and release their callback/held
   value roots according to reachability. Do not post tasks against stale
   documents. The staged API currently exposes global pending-work polling
   but not all per-registry realm/task identities: E0 must extend that
   contract *before* the engine switch.
5. Test timer cancellation and completion, once-listeners, nested closures,
   self-replenishing Promise chains, event-loop re-entry, GC inside callbacks,
   OOM/interrupt recovery, and task deduplication with both engines. Compare
   heap retention, RSS, p95/p99 checkpoint latency and timer fairness on
   matched workloads. **No Rust build, runtime measurement or browser
   integration test was possible in this executor.**

Official algorithms: [ECMA-262 PerformPromiseThen, FulfillPromise and
RejectPromise](https://tc39.es/ecma262/multipage/control-abstraction-objects.html)
and [WHATWG HTML perform a microtask checkpoint](https://html.spec.whatwg.org/multipage/webappapis.html#perform-a-microtask-checkpoint).

## Normative sources and boundaries

- [ECMA-262 2026, Managing Memory](https://tc39.es/ecma262/2026/multipage/managing-memory.html):
  `WeakRef`, `FinalizationRegistry`, weakly holdable targets and kept objects.
- [ECMA-262, Weak Reference Processing Model](https://tc39.es/ecma262/2026/multipage/executable-code-and-execution-contexts.html#sec-processing-model-of-weakref-and-finalizationregistry-targets):
  liveness, atomic weak clearing, cleanup eligibility and host hooks.
- [WHATWG HTML, job-related host hooks and microtask checkpoints](https://html.spec.whatwg.org/multipage/webappapis.html):
  `ClearKeptObjects` after the microtask drain; registry cleanup as an HTML
  JavaScript-engine **task**, not a Promise reaction or GC callback.

The ECMAScript specification deliberately does not require collection or cleanup
by a given deadline. Explicit deterministic GC tests below are *engine tests*,
not timing assumptions allowed in ordinary JavaScript. The above semantics are
TC39/Ecma International and WHATWG requirements, not W3C-defined APIs.

## Existing code to change together

At PR #19 head `4256a657`, `heap.rs::try_collect` traces **every** slot and
array element strongly and forwards them indiscriminately. Consequently:

1. `weak_refs.rs::weak_ref_construct` stores the referent in the ordinary
   `WEAK_REF_TARGET` property, so it is strong.
2. `registry_construct` discards the cleanup callback; the private
   `REGISTRY_CELLS` array stores target/held/token triples, all strong.
3. `collections.rs::new_store` creates an ordinary entries array for every map
   and set, including WeakMap and WeakSet; their keys and values are strong.
4. `VmRoots` tracks VM roots but no agent-level kept-object set; `Runtime::eval`
   runs Promise jobs internally and exposes no browser cleanup-task hook.
5. Atom/symbol storage is permanent; dynamic symbols need separate liveness
   accounting for fully memory-effective weak keys/referents.

Changing only `weak_refs.rs`, or weakening map keys without ephemeron processing,
cannot meet this contract.

## Bounded goal and invariants

Target: one GC reachability model shared by WeakRef, FinalizationRegistry,
WeakMap and WeakSet, with object and eligible-symbol semantics, compacting
forwarding, agent kept-alive roots, and correctly scheduled host cleanup.

Invariants:

- Keep `#![forbid(unsafe_code)]`, `size_of::<Object>() <= 48` and the existing
  twelve-byte `Kind` representation; no per-target `Rc`/`Weak` allocation.
- Ordinary objects, properties and Map/Set retain strong tracing unchanged.
- A WeakRef's target, a registry's target and unregister token, a WeakMap key and
  a WeakSet member do not become roots solely because their owners are live.
- A live WeakMap's value is marked **iff** its map and key are live (including
  transitive fixed-point cases). A value pointing back to its key must not
  make the key live by itself.
- Registry callback, realm and held values are strong while their registry and
  respective cells are live. A pending cleanup's held value stays rooted until
  processed or unregistered; the target does not.
- Weak references to the same dead referent clear within the same successful GC;
  surviving handles forward exactly once. A dead handle must never alias a later
  allocation reusing its former object index.
- Constructing and successfully dereferencing a WeakRef adds its target to
  agent-level kept objects. `deref()` is O(1) and avoids per-call allocations
  after the kept-root collection reaches a deduplicated steady state.
- Kept roots live through the synchronous job **and** Promise microtask drain;
  the host clears them at the checkpoint. A host must not clear them on an
  arbitrary nested `Runtime::eval` return or ahead of queued microtasks.
- No JavaScript executes inside GC. Browser cleanup runs in its recorded realm
  through a separate task source; at most one task per registry is pending.
- Any fallible GC scratch allocation or cleanup-queue reservation happens before
  mutation. On failure, weak edges, arrays, roots, counts and queues remain
  coherent; no partial compaction or attempted callback.
- No native recursion proportional to attacker-controlled graph depth, no
  unbounded permanent side tables, no new shipped `acro-script` dependency.

## Integration design

### Representation and trace ownership

Use a compact `Kind::WeakRef` with a split tagged `Value` for its referent, or
an equivalent in-object non-traced handle; no ordinary property may mirror the
target. Retain a distinct empty sentinel for cleared targets. The target can be
an eligible symbol, not just an object; `Symbol.for` symbols are ineligible.

Give private backing arrays a GC-recognizable representation, rather than
making all `Kind::Array` elements weak. The registry cell representation must
trace only the held field; the registry owner must retain callback and realm.
WeakMap entries are ephemerons; WeakSet entries are weak keys. The backing store
and its metadata are otherwise normal strong edges from a live collection.
Check that no private backing array is exposed through reflection or an
iterator before specializing its tracing; strong Map/Set iteration is unchanged.

Prefer contiguous entry triples and existing bucket hashes. A dead WeakMap/
WeakSet entry must release **both** key and value and not permanently inflate
the entry count, bucket chains or array capacity. Weak collections expose no
iterators, so their dead slots may be compacted/rebuilt at GC, if bucket
metadata is forwarded/reconstructed transactionally. A private freelist plus
bounded shrink policy is also viable, but must have measured memory overhead.

### Collector mark, plan and commit

1. Mark strong VM roots (including kept-alive objects and pending cleanup
   tasks), ordinary edges, registry callbacks/held values and collection
   backing-store metadata. Omit weak referents and keys.
2. While visiting a *live* WeakMap's entries, immediately mark values whose
   keys are live. Index the others by key in **fallible, GC-temporary** scratch;
   when marking a new key, activate its pending values. This implements the
   ephemeron fixpoint without rescanning all entries once per marking wave.
   The per-key heads and entry nodes must be bounded by heap object and weak
   entry counts; omit a permanent reverse-reference table.
3. After reaching the fixpoint, decide weak survival and eligible registry
   cleanup. Count/plan surviving weak entries and reserve all forwarding,
   compaction, cell and task-queue buffers before beginning mutations.
4. During the existing no-allocation commit, forward live weak targets/tokens,
   replace dead ones with empty sentinels, and rebuild weak entry metadata and
   live counts. Update VM kept roots and pending task handles through the same
   object-forwarding map. Preserve all nonweak forwarding behavior.
5. Only after the GC is committed may the host be told to queue cleanup tasks.
   Do not clear a pending held value until a cleanup task consumes it or a
   matching `unregister` removes it. Batch work fairly and report exceptions
   through the host, without turning finalization into a microtask.

The present `heap.rs` mark phase reserves an object stack, and its plan phase
reserves new object/slot/element/string arenas. Weak processing must retain
this failure-atomic contract. Existing `roots.visit_code` may release dead
compiled-code roots before planning; do not silently widen its mutation scope.

### Host checkpoint contract

Separate the two mechanisms: kept-alive roots cleared after the full microtask
checkpoint, and finalization tasks dispatched later. `Runtime::eval` currently
drains jobs only after a successful script result; define the host checkpoint
and error paths explicitly before relying on eval return as the lifetime
boundary. A `collect_garbage()` call within a job must not clear kept roots.
The E0 host interface must specify task ownership, realm, cancellation on
runtime destruction, duplicate scheduling, exception reporting and a bounded
per-task cleanup budget. The pure-Rust engine remains staged until integration.

## Independent reference model and necessary actual tests

Run `python3 scripts/weak_gc_reference_model.py` to exercise an independently
specified **object-only** graph algorithm. This verifies the intended
reachability relationships and an O(entries) ephemeron worklist model; it does
**not** compile, exercise or prove the engine GC or its memory accounting.

For the Rust implementation, require deterministic tests for:

1. All weak references to the same dead target clear; live targets preserve
   identity across repeated compaction (including reclaimed-index reuse).
2. Kept-alive constructor/deref roots survive GC through nested calls and all
   Promise microtasks, then release at the checkpoint; repeated deref allocation
   and root duplication remain bounded.
3. Registry callback/realm/held value remain strong; target/token are weak;
   indirect references from held value to target are correctly strong; `register`
   and `unregister` remain atomic under OOM and interrupts.
4. Dead registry target is never passed as a cleanup argument; pending held
   values are rooted, at most one task is scheduled, exceptions are reported,
   callbacks do not run in GC or microtasks, and unregister can cancel pending.
5. WeakMap back-reference cycles die, late-live keys activate values to a
   fixed point, dead entries/buckets/capacity are reclaimed, and retained memory
   stays bounded through many insert/collect cycles. WeakSet similarly releases
   dead members. Strong Map/Set results remain bit-identical to baseline.
6. Dynamic eligible-symbol liveness and `Symbol.for` exclusion; cross-realm
   callback and task behavior when multiple realms are introduced.
7. Fallible reservation/interrupt injection at every newly allocated scratch
   stage and at queue reservation; failures leave heap and roots unmodified.
8. Heap-limit recount, compiled-code root handling, 48-byte object/12-byte
   Kind assertions, Test262 weak-built-in subsets, and differential oracle.

Use at least small/medium/large cardinalities, mostly-live/mostly-dead/cyclic
graphs, many compaction cycles, and long churn with dead keys. Record heap
retention, peak scratch, allocator bytes, throughput and GC p50/p95/p99, with
matched before/after profile and hardware. **No measurement is claimed here.**

## Integration and stop gates

Implement and test in green, separately reviewable commits: GC trace and
ephemeron substrate; WeakRef and checkpoint roots; registry cells and host
cleanup; weak collections and compaction; symbol liveness; memory/time stress.
Never claim a partial stage is production-equivalent merely because its
WeakRef/FinalizationRegistry Test262 subset passes. Do not switch E9 or modify
`acro-script` until E0 host integration, local compiler/test gates, fault
injection, conformance and memory/latency evidence are all available.
