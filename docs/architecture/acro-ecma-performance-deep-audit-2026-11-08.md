# Acro-ECMA performance architecture: adversarial source audit (2026-11-08)

## A37 evidence, previously uncovered language failures and A38 repairs — 2026-11-08

**A37 user-host results.** The new targeted async-generator completion tests passed **2/2**, and shape-family property tests passed **2/2**. Rust formatting and all-target compilation passed with the existing six `examples/test262.rs` dead-code warnings. The complete `cargo test -p acro-ecma --all-targets` reached `tests/language.rs` and stopped at **264 passed, 4 failed**. Therefore A37 **did not** pass the complete source gate; its attached parity HTML should be treated as a separately supplied benchmark report rather than the output of a successful gated invocation.

| Warm evaluate+conversion workload | A36 Acro ms | A37 Acro ms | A37 QuickJS-NG ms | A37 QJS/Acro |
| --- | ---: | ---: | ---: | ---: |
| Polymorphic named reads | 37.893 | 26.081 | 25.230 | 0.967× |
| Recursive Fibonacci | 10.782 | 11.035 | 7.544 | 0.684× |
| Retained closures | 33.690 | 36.380 | 27.437 | 0.754× |
| Retained nested closures | 30.211 | 31.379 | 29.659 | 0.945× |
| Ordinary monomorphic reads | 42.300 | 44.810 | 51.719 | 1.154× |
| RegExp churn | 1.000 | 1.012 | 0.772 | 0.763× |
| Array push/sum | 19.793 | 20.801 | 21.953 | 1.055× |

The polymorphic workload improved by **31.2% of Acro time**, consistent with the new shared-shape-prefix guard; Acro moved from 0.665× to 0.967× QuickJS throughput. This is promising **separate-run evidence**, not a balanced alternating source A/B test; the 5–8% increases in other Acro workloads demand repeat measurement before claiming Pareto improvement. No peak-RSS or whole-engine memory measurement is provided. The new shared-shape helper allocates no memory and preserves monomorphic hits, but this alone does not prove universal performance gains.

**Classification of A37's four failed language tests (against exact failing source and Node.js oracle):**

1. `array_index_accessors_grow_length_and_primitives_read_no_symbols`: the original test expected `String.prototype.split` to ignore an inherited `Boolean.prototype[Symbol.split]` getter. ECMA-262 `GetMethod(separator, @@split)` must invoke that getter, including its deliberate throw. Acro already threw as expected; the test expectation was incorrect. Test now covers both the ordinary primitive-string fallback and the observed getter exception.
2. `deeply_bound_calls_preserve_this_and_argument_order`: binding a callable Proxy returned a bound function with the wrong `[[Prototype]]`; `FunctionBind` read the Proxy's private `heap.object(target)?.proto` instead of invoking observable `[[GetPrototypeOf]]`. That broke subsequent `.bind`. Fixed to use `Vm::prototype_of_object`; added a Proxy `getPrototypeOf` trap-count/identity assertion and retained the nested bound-argument check.
3. `group_repeats_past_the_depth_limit_throw_instead_of_failing_silently`: `/(?:ab)+/` took one recursive matcher frame per two-character repetition, reaching a 512 KiB stack guard even for 100 ordinary repetitions in the user's debug Rust build. Added an **allocation-free iterative repetition** for bounded-size, capture-free `Node::Seq` of 2–32 literal `Char` atoms. It preserves unicode decoding, backward lookbehind, captures elsewhere, greedy/lazy continuation order and the native work charge, with all ambiguous/capturing patterns on the generic backtracking fallback. The test now requires full correct matching of 20,000 simple repetitions (as in Node.js) plus forward/backward, lazy/greedy, /i and /u checks, and still requires a deterministic complexity RangeError for long ambiguous alternatives.
4. `large_class_private_names_and_captured_fields_remain_correct`: duplicate class-private identifiers were rightly rejected by the preflight compiler as `EvalError::Source(Syntax)`; the test incorrectly expected a post-compilation catchable `EvalError::Thrown(SyntaxError)`. Updated the assertion to the runtime API's established early-error contract, preserving the requirement to reject duplicates.

**A38 verification boundary.** The A38 changes include no new allocations in the fixed-string hot matcher, no changes to the production engine or release flags, and no relaxation of error limits for ambiguous regular expressions. Correct JS expectations were checked against Node.js; files were read back from GitHub and `bash -n scripts/acro-ecma-a38.sh` passed. There is no Rust toolchain in this environment, so `cargo fmt`, compiler, full language suite, all targets, OOM, GC/fuzz or A38 parity **have not run** since these commits. The mandatory A38 script requires those gates in sequence, outputting `target/acro-a38.html` only on success. If any regression appears, fix the exact failing source without weakening conformance requirements.


## A36 all-target follow-up and bounded shared-shape reads — 2026-11-08

**Observed A36 on the user's Rust host (before the changes below):** `cargo fmt --check` and `cargo check --all-targets` passed; library tests 105/105, targeted simple-frame 8/8, quickening 5/5, retained closures 5/5, weak GC 6/6, RegExp reuse 2/2, workload smoke 1/1 and parity-example 13/13 all passed. The differential parity report selected **181/181 PASS** with zero oracle failures. However, an additional `cargo test -p acro-ecma --all-targets` **FAILED** two `async_generator_completion_atomicity` tests; do not call A36 a full clean test run. The six previously known unused-report warnings and PGO training coverage warnings do not explain the two failures.

| A36 warm workload | Acro ms | QuickJS-NG ms | QJS/Acro |
| --- | ---: | ---: | ---: |
| Polymorphic named reads | 37.893 | 25.201 | 0.665× |
| Recursive Fibonacci | 10.782 | 7.406 | 0.687× |
| RegExp churn | 1.000 | 0.773 | 0.774× |
| Retained closures | 33.690 | 27.803 | 0.825× |
| Retained nested closures | 30.211 | 29.561 | 0.978× |
| Array push/sum | 19.793 | 20.688 | 1.045× |
| Arithmetic | 78.420 | 86.423 | 1.102× |
| Property access (monomorphic) | 42.300 | 51.473 | 1.217× |

The columns above use the report's **evaluate+conversion warm medians**, not fresh-runtime totals. A36 and A35 are separate runs, not matched source A/B experiments. A36's diagnostics show polymorphic reads spending 37.8306 ms in dispatch versus 0.0201 ms parse+compile; the new workload is useful evidence for targeting property lookup, not proof of improvement by any later commit.

**Root cause of the two test failures:** Both tests installed an inherited `Object.prototype.then` getter and synchronously removed it immediately after `g.next().then(...)`. Async-generator `yield` awaits its operand; the Promise resolution of the iterator result runs after the synchronous script, so the getter is already gone. The original expectation of a getter call was therefore wrong. The exact original JavaScript produced `getterCalls=0` and an unset second result in Node.js as well. Moving the deletion into the first promise reaction invokes the getter once and verifies the intended reentrant `next`/`return` operations. Both corrected scripts and all expected results were independently exercised against Node.js; Acro execution of the corrections is pending host verification. No runtime behavior, expected yielded/returned values or FIFO assertions were weakened.

**Source optimization after examining the new bottleneck:** Added `Heap::extends_cached_shape` and a guarded call in the `GetNamed` own-slot cache. Shared shape records are immutable and property-slot prefixes persist across append-only shape transitions. Thus `{x}`, `{x,y}` and `{x,y,z}` safely reuse the same cached own `x` slot while retaining normal receiver semantics. The check is **bounded to at most three parent edges**, requires non-dictionary shapes and `holder == NO_OBJECT`, and is disabled for inherited cache hits, proxies, accessors and non-prefix unrelated shapes. Descriptor changes and deletes enter the original dictionary/generic path. It allocates **zero** cache entries and does not change retained native-memory charges or GC weak-holder forwarding. A regression tests the prefix case, accessor redefinition, delete+inherited fallback, and inherited-property shadowing. Node.js confirms the expected results. Acro format/compile/tests, performance and OOM remain **unverified** for this change, because this environment has no Rust toolchain.

**Verification/handover:** The new `scripts/acro-ecma-a37.sh` runs rustfmt, all-target compile, both targeted regressions, then **the complete all-target test suite** before the 11-sample 181-case release parity report to `target/acro-a37.html`. Its shell syntax passed `bash -n`. Do not infer source gains from A36. Compare A36 and A37 with equal host/toolchain and repeat or alternate baselines before retaining the new IC guard on performance grounds. If it regresses unrelated high-diversity shape workloads, remove only the bounded ancestor extension and preserve the existing monomorphic IC. Fibonacci, deep closure allocation, RegExp churn, bytecode/JITless PGO and full Test262 + OOM + peak RSS still need separate evidence.


## A34 validation and targeted call/closure/bootstrap follow-up — 2026-11-08

**Input and validation scope.** The user-provided macOS A34 transcript follows head `9fdfa0d8`, the previous A33 changes. It reports 179/179 selected parity cases and successful `cargo check -p acro-ecma --all-targets`, 104 library tests, 2 RegExp-cache tests, 6 weak-GC tests, 5 closure-retention tests, 13 parity-example tests, and successful `--release` example compilation. It also reports two **format-only** `cargo fmt --check` differences, both corrected in commits `b55c549b` (`heap.rs`) and `ed43e4d0` (`regexp.rs`). The six `test262.rs` dead-code warnings in `cargo check --all-targets` are not compiler errors and were not silenced. These macOS results precede the follow-up performance source commits described below.

| A34 warm workload | Acro ms | QuickJS-NG ms | QJS/Acro | Interpretation |
| --- | ---: | ---: | ---: | --- |
| Recursive Fibonacci | 10.778 | 7.612 | 0.71× | Dispatch diagnostic 10.6819 ms dominates parse + compile (0.0256 ms) |
| Retained closures | 36.354 | 28.242 | 0.78× | Remains slower; A33 was 0.875×, but separate runs cannot establish regression causality |
| One-shot closures | 11.038 | 13.995 | 1.27× | Faster than oracle in A34; A33 was 1.073× |
| Array push/sum | 19.970 | 21.052 | 1.05× | Near parity; guard must stay exact |
| RegExp churn | 1.081 | 0.840 | 0.78× | Unique short anchored programs still slower |
| Arithmetic | 80.193 | 79.102 | 0.99× | Remains near parity |
| Property access | 41.116 | 52.456 | 1.28× | Preserve inline-cache results |
| Constructors | 60.280 | 68.660 | 1.14× | Preserve current object initialization |
| String building | 0.902 | 1.656 | 1.84× | Preserve current rope strategy |

A34 phase measurements are Acro-only diagnostic runs, not measured QuickJS phases; A33 and A34 reflect different runs, and neither is a balanced before/after experiment for the code commits below. Reported memory categories are partial native buckets, **not** peak RSS.

**Further bounded code work:**

1. `fdf80f58` + `4b541128`: Introduced `Heap::alloc_closure_with_shape` for an already-verified two-descriptor layout, and used it in the ordinary repeated `Instr::Closure` path. One charged and fallible fresh object allocation is followed by the existing exact two-slot installer; a second object lookup / general-layout check is skipped. The first closure still bootstraps `length` then `name` through the existing full property system. Each closure retains independent length/name slots, prototype, code, and capture environment. Regression test covers the combined factory, descriptor values, later independent additions, GC forwarding and heap recount. An unreachable incomplete allocation on OOM has the same lifetime and cannot escape to JavaScript.
2. `4b541128`: Reordered the interpreter safepoint's pure checks to return immediately when native callbacks inhibit GC, and to check allocation pressure before RegExp pressure. This preserves the heap allocation-flag consumption, interrupt ticks, RegExp growth threshold and all collection eligibility, with less repeated work on inhibited entries and heap-pressure collections.
3. `01717f54`: Added a 64-entry, fixed-size, **per-realm** direct-mapped property-atom lookup cache for ASCII names in `Builder`. Every hit compares the complete byte sequence against the stored atom before reuse; colliding names cannot alias. Non-ASCII strings retain the original UTF-16-aware intern path. Only a successful interning operation populates a hint. No native allocation, new dependency, shared realm mutable objects or cross-realm handles are introduced. A focused test exercises colliding ASCII names and non-ASCII names. Existing descriptor order and shape internals are unchanged.

**Verification and proof boundary.** Exact final source contents were read back from the connected GitHub repository and compared byte-for-byte with reviewed local files for `heap.rs`, `vm.rs`, `builtins.rs`; the reported RegExp formatting repair was also read back. This environment still has **no `cargo`, `rustc` or `rustfmt`**; the three new performance changes have not been compiled, formatter-checked, run through tests, fault injected, measured in balanced A/B runs or checked for peak RSS. They are source-level optimization candidates, **not established throughput improvements**. The old A34 successes must not be represented as post-change validation.

**Architectural stop boundary.** Neither full dead-register-elision on call/return nor a wholesale prebuilt mutable realm image is safe to claim from static reasoning alone. Register initialization determines both reads of `undefined` and GC roots, and generic `this`/arguments/proxy paths must remain intact. Prebuilt mutable builtin objects would violate realm isolation; name/shape blueprints need charged fallible allocation, atom-ID remapping and exact descriptor order. The limited fast paths above preserve these invariants. Continue only after a fresh A35 compile, full regression run and balanced A/B profiles have isolated the next cost.

## A33 validation intake and bounded follow-up — 2026-11-08

**Input:** User-provided `acro-a33.html` and macOS terminal transcript, from the
PR #19 head `5f06f6a` before the changes below. The report selects 179 cases,
all with matching results against the QuickJS-NG oracle, but supplies **no
Test262 corpus, full conformance gate or independent process peak RSS**.
Its 11-sample warm workload medians, which must not be attributed to any single
preceding source commit, were:

| A33 warm workload | Acro ms | QuickJS-NG ms | QJS/Acro | Remaining interpretation |
| --- | ---: | ---: | ---: | --- |
| Recursive Fibonacci | 10.697 | 7.338 | 0.686× | Repeated script frame/tick/return overhead |
| Retained closures | 30.841 | 26.995 | 0.875× | Per-iteration environment and closure storage |
| Array push/sum | 19.689 | 20.566 | 1.045× | Guarded packed native path reaches parity |
| RegExp churn | 0.995 | 0.758 | 0.762× | Unique anchored regexp construction |
| Arithmetic loop | 77.564 | 76.461 | 0.986× | Near parity; do not rewrite arithmetic |
| Property access | 42.350 | 51.556 | 1.217× | Preserve inline cache/shape wins |
| Constructors | 58.520 | 67.697 | 1.157× | Preserve construction wins |
| One-shot closures | 12.664 | 13.592 | 1.073× | Protect ephemeral closure cost |
| String building | 0.798 | 1.545 | 1.937× | Protect rope/string advantage |

The log exposed one distinct Rust compiler defect: the compact RegExp unit
test referenced the private `Node` enum without importing it, triggering three
`E0433` reports. Commit `b33d60bf` adds the missing test import. Commit
`4098b1e4` reproduces the **27 exact rustfmt hunks** in the attached log across
six files, with mechanically verified no-extra-edit contents. The reported
RegExp cache (2), weak-GC (6), closure retention (5) and benchmark example (13)
tests passed on the user's macOS host; `--lib` and all-target test compilation
were blocked by `E0433`. The source fixes here have not been rerun on that host.

Two further source-level structural optimizations were committed separately:

1. **Single-slot declarative environments (`0bf61df8`):** A `Kind::Env`
   with one binding stores that `Value` in its otherwise unused
   `Object::proto` field; an `inline` flag in the existing `Kind` payload
   distinguishes this representation. This eliminates the separate
   eight-byte slot per one-binding environment, plus its arena reservation
   work, without changing the object header or live environment identity.
   `env_get/set`, `alloc_env`, `clone_env`, GC live-slot counting,
   strong tracing (which already visits `Object::proto`), compaction forwarding,
   and parent forwarding are coordinated. Zero- and multi-slot environments
   retain arena-backed behavior. Added tests assert independent clone writes,
   no slab growth, post-compaction reachability and parent chains.
2. **Inline short anchored ASCII RegExp (`b3caaf95`):** Eligible non-`i`,
   non-`m` `^literal$` patterns of 1–8 ASCII units now store their exact
   bytes inside the compiled `Node`, avoiding a per-pattern `Vec<u8>`
   reservation. Longer literals preserve the previous `AnchoredAscii(Vec<u8>)`
   path, and complex patterns preserve generic compilation. Execution and
   interpreter fallback retain exact UTF-16 comparison, sticky/start handling,
   work-budget charging, and no capture allocation on a negative match.
   Retained-native-payload accounting charges no external literal buffer
   for this inline case. Existing tests were extended to verify short and
   long representation selection; precise speed and RSS effects are unknown.

**Proof boundary:** All changes above were statically reviewed and GitHub code
readback verified; this execution environment has no Rust toolchain, so these
new code commits do **not** have compilation, local Acro execution, Test262,
injected-OOM, same-host before/after throughput or RSS verification. An inline
environment adds a branch for multi-slot accesses, and a new short RegExp
variant adds dispatcher code; their overall Pareto effect cannot be claimed
until measured. The source-level hypotheses are plausible, not evidence of a
measured win. Run the full regression set and balanced A/B before any further
unverified behavioral redesign.

**Remaining large targets:** (a) Profile exclusive Fibonacci call/return
transitions before changing register liveness or GC root windows; the generic
fallback and budget ticks are mandatory. (b) Design a static realm-bootstrap
descriptor/atom/shape blueprint, but only with per-realm mutable identities,
fallible charged capacity planning, OOM failure atomicity and full descriptor
order equivalence. A33's separate realm diagnostic is about 0.08–0.10 ms,
while representative paired QuickJS setup is about 0.06–0.07 ms; those are
different measurement contexts and must not be subtracted as one experiment.
(c) Examine RegExp source/flags buffers, unique-pattern cache churn and
compiler scratch accounting after measuring the inline short form.

## Continued source pass: native callback frames and closure metadata — 2026-11-08

The existing `FrameEntry` specialization was limited to `Instr::Call` before this
pass. Native built-ins invoke ordinary JavaScript callbacks through
`Vm::call_value`, which still unconditionally selected the generic `push_frame`
path. Commit `0b905685` applies the *same* compiled-code frame classification
to these entry calls: plain strict/arrow frames and sloppy calls with object or
nullish receivers may use `push_simple_frame`, while primitive receiver boxing,
materialized `arguments`/rest/hidden registers, invalid code slots and other
function kinds retain the generic entry path. Class constructor rejection,
stack and frame bounds, fallible reservations, local initialization, GC
inhibition and exception unwinding are not bypassed. The class check and frame
classification now share one Code lookup.

The retained-closure path also had two measurable-in-source redundancies:

- Commit `0986ad9e` moves `Rc::clone(&child_code.name)` into the name-cache
  miss branch. Subsequent closures with the same code reuse the already rooted
  JS string without native `Rc` increment/decrement work.
- Commit `2d71ae2a` combines three child-Code metadata reads (parent-env need,
  function prototype category and function length) into one, preserving each
  category's exact realm prototype. The immutable name is cloned only when the
  per-code cache is missing. A missing child Code now fails before creating an
  orphaned function object; this difference affects only an internal corrupt
  code index, not a valid script.

New regressions exercise native Array callbacks with strict, sloppy, object
and primitive `this`, nested native-to-JS reentry, exception cleanup, class
call rejection, four function-prototype categories and independent captured
values. Eight source snippets passed under Node.js as an independent
JavaScript-result reference; **the Acro tests were not executed**. No Rust
toolchain was available in this environment; compilability, benchmark impact,
GC/OOM stress, full Test262 and peak RSS remain unverified. Expected reductions
are narrower frame setup for callbacks and fewer hot closure metadata/refcount
operations; no specific percentage or workload speedup is claimed. Full
balanced same-machine A/B measurements against the exact pre-pass SHA
`14149f4d` and final code SHA `2d71ae2a` are still required.

## Targeted implementation follow-up — 2026-11-08

**This section supersedes the earlier proposed-only status for the first three priorities below.** Existing PR #19 branch `acro-ecma/engine-2026-11` is still staged. This pass made concrete source-level changes, but **the Rust toolchain and reliable paired performance measurements are unavailable in the current environment**, so compilation, release throughput and full conformance have not been established.

### Implemented: fast ordinary closure calls

- `vm.rs::push_simple_frame` is a minimal setup path for a real `Kind::Closure` whose compiled Code does not need an `arguments` object, rest array, home object or new.target hidden register. It performs **the same max-frame/max-stack checks**, fallible reservation, argument window sizing, `undefined` local initialization and deferred frame push as `push_frame`. Caller tick, interrupt and GC safepoint remain in the existing `Call` dispatch.
- `bytecode.rs::FrameEntry` stores one compiled-code-local mode: `General`, `Plain` (strict or arrow; receiver unchanged), or `Sloppy` (object receiver unchanged; nullish receiver becomes global). `lib.rs::register` computes it once during code installation. Direct calls inspect the actual callee's Code and choose the fast path only with valid receiver semantics. A sloppy function called with a primitive receiver, or code needing implicit bindings, takes the original generic `push_frame`; constructors continue down `invoke`. Class constructors still throw when called without `new`.
- This avoids repeated tests for four option-register fields, some redundant Code lookups and conditional argument/rest/home/receiver setup on ordinary recursive calls; it **does not** eliminate register initialization, budget ticks, GC or function-kind guards. The Fibonacci speedup is therefore expected to be **bounded and nonmagical**. `tests/simple_frame_fastpath.rs` covers strict/sloppy/arrow and object receivers, arguments/rest fallback, recursion and exception unwind, retained closures and prohibited class calls.
- Extra field footprint is automatically included in the existing installed-Code `size_of::<Code>()` memory charge; do not treat a new code-layout field as free native memory.

### Implemented: packed Array native call bypass

- Actual `Kind::Native(Native::ArrayPush/ArrayPop)` callees in `Instr::Call` with **exact arity one or zero** now try `Vm::try_append_packed_array` / `Vm::try_pop_packed_array` directly. A single callee-kind heap read services **both** the ordinary closure and native candidates (no duplicated object-record lookup).
- The named-property lookup that produced the callee, argument evaluation, `tick`, `safepoint`, receiver `this`, and the helper's existing packed/length/prototype guards remain. Failed helper guards fall back to `invoke` and `Native::ArrayPush/Pop` with full generic observable semantics. Proxy/bound/replaced functions and arbitrary receiver objects cannot masquerade as these native functions.
- `default_packed_array` additionally rejects own *indexed named property descriptors*; this prevents fast native helpers from skipping accessors or nondefault index descriptors. The common root-shaped packed array does not run a property-key scan. Single-arg retrieval indexes the stack with `usize`, not `u16 + 1`, avoiding an integer overflow in extreme register windows.
- `tests/packed_native_calls.rs` covers 3,000 ordinary pushes, pops, method replacement, generic array-like receivers, nonwritable lengths, sparse holes, custom prototype setters, and indexed own accessors. This targets the observed `array_push_sum` deficit, not a general array representation rewrite.

### Implemented: compact one-slot lexical environment operations

- `Heap::clone_env` now checks arena capacity **before** invoking the fallible reserve/accounting helper and copies the frequent single-slot `for (let i=...)` environment with one `Value` push. It checks slot offsets against `u32` bounds and leaves distinct environment objects, parent relationships, slot caps, GC tracing, and allocation-error handling unchanged.
- `Heap::alloc_run` directly pushes a single initialized slot instead of calling generic `Vec::resize`. The `size > 1` path remains unchanged.
- Heap unit regressions cover 2,000 independent single-slot clones and multislots with original mutation after clone and exact arena-accounting equality. These are source-level operation and allocation reductions, **not** proof that the larger closure-memory footprint is solved.

### Still highest-value architecture after this pass

1. **True compact/capture-specific environment representation** (more than a `Vec` copy improvement): retained closures still create heap Env objects and per-closure named slot runs. Prove escape/lifetime aliasing, GC moving trace and OOM before any inline capture layout. The **~10ms** original closure workload gap remains the highest measured deficit.
2. **More efficient generic script call/return state**: the fast entry eliminates setup branching but not stack-register initialization, frame transitions and per-call safepoint/tick. A sufficiently verified frame layout could reduce overhead more, but avoid skipping initialization of observable `undefined` locals or weakening OOM/interrupt semantics. Original `fib_recursive` gap is **~5.7ms**.
3. **Per-realm bootstrap blueprint and early capacity planning**: fresh-runtime overhead remains dominated by creating standard objects, functions and properties. Do not share mutable JavaScript prototypes across realms or eagerly allocate uncharged native memory.
4. **Anchored short-pattern RegExp compiler**: optimize the cache-miss path for genuinely distinct simple patterns; do not enlarge the cache for the 1,000 unique-pattern workload.
5. **Prototype-guarded method call feedback**: the current native identity check is already safe; future call-site caches must be invalidated by property/prototype mutations and GC. Do not replace it with an unsound shape-only call cache.
6. **Avoid rewriting value representation, ropes or shape system** without a new workload demonstrating a regression; A32 already outperforms QuickJS-NG on property reads, constructors, one-shot closures and string concatenation.

### Required independent evidence

Use **exact base and head SHAs** on one machine, `--release` A/B randomized order, >=11 alternating samples, identical heap/time limits. Separate fresh-setup, parsing, compilation, execution, GC, and warm repeated execution. Run full pinned Test262, new `packed_native_calls` and `simple_frame_fastpath` integration tests, `cargo test -p acro-ecma --lib` (including lexical clone tests), existing closure, weak GC, native budget/OOM tests and browser embedding before any engine replacement. The structural CPU savings are credible, but workload gain and zero-regression remain unverified.

**Scope:** PR #19, `acro-ecma/engine-2026-11`; newest code after the removal of ineffective arithmetic quickening. Sources inspected at PR head include `vm.rs`, `bytecode.rs`, `compiler.rs`, `compiler/emit.rs`, `heap.rs`, `ops.rs`, `builtins.rs`, `regexp.rs`, `regexp_builtins.rs`, `string.rs` and `lib.rs`. The analysis is **not** a claim that every semantic path in the whole ECMAScript implementation has been proved correct.

## Evidence discipline and benchmark economics

The user-supplied `acro-a32.html` reports 179/179 selected parity passes; 170 differential cases, nine workloads, 11 samples per differential/workload, 256 MiB engine heap limit, **no Test262 corpus**. The HTML does not uniquely identify the exact post-edit source commit; numbers are a **baseline**, not proof of a change's effect. The selected tests do not establish full engine replacement conformance, native peak-RSS safety, or browser correctness. Fresh-runtime timing includes creation and compilation; workload throughput is dominated by dispatch. The heap columns are distinct accounting models, not comparable RSS.

| A32 workload | Acro ms | QuickJS-NG ms | QJS/Acro | Acro - QJS ms | Architectural interpretation |
| --- | ---: | ---: | ---: | ---: | --- |
| fib_recursive, fib(25) | 15.556 | 9.878 | 0.64 | +5.678 | Script call/return, frame setup, safepoints and repeated register traffic |
| closures, 100k captured callbacks + invocations | 45.932 | 36.025 | 0.78 | +9.907 | Environment cloning + retained function allocations + calls |
| array_push_sum, 300k pushes and dense reads | 30.479 | 27.703 | 0.91 | +2.776 | Dynamic method lookup, native call path, indexed reads, capacity checks |
| regexp_churn, 1k distinct anchored patterns | 1.370 | 1.015 | 0.74 | +0.355 | Mostly cache misses, UTF-16 copying, pattern compilation and object setup |
| loop_arithmetic, 3M iterations | 113.681 | 112.487 | 0.99 | +1.194 | Already near parity; opcode arithmetic overhaul is NOT the first investment |
| property_access, 1M iterations | 60.787 | 68.507 | 1.13 | -7.720 | Existing monomorphic ICs and shared shapes are effective |
| constructor_objects, 300k | 80.668 | 89.456 | 1.11 | -8.788 | Existing object shape/call/constructor fast paths already competitive |
| closure_one_shot, 100k | 16.283 | 18.106 | 1.11 | -1.823 | Existing ephemeral closure behavior is good; avoid collateral regression |
| string_build, 20k appends | 1.193 | 2.050 | 1.72 | -0.857 | Current rope/concatenation design is an advantage |

The median across the 170 rounded A32 short-case ratios is about **0.82×**, with 164 below 1. More diagnostic: the median A32 *paired per-case setup* is **Acro 0.101 ms** versus **QuickJS 0.083 ms**, a gap near **18 microseconds per fresh realm**. The median separately instrumented Acro realm/bootstrap phase is about **0.098 ms**; parse about **0.0067 ms**, compilation **0.00285 ms**, dispatch **0.0016 ms** for these short cases. Do not compare phase clocks to paired case medians as if they were from the same sample: phase profiling runs separately. The independently reported 0.098-ms bootstrap accounts for most of Acro's startup budget.

**Quantified call opportunity:** fib(25) enters fib **242,785 times** (including leaves). At A32 durations this is about 64.1 ns/call for the entire Acro workload versus 40.7 ns/call for QuickJS, **not** just the call-entry routine. A hypothetical 10 ns reduction in Acro *amortized work per invocation* would save approximately 2.43 ms, subject to code-size/cache effects; this is an arithmetic sensitivity analysis, not a speedup claim.

## High-value changes, ranked by actual exposed deficit

### P0 — Script-call fast frame tier and return transitions (largest compute-only opportunity)

**Confirmed current work:** In `vm.rs`, `Instr::Call/CallUndefined/New` executes `save_pc!`, `tick`, `safepoint`, callee lookup and `Kind::Closure` classification on each call. A direct closure already avoids generic proxy/bound/native `invoke`, but still invokes `push_frame`: reads Code metadata; checks stack limits; checks Vec reservation; resizes/initializes local registers; considers arguments/rest/home/new.target; checks sloppy `this`; pushes the frame. Each return copies frame metadata and reloads top state. These are especially costly at >240k fib calls.

**Architecture to implement:** a *verified fast-entry template* for ordinary closures with no arguments object, no rest, no home and no special constructor/generator/async requirements; preserve the original slow frame entry as fallback. The template contains prevalidated register bounds, callee code index, frame size, parameter count, `this` conversion mode and flags. Fuse call classification with ordinary frame preparation when the receiver is an actual `Kind::Closure`. Do not key solely by function-object **shape**: distinct same-shaped closures may have different Code, environments or class-constructor behavior. Preserve per-call budget tick, cancellation, GC roots, max-depth, argument count, mutable closure values and `this` semantics. Consider hot/cold frame-field layout only after validating frame size and GC handles.

**Acceptance:** recursion, sloppy/strict `this`, arrows, named recursion, deopt to Proxy/bound/native/class, reentrant accessors, call stack OOM and frame unwind tests; no partial frame push after OOM; sustained reduction in *execution-only* fib latency with no constructor or one-shot closure regression.

### P0 — Per-iteration closure/environment allocation layout

**Confirmed current work:** `Instr::Closure` calls a safepoint, allocates a heap object, initializes `length`/`name` storage and roots its environment. `CloneEnv` copies the environment: `Heap::clone_env` allocates an object and a slot-run copy. In the `closures` workload this occurs ~100k times for distinct captured `let i` bindings, followed by 100k closure calls.

**Architecture to implement:** capture-size-specific allocations and an allocator/compaction scheme for the dominant 1-slot environment and 2-property function-object cases. Reuse canonical function shapes and names (already present). Reduce allocation book-keeping and obsolete slab runs, not live identity. Optionally use compiler-proven by-value captured binding storage **only** when writes, aliasing, eval/with and cross-invocation reads have been exhaustively excluded. An escaped closure must keep its own environment and exact iteration value. Do not simply reuse the same binding object across loop iterations; that would break JavaScript.

**Acceptance:** 100k retained closures + post-GC reachability, per-iteration `let` distinctness, mutation visibility, WeakRef and GC compaction, OOM-at-each-allocation tests; lower time and peak native/managed memory, without harming `closure_one_shot`.

### P1 — Builtin-call specialization for packed array push (and, secondarily, dense reads)

**Confirmed current work:** `a.push(i)` goes through named method lookup, generic `Call`/native invocation, then `Native::ArrayPush` and `Vm::try_append_packed_array`. The packed append is already optimized and prototype guarded; its *dispatch and call scaffolding* remains. Dense indexed reads already have direct `GetKeyed` fast paths, so duplicating dense-array code without reducing a call is weak.

**Architecture to implement:** a call-site intrinsic for the *current, identity-verified* native `Array.prototype.push` with one value, and stable receiver/prototype/length invariants. Guard callee identity every time it could be observable, including when the property or prototype is replaced. Preserve calls to an extracted/borrowed push, Proxy/accessors, non-writable length, non-extensible arrays, holes and inherited indexed setters via generic fallback. Reuse `try_append_packed_array`, not a separate unchecked `length++` implementation.

**Acceptance:** 300k push/sum improvement without extra per-element heap allocations, plus tests for monkey-patched push, custom/proxied prototypes, length descriptors, sparse arrays, wrong receiver, exceptions and GC.

### P1 — Declarative realm/bootstrap blueprint (largest cold-start opportunity)

**Confirmed current work:** every `Runtime::new` calls `builtins::create_realm`. The builder allocates all built-in native-function objects, installs numerous properties using atom and shape transitions, then gives each function `length` and `name`. Shared native shapes and a 16-entry name cache exist, but the realm is still built procedurally on every fresh runtime. The A32 median setup difference (~18 microseconds) matters to most short scripts.

**Architecture to implement:** immutable **bootstrap descriptors** generated at build time (native IDs, atom IDs, final property shapes/attributes, builtin initializers and lengths), with fallible bulk reservation of the object/slot/shape/atom arenas and per-realm instantiation. Separate static *metadata* from *live JavaScript objects*: each Realm must receive its own distinct mutable Object, Function, prototype and constructor objects; no cross-realm identity sharing. Treat memory charges, deterministic OOM, descriptor order, getter/setter identities and GC roots as release invariants. Do **not** lazily omit standard globals unless an observability-equivalent initialization protocol is demonstrated.

**Acceptance:** realm-visible descriptors/identities/prototypes, Object.keys/reflection, method overwrites and separate realms, OOM after every construction stage, and a lower paired fresh-runtime setup median while preserving persistent-runtime throughput.

### P1/P2 — RegExp construction and short-pattern compilation

**Confirmed current work:** `regexp_builtins::create` coerces patterns and flags, copies them into UTF-16 `Vec<u16>`, hashes/caches compiled patterns, compiles every miss, allocates RegExp instances and sets `lastIndex`. The 1000-workload patterns are intentionally different (`^r0$`, `^r1$`, ...); the cache will not eliminate misses. `regexp.rs` already has an anchored-ASCII recognition path. A blanket cache enlargement would likely cost memory without improving this benchmark.

**Architecture to implement:** use a compact specialized compiled form for provably simple anchored ASCII literals, with a direct matcher; avoid constructing a general `Node::Seq` tree and avoid repeat conversion/copy of already-canonical flat text where semantics permit. Flag processing and Unicode/lone-surrogate behavior still need strict equivalence. Split costs of string creation, UTF-16 conversion, hash lookup, compile and execution before extending the generic matcher.

**Acceptance:** distinct patterns and repeated patterns separately; unchanged `lastIndex`, flags, captures, Unicode modes, stateful /g/y semantics, interrupt budget, OOM charges and GC reclamation.

### P2 — Truly useful superinstructions and *real* adaptive quickening

**Definite defect corrected in this audit:** `LdarArith`, `LdarArithNumber` and `LdarArithGeneric` all matched the **same handler** and executed the same number guards, arithmetic and fallback. Their only distinct behavior was rewriting a `Cell<Instr>` with the next label: **no actual specialized CPU path**. This is marker churn, not useful quickening. Removed both redundant variants, their writes and the now-unnecessary mutable `Code.instrs` representation; restored `Box<[Instr]>`. This does not remove the valuable `Ldar + arithmetic` superinstruction, which still saves a dispatch.

**Already useful:** PC-preserving fused `Ldar+Star`, `LdaSmi/Const/Undefined+Star`, and `Ldar+(Add/Sub/Mul/Div)`. Every second opcode remains in the stream as a jump/handler target; ordinary entry skips it. The compiler fusion scan costs O(instruction count), no additional metadata. Avoid unguided opcode proliferation: more variants enlarge VM I-cache and compilation without a guaranteed hit frequency.

**Architecture for *genuine* quickening:** compiler-validated feedback for a small number of hot, frequently executed sites, where specialized code demonstrably omits work: monomorphic builtin-call sites, fixed-layout local/frame moves, or prototype-guarded indexed operations. Each variant must retain a type/identity guard and explicit fallback. Measure counts of eligible fused pairs *at compilation*, run-time hits, deopts, and amortized dispatches/op. Keep bytecode PCs, exception-handler ownership, GC, native work ticks, cancellation and OOM limits stable. Never fake a win by replacing the same handler with a renamed opcode.

### P2 — Scope analysis/compiler allocation optimization for large frameworks

Existing compiler has preindexed large lexical scopes, single-pass hidden-binding analysis and template compilation. A32's median cold short-case compile phase (~2.85 microseconds) is much smaller than realm construction. Full React/Vue/Angular bundles can differ radically: profile AST parse and nested capture analysis on representative *large* modules, then consider linear-time preindexed name/scope tables and preallocated code buffers. Do not perturb hot object construction to optimize cold compilation prematurely. Code registration, template sites and closure parent-env flags must remain GC and error atomic.

### P3 — Shapes, ICs, arrays, strings and Value storage: protect demonstrated wins

- **Hidden classes:** `Heap::shape_lookup` walks ancestor shapes, but transitions use a keyed map after the first branch and ordinary objects switch to dictionaries after 64 named properties. A 64-bound miss is not an unbounded framework-size algorithmic pathology. Shared shapes/monomorphic named property caches are productive; avoid replacing them wholesale.
- **Prototype IC correctness:** the cached-add guard already excludes non-extensible objects and changed/custom prototype chains to preserve inherited setters/read-only data and Proxy traps. Future guarded *polymorphic* caches require holder identity + shape + prototype-chain mutation epoch and safe invalidation, not just receiver shape.
- **Elements:** a packed run can now extend in place when it owns the end of the element arena; holes and prototype fallback are implemented. Avoid unguarded “all arrays packed” assumptions or uncharged element representations.
- **Strings:** the current rope-like concatenation is significantly faster in A32; do not eager-flatten or replace `JsStr` representation based on an unrelated benchmark.
- **Values:** 8-byte NaN-boxing/32-bit handles are already effective; no evidence supports rewriting the tagged representation, switching to 16-byte enum Values or adopting unsafe tagged pointers. The Rust crate explicitly forbids unsafe code.
- **Compiled-code ownership:** immutable `Rc<Code>`, per-code constant GC roots, and bounded per-site IC arrays are appropriate. Any future adaptive instruction mutation must again justify its code-size, memory, deopt and GC contracts; `Cell` by itself confers no speedup.
- **GC:** moving collection and weak processing have tests, but native scratch, compiler buffers and RSS are not all charged under the single heap limit. New hot caches must be capacity-bounded, fallible, accounted and GC-remappable. A performance win that adds unbounded native memory is unacceptable.

## Execution order: one invariant per isolated commit

1. **Already done in this audit:** remove fake fused arithmetic quickening and restore immutable instructions. It is a reduction of repeated writes, redundant states and mutable code, not a claimed measured speedup.
2. Implement fast script-call entry for simplest closures, guarded by actual Code and `Kind::Closure`. Prove no semantic change to `this`, arity, arguments/rest, class, proxy, native, OOM or interrupts. Compare fib and closure workloads, guard constructor/property regressions.
3. Improve retained one-slot closure/environment allocation in a separate commit; test cloned lexical binding identity, GC and peak memory.
4. Add identity/prototype-guarded intrinsic for one-arg Array.push; preserve the generic fallback. Guard array and prototype descriptor tests.
5. Prototype bootstrap blueprint with per-realm object identity and failure-atomic bulk initialization; compare fresh-runtime median and memory.
6. Specialized, charged anchored ASCII RegExp compilation for genuinely distinct patterns; do not mistake cache hits for compile speed.
7. Expand quickening/superinstructions **only** where static dispatch count and observable fallback invariants show a benefit, and where instruction-frequency or paired workload results support it.

### Nonnegotiable gates

- Syntax/format/compiler: `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`.
- Unit/integration: `cargo test -p acro-ecma --lib`, `cargo test -p acro-ecma --test quickening_superinstructions`, existing `weak_gc`, `closure_environment_retention`, `regexp_cache_reuse`, parity benchmark example.
- Independent execution timing: paired same-host, same-release A/B runs at **specific commit SHAs**; compare per-phase **parse, compile, startup, dispatch, GC** and warm evaluation; record medians/spread; no claims of speedup from unpaired runs.
- Stability: Test262 full pinned revision, browser/integration, throw/side-effect ordering, Proxy, Unicode, OOM/failure atomicity, memory charge and process peak RSS. No default engine switch until release gates pass.

**This document is a source-grounded priority decision, not a promise or claim that all proposed architecture has already been implemented.** The cloud environment for this pass has no Rust toolchain; new source edits are GitHub-readback verified but remain uncompiled. Correctness and runtime speedups are not asserted without execution.


## Continuation after the initial audit — source changes on 2026-11-08

The branch subsequently gained guarded ordinary \`FrameEntry\`/simple-frame calls, guarded one-arg native \`ArrayPush\` and zero-arg \`ArrayPop\`, plus one-slot per-iteration environment clone specialization. They are *already present* in current \`vm.rs\`, \`bytecode.rs\` and \`heap.rs\`; do not implement duplicate tiers.

This continuation found and corrected additional definite hot-path waste:

1. Short unique \`^ASCII$\` RegExp programs with neither ignore-case nor multiline now retain one compact ASCII byte buffer rather than a \`Node::Seq\` allocation containing full AST \`Node\` records for every character. The matcher keeps exactly the earlier direct-check, capture and budget behavior. \`/i\` and \`/m\` use the old AST path, and denied scratch allocation falls back to the previous compiler route rather than inventing a SyntaxError. Compiled native payload accounting charges the byte buffer capacity. Source: \`regexp.rs\`.
2. The function \`length\`/\`name\` two-slot initialization path now checks charged arena capacity before invoking its reservation-and-memory-accounting helper. The common retained closure workload performs this allocation 100,000 times; existing capacity requires no new reservation or charge. Source: \`heap.rs\`.
3. Guarded Array \`push\` uses the low-level dense storage primitive instead of \`set_element\`, which includes unnecessary mapped-Arguments bookkeeping. The guard proves the receiver is a real Array, not an Arguments object; sparse growth and budget checks are unchanged. Source: \`vm.rs\` and \`heap.rs\`.
4. The cached standard closure layout is verified when first constructed; shared shapes never mutate or disappear. Repeating the 2-node shape ancestry walk for every subsequent closure was redundant. It is retained as a debug assertion and per-object type/shape/capacity guards remain. Source: \`heap.rs\`.

These changes are credible improvements in allocations, branch work and retained native payload; they are **not measured** post-change and have not been compiled or executed by this cloud environment.

**Evidence correction:** The original A32 HTML was re-read directly. Earlier versions of this document used some workload values differing by ~0.1 ms from that file. The table above has been corrected to the exact A32 workload median values and rounded QJS/Acro ratios. For the next optimization decision, the throughput ranking remains calls, retained closures, packed array methods, and RegExp churn, with realm bootstrap dominating tiny fresh-runtime cases. Do not claim parity based on 179 selected cases or claim source fixes cause the A32 timings.
