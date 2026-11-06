# Acro ECMA engine handover

This file holds the handover sections for the Acrolium ECMAScript engine (`crates/acro-ecma`). They were
extracted, unchanged, from lines 3 to 541 of `docs/agents/NEXT_AGENT_PLAN.md` on the source branch
`claude/acro-ecma-engine-2026-11-03` at commit `2d0bae6d`, the last commit of that branch that touched
the file. `main` has its own `docs/agents/NEXT_AGENT_PLAN.md`, which is unrelated, so the engine's
sections live in this separate file.

Read this with three things in mind:

- Branch names, the "not pushed, no PR" statements, and the PR/CI constraints describe the source
  branch at the time they were written. This pull request is the authorised push and PR for the
  engine; the source branch is preserved unchanged.
- The "Current handover" section is the most recent. Its measured numbers were taken on the source
  branch and may differ from the numbers in the pull request description, which were re-measured on
  the pull request branch.
- The sections name commits by hash. Those hashes are from the source branch. This pull request
  replays the engine commits, so the hashes differ on this branch; the commit messages are the same
  except where the pull request description says otherwise.

## PR #19 RegExp and TypedArray conformance follow-up — 2026-11-07

The reported Test262 gaps motivated a further pass on the existing
`acro-ecma/engine-2026-11` PR branch. The counts (RegExp 289, TypedArray 68,
TypedArrayConstructors 32, Function 7) were supplied by the user and have **not**
been remeasured in this environment. Current sources already implement RegExp
symbol protocols, `RegExp.escape`, modifier groups, Unicode property escapes,
and the `v` flag; this pass targeted observable bugs in those implementations.

**Focused commits pushed (in order):**

1. `0365fdf` — `get_method` for `String.prototype.match`, `replace`,
   `split`, `search`, and `matchAll` now performs [[Get]] on non-nullish
   *primitive* patterns. A primitive's prototype can provide an own symbol
   method, and GetMethod must see it.
2. `29aaf1e` — `TypedArray.from` rejects present, non-callable
   `Symbol.iterator`, uses the result of one observable property read
   instead of looking it up twice, and rejects custom constructors returning
   typed arrays shorter than the requested length. `TypedArray.of` applies
   the same short-target check.
3. `65c90b4` — typed-array concrete constructors apply the same
   GetMethod/one-read rules and use fallible growth for collected iterator
   values. Typed-array buffer length/offset multiplication and addition
   are checked before comparing with the buffer size.
4. `01b53a2` — `TypedArray.prototype.set` streams each source Get,
   conversion and target write for array-like sources, instead of gathering
   all source values first. Keep a full temporary snapshot **only** when
   the source is another typed array, because two views may overlap.
5. `266da50` — `RegExp.escape` emits UTF-16 escape sequences directly,
   avoiding a temporary Rust `String` per escaped code point. No escape
   classes or textual outputs were intentionally changed.

**Validation evidence:** Added Rust integration tests covering primitive
`@@match`/`@@replace`/`@@split`/`@@search`/`@@matchAll` dispatch,
typed-array iterator getter call counts and noncallable iterators, custom
undersized `from`/`of` constructors, typed-array constructor overflow,
array-like `set` getters observing earlier writes, overlapping views, and
long `RegExp.escape` inputs. The JavaScript expectations were checked in
Node 24. `RegExp.escape` classification/output was cross-checked against
Node for all 65,536 individual UTF-16 code units and selected supplementary
pairs, with no differences in that comparison. This is *not* evidence that
Acro compiled or passed its new Rust tests.

**Environment limitations:** `cargo`, `rustc` and `rustfmt` were not
available; no Acro test suite, Test262 run, QuickJS-NG differential sweep,
performance benchmark or RSS profile was executed. GitHub branch writes were
checked before and after pushes. This is a bounded static/conformance pass,
not an assertion that any category's gap count is now zero.

**Next local-agent plan (continuous, focused commits, no new PR):**

1. First compile and validate this branch: `cargo fmt --all -- --check`,
   `cargo test -p acro-ecma`, `cargo clippy -p acro-ecma --all-targets
   -- -D warnings`, then existing differential and Test262 harnesses.
   Repair *all* resulting failures before treating any change as verified.
2. Rerun the pinned Test262 categories exactly as originally counted; save a
   machine-readable pass/fail inventory and classify test failures by root
   cause, avoiding double-counting shared harness failures or spec/oracle
   mismatches. Preserve the four typed-array outcomes that appear correct
   under the spec even when the oracle differs, until independently verified.
3. Prioritize the 127 reported RegExp generic-receiver protocol gaps:
   descriptor getter/call order, overrides of `exec`, `flags`, `lastIndex`,
   constructor/species, proxy traps, throwing getters, zero-length matches,
   replacement callbacks, and iterator closing. Differential-test the five
   symbol methods on both real regexes and spoofed ordinary receivers.
4. Group the 70 modifier-syntax failures by parser stage (`(?ims-ims:...)`,
   lexical restrictions, nested groups, Unicode modes and flag scope).
   Audit v-mode property-of-strings (46 failures) against Unicode data,
   `\q` strings, intersections/subtractions, case-folding and negated sets.
   Do not invent partial Unicode tables or silently approximate regex results.
5. Benchmark and profile `RegExp.escape`, long global matches and replace,
   typed-array `from`/`of` and `set` with side-effecting sources and
   overlapping views. Verify OOM/interrupt paths, live heap accounting,
   callbacks that detach or resize buffers, species constructors, and GC
   forwarding. Compare performance and peak RSS to `4c78af0` as baseline.
6. Inspect the remaining typed-array prototype/constructor and Function
   failures separately. Correct spec differences, not merely differences
   against QuickJS-NG. Make one focused verified commit per concern and
   update this handover with the actual unresolved findings.

## PR #19 memory review: nested closures, object/class initialization — 2026-11-06

This follow-up stays on `acro-ecma/engine-2026-11` (the existing PR #19) and
targets allocation/retention in React/Vue/Angular-like closure and class patterns.
The source was reviewed in multiple passes. No new PR was created.

**Focused commits pushed:**

1. `17ce292` — property shape transitions now encode `(Atom, attributes)`
   instead of only the atom. Descriptor bits travel with each shared shape
   node, including through `own_property`, `own_named`, and one-object-only
   dictionary conversion. Previously *every* closure's own configurable-only
   `length` and `name`, plus class methods, private fields, and non-default
   descriptors, forced a private `Dict` allocation. The hot path now shares
   immutable descriptor layouts and materializes a private dictionary only
   for descriptor mutation, deletion, or the 64-property threshold. Shape
   transitions with the same name but different descriptor bits stay distinct.
2. `c033495` — reserve dense slots once for fixed-size array literals and
   `Array(...values)`. Avoid repeated copy-on-growth slab runs while building
   arrays and reduce the unused capacity of small initial arrays. The common
   capacity helper bounds arena offsets before allocating; element index
   increment is checked.
3. `1ccc882` — preallocate dense slots in `arguments` and rest-parameter
   arrays. Their call-entry size is known, so growing 4/8/16/... during
   argument copying was avoidable. Convert/count-check once, then use the
   checked range.
4. `d54bd8b` — for large class declarations only, index private names after
   eight distinct names; keep the no-index common case. This removes
   quadratic duplicate-name lookup during compilation of generated classes.
5. This handover/test commit — pin transition-map accounting and add
   descriptor/method property tests. JS oracle outputs were checked in Node.

**Static checks and evidence:** traced `Heap::add_property_with`,
`shape_transition`, `convert_to_dictionary`, `own_property`, `own_named`,
`set_attributes`, the named write inline cache (which populates only after
checking writable/accessor flags), `Instr::Closure`, `Instr::CreateArray`,
`Native::ArrayCtor`, `create_arguments`, `push_frame`, and class emission.
Added heap-level tests for shared descriptor shapes, per-object reconfiguration,
different descriptor flags for the same key, exact array reservation, and
transition-table allocation prediction. Added language tests for nested class
captures, dozens of public/private fields, private-name collision, long
rest/arguments arrays, dense holes, method attributes, and closure descriptor
independence. The JavaScript expected outputs were verified with Node.

**Unverified here:** no `cargo`/`rustc`/`rustfmt` binary was present; the
new Rust tests and all existing suites were **not run**, and no Acro-ECMA vs
QuickJS-NG speed/RSS measurements were taken. GitHub showed no workflow runs
on the commits checked. These changes are promising, not proven production
ready; fix formatting/compile/test failures before measuring performance.

**Next local-agent plan (do all feasible phases continuously; one concern per
commit, no new PR):**

1. Check out this PR branch and run `cargo fmt --all -- --check`,
   `cargo test -p acro-ecma`, `cargo clippy -p acro-ecma --all-targets
   -- -D warnings`, the available Test262 subset, and integration tests.
   First fix any syntax, type, borrow-check, accounting, or semantic failures.
2. Differential-test `Object.getOwnPropertyDescriptor`, `Reflect.ownKeys`,
   `Object.freeze/seal`, `Object.defineProperty`, delete, method/private
   descriptor flags, symbol names, prototype modifications, strict writes and
   inline-cache reuse, before/after GC and at 63/64/65 properties.
   Explicitly prove dictionary conversion preserves descriptor flags and
   cached writes never bypass non-writable or accessor properties.
3. With fixed heap sizes and low-noise pinning, compare against pre-review
   `7914c63`: 100k retained closures, 1/2/10/24/64 field instances,
   re-instantiated classes, deep closures and shadowed lexical bindings,
   small/large array literals, rest and `arguments` calls. Record heap used,
   object/dictionary/shape counts, collections, peak RSS, throughput and p95.
   Reject regressions in normal small-object, array-push and direct-call cases.
4. Evaluate architecture gaps with profiling and differential coverage:
   shapes are currently monotonic and are not GC-pruned, and atom/private-name
   interning also retains names indefinitely; repeated dynamically generated
   classes can therefore accumulate metadata. Named closure `name` strings
   are still allocated per instance. Capture analysis is conservative per
   identifier rather than precise per binding, which can over-allocate
   environments when nested scopes shadow names. Retained environments need
   generational/incremental collection and allocation pacing under live heaps.
   Optimize only after rooting, cache invalidation, GC forwarding and limit
   accounting are established; do not introduce silent semantics changes.
5. Complete full QuickJS-NG substitution gates: Test262 coverage, modules,
   host API/ABI, interrupts, memory bounds, security hardening, embedding
   integration, long-running GC/finalization tests and production benchmarks.
   This review does not claim those gaps closed. Preserve unrelated branch
   changes, push focused commits, and leave the next handover describing
   why work stopped.

## PR #19 deep-chain and closure-construction review — 2026-11-06

This review follows the nested-scope/function-call pass below. Seven focused
source/test commits were pushed on the same PR branch; no new PR was created:

1. `21ec9b8` — make `Vm::is_constructor` and `Vm::is_callable` iterative
   over proxy/bound wrappers. A VM unit test constructs 2,048 proxy wrappers
   followed by 512 bound-function wrappers without native recursion.
2. `ba8bbd6` — flatten deeply nested bound *calls* in one argument pass.
   The innermost bound function's `this` wins; older bound arguments precede
   newer ones and call-site arguments. Keep the common one-bind path lean.
3. `8008380` — flatten deeply nested bound *constructors*, preserving each
   ECMA-262 `new.target` substitution and user-supplied `Reflect.construct`
   targets. Avoid N recursive constructor frames and repeated stack copies.
4. `df11c70` — share a single rooted empty-string value as the `name` of
   anonymous closures, avoiding one heap-string allocation per closure.
   Make the fixed-string root cache's Vec growth fallible.
5. `f191713` — iterate through transparent proxy `apply` and `construct`
   chains, preserving trap lookup, revocation and `new.target` behavior.
6. `a5134a3` — iterate through transparent proxy `get` chains, including
   `new.target.prototype` reads on ordinary `new` of deeply proxied constructors.
7. `42a57b8` — add tests for trap lookup order, fixed-property invariants,
   and revocation through transparent wrappers.

**Checks performed:** static source review, JavaScript expected-output checks
under Node for representative bind/proxy/function-name scenarios, and GitHub
commit/ref checks. The Rust toolchain and pinned Test262 corpus are absent
here: tests were *added but not run* and no performance/RSS measurements were
made. The real engine and QuickJS-NG results must be measured locally.

**Next agent plan (continue automatically, one verified concern per commit):**

1. Verify this exact PR head and run `cargo fmt -p acro-ecma -- --check`,
   `cargo test -p acro-ecma`, and
   `cargo clippy -p acro-ecma --all-targets -- -D warnings`.
   Repair any compile, borrow-check, formatting, lint or regression failure in
   a focused commit before proceeding; do not infer passing tests from source.
2. Differential-test 1, 2, 10, 100, 512, and 2,048 layers of bound functions,
   proxies, and mixed wrappers. Cover argument order, `this`, `new.target`,
   `Reflect.construct`, class extension, revoked proxies, getters with side
   effects, trap exceptions and non-configurable-property invariants.
   Test under low stack, frame, heap and tick budgets; check recovery after
   caught and uncaught errors and GC forwarding during nested callbacks.
3. Benchmark representative framework patterns against the pre-review head
   `8ac4ce9`: higher-order callbacks, 100k closures, nested component-style
   factories, repeated bound method invocations, construction through proxies,
   and shallow/deep wrapper calls. Record throughput, allocation counts,
   collections, peak RSS and p95/p99; report any regression in common one-bind
   and one-proxy cases before considering further changes.
4. Investigate the remaining property operations on transparent proxy chains
   (`set`, `has`, `getPrototypeOf`, `ownKeys`, etc.). Some still recurse;
   only refactor with invariant/trap-order differential coverage. Deep chains
   with actual user traps still require bounded native re-entry.
5. Examine **closure allocation architecture**: `Heap::add_property_with`
   forces dictionary mode for non-default attributes, including function own
   `length` and `name`, so each closure pays for dictionary metadata.
   Captured lexical environments also retain whole scopes, not individual
   captured variables. Shared shape attribute descriptors or virtual own
   function properties and selective captures may help materially, but these
   are architectural changes requiring Test262, GC, mutation/descriptors,
   memory and benchmark evidence before any implementation.
6. Continue full QuickJS-NG parity, host integration and switching gates from
   below. Preserve external changes; do not create another PR or add hosted
   CI without explicit authorization. Leave a new handover when stopping.

**Why this review stopped:** all statically bounded chain/call fixes identified
in this pass were pushed. The remaining class of high-impact changes affects
property descriptors, capture representation and collector roots, which cannot
be established safe without compiler/runtime and conformance validation.

## PR #19 nested-scope and function-call review — 2026-11-06

Six further focused commits on the existing PR branch after `51b2774`:

1. `1ec238b` — the dispatcher's same-code frame transitions reuse their existing
   `Rc<Code>` rather than cloning/dropping it on every recursive call and return.
   Frames root active code indices; tests cover self-recursion, mutual recursion
   and nested lexical captures.
2. `22ec458` — construct rest parameter arrays directly from the live VM stack,
   removing the temporary native Vec and second copy; meter proportional work.
   Tests combine nested closure capture, rest and `arguments`.
3. `f6e6cf6` — fix fresh lexical bindings in `for...of` and `for...in`
   iterations. Clone captured loop environments at continue/iteration transitions,
   reset captured bindings and destructuring TDZ slots, and keep errors in the
   loop's iterator-close region. This closes a definite JavaScript semantic bug
   against ECMA-262 §14.7.5.7 ForIn/OfBodyEvaluation, which creates a distinct
   lexical environment on every lexical-binding iteration.
4. `29a7254` — charge call ticks and run GC safepoints on `CallArray` and
   `NewArray`, matching ordinary calls and preventing recursive spread calls
   from avoiding the intended call-site budget.
5. `162dec7` — use fallible temporary reservations for native call spill
   arguments and bound/proxy/native constructor argument copies.
6. `2faefd7` — test more-than-eight-argument native, bound and proxy windows.

**Verification:** Static source review and GitHub read-back of all five affected
source/test files succeeded; JavaScript expected results for for-in/of closure
captures, destructuring TDZ and constructor arguments were checked with Node.
**The Rust code has not been compiled, formatted or exercised in this environment.**
A GitHub ref-update service error required REST file updates for the last two
commits; the final branch ref and file contents were independently verified.

**Next local agent — continuous task, one focused commit per verified issue:**

1. Check out the branch and run `cargo fmt -p acro-ecma -- --check`,
   `cargo test -p acro-ecma`, and
   `cargo clippy -p acro-ecma --all-targets -- -D warnings`.
   Fix compilation, formatting or tests before benchmarking; do not treat the
   added tests as passing merely because they were committed.
2. Differential-test the precise `for...of`, `for...in`, and
   `for await...of` lexical environment behavior: per-iteration closure capture,
   nested shadowing, destructuring defaults/TDZ, labeled continue, break, early
   return, iterator-close exceptions and generator suspension. Also stress-test
   extremely deep nested function calls and exception unwinding.
3. Benchmark `fib_recursive`, mutual recursion, nested lexical access,
   rest-argument calls and spread calls against `51b2774` with an unloaded
   machine. Report run-to-run spread, peak RSS and allocations. Fresh lexical
   environments necessarily cost allocations where previously the engine was
   incorrect; no conformance shortcuts are permitted to recover speed.
4. Inspect `is_constructor` and `construct_with_target` for deep bound/proxy
   recursion and stack-depth control. Their native recursion remains a possible
   stack-exhaustion risk; an iterative or bounded solution needs executable
   compatibility tests before acceptance. The copying collector still retains
   broad environments rather than individual captures.
5. Complete Test262 and production host-switch gates from the sections below.
   Do not create a new PR or enable hosted CI without user authorization.

**Why this cycle stopped:** five bounded code improvements plus a separate
regression-test commit were pushed and read back. Further compiler/constructor
architecture changes cannot be shown safe using static inspection alone, and
this environment has no Rust compiler or pinned Test262 corpus to validate them.

## PR #19 final static sweep addendum — 2026-11-06

After the ten engine commits listed below, two more focused commits were pushed:

- `fc5b3b5` — make FinalizationRegistry.register atomic under heap exhaustion by
  rolling back any incomplete private triple. Precharge unregister's native work
  before compacting, and recover trailing partial triples left by older failures.
- `4220801` — propagate native temporary Vec allocation failures from
  AggregateError iterable collection as VM out-of-memory, with a regression test
  for collecting 256 items in order.

These are also **static-only fixes**; the reviewer could not run cargo or
fault-injection tests. The next agent should in particular inject allocation
failure between the first, second and third registry cell writes and verify that
retry/unregister preserves record alignment. Under a tiny VM tick budget,
verify that a failed unregister does not alter the cell array; then retry with
sufficient budget. Test AggregateError's iterable completion, exceptions,
large collections, and allocation failure. Retain the conformance, benchmark,
32-bit compile and host-switch gates below. This addendum brings the review to
**twelve focused engine commits** after `05a4d66`.

## PR #19 follow-up review — 2026-11-06, after ten additional focused commits

This section supersedes the PR #19 review handover below. The goal remains **complete
QuickJS-NG substitution**, but `acro-script`/host integration and the switching gates are
not ready. The review inspected all 60 changed first-party files, the workspace manifest,
critical engine execution paths, and selected unchanged integration descriptions. The 467
vendored files were not re-audited individually. The reviewer environment has **no Rust
compiler or cargo**, so all results below are **static, not executable verification**.

Additional commits since `05a4d66` (already pushed in order to `acro-ecma/engine-2026-11`):

1. `935d14d` — keep the script completion rooted while queued Promise jobs run.
2. `3980667` — return an OOM error, not a silently empty string, when flattening a
   returned rope exceeds the heap limit.
3. `8e7d118` — preserve top-level BigInt completion type and decimal value.
4. `28dadf6` — meter RegExp matching work and bound catastrophic backtracking. The
   explicit 16M-work limit is a robustness guard, not a claim of spec parity.
5. `6d2b50f` — use u64 safe-integer length checks to avoid 32-bit usize literals
   and unchecked additions in Array operations.
6. `dfcfc83` — directly test GC forwarding of pending completions; fix the earlier
   test's false assumption that collection occurs within native callbacks.
7. `a797bca` — make temporary buffer reservations fallible in VM array copying,
   BigInt decoding, iterator helpers, and typed-array reads.
8. `4df0814` — compact FinalizationRegistry unregister entries in place, avoiding
   the entire copy and replacement array.
9. `bd6bf7d` — meter TypedArray.from iterator/array-like/mapping work and make
   its temporary vector growth fallible.
10. `1c5c83c` — fill VM argument windows directly from the private spread array,
    removing the intermediary Vec and second copy; test calls, constructors and
    derived-super spread.

**Invariants and verification, highest priority for the local agent:**

1. Check out this existing PR branch, confirm the expected head, and keep unrelated
   branches/agents' work untouched. Run `cargo fmt -p acro-ecma -- --check`,
   `cargo test -p acro-ecma`, and
   `cargo clippy -p acro-ecma --all-targets -- -D warnings`.
   **No tests for the ten commits were run by this reviewer.** Repair compile,
   formatting or test failures in focused commits before continuing.
2. Run a 32-bit target compile check where supported; the safe-integer constant no
   longer overflows usize, but the broader `ToLength -> usize` conversions may still
   saturate on 32-bit and need a separate semantics design.
3. Run the pinned six-subset Test262 ledger with zero regressions, then full
   RegExp, language, TypedArray/Constructors, BigInt, FinalizationRegistry and Promise
   differential subsets. Include deep regex, catastrophic backtracking, 2M-character
   linear regex, huge array-like source, large-rope completion, GC forwarding and
   spread/super constructor tests. Record before/after pass counts and any newly
   unsupported compliant case.
4. Benchmark the new RegExp accounting and direct argument-window path against
   the parent commit (not against unrelated benchmark runs). Confirm no meaningful
   performance regression on ordinary linear regex matches and spread calls, and
   report p50/p99, allocations and peak RSS. The O(N^2)->O(N) registry and
   single-copy spread improvements are algorithmic expectations, not measurements.
5. Complete real weak edges, WeakRef clearing and FinalizationRegistry cleanup
   scheduling; the current implementations **retain targets strongly**. Finish
   modules, direct eval lexical scope, other syntax, and Test262 parity.
   Do not switch `acro-script` until compatibility, performance (>=1.3x
   geometric mean, no workload below 1.0x), peak memory, fuzzing/fault injection
   and the host contract gates pass.

**Why this review stopped:** no Rust toolchain, no local integration/test corpus,
and the remaining architectural rewrites cannot be statically proven compatible.
The reviewer completed bounded source-level fixes and pushed them. Continue as one
task on this existing branch with one measured/proven concern per commit. Do not
open another PR or add hosted CI without explicit authorization.

## PR #19 review handover — 2026-11-06 (supersedes older priorities for review fixes)

Review scope: first-party engine code, heap and VM limits, regex execution, weak-reference internals,
the benchmark harness, test coverage and the staged switching contract. The vendored QuickJS-NG
source was not exhaustively audited. This review was performed through the GitHub source connector;
**no Rust toolchain is installed in the review environment**, so the following commits are
*uncompiled and untested there*. Do not treat their tests as passing until run locally.

Focused commits pushed to the existing PR branch, in order:

- `46977cf`: enforce the public source byte cap for dynamically generated `eval` and
  `Function` source, including regression tests and recovery after exhaustion.
- `56b1e76`: bound RegExp pattern-parser nesting (groups, lookarounds and Unicode-set classes)
  to 128 levels to avoid native-stack exhaustion; add deep-input tests.
- `973bebb`: read the private FinalizationRegistry cell-array length in O(1), rather than
  copying every earlier cell on every registration; test repeated registration and removal.

**Next agent — execute in order, without starting a new PR:**

1. Check out `acro-ecma/engine-2026-11` and preserve unrelated changes. Verify all three
   commits with `cargo fmt -p acro-ecma -- --check`,
   `cargo test -p acro-ecma`, and
   `cargo clippy -p acro-ecma --all-targets -- -D warnings`. Repair any failures
   as small isolated commits. This is the immediate stop reason for the present review.
2. Run the pinned six-subset Test262 regression gate with the existing ledger, plus complete
   `test/built-ins/RegExp`, `test/built-ins/FinalizationRegistry` and
   `test/language` comparisons. Record before/after totals and any new mismatch.
3. **Correctness/availability blocker:** `regexp.rs::Compiled::exec` and recursive matcher
   backtracking have no VM tick/deadline/cross-thread cancellation checks while a match is
   in progress. An exponential pattern can monopolize the execution thread. Design a
   bounded, periodically checked work budget tied to VM interrupts. On exhaustion, report
   a failure or interruption explicitly; never silently return a false match. Add adversarial
   regex tests for both timeout and ordinary long linear matches.
4. **Semantics/memory blocker:** `weak_refs.rs` deliberately retains WeakRef and
   FinalizationRegistry targets strongly and never dispatches cleanup callbacks. Passing
   synchronous Test262 cases is not evidence of real weak-reference behavior. Implement
   actual weak edges, GC clearing, job scheduling and observable callback semantics before
   claiming a production-compatible substitute.
5. Finish the documented module loader, direct-eval lexical scope, explicit resource-management
   syntax, missing built-ins and language/RegExp gaps. Repeat the full oracle parity gate,
   throughput gate (1.3x geometric mean, no workload below 1.0x), peak RSS/heap and p99
   latency measurements, fault injection, fuzzing and relevant browser tests.
6. Keep `acro-script` on QuickJS-NG until all switching gates pass. No hosted CI, new PR,
   or unrelated workspace changes without user authorization. Commit one concern at a
   time; always leave the next handover with measurements and why any work stopped.

## Newest handover for `acro-ecma/engine-2026-11` — 2026-11-05, after the third handover

This section supersedes the one below it. Full QuickJS-NG substitution is still not reached: the language gap, the RegExp gap, the unmeasured throughput, peak heap and fuzzing gates, and the switch of `acro-script` all remain.

Commits after `0246e38c`, in order, each with the crate tests green (284 at `29576666`, 286 at `47493f19`, 287 at `7d1dd63f`), clippy with `-D warnings`, `cargo fmt --check`, and the six-subset gate at 8,182 of 8,182 with 0 regressions:

- `f4b38921` compiler: methods and accessors are marked in compiled code, so they are not constructors and have no lazy `prototype`. A generator method keeps its `prototype`.
- `b21d6540` compiler: a keyed read on a nullish base throws before the key is converted. A compound assignment or update on a keyed member converts the key once, through a new `ToKey` instruction.
- `12183fb1` compiler: a compound assignment or update inside `with` writes to the object the read chose (`load_reference` and `store_reference`).
- `04520b52` compiler: a strict write to a name that its read removed throws a ReferenceError (`ThrowUnresolved`).
- `90674c1e` parser and compiler: hashbang comments are skipped at the start of a script or eval code, and a private name is a valid logical-assignment target.
- `29576666` compiler: `super` in an object-literal method searches from the literal's prototype. The parser unit test that asserted this was unsupported is updated; the other unsupported forms it asserts remain.
- `5497e2f7` compiler: `super` property assignment, update and delete. The compiler emits a `SetSuper` instruction that writes through the home object's prototype with the current `this`, and `ThrowSuperReference` for `delete super.x`. The parser test that asserted these forms were unsupported is updated.
- `47493f19` compiler: completion values reset at `if`, loops, `try` and `with`, and a `finally` block is compiled without the completion register, so its own values never become the statement's completion.
- `01e48803` docs: the status note and handover at `47493f19`, with the super and completion-value batches.
- `d652eea9` parser: a rest element in an assignment pattern takes no initializer, an object rest element takes a simple target, and an initialized `for-in` binding is an early SyntaxError unless it is a sloppy `var` with a plain name (Annex B, still unsupported). The parser unit test `rest_elements_and_for_in_initializers_are_early_errors` covers these forms.
- `7d1dd63f` parser: the array and object literals record a rest element followed by a comma, in an `Expr::Array` and `Expr::Object` flag, so assignment-pattern conversion rejects it. The expression forms still parse and run. This is the only AST change in the batch.
- `fae8b18f` regexp: a repeat whose body is one character with no captures (a literal, the dot, or a set) loops over the input and tries the continuation at each length, stepping back a character at a time, surrogate pairs included in full Unicode mode. Before, each iteration recursed, and past the depth limit of 8,000 the attempt failed silently, so `/^a+$/` on two million characters returned false. `property-escapes` goes from 165 to 606 of 613 with this change alone.
- `0281d19e` heap: a rope carries its depth, and a concatenation whose depth exceeds the larger of 1,024 and one-sixteenth of the joined length copies both sides into a flat string. Before, each append kept one rope node live, so `r += 'a'` for 1,200,000 iterations ran out of the 16 MB default heap.

Measured at `0281d19e`: the RegExp directory completes in one run for the first time, 1,577 of 1,866 with a gap of 289 (from 733 at `ad6c768c`). The gap by directory: `prototype` 127, `regexp-modifiers` 70, `unicodeSets` 39, `escape` 19, `property-escapes` 7, `named-groups` 7, `lookBehind` 4, `Symbol.species` 4, `match-indices` 1, and 11 top-level tests. `unicodeSets` and `property-escapes` are the properties of strings in `v` mode, all SyntaxError. The `prototype` gaps are the `Symbol.match`, `Symbol.replace`, `Symbol.split`, `Symbol.search` and `Symbol.matchAll` protocol on generic receivers (for example `RegExp.prototype[Symbol.split]` on a non-RegExp receiver, which throws "incompatible receiver"), plus the order of `exec` and `flags` reads.

Known open risk: a repeat of a group still recurses once per iteration, and past `MAX_DEPTH` (8,000) the attempt fails silently with no match. This is a wrong answer and not an error. Fixing it needs an iterative group repeat or a hard error on overflow.

Measured at `7d1dd63f`, and re-measured at `0281d19e` with the same result: language 20,703 of 22,351, a gap of 1,652 (from 1,662 at `47493f19`, 1,730 at `29576666`, and 1,883 at `3fc1e511`). The full run is `test/language` with no subset flags, 23,726 tests and 817 module tests skipped. The built-in figures below are from `29576666`, not re-measured: Function 488 of 495, TypedArrayConstructors 634 of 662, TypedArray 1,254 of 1,316, ThrowTypeError 12 of 13; Proxy, Reflect, Object, Array, WeakMap, JSON, Promise, Iterator and Date have no gap; Map 1, Set 2, BigInt 1, Atomics 1.

Remaining language gaps by cause, from the measured ledger:

- Modules and dynamic `import()`: about 531 tests. Needs a module loader.
- Direct `eval`: about 177 tests. Needs scope access from `eval`. Of the 54 gaps whose message is a `super`, `new.target` or private-name rejection, 50 are direct-eval tests.
- `using` and `await using`: 113 tests by path at `7d1dd63f`. Needs parsing and desugaring to try and finally with an internal dispose instruction.
- Completion values: `47493f19` implements them. One test still fails, `statements/using/cptn-value.js`, because `using` is not parsed.
- Early errors: about 180 tests expect a SyntaxError that the parser does not raise, for example in class bodies and for-of heads. Counted at `29576666`, not recounted.
- Class directories: 264 gaps whose path contains `class` at `7d1dd63f`, with `super` and private-name syntax in direct eval and some early errors.
- Loop heads: 96 tests by path at `7d1dd63f`. The TDZ and fresh-binding cases in `for-in` heads, and `for-in` and `for-of` head early errors.

Next bounded target, in order: (1) the RegExp `Symbol.*` protocol methods on generic receivers, `exec` and `flags` (127 `prototype` gaps); (2) `regexp-modifiers` syntax (70 gaps, all SyntaxError); (3) `RegExp.escape` (19 gaps); then the properties of strings in `v` mode (46 gaps). The loop-head early errors (about 96 tests) and `using` and `await using` (113 tests) follow in the language suite. The class-element early errors come after the direct-eval share is split out, since direct eval needs scope access. Invariants to keep: safe Rust only in engine crates; `vendor/rquickjs` stays a dev-dependency; the six-subset gate stays at 0 regressions with the same `--subset` flags; one concern per commit; background jobs must not run `git commit`; no hosted CI without explicit instruction.

## Second newest handover for `acro-ecma/engine-2026-11` — 2026-11-05, after the second handover

This section supersedes the next one, which describes the branch at `647efce6`. Full QuickJS-NG substitution is still not reached.

Commits after `91cf95c7`, in order, each with `cargo test -p acro-ecma` green (278 tests at `3fc1e511`), clippy with `-D warnings`, `cargo fmt --check`, and the six-subset gate at 8,182 of 8,182 with 0 regressions:

- `f0893310` proxy: stores reach a proxy on the prototype chain, and traps keep fixed properties. An ordinary store reaching a proxy calls the proxy's `[[Set]]` with the original receiver. A missing get trap reads its target with the receiver. get, set, has and deleteProperty check the target's fixed properties.
- `31bfc3c5` proxy: reads, instanceof and deletes reach proxies and lazy function properties. `instanceof` walks with `[[GetPrototypeOf]]`. An indexed read walks the chain through proxies. A function's `prototype` is materialised by the descriptor and define paths. Deleting an array's `length` or a function's `prototype` fails.
- `97661862` builtins: restricted caller and callee follow strictness, and functions from the constructor are anonymous. A read of `caller` or `arguments` on a sloppy function returns undefined, as QuickJS-NG does. A strict arguments object has the accessor `callee`. `%ThrowTypeError%` has length 0, an empty name, and is not extensible.
- `3fc1e511` builtins: Function.prototype lists length before name, and a revoked proxy stops construction.

Measured at `3fc1e511` (acro-ecma passes / oracle passes): Proxy 273/273, Reflect 153/153, Function 487/495, ThrowTypeError 12/13, WeakMap 140/140, WeakSet 84/84, WeakRef 28/28, FinalizationRegistry 46/46, JSON 164/164, Object 3,410/3,410, Array 3,067/3,067, Date 583/583, Promise 642/642, Iterator 653/653, DisposableStack 92/92, AsyncDisposableStack 103/103, SuppressedError 21/21, TypedArrayConstructors 630/662, TypedArray 1,252/1,316, Set 380/382, Map 202/203, BigInt 75/76, Atomics 204/205. RegExp (1,133/1,866) was measured at `ad6c768c`. The language figure at `3fc1e511` is 20,471 of 22,351, a gap of 1,883, down from 1,893 at the start of this section. The ten tests were not attributed to a single commit.

Remaining gaps, by size and cause:

- Language: see the status note for the final figure. The largest groups are `expressions/dynamic-import` (531, needs a module loader), `eval-code/direct` (177, needs scope access), `using` and `await using` (110, parsing and desugaring), and the class directories.
- RegExp: 733. TypedArray: 68. TypedArrayConstructors: 32. Not analysed by cause.
- Function: 8. Six need `Function.prototype.toString` to return the source text, which the engine does not keep (parser spans, a per-code source reference, and a heap-accounting decision are needed). One needs methods to be marked in compiled code, so they get no lazy `prototype`. One needs the Function constructor to reject parameter text that closes its comment early.
- ThrowTypeError: 1. The strict arguments object's `callee` is an accessor for strict functions only; a function with non-simple parameters also has an unmapped arguments object, which needs a parameter-simplicity flag in the compiled code.
- Set: 2 (set-like objects that mutate during `isDisjointFrom` and `isSubsetOf`). Map: 1 (iterator close after a failed `set`). BigInt: 1 (`toString` over `a-z`). Atomics: 1 (the runner has no immutable-buffer factory).

Known risks introduced in this section: the lazy `prototype` on methods is wrong for the object-literal getter test and for any method with `prototype` (fails `Function/Symbol.hasInstance/this-val-poisoned-prototype`). The `arguments` object is mapped for every sloppy function, including those with non-simple parameters.

Next bounded target, in order: (1) mark methods and accessors in compiled code, so a method has no lazy `prototype` (one `Function` test); (2) decide the function source text design, which unlocks six `Function` tests and the class `toString` tests; (3) the cover grammar early errors and completion values in the language suite. Invariants to keep: safe Rust only in engine crates; `vendor/rquickjs` stays a dev-dependency; the six-subset gate stays at 0 regressions with the same `--subset` flags; one concern per commit; background jobs must not run `git commit`; no hosted CI without explicit instruction.

## Latest handover for `acro-ecma/engine-2026-11` — 2026-11-05, after the first handover

This section supersedes the first 2026-11-05 section below, which describes the branch at `0cd89255`. Full QuickJS-NG substitution is not reached: the language gap, the RegExp gap, and the switching gates (throughput, peak heap, fuzzing) are all open.

Commits after `0cd89255`, in order, each with `cargo test -p acro-ecma` green (274 tests at the tip), clippy with `-D warnings`, `cargo fmt --check`, and the six-subset gate at 8,182 of 8,182 with 0 regressions:

- `b817c623` collections: hold unregistered symbols weakly and add WeakMap upserts. WeakMap, WeakSet, WeakRef and FinalizationRegistry accept unregistered symbols. Symbol.for keys are still refused.
- `9610fe19` json: stringify calls toJSON on BigInts and treats array proxies as arrays.
- `6e59528b` json: add JSON.rawJSON and JSON.isRawJSON. This adds a private name, so the dispose symbols move to atoms 45 and 46 and there are 25 private names.
- `7f0ba296` json: give the reviver a source context and walk array proxies by length.
- `e520eb6f` proxy: keep names that no property has, so proxy traps can receive them. Ordinary lookups still leave unseen names out of the atom table.
- `1d3dc17b` proxy: check the prototype and extensibility traps against the target.
- `ad6c768c` typed-array: throw a RangeError for an oversized array-like before reading it. This was a hang: `new TypedArray({ length: 2**53 })` looped over the whole range.
- `647efce6` builtins: Reflect.get uses its receiver, and BigInt is a constructor that refuses new.

Measured at `647efce6` with `--subset` per directory (acro-ecma passes / oracle passes): WeakMap 140/140, WeakSet 84/84, WeakRef 28/28, FinalizationRegistry 46/46, JSON 164/164, Reflect 153/153, Object 3,410/3,410, Array 3,067/3,067, Date 583/583, Promise 642/642, Iterator 653/653, DisposableStack 92/92, AsyncDisposableStack 103/103, SuppressedError 21/21, TypedArrayConstructors 630/662, Proxy 251/273, Function 463/495, TypedArray 1,252/1,316, Set 380/382, Map 202/203, BigInt 75/76, Atomics 204/205.

Remaining gaps, by size:

- Language: `test/language` gap 1,893 (20,461 of 22,351). The largest groups are `expressions/dynamic-import` (531, needs a module loader), `eval-code/direct` (177), `statements/class` and `expressions/class`, and `using`/`await using` (110). Not changed by this continuation.
- RegExp: gap 733 (1,133 of 1,866). Not re-analysed.
- TypedArray: gap 68. Not analysed by cause.
- Proxy: gap 22. Left: `set` trap invariants and the receiver of a `set` with a null trap, `has` and `deleteProperty` invariants, `defineProperty` with a proxy target and no trap, `getOwnPropertyDescriptor` for a missing trap on a proxy target, `get` invariants on accessors, and `setPrototypeOf` with a non-callable trap.
- Function: gap 32. Constructor and call-site cases, `toString` detail, and property order (per the first handover).
- TypedArrayConstructors: gap 32. Not analysed by cause.
- Set: gap 2 (set-like objects that mutate during `isDisjointFrom` and `isSubsetOf`). Map 1 (iterator close after a `set` failure). BigInt 1 (`toString` over `a-z` converts a BigInt to a number). Atomics 1 (`notify` immutable-buffer factory missing from the runner, not the engine).

Known deviation introduced in `647efce6`: `Reflect.get` with a receiver forwards the receiver for named keys only. Index keys still read with the target as receiver. The fix is to read elements through the receiver as well.

Not performed on this continuation: `cargo test --release`; the benchmark; fuzzing; sanitizers; toolchains below 1.87; platforms other than macOS; the `acro-script` and browser suites.

Next bounded target, in order: (1) the remaining Proxy invariants listed above, starting with `set` and `has`; (2) the `Function` gap; (3) the cover grammar early errors and completion values in the language suite. Invariants to keep: safe Rust only in engine crates; `vendor/rquickjs` stays a dev-dependency; the six-subset gate stays at 0 regressions with the same `--subset` flags; one concern per commit; background jobs must not run `git commit`; no hosted CI without explicit instruction.

## First handover for `acro-ecma/engine-2026-11` — 2026-11-05

This section is the most recent. It describes the pull request branch, which holds the engine alone and was replayed from the source branch. The branch has 258 commits above `main` (`774aab31`): 250 engine commits replayed in order with their original messages and authors, the workspace Rust floor (`952352fe`), and seven documentation commits (the handovers, the evidence record and its ledger link fix, the architecture status, and the corrections and additions made after the first status). The source branch `claude/acro-ecma-engine-2026-11-03` and its worktree were not changed. Its accidental commit `f5a9b6e2` is not on this branch; its Atomics content is in the commit `builtins: add the Atomics object and its operations`.

Verification performed on 2026-11-05 on the branch tip, before the documentation commits: `cargo test -p acro-ecma` (264 tests passed across seven test targets), `cargo clippy -p acro-ecma --all-targets -- -D warnings`, `cargo fmt -p acro-ecma -- --check`, `scripts/assert-no-ci.sh`, `cargo check --workspace`, and the six-subset gate, which gives 8,182 of 8,182 with 0 regressions. The language and built-ins measurements are in the 2026-11-05 status of `docs/architecture/07-acro-ecma-engine.md`.

Not performed: `cargo test --release`; the `engine_vs_quickjs` benchmark on this branch, so no performance claim is made for it; fuzzing, sanitizer and allocation-failure runs; toolchains older than 1.87; platforms other than macOS; the `acro-script` and browser suites, because no crate in the workspace depends on `acro-ecma`. The `TypedArrayConstructors` run was stopped after about four and a half minutes without finishing, and the other built-in directories without a row in the status table were not run.

Known risks: the handover of 2026-11-04 records that the per-test deadline does not interrupt a native regular-expression match, so a long match can run past the deadline. This was not re-examined here. An earlier full `RegExp` run aborted on memory growth. The per-directory run on this branch finished, with 1,879 tests. `TypedArrayConstructors` has not finished in any run so far, so the next agent should start there with a time limit and a memory check before treating it as a regression.

Next bounded target: the Proxy gap (53 tests) and the WeakMap gap (33 tests), whose causes have not been analysed, and then `JSON.rawJSON` and `JSON.isRawJSON`, which are probably the 32 JSON gap. Language: the cover grammar (`({ a = 1 })` and a duplicate `__proto__` outside a pattern), then completion values, then `using` and `await using`. Invariants to keep: safe Rust only in engine crates; `vendor/rquickjs` stays a dev-dependency; the six-subset gate stays at 0 regressions with the same `--subset` flags; one concern per commit; background jobs must not run `git commit`; no push, pull request or hosted CI without explicit instruction from the user.

## Current handover for `claude/acro-ecma-engine-2026-11-03` — 2026-11-04 (source branch)

This section supersedes the 2026-11-03 handover below it, which is kept unchanged for history.

### Compatibility goal: Test262 ledger and built-in batches (2026-11-04)

Goal: make acro-ecma a full QuickJS-NG substitute. Production substitution stays a user decision; QuickJS-NG remains the default engine. This session measured progress against the pinned oracle on Test262 and committed each green batch. The goal is not met.

Pin and runner: Test262 `d53ebc8b1931d9f1541e43d59650776e4b766248`, the same pin as `docs/evidence/javascript-test262.md`. The runner is `crates/acro-ecma/examples/test262.rs`, and the ledger doc is `docs/evidence/test262-acro-ledger.md`. The regression baseline `docs/evidence/test262-acro-pass.txt` is checked with `--check`.

Status, six subsets (Boolean, Math, switch, Array, Object, String; 8206 tests): oracle passes 8182; acro-ecma passes 8182 at `136eabc1`, up from 8104 at `60c988ee`; 0 regressions against the baseline; parity gap 0. The gate is closed. The baseline had not been regenerated since `301fcdff` (8138 lines) until `18d2cd68`. The Date directory, outside the gate, passes 575 of 594 (oracle 583) as measured after the Date object; the other directories outside the gate have not been measured since the gate reached parity.

Commits this session on `claude/acro-ecma-engine-2026-11-03`, all green under `cargo test -p acro-ecma`, `clippy -D warnings`, and `cargo fmt --check`:

- `bfd4818d` test: the pinned Test262 ledger runner.
- `c5f54dd6` switch statements with fall-through and case-scoped TDZ.
- `af1f8fa9` trigonometric, hyperbolic and integer Math functions.
- `6cd55c69` Array search, callback, copy and fill methods, `Array.of`, `isPrototypeOf`, `toLocaleString`.
- `0782e897` array literal elisions as holes.
- `56c9fd0c` property attributes in dictionary mode, accessors, the `delete` operator, descriptor reflection.
- `5cf8a0b2` for-in loops, bound functions, and the global `Function` constructor (which throws). This commit bundles two concerns; the message says so.
- `1b274c66` the implicit arguments object (unmapped, no parameter aliasing).
- `ea107f0a` Object statics, array-length validation, strict `Object.assign`.
- `69150285` EvalError, URIError, Number and Boolean prototypes; Boolean `toString`/`valueOf`.
- `919c86dc` writable array `length`, which also closes the five `defineProperties` tests that had passed by accident.
- `12ca1d1a` String prototype methods for positions, trimming, padding and case (no regular expressions).
- `d239ae9b` boxed String, Number and Boolean objects: `new` and `Object()` wrap primitives, and the three prototypes are wrappers of `""`, `0` and `false`. Adds `Number.prototype.valueOf`, `toString(radix)` and `toFixed`.
- `fb3d9be7` Array callback methods (`forEach`, `map`, `filter`, `some`, `every`, `reduce`, `reduceRight`) and the Number constants. `map` and `filter` throw a TypeError for a `constructor` that is neither undefined nor an object, which a Test262 case requires. `@@species` is not modeled.
- `2661f3e6` generic Array receivers for `push`, `pop`, `join` and `indexOf`, and the mutators `shift`, `unshift`, `reverse`, `splice`, `sort` (a stable merge sort, because the comparator may throw) and `copyWithin`. Assigning a read-only `length` throws, and so does a length that would pass 2^53 - 1. A String wrapper's characters are non-deletable.
- `bcfdc1d2` `flat`, `flatMap`, `Array.from` and the ES2023 copy methods `toSorted`, `toReversed`, `with` and `toSpliced`. `Array.from` constructs its result when `this` is a constructor, through the new `Vm::construct_value`, a native-side [[Construct]]. `sort` and `toSorted` share `sorted_values`.
- `32adc7d1` built-in functions have their own `length` and `name`, read-only and not enumerable but configurable, defined in `Builder::method`, which `constructor` also calls. `native_length` is an exhaustive table, so a new `Native` variant must be given a length. User closures still lack both properties.
- `f865c496` `for`-`of` loops (`GetIterator` and `IteratorNext`) and array iterators from `values`, `keys` and `entries`, with `Array.prototype[Symbol.iterator]`. Iterator state lives in engine-internal private symbols (`names::ITER_*`), which `own_symbol_keys` never lists. `for`-`of` does not call `iterator.return` on early exit.
- `82ab8114` regular expression literals. The parser re-scans from the slash, so the lookahead is refilled and the stale lexer error cleared, and it checks the pattern as an early error. `Expr::RegExp` is boxed to keep `Expr` at its size budget.
- `a6cca0a7` RegExp objects and the String pattern methods, on the engine in `crates/acro-ecma/src/regexp.rs` (backtracking over UTF-16, code points in `u` mode) and `regexp_builtins.rs`. `matchAll` is not added yet, and a lookbehind is matched by trying start positions, not backward matching.
- `50e94b14` the Annex B accessors on `Object.prototype` (`__proto__`, `__defineGetter__` and the rest), `Object.prototype` as an immutable prototype, and `Symbol.toStringTag` on `Math`, `JSON` and `Reflect`.
- `6819696c` the extensibility flag. `Object` has a `non_extensible` bool in the bytes `Kind::Wrapper` used to take, now that `Kind` is twelve bytes (`Kind::wrapper` and `wrapped_value`). `preventExtensions`, `freeze`, `seal` and their `is` checks are added, along with `Reflect.preventExtensions` and `Reflect.isExtensible`.
- `5db75845` symbols. A symbol is `Value::symbol(atom)`, with symbol atoms kept out of the text map. The thirteen well-known symbols are fixed atoms 7 to 19. `Symbol.for` uses a registry in the atom table. Symbols are never collected, because the atom table is permanent.
- `7cbc2a80` the six standard `Math` constants (`LN10`, `LN2`, `LOG10E`, `LOG2E`, `SQRT1_2`, `SQRT2`).
- `5242bd20` `JSON.parse` and `JSON.stringify` in their own module, `crates/acro-ecma/src/json.rs`. The parser follows the JSON grammar over UTF-16 units and applies a reviver bottom-up. `stringify` calls `toJSON`, applies a replacer function or property list, unwraps wrapper objects, indents with a gap, escapes lone surrogates and refuses cycles. `ErrorKind::Syntax` is new and maps to `syntax_error_proto`.
- `238d52bd` the `Reflect` object, built on the `Object` operations. `Reflect.construct` checks that `newTarget` is a constructor, which Test262's `isConstructor` helper depends on, and it does not yet take the prototype from `newTarget`. `Reflect.set` always reports success, because the element and property writers do not report refusal, which is a known gap. `Reflect.isExtensible` and `preventExtensions` are missing until the extensibility flag exists.
- `2c3c16aa` `Math.random` (xorshift64* seeded from the clock), `Math.f16round` (ties to even, overflow at 65520) and `Object.fromEntries` (array-like pairs only; no `Symbol.iterator`).
- `56a2aa77` a keyed write to an index that has a named property goes through that property's attributes. Before this, the write went into the element store, which made a read-only index writable.
- `b227dbae` the `Date` object: the constructor, `Date.UTC`, `Date.parse` (ISO, and the `toString` and `toUTCString` formats), `Date.now`, the getters and setters, the string conversions, `toJSON` and `Symbol.toPrimitive`. Local time is UTC, so the offset is zero. The time value is a private slot (`names::DATE_VALUE`). `ToPrimitive` is now `Vm::convert_to_primitive`, which honours `Symbol.toPrimitive`, and `+` uses the default hint. The six-subset baseline grew by 149 paths.
- `a7564c6f` two Date conformance fixes found by the Date directory: a setter whose time value is NaN returns NaN without storing, so a value written by an argument's `valueOf` survives; and `Date.prototype[Symbol.toPrimitive]` is non-writable.
- `1016695e` `Object.groupBy` (a null-prototype object of arrays), `String.raw`, `toLocaleLowerCase` and `toLocaleUpperCase` (the root-locale case mapping), and `Array.prototype[Symbol.unscopables]`. The callback methods and `lastIndexOf` convert a primitive receiver with `ToObject`. This commit bundles four concerns.
- `a6f69c41` `Symbol.species` for `map`, `filter`, `slice`, `splice` and `concat`. `Output` in `builtins.rs` is either a plain array, written by the element store, or the object a species constructor returned, written with `CreateDataPropertyOrThrow`. `concat` honours `Symbol.isConcatSpreadable`, and throws a TypeError when the total passes 2^53 - 1. `slice` and `concat` convert a primitive receiver first.
- `426ce66a` `flat` and `flatMap` build their result with `ArraySpeciesCreate` as well.
- `842daa7e` generator functions. A call runs its parameters and stops at `GeneratorStart`, which records the frame in a private record of a new generator. `next`, `throw` and `return` restore the frame, and `Yield` saves it again. `yield*` is not supported yet. `GeneratorStart` and `Yield` are in `generator.rs`.
- `1d23b249` promises, the job queue and async functions. `promise.rs` holds the reactions, the job queue (a realm root drained by `Vm::run_jobs` after each evaluation), thenable adoption and the constructor, `then`, `catch`, `finally`, `resolve` and `reject`. An async body runs until its first `await`, which subscribes it to the awaited promise and suspends it. `Promise.all`, `race`, `allSettled` and `any` are not implemented yet.
- `8489dad8` getters and setters in object literals, with plain and computed keys. A getter or setter defines only its own half.
- `1e22f99f` `parseInt`, `parseFloat` and `isNaN`, with `Number.parseInt` and `Number.parseFloat` as the same function objects. A property key that `ToPrimitive` turns into a symbol now names that symbol.
- `132cd59a` four small conformance fixes: a named array index beyond the element store extends `length`; string methods read a primitive separator's symbol method only when it is an object; `Object.getOwnPropertyDescriptor` converts a primitive with `ToObject`; a `switch` case block rejects duplicate lexical names and a lexical name that a `var` also declares. Strict-mode duplicate functions in a `switch` are not rejected, because the engine does not track strict mode at all.
- `b59b3936` `Promise.all`, `race` and `allSettled`. Each element goes through `this.resolve`, then `then`. The join OOM test's heap limit rose to 192 KiB, because the realm defines more promise functions now.
- `51eb4705` untagged template literals. The lexer scans one chunk at a time (`Lexer::scan_template`), and the parser alternates chunks with substitutions. Substitutions go through `ToStringValue`, not `ToPrimitive`. Tagged templates are still rejected.
- `55843768` default and rest parameters. A default compiles to `if (x === undefined) x = default`, and the captured-name analysis now walks defaults. A rest parameter is built from the frame's extra arguments in `push_frame`, before the locals are cleared. Destructuring parameters are still rejected.
- `29e13e46` the global `eval`, as an indirect eval. It parses, compiles and runs its string in the global scope through `indirect_eval`, and throws a SyntaxError on a parse or early error. Direct eval is not supported. Script registration moved to a free function so that the native can share it.
- `a51735d7` destructuring declarations and parameters. A declarator's target is a `Binding` (a name or a `Pattern`). Array patterns step the iterator with `ArrayPatternStep` and `ArrayPatternRest`, and object patterns read properties after `CheckObjectCoercible`. A destructuring parameter becomes a hidden `%pN` parameter, and its pattern is bound at the top of the body. Object rest, and destructuring in for-in, for-of and assignments, are not supported.
- `b0fc9710` `Array.fromAsync`, in `from_async.rs`. It runs as a state machine over a heap array that each await's continuation shares. It awaits async iterators, sync iterators (approximating `CreateAsyncFromSyncIterator`), and array-likes.
- `9e1132dd` spread in array literals and calls. A spread element iterates its value into an array literal (`ArrayAppend` and `ArraySpread`), and a call unpacks into its arguments (`CallArray` and `NewArray`). `String.prototype[Symbol.iterator]` yields code points, with a surrogate pair as one step.
- `c8304569` `Object.prototype.valueOf` converts its receiver with `ToObject`, so `undefined` and `null` throw. `startsWith`, `endsWith` and `includes` reject a RegExp argument. `NaN`, `Infinity` and `undefined` are read-only, non-configurable properties of the global object.
- `5948ecd4` `String.prototype.matchAll` and `RegExp.prototype[Symbol.matchAll]`. The iterator's state lives in two private slots (`names::REGEXP_ITERATOR_STRING` and `names::REGEXP_ITERATOR_FLAGS`). Its copy of the regexp skips the species constructor and the observable `flags` getter.
- `f82cad98` async arrow functions, `async x => ...` and `async (a, b) => ...`. The parser's arrow lookahead now starts at any offset, so the `async` head reuses it, and a plain `async(...)` call still parses as a call. An arrow's concise body takes its own await state.
- `15463220` the Function constructor. `Function(...params, body)` joins its arguments into one function expression and evaluates it in the global scope. The wrapper must parse as exactly one function expression, so a body cannot close it early. Indirect eval and the constructor share `parse_source` and `run_global_script` in `lib.rs`. The constructor is marked constructible, so `new Function` works. The result has no `name` of `anonymous`, because closures still lack `name`.
- `d51ef4c7` strict mode. A `use strict` string statement in a function or script prologue makes that code strict, and nested functions inherit it (`has_use_strict` in `compiler.rs`, `Code::is_strict`). Strict code keeps a nullish `this`, throws a TypeError on a refused store (`set_named` and `set_keyed_checked` in `ops.rs`, which share `put_named` and `put_keyed`), and throws a ReferenceError on an assignment to an undeclared name. Stores from native code still ignore a refusal. The prologue check compares the decoded text, so an escaped spelling also counts, which the spec does not allow.
- `33c4aec5` `finally` blocks, with or without `catch`. The protected region holds the `try` and `catch` blocks. An exception, and every `break`, `continue` or `return` that leaves the region, sets a completion kind in a register and runs the finally block, which dispatches on that kind afterwards. A jump to a target outside the innermost finally block is routed through it (`try_finally`, `leave_through_finally` and `return_value` in `compiler/emit.rs`). Whether a generator's `return()` runs pending finally blocks is not verified.
- `b89471db` `Array.from` reads a source with a callable `@@iterator` through its iterator, as the spec does, and only an object without one as array-like. The array-like path had been the only one, so an iterable without `length` produced an empty array. `get_iterator` is split into the read of the method and `iterator_from_method`, which takes the method already read.
- `d792ac05` an object-literal getter or setter that reads or writes an outer local. The capture analysis treated the accessor as a leaf, so the compile failed with an internal error. It now visits the accessor's body like a function expression.
- `3be11a50` class declarations and expressions without heritage. A class is an `Expr::Class` of `ClassMember`s (constructor, method or accessor, static or not). A declaration is a `let` binding of its class, so a redeclaration is an early error. The constructor is a closure whose template is marked `is_class_constructor`, which makes calling it without `new` throw. Methods and accessors are defined with `DefineMethod` and `DefineAccessor { enumerable: false }`. Class code is strict. Heritage, fields, static blocks, private names and `super` are reported as unsupported.
- `f3faa5f4` every function has an own `length`: the parameters before the first default value, with a rest parameter not counted. The count is stored in `Code::length` and `CodeTemplate::length`, and `Instr::Closure` defines the property as read-only and configurable.
- `2a72ec01` `async function*` declarations, expressions, object methods and class methods parse with both flags set, so their redeclaration early errors match generators'. A call throws `TypeError: async generators are not supported yet`, because the async generator object and its request queue are not implemented, and a silent fallback to a sync generator would be wrong.
- `8e212bec` the generic Array methods store with `Set(O, P, V, true)`, so a refused write throws. `set_index` and `set_length` now use `set_keyed_throwing` and `set_named_throwing`, which share the refusal path of the bytecode stores (`put_named` and `put_keyed` in `ops.rs`).
- `6317277e` `Object.setPrototypeOf` and the `__proto__` setter refuse a change on a non-extensible object. `Object.assign` stores each property with the throwing store, which replaces the `can_assign` pre-check. That pre-check ignored index keys and non-extensible targets, so it has been removed.
- `dfb833b4` `Object.fromEntries` takes an iterable through the iterator protocol, where it had read an array-like. An error from an entry closes the iterator through `close_iterator_on_error` (`ops.rs`), which calls `return` and keeps the original error. An error from the iterator's own `next` does not close it, as Test262 requires. `Array.from`'s iterable path closes the same way when its mapper or define throws.
- `f9ec8981` `Object.assign` applies ToObject to its target and to each non-nullish source, so a primitive target is returned as a wrapper and a string source copies its indices. `to_object_value` in `builtins.rs` is that ToObject, shared by natives that take any value.
- `b0beed80` `Array.prototype.fill` applies ToObject to its receiver, and its stores use `set_keyed_throwing`, so a frozen array throws.
- `e8bcdf5f` the RegExp symbol methods that `String.prototype.match`, `search` and `matchAll` invoke. `Symbol.match` sets a match result's `input` to the string that was matched, and a missing method is a TypeError.
- `a18593b4` `Array.of` constructs its result from `this` with the count, defines each element, then sets `length`, as the spec does. It always built an ordinary array before.
- `a38dc1df` `Object.assign` copies symbol-keyed properties. It walks the string keys and then the symbols, reads each key's enumerability when its turn comes, and stores a symbol key as the symbol (`key_value` in `builtins.rs`). The old path converted the symbol to its text.
- `f5996931` `Object.defineProperties` names an array index by its canonical index key, so `"0"` in a literal is an element, not a named property.
- `6c4778e6` `Proxy` (`proxy.rs`). A proxy is `Kind::Proxy { target, handler }`, with `NO_OBJECT` as the handler once revoked. The object operations in `ops.rs` dispatch to its traps at their entry points, and the prototype walk intercepts a proxy in a chain. The inline caches never serve a proxy. `Proxy.revocable` revokes through a bound native. The trap invariants are not checked yet, and `Reflect` and a few natives still read a proxy's prototype or extensibility from the object record.
- `eb68fbfe` a refused `delete` in strict code throws a TypeError (`DeleteKeyed` in `vm.rs`). An index store with no own element consults the prototype chain first, so an inherited setter runs and an inherited read-only property refuses the store (`put_keyed` in `ops.rs`).
- `5cb69078` `Math.sumPrecise` (`exact_sum.rs`). The finite values are added exactly into two wide integers, positive and negative, in units of 2^-1074, and the difference is rounded once, ties to even. The native handles NaN, infinities, negative zero and an empty list, and closes the iterator on a non-number.
- `ac975037` `Array.prototype.toLocaleString`, which calls each element's own `toLocaleString`. Arrays had inherited `Object.prototype.toLocaleString`, which calls `toString`.
- `70c2b435` `encodeURI`, `encodeURIComponent`, `decodeURI` and `decodeURIComponent` in `uri.rs`. They throw a URIError through the new `ErrorKind::Uri`, which maps to the realm's URIError prototype.
- `cd9b5bc5` `is_regexp` (`regexp_builtins.rs`) is IsRegExp: it reads `Symbol.match` with a full Get, so a throwing getter propagates, and a falsy `Symbol.match` makes a RegExp a string for `startsWith`, `endsWith`, `includes` and `matchAll`.
- `8565198f` an array's length beyond its element store lives in its `length` slot. `store_array_length` handles every length write, and `note_array_index` extends the length for a named index past the end. The Array constructor and `map`'s too-sparse result no longer throw a RangeError for such a length.
- `5744ebb8` a write past 2^20 that would extend the dense store by more than 1024 holes goes to a named property instead. The doubling pattern `x[2^k - 2]` had reserved memory proportional to the index and ran out of memory.
- `bc303376` a `switch` statement's completion value starts at `undefined` (`compiler/emit.rs`), so an earlier statement's value no longer leaks through it. The switch subset is complete.
- `e03140d2` `Vm::own_keys` (`ops.rs`) is [[OwnPropertyKeys]]: indices, string keys with an array's `length` first, then symbols, with no descriptor reads, and it replaces `own_property_keys` and `own_symbol_keys`. A proxy's keys come from its trap alone. `Object.keys`, `values`, `entries`, `assign`, `getOwnPropertyDescriptors`, `defineProperties`, `for`-`in` and JSON read each key's descriptor when its turn comes. The proxy `ownKeys`, `getOwnPropertyDescriptor` and `defineProperty` traps check the spec invariants against the target (`proxy.rs`), through `Vm::is_compatible_descriptor`. `Object.freeze` and `seal` stop extending first and throw on a refused definition. A String object's characters accept only compatible definitions.
- `099ef4c8` the native error constructors inherit from `Error`, and error objects carry `Kind::Error`, so `Object.prototype.toString` tags them. The builtin tag asks IsArray and IsCallable, so a proxy of an array or function tags correctly. `Object.getPrototypeOf`, the `__proto__` getter and `__lookupGetter__` read the prototype through `Vm::prototype_of_object`, and the `__proto__` setter uses the proxy's `setPrototypeOf` trap. A proxy without a `set` trap forwards to its target with the proxy as receiver (`Vm::set_with_receiver`), so an inherited setter runs with the proxy as `this`.
- `8a2908a7` `Array.fromAsync` closes its iterator when the mapper or a define throws, or when a mapped or sync value rejects (`close_and_reject` in `from_async.rs`). An async iterator's `return` result is awaited first, and an exception from `return` is dropped. `next()` errors do not close it.
- `cc784299` a generator resumed by `return()` runs its pending finally blocks. Each `yield` is followed by `JumpUnlessReturning`, which tests the `resuming_return` flag that `resume_generator` sets. When it is set, the code returns the sent value through the finally routing (`return_value`). A return on a generator that has not started or has finished is unchanged.
- `cbaae0d6` `Function.prototype` has its own `length` (0) and `name` (""), and `toString`, which gives `function NAME() { [native code] }` for every function, because compiled code keeps no source text. `Array[Symbol.species]` is a getter, and `Number.prototype` gets `toExponential`, `toPrecision` and `toLocaleString`. The formats round the exact binary value half up. `toLocaleString` is locale-free, so `1234.5` prints where node prints `1,234.5`.
- `0f323706` `Vm::own_keys` lists the array indices of an object in ascending order, whether they are elements, named, or a String's characters.
- `d23cfd96` generator and async functions get `%GeneratorFunction.prototype%` and `%AsyncFunction.prototype%` as their prototypes (`closure_proto` in `vm.rs`), with their tags. The `GeneratorFunction` and `AsyncFunction` constructors share the `Function` constructor's code (`dynamic_function_of`). The String iterator's prototype carries its tag. `isPrototypeOf` walks the chain through proxies.
- `0dea474c` the `ownKeys` invariant for a non-extensible target checks that every configurable key of the target is present in the result, and throws when one is missing.
- `3f95b887` arrow heads take rest, default and destructuring parameters, through the function parser (`parameters`), and the head lookahead scans bracket nesting. A default that calls a function is still not accepted in an arrow head.
- `18d4bde1` the generic Array methods take lengths and indices up to 2^53 - 1 as `u64`. A read past u32 goes through `get_index`, a write through `set_index` or `create_data_index`, and a new plain array's larger index through `store_index`. `extend_length` limits a new array to 2^32 - 1 through `store_array_length`. `array_create_length` is ArrayCreate's check, which the four copy methods make before they read the receiver. `splice` is rewritten on 64-bit indices.
- `2453c888` `Array.fromAsync` throws a RangeError for a non-constructor receiver whose array-like length is above 2^32 - 1, before it fills the result.
- `581982f4` Map, Set, WeakMap and WeakSet (`collections.rs`). A collection's store is a heap array: entries as key, value and next-entry triples, a bucket array, live and total counts, and a kind. A deleted entry keeps its slot with a hole key so iterators stay valid, and a key hashes by content, bits, or a hidden identity number (`OBJECT_HASH`). %IteratorPrototype% carries the `Iterator` toStringTag accessor.
- `2e4bc183` the BigInt type. A BigInt is a value with its own tag (`TAG_BIGINT`), whose payload is an object of kind `Kind::BigInt { negative }` holding its limbs as elements. The arithmetic is in `bigint.rs` (Knuth division, two's-complement bitwise operators, floor shifts, exact rounding to a number). `numeric_binary` and `numeric_unary` serve the interpreter's operators, and `ToNumeric` is its own instruction, so update expressions keep the BigInt while unary plus throws. A literal is a string constant turned into a BigInt by `BigIntLiteral` on each evaluation, because the collector does not mark object constants (see below). `bigint_builtins.rs` holds BigInt, asIntN, asUintN and the prototype methods.
- `60c988ee` heap: trace typed array buffers and proxy targets. The collector now marks and forwards the buffer of a typed array and the target and handler of a proxy, which live in the object's kind. A view or proxy whose other references were gone read a dangling handle after a collection.
- `db44c0a6` ecma: add class heritage with super and new.target. The parser reads `extends`, `super(...)`, `super.name` and `super[key]`, and `new.target`. The compiler and interpreter link the classes, bind `this` in derived constructors, set home objects, and pass `new.target` through `super(...)`. The commit message lists the early errors and the forms still unsupported.
- `f0c5d1b5` functions: map sloppy arguments objects to their parameters. A sloppy function with a simple parameter list keeps its parameters in its environment, and its arguments object is `Kind::Arguments { env, map }`, whose `map` gives each mapped index the environment slot of its parameter. `Heap::element`, `set_element`, `map_argument` and `unmap_argument` read and write through the mapping, and `Instr::MapArgument` links the indices after the scope opens. A redefinition that makes an index an accessor, or non-writable, non-enumerable or non-configurable, breaks its mapping, and so does a delete (`define_property` and `delete_property` in `ops.rs`).
- `c9ed3771` functions: box a primitive this for sloppy functions. `push_frame` replaces a primitive `this` with its wrapper in sloppy code, as ToObject requires, and a strict function still receives the primitive.
- `18d2cd68` docs: refresh the Test262 baseline, ledger and handover. The baseline had been stale since `301fcdff`.
- `31b03541` regexp: let one group name repeat across alternatives. Two groups may share a name when they sit in different alternatives of the same disjunction, tracked by a path of (disjunction, alternative) pairs (`may_share_name` in `regexp.rs`). A backreference to a shared name reads the group that took part (`back_reference`), and the groups object takes that group's value, in order of first appearance (`group_names`).
- `b43a011e` regexp: fill the indices array of a match under the d flag (`indices_array` and `index_pair` in `regexp_builtins.rs`).
- `599197af` regexp: add the `\p` and `\P` property escapes. `unicode_property_data.rs` is generated by `scripts/generate-unicode-properties.js` from Node's Unicode 17.0 data (the same version as QuickJS-NG's tables), with names and aliases from QuickJS-NG's `unicode_gen_def.h`. Node's `\p{...}` checks each name, so 38 General_Category values, 175 Script and Script_Extensions values and 53 binary properties remain. `Katakana_Or_Hiragana` is excluded, as ECMA-262 excludes it. Properties of strings are not supported.
- `7d4c7fce` regexp: accept the `v` flag with set notation in classes. Nested classes, `&&`, `--`, `\q{...}` and the reserved-punctuator rules are parsed by `class_v` in `regexp.rs`, and a class's strings match longest first (`class_set_match`). `unicodeSets` and the `flags` string report `v`.
- `0498652e` docs: refresh the Test262 baseline, ledger and handover for the RegExp batches.
- `bdd338ca` functions: add async generator objects, and yield* delegation. The bundled commit has two concerns, which its message says. An async generator is a `Kind::AsyncGenerator` whose requests wait in a queue (`ASYNC_GENERATOR_QUEUE`), and `async_generator.rs` runs the body for the request at the front: a yield or the end of the body completes it (`complete`), `drain` finishes the rest, and `resume` awaits a return value at a yield first. The body's `await` goes through the async-function handlers, which now recognise an async generator (`await_settled`). `AsyncGeneratorStart` creates the generator. A yield operand and a `return` value are awaited by the compiler (`async_generator` in `FnState`). `yield*` compiles to a loop of `DelegateStart`, `DelegateCall`, `DelegateCheck` over four registers (`yield_star` in `compiler/emit.rs`). A sync iterable inside an async generator is wrapped by `create_from_sync`, whose `AsyncFromSyncIteratorPrototype` natives settle each step's value. `for await` is still unsupported (`parser.rs`).
- `2593c9b1` docs: refresh the Test262 baseline and handover for async generators.
- `136eabc1` functions: add the with statement, checking its object first. A sloppy `with` keeps its object in a hidden binding (`%withN`, captured so closures reach it). Each identifier access inside the body checks the enclosing objects innermost first (`load_name`, `store_name`, `with_scopes_for`, `typeof_in_with`), through `WithHas` (HasProperty plus `@@unscopables`, in `with_binding_visible`) and then `GetNamed`/`SetNamed`. A binding declared inside the `with`, or inside a function nested in it, shadows the object, so only the `with` statements outside that binding are checked (`binding_location`). Strict code rejects `with` at compile time.
- The commit after `136eabc1` records the baseline (8182 lines), the ledger and this handover.

Verification performed: `cargo test -p acro-ecma` (debug and `--release`, 118 tests each), clippy `-D warnings`, `cargo fmt --check`, `./scripts/assert-no-ci.sh`, and the six-subset ledger check after each commit.

Verification for `d239ae9b`: `cargo test -p acro-ecma` green (the `language` suite has 72 tests, and the `differential` QuickJS comparison gained five programs); `clippy -D warnings` clean; `cargo fmt --check` clean; `./scripts/assert-no-ci.sh` passes; the six-subset ledger shows 0 regressions. The baseline grew by 344 lines and lost none. Node v25.9.0 (V8) checked the wrapper and `toFixed` expectations.

Verification for `fb3d9be7`: `cargo test -p acro-ecma` green (`language` 74 tests; `differential` gained three programs); `clippy -D warnings` and `cargo fmt --check` clean; six-subset ledger 0 regressions; the baseline grew by 1330 lines and lost none. Node v25.9.0 (V8) checked the expected values. Collection cannot run while a native frame is active (`gc_inhibit` in `vm.rs`), so raw references held across `call_value` are safe.

Verification for `2661f3e6`: `cargo test -p acro-ecma` green (`language` 75 tests; `differential` gained two mutator programs); `clippy -D warnings` and `cargo fmt --check` clean; six-subset ledger 0 regressions. The regressions found on the way (a string receiver's `pop`, a read-only `length`, the 2^53 - 1 limit, and `shift` on a function) were fixed in the methods, not in the baseline. The baseline grew by 256 lines and lost none.

Verification for `bcfdc1d2`: `cargo test -p acro-ecma` green (`language` 76 tests); `clippy -D warnings` and `cargo fmt --check` clean; six-subset ledger 0 regressions; the baseline grew by 91 lines and lost none. A `Array.from` regression appeared while `Array.from` ignored `this`: the test expected a TypeError from a constructor that the engine never ran, so the fix was to construct the receiver, not to change the baseline.

Verification for `1016695e`, `a6f69c41` and `426ce66a`: `cargo test -p acro-ecma` green (`language` 92 tests, including the new species, spreadable, unscopables, `String.raw` and receiver tests); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7249 passes and 0 regressions, and the baseline grew from 7073 to 7249 lines across the three commits without losing one. Node v25.9.0 under `TZ=UTC` checked the expected values.

Verification for `b227dbae` and `a7564c6f`: `cargo test -p acro-ecma` green (`language` 88 tests, with `date_objects_and_their_methods` covering the Date methods); `clippy -D warnings`, `cargo fmt --check` and `./scripts/assert-no-ci.sh` clean; the six-subset ledger shows 7073 passes and 0 regressions. The expected values come from node v25.9.0 under `TZ=UTC`. Without `TZ=UTC`, node reports the local offset, which made one expectation wrong during this batch. The Date directory was measured separately and is not part of the union numbers.

Verification for `842daa7e`, `1d23b249`, `8489dad8`, `1e22f99f` and `132cd59a`: `cargo test -p acro-ecma` green (`language` 99 tests, including `generator_functions_suspend_and_resume`, `promise_reactions_run_in_order_after_the_script`, `async_functions_await_and_settle_their_promises`, `object_literal_accessors_define_getters_and_setters`, `global_parse_functions_and_symbol_keys` and `array_index_accessors_grow_length_and_primitives_read_no_symbols`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7420 passes and 0 regressions, and the baseline grew from 7249 to 7420 lines. Every expected value came from node v25.9.0 under `TZ=UTC`, except one `split` case, which follows test262 because node reads the symbol the spec forbids.

Verification for `b59b3936`, `51eb4705`, `55843768` and `29e13e46`: `cargo test -p acro-ecma` green (`language` 103 tests, including `promise_combinators_settle_in_node_order`, `template_literals_join_their_substitutions`, `default_and_rest_parameters` and `indirect_eval_runs_scripts_in_the_global_scope`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7455 passes and 0 regressions. Expected values came from node v25.9.0 under `TZ=UTC`.

Verification for `a51735d7` and `b0fc9710`: `cargo test -p acro-ecma` green (`language` 105 tests, including `destructuring_declarations_and_parameters` and `array_from_async_collects_each_kind_of_source`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7502 passes and 0 regressions. Expected values came from node v25.9.0 under `TZ=UTC`.

Verification for `9e1132dd`, `c8304569` and `5948ecd4`: `cargo test -p acro-ecma` green (`language` 110 tests at `5948ecd4`, including `spread_in_array_literals_and_calls`, `string_iterator_steps_by_code_point`, `object_value_of_and_regexp_search_arguments`, `global_value_properties_are_fixed` and `string_match_all_and_regexp_iterator`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7536 passes and 0 regressions, and the baseline grew from 7502 to 7536 lines without losing one. Expected values came from node v25.9.0 under `TZ=UTC`.

Verification for `f82cad98`: `cargo test -p acro-ecma` green (`language` 111 tests, including `async_arrow_functions_await_and_keep_this`, whose job order node v25.9.0 confirmed under `TZ=UTC`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7549 passes and 0 regressions, and the baseline grew from 7536 to 7549 lines without losing one.

Verification for `15463220`: `cargo test -p acro-ecma` green (`language` 112 tests, including `function_constructor_builds_functions_in_the_global_scope`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; `./scripts/assert-no-ci.sh` clean; the six-subset ledger shows 7563 passes and 0 regressions, and the baseline grew from 7549 to 7563 lines without losing one.

Verification for `d51ef4c7`: `cargo test -p acro-ecma` green (`language` 113 tests, including `strict_code_keeps_this_and_throws_on_refused_writes`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7582 passes and 0 regressions, and the baseline grew from 7563 to 7582 lines without losing one. Seven `onlyStrict` gap paths remain.

Verification for `33c4aec5`: `cargo test -p acro-ecma` green (`language` 114 tests, including `finally_blocks_run_on_every_exit`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; `git diff --check` clean; the six-subset ledger shows 7592 passes and 0 regressions, and the baseline grew from 7582 to 7592 lines without losing one.

Verification for `b89471db`: `cargo test -p acro-ecma` green (`language` 115 tests, including `array_from_reads_iterables_and_array_likes`, whose expected values node v25.9.0 confirmed; `array_flat_from_and_copy_methods` now expects the spec's constructor argument for an array, which node confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7611 passes and 0 regressions, and the baseline grew from 7592 to 7611 lines without losing one.

Verification for `d792ac05` and `3be11a50`: `cargo test -p acro-ecma` green (`language` 117 tests, including `accessors_capture_the_outer_bindings_they_use` and `classes_without_heritage_define_their_members`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7627 passes and 0 regressions, and the baseline grew from 7611 to 7627 lines without losing one. `d792ac05` leaves the baseline unchanged.

Verification for `f3faa5f4`: `cargo test -p acro-ecma` green (`language` 118 tests, including `functions_have_a_length_that_stops_at_the_first_default`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7653 passes and 0 regressions, and the baseline grew from 7627 to 7653 lines without losing one.

Verification for `2a72ec01`: `cargo test -p acro-ecma` green (`language` 119 tests, including `async_generator_functions_parse_and_redeclare_like_generators`, whose parse and early-error results node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7670 passes and 0 regressions, and the baseline grew from 7653 to 7670 lines without losing one.

Verification for `8e212bec` and `6317277e`: `cargo test -p acro-ecma` green (`language` 121 tests, including `array_mutators_throw_when_a_write_is_refused` and `refused_prototype_changes_and_assigns_throw`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7673 passes and 0 regressions, and the baseline grew from 7670 to 7673 lines without losing one.

Verification for `dfb833b4`: `cargo test -p acro-ecma` green (`language` 122 tests, including `object_from_entries_and_array_from_close_the_iterator_on_entry_errors`, whose entry-error values node v25.9.0 confirmed; the non-object `next` case follows Test262, because node closes the iterator there); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7686 passes and 0 regressions, and the baseline grew from 7673 to 7686 lines without losing one.

Verification for `f9ec8981` and `b0beed80`: `cargo test -p acro-ecma` green (`language` 124 tests, including `object_assign_wraps_primitives_and_copies_string_indices` and `array_fill_boxes_its_receiver_and_throws_on_a_frozen_array`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7695 passes and 0 regressions, and the baseline grew from 7686 to 7695 lines without losing one.

Verification for `e8bcdf5f` and `cd9b5bc5`: `cargo test -p acro-ecma` green (`language` 126 tests, including `match_results_name_the_string_they_matched` and `is_regexp_reads_symbol_match_before_the_brand`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7703 passes and 0 regressions, and the baseline grew from 7700 to 7703 lines without losing one.

Verification for `a18593b4` and `a38dc1df`: `cargo test -p acro-ecma` green (`language` 128 tests, including `array_of_constructs_its_result_from_this` and `object_assign_copies_enumerable_symbol_keys`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7716 passes and 0 regressions, and the baseline grew from 7703 to 7716 lines without losing one.

Verification for `f5996931` and `70c2b435`: `cargo test -p acro-ecma` green (`language` 130 tests, including `define_properties_stores_array_index_names_as_elements` and `uri_functions_encode_and_decode_utf8_escapes`, whose outputs node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7740 passes and 0 regressions, and the baseline grew from 7716 to 7740 lines without losing one.

Verification for `5cb69078` and `ac975037`: `cargo test -p acro-ecma` green (`language` 132 tests, including `math_sum_precise_rounds_the_exact_sum_once` and `array_to_locale_string_calls_each_element_method`; node has no `Math.sumPrecise`, so its values follow the specification); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7755 passes and 0 regressions, and the baseline grew from 7740 to 7755 lines without losing one.

Verification for `eb68fbfe`: `cargo test -p acro-ecma` green (`language` 133 tests, including `strict_deletes_throw_and_index_stores_reach_inherited_setters`, whose expected values node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7763 passes and 0 regressions, and the baseline grew from 7755 to 7763 lines without losing one.

Verification for `6c4778e6`: `cargo test -p acro-ecma` green (`language` 134 tests, including `proxies_forward_to_their_handler_traps`, whose outputs node v25.9.0 confirmed); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7806 passes and 0 regressions, and the baseline grew from 7763 to 7806 lines without losing one.

Verification for `8565198f`, `5744ebb8`, `bc303376`, `e03140d2` and `099ef4c8`: `cargo test -p acro-ecma` green (`language` 138 tests at `099ef4c8`, including `array_length_stays_logical_beyond_the_element_store`, `switch_completion_value_starts_undefined`, `own_key_listings_and_proxy_invariants_follow_the_spec` and `native_errors_inherit_error_and_tags_follow_the_proxy_target`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7887 passes and 0 regressions, and the baseline grew from 7806 to 7887 lines without losing one. Expected values came from node v25.9.0 under `TZ=UTC`. The regressions found on the way (a dense-store out-of-memory in `x[2^k - 2]`, a String object refusing `freeze`, and an array's `length` missing from a proxy's default `ownKeys`) were fixed in the engine, not in the baseline. `crates/acro-ecma/examples/probe.rs` is a scratch probe that is not part of any commit.

Verification for `581982f4` and `2e4bc183`: `cargo test -p acro-ecma` green (`language` 193 tests at `2e4bc183`, including `map_and_set_key_by_value_and_keep_their_order` and `bigint_arithmetic_bitwise_conversions_and_comparisons`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7991 passes and 0 regressions. Map and Set were checked against node v25.9.0 on a broad probe and under collection (20,000 object keys across garbage collections). The BigInt type was checked on 7,500 random operator results from a deterministic generator, every line equal to node v25.9.0, and on the conversion and error cases. Two faults were found on the way and fixed in the engine: deleted Map entries read back as undefined (the element store reports a hole as absent), and a BigInt literal stored as an object code constant, which the collector would not have marked in a release build.

Verification for `8a2908a7`, `cc784299`, `cbaae0d6`, `0f323706`, `d23cfd96`, `0dea474c`, `3f95b887`, `18d4bde1` and `2453c888`: `cargo test -p acro-ecma` green (`language` 191 tests at `18d4bde1`, including `generator_return_runs_the_finally_blocks_around_the_yield`, `function_prototype_array_species_and_number_formats`, `key_order_prototype_walks_and_function_kind_tags`, `arrow_parameters_take_rest_defaults_and_patterns` and `generic_array_methods_take_lengths_past_u32`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 7956 passes and 0 regressions. Expected values came from node v25.9.0 under `TZ=UTC`, except `Number.prototype.toLocaleString`, which is locale-free by design. Regressions found on the way were fixed in the engine: a generator's `return` skipped finally blocks, which the `Array.fromAsync` close case needed; a `GeneratorFunction` tag without its constructor (the constructors now exist); a String object refusing `freeze`; an `ownKeys` result that dropped a key of a non-extensible target was accepted; and an expectation that a deleted function `length` reads `undefined`, which node reads as 0. Across all the commits since `6c4778e6`, the baseline grew from 7806 to 7956 lines without losing one.

Verification for `60c988ee` and `db44c0a6`: `cargo test -p acro-ecma` green (`language` 150 tests, including `derived_classes_bind_this_through_super`, `derived_constructors_check_this_and_their_result` and `new_target_and_super_members_follow_their_function`; `heap_roots` 2 tests, which abort on the previous collector; the parser tests `heritage_and_super_follow_their_context` and `unsupported_features_are_reported_as_such`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset ledger shows 8104 passes and 0 regressions, and the baseline grew from 8023 to 8104 lines without losing one. Node v25.9.0 was not run for this batch, so the class expectations come from the specification and from the Test262 files. The collector fault was found by the `resizable-buffer` tests: a typed array kept only a raw buffer index, which the collector neither marked nor forwarded, and proxies had the same gap.

Verification for `f0c5d1b5` and `c9ed3771`: `cargo test -p acro-ecma` green (`language` 165 tests, including `sloppy_arguments_are_mapped_to_their_parameters`, `defining_a_mapped_argument_as_read_only_breaks_its_mapping`, `mapped_arguments_keep_their_parameters_across_collections` and `sloppy_functions_box_a_primitive_this_and_strict_ones_do_not`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset gate shows 8168 passes and 0 regressions. The mapping-only tree was built and tested on its own before it was committed, because the two changes share `vm.rs` and `language.rs`. The collection test fails when the collector's arguments mark arm is disabled, so it does exercise the mapping under collection. The six Object/defineProperty mapped cases and `thisarg-primitive-sloppy` pass in the gate. Node was not run for these two commits; the expected values follow ECMA-262 and the Test262 files that cover them.

Verification for `31b03541`, `b43a011e`, `599197af` and `7d4c7fce`: `cargo test -p acro-ecma` green (`language` 169 tests, including `duplicate_named_groups_share_a_name_across_alternatives`, `unicode_property_escapes_match_the_named_code_points` and `v_flag_sets_and_strings_follow_the_specification`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset gate shows 8175 passes and 0 regressions. The expected values for the RegExp cases were checked against Node v25.9.0, whose Unicode version is 17.0, the same as the tables. The v-flag cases matched Node on 34 patterns, including the early errors. The property generator checks each name against Node, and its counts (38 General_Category values, 175 scripts, 53 binary properties) follow from the names in QuickJS-NG's definitions. The 5 v-flag gate tests and the 2 duplicate-name tests pass. The `599197af` and `7d4c7fce` split was verified: the property-only tree was built and tested before commit, because both features touch `regexp.rs`.

Verification for `bdd338ca`: `cargo test -p acro-ecma` green (`language` 171 tests, including `async_generators_queue_their_requests_in_order` and `yield_star_delegates_to_sync_and_async_iterators`, whose full drained output node v25.9.0 confirmed; `async_generator_functions_parse_and_redeclare_like_generators` now checks the `AsyncGenerator` tag of a call's result); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset gate shows 8181 passes and 0 regressions. The Array subset is complete: the four async-generator `fromAsync` cases and the two `yield*` cases pass.

Verification for `136eabc1`: `cargo test -p acro-ecma` green (`language` 172 tests, including `with_statements_check_their_object_before_the_bindings_they_shadow`, whose nine results node v25.9.0 confirmed; `source_errors_are_deterministic` now uses `for await` for an unsupported form, and the parser test `unsupported_features_are_reported_as_such` accepts `with`); `clippy -D warnings` and `cargo fmt --check` clean; the six-subset gate shows 8182 passes, the oracle's 8182, with 0 regressions and parity gap 0.

Not verified or not done: Test262 beyond these six subsets; fuzzing; GC stress; allocator fault injection; benchmarks (no performance claim; dictionary-mode built-ins and globals lose inline caches, which is a known regression to measure before the performance gate); `acro-script` integration.

Known gaps and risks, by ledger failure count (Object subset):

- `value is not a function` (3 in the six subsets): missing built-in methods, not yet classified one by one.
- `Array[Symbol.species]` is not defined, so the default constructor path is always used. The lookup itself works for `map`, `filter`, `slice`, `splice`, `concat`, `flat` and `flatMap`.
- User-defined closures have `length` (`f3faa5f4`) but not `name`. Built-in functions have both.
- `with` (`136eabc1`): a call of an unqualified name inside a `with` body passes `undefined` as `this`, where the specification passes the object when the object provides the name. `delete name` inside a `with` body is not checked against the object. Direct `eval` does not exist, so no `with`-scoped eval is possible yet.
- Async generators (`bdd338ca`): an async generator's `prototype` property is not created, as for sync generators, and `%AsyncGeneratorFunction%` has no constructor. `for await` is unsupported. The `yield*` loop does not await the result of `return` when the iterator has no `throw` method and must be closed, and it does not wait for the close either; the async-from-sync wrapper does not close its sync iterator when a value rejects.
- Classes: fields, static blocks and private names are unsupported. Heritage, `super` calls and property reads, and `new.target` work. `super` in an object-literal method, and assignment, update or deletion of a super property, are unsupported. A class method can still be constructed, which the spec forbids, and a named class expression binds its name only inside the constructor, so a method that refers to its class by name fails. A class has no own `name`. `Reflect.construct` ignores its `newTarget` argument, so `new.target` inside the constructor is the target itself.
- A `super(...)` call runs the parent constructor in a nested run with collection inhibited, as `construct_value` already did for native callers. A long-running parent constructor therefore delays collection.
- A class without a constructor forwards its arguments through a spread, so a script that replaces `Array.prototype[Symbol.iterator]` observes the forwarding. The specification forwards the argument list without iterating it.
- `for`-`of` does not call `iterator.return` when its loop exits early. `Array.from` and `Object.fromEntries` close only on an error from an entry, not on a normal early stop, which they never make.
- Arrow heads take rest, default and destructuring parameters. A default that calls a function, or a parenthesis inside a head, such as `(a = f()) => a`, is still a syntax error.
- `Proxy` has its core traps and the `ownKeys`, `getOwnPropertyDescriptor` and `defineProperty` invariants, but not the `getPrototypeOf`, `setPrototypeOf`, `isExtensible` and `preventExtensions` invariants. `Map`, `Set`, `WeakMap` and `WeakSet` are not started. The `Iterator` global and `%IteratorPrototype%[Symbol.toStringTag]` are missing.
- `Function.prototype.toString` returns the native form for every function, since compiled code keeps no source text. `Number.prototype.toLocaleString` and `BigInt.prototype.toLocaleString` ignore locale data.
- BigInt literals allocate a new BigInt on each evaluation (`BigIntLiteral`). Object constants are not allowed in code, because the collector marks code constants after objects; a cached literal would need that ordering changed first.
- A BigInt is an object record with one element per limb, so a large BigInt uses a full Value per limb, and there is no BigInt `asIntN` shortcut beyond the bit-length check.
- Map and Set never compact their entries, so a collection that churns through many distinct keys keeps the deleted slots (a memory growth risk). WeakMap and WeakSet hold their keys strongly.
- Typed arrays and `ArrayBuffer` exist, including resizable buffers. Iteration of a length-tracking view across a shrink, and `Object.freeze` over a resizable buffer, still differ from the oracle. `Symbol`, `RegExp`, `JSON`, `Reflect` and `Date` exist. `matchAll` exists, but its copy skips the species lookup and the observable `flags` getter. Unicode property escapes exist for General_Category, Script, Script_Extensions and the binary properties; properties of strings do not. The `v` flag's set notation exists, without properties of strings. The Date directory's remaining failures are one subclass case and accessor and async method syntax.
- Builtins ignore a refused write (`set_named_with`, `set_keyed`), except the generic Array methods (through `set_index` and `set_length`) and `Object.assign`, which throw. Only bytecode throws in strict code. Direct eval does not exist yet, so no strictness comes from it.
- Lone surrogates are lost when a string is case-mapped (`toLowerCase`/`toUpperCase` go through Rust's `String`).
- Function constructor: the built function has no `name` of `anonymous`, because closures lack `name` (see `15463220`).
- Dictionary mode is the storage for any non-default attribute, so built-in prototypes are dictionaries and lose inline caches.
- Properties of strings (`\p{RGI_Emoji}`, `Basic_Emoji`, `Emoji_Keycap_Sequence` and the other sequence properties) are a syntax error. The `v` flag's string set operations work for `\q{...}` strings only.
- Mapped arguments (`f0c5d1b5`): a redefinition that makes an index non-enumerable or non-configurable breaks its mapping, while the specification keeps the mapping as long as the index stays writable. A parameter then no longer follows that index. Accessor and non-writable redefinitions follow the specification. Sloppy functions with simple parameters that use `arguments` read their parameters through the environment, which is slower than a register.

Next bounded target: measure the Test262 directories outside the six-subset gate against the pinned oracle, starting with the language directories that the gate does not cover, and take the largest gap first. Invariants to keep: safe Rust only; `vendor/rquickjs` stays dev-only; the union baseline stays at 0 regressions, regenerated only with the same `--subset` flags; one concern per commit; no push, PR, or hosted CI without explicit user authorization.

### Full-substitution measurement (2026-11-04, after the six-subset gate reached parity)

The stop hook requires full QuickJS-NG substitution, and the six-subset gate is only part of it. This section records the broader measurement and the batches taken from it.

Measured against the pinned oracle with `--subset test/language` (23,726 tests, 817 skipped as modules): the oracle passes 22,351 and acro-ecma passed 10,888 at the start of this batch, a parity gap of 11,465 (ledger `target/test262-*`, not committed). The largest gap groups are class `elements` (fields, private names, static blocks, about 2,800 tests) and class `dstr` (about 2,400), `for await` (about 1,240), `for-of` iterator close and destructuring, `dynamic-import` (about 530, needs a module loader), `async-generator`, direct `eval`, and `using` declarations. Measured `built-ins` directories one at a time, because `RegExp` aborted the single run on the default 2 MiB worker stack; the runner now gives workers 256 MiB (`62b0ceff`).

Commits since the six-subset gate, in order: `d2509fdc` async generator functions get a prototype and `AsyncGeneratorFunction`; `62b0ceff` runner worker stacks; `9421d93e` logical assignment (`&&=`, `||=`, `??=`), identifiers with `\u` escapes checked against the ID_Start and ID_Continue tables, legacy octal literals and escapes (rejected in strict code at compile time), and optional chaining (member, index, call, `delete`, parenthesized callee receiver); `7ca4d547` object spread and object rest, destructuring assignment with member and index targets, and catch parameter patterns. The last commit's known deviation: an assignment target's object is read after the value, where ECMA-262 reads the target reference first.

The class-fields batch that this paragraph described as in progress was completed in `aace8d50`; see the next section.

### Language batches (2026-11-05, measured against the pinned oracle)

Commits, in order, each green on `cargo test -p acro-ecma`, `clippy -D warnings` and `cargo fmt --check`: `aace8d50` class fields, static blocks and private names; `3de82642` private methods and accessors; `de9486a3` `for await` loops; `397a793e` destructuring assignment targets in `for-in`/`for-of` heads; `b8b59f9e` iterator close for array patterns and `for`-`of` loops on `break`, labeled jumps, `return` and throws; `4ec18e1c` async iterator close for `for await`; `820b2e08` naming of anonymous functions and classes from their bindings; `92443a61` generator parameter patterns bind before the generator object exists; `4e4da6cf` static block home object; `fce12c68` private member targets in `for`-`in`/`for`-`of` heads. `4ec18e1c`, `820b2e08` and `92443a61` were rebuilt from the working tree after a mistaken staging, so each one builds on its predecessor alone.

Design, for the next agent to keep: a class's private names are bindings in a class scope, one `NewPrivateName` per name. Instance private methods and accessors wait in hidden bindings named `%#m`, `%get#m` and `%set#m` and are installed by the instance initializer ahead of the fields; static ones are defined on the constructor when the class is evaluated. Private methods are data slots without `ATTR_WRITABLE`, and private accessors reuse `ATTR_ACCESSOR` with a `Kind::Accessor` pair. Class fields and static blocks move into two synthesized initializer functions (`ClassMemberKind::Initializer`), and `super(...)` runs the instance one after the base's `this` is bound. `for`-`of` loops keep a `LoopIterator` (iterator, closing flag, async flag) on their jump context. `break`, `continue` and `return` close the loops they leave, innermost first, and a `try` with `finally` replays its escapes so that only the loops a replayed jump actually leaves are closed then. An exception in a body closes the iterator through a handler, unless the closing flag is already set, so an error from `return` is not closed twice.

Measured with `--subset test/language` on `92443a61` (23,726 tests, 817 skipped as modules): the oracle passes 22,351 and acro-ecma passes 18,930, a parity gap of 3,424, down from 10,519 at the start of this batch (acro-ecma passed 11,834 then). Measured against the six-subset baseline, the gate reports 8,182 of 8,182 with 0 regressions after every commit that touched the engine. The `built-ins` directories have not been measured on this build; the last `built-ins` run was on an older binary and is not recorded here.

Largest remaining gaps, from `target/measure/language-now.tsv` (not committed): `expressions/dynamic-import` 531 (needs a module loader), `statements/class` 506 and `expressions/class` 412, `expressions/object` 260, `eval-code/direct` 177 (direct eval has no scope access yet), `expressions/assignment` 138, `expressions/arrow-function` 98, `statements/for-of` 97, `expressions/compound-assignment` 89, `statements/function` 83, `block-scope/syntax` 66, `statements/await-using` 64 and `statements/using` 46 (explicit resource management is not implemented), `expressions/async-generator` 57, `statements/with` 53. By message: about 1,145 are negative tests for early errors that the engine accepts (for example escaped `async`, `await` and `yield` in the wrong context, strict-body rules), 593 are `SyntaxError`s from syntax the engine rejects (object literals, assignment forms, arrow parameters), 195 expect a `SyntaxError` that is never thrown.

Known gaps verified against node after this batch: `arguments` inside a class field initializer is accepted, and node reports a SyntaxError; `o.#y` for an undeclared `#y` is accepted, and node reports a SyntaxError. Both are early errors that the parser does not check yet. Two later commits fixed what the first measurement had missed: `4e4da6cf` gives static blocks a home object, so `super.x` in a static block works (it had been an internal fault), and `fce12c68` accepts private member targets in `for`-`in` and `for`-`of` heads (it had been a SyntaxError).

Next bounded target: the early-error family, since it is the largest single message group (about 1,145 tests). Start with escaped contextual keywords (`async`, `await`, `yield`, `let`, `static`) and strict-mode restrictions on binding names, in `crates/acro-ecma/src/parser.rs`. Measure with `--subset test/language/expressions/object --subset test/language/expressions/assignment --subset test/language/arrow-function` as well, because they share the object-literal and cover-grammar paths. Invariants to keep: safe Rust only; `vendor/rquickjs` stays dev-only; the six-subset baseline stays at 0 regressions and is regenerated only with the same `--subset` flags; one concern per commit; no push, PR or hosted CI without explicit user authorization.

Verification performed for this section: `cargo test -p acro-ecma` (182 tests in `language`), `cargo clippy -p acro-ecma --all-targets -- -D warnings`, `cargo fmt -p acro-ecma -- --check`, `./scripts/assert-no-ci.sh`, the six-subset gate with `--check` on the final tree, and the language and class directory measurements. Expected values came from node v25.9.0; where node disagreed with my first expectation, node's value was used. Not performed: a `built-ins` measurement on this build, `cargo test --release`, and any check of the probe harness's async results beyond the regression tests.

### Built-ins measurement and the batches after the language batches (2026-11-05)

Commits after `92a6c361`, in order, each green on `cargo test -p acro-ecma`, clippy and fmt, and each gated with 8,182 of 8,182 six-subset passes and 0 regressions: `a886cf4f` arguments in class initializers and undeclared private names are early errors; `646887ba` escaped reserved words are a distinct token that property names accept, `yield` is an identifier outside generators and strict code, and arrow heads are recognized by the `=>` after the matching `)`; `ac5d8d77` numeric separators after a leading zero are errors; `d52be4c4` block-scope function repeats and `var` hoisting clashes; `c8405220` class field names, computed field keys converted once with `ToPropertyKey`, and refused field definitions throw; `dbb855ac` strict `eval` and `arguments` bindings and assignments; `14d30930` `delete name` inside `with`; `efa24355` read-only `lastIndex` writes throw.

Measured with `--subset test/language` on `c8405220`: the oracle passes 22,351 and acro-ecma passes 19,840, a gap of 2,514 (from 3,424 at `92443a61` and 10,519 at the start of this batch). Measured per directory with `--subset test/built-ins/<dir>` on `c8405220` (21,206 tests in 62 directories): the oracle passes 15,871 and acro-ecma passes 13,813, a gap of 2,067. The largest gaps are `Iterator` 635 (the iterator helpers: acro-ecma passes 18 of 653), `Promise` 230, `Atomics` 205 (acro-ecma passes none), `Set` 155 (set methods), `AsyncDisposableStack` 103 and `DisposableStack` 92 and `SuppressedError` 21 (explicit resource management: none pass), `Function` 87, `TypedArray` 68, `Uint8Array` 60, `Proxy` 56, `Error` 49, `DataView` 48, `Map` 42, `ArrayBuffer` 38.

Two directories are not measured yet. `RegExp` and `TypedArrayConstructors` each aborted a full run: the first with memory use that grew to about 4.6 GB and no completion, and the second at 26 CPU minutes without completion. Running every test file of `TypedArrayConstructors` through the probe with an 8-second limit found none slow, so its hang is not in the test bodies alone. The first `RegExp` hang was a real defect, a `lastIndex` write that was ignored where the specification throws, and it is fixed in `efa24355`. The per-test deadline does not interrupt the native regex matcher, so a long property-escape match can run past it; that is a known risk.

Verification performed: the six-subset gate on `c8405220` and on the HEAD commit (8,182 of 8,182, 0 regressions); `cargo test -p acro-ecma` on each commit; clippy `-D warnings` and `cargo fmt --check` on each commit. Node v25.9.0 supplied every expected value. Not performed: the full `RegExp` and `TypedArrayConstructors` measurements, `cargo test --release`.

Superseded: the iterator helpers were done in `4b954c64` and `728aa060`; see the section after the next one. The previous target was: the iterator helpers, the largest built-ins gap (about 635 tests, with acro-ecma passing 18 of 653). They are the `Iterator` constructor and its prototype methods `map`, `filter`, `take`, `drop`, `flatMap`, `reduce`, `toArray`, `forEach`, `some`, `every`, `find`, and `Iterator.from`. Start in `crates/acro-ecma/src/builtins.rs` where the other iterator prototypes are set up. Invariants to keep: safe Rust only; `vendor/rquickjs` stays dev-only; the six-subset baseline stays at 0 regressions; one concern per commit; no push, PR or hosted CI without explicit user authorization.

### Built-ins batches after the Set methods (2026-11-05)

Commits on `claude/acro-ecma-engine-2026-11-03`, in order (local, not pushed, no PR): `4b954c64` Iterator global and helpers; `728aa060` Iterator proposal methods and `Symbol.dispose`; `ba21c800` error cause, `Error.isError`, `Map.groupBy`, `Map.prototype.getOrInsert`, `Promise.withResolvers`, `Promise.try`; `d6ec76f7` Set methods. The gate and measurement results for those four are in the earlier notes, not re-measured here.

`f5a9b6e2` is an accident and does not build on its own. A background job committed the Atomics wiring in `builtins.rs` and the Atomics test under the Set-methods subject line. `builtins.rs` names `crate::atomics`, which `lib.rs` did not declare at that commit. History was not rewritten; `5fc3962c` is the first commit after it where the tree builds. Before anyone shares the branch, squash or reword `f5a9b6e2` into `5fc3962c` with an explicit instruction. Background jobs must not run `git commit`.

Then, each gated with the six-subset run (8182 of 8182, 0 regressions):

- `5fc3962c` Atomics. `Atomics.wait` validates and converts its arguments and then throws, because the thread is a browser main thread that may not block (AgentCanSuspend is false), matching the oracle's `CanBlockIsFalse` results. Seven `CanBlockIsTrue` tests that a non-blocking `wait` had passed now fail, as they do for the oracle. `built-ins/Atomics`: oracle 205, acro-ecma 204, gap 1 (`notify/immutable-buffer-returns-0.js`: the runner has no immutable ArrayBuffer factory). Not implemented: `Atomics.waitAsync` (101 failing tests), and the agent-based `wait`/`notify` tests, which need `$262.agent`.
- `4a2a8913` `Promise.any`; `Promise.all`, `race`, `allSettled` and `any` take their result from `NewPromiseCapability(this)`; `Promise.resolve` returns its argument only when its constructor is the receiver; an abrupt step during iteration closes the iterator. The promise constructor takes its prototype from `new.target`. `Promise.any` rejects with an AggregateError without an own `message`: the specification gives none, and node adds one. Test262 has no message requirement.
- `0068c9e9` internal promise functions (resolve, reject, executor, element) get the own `length` and `name` that the native table gives them.
- `0f894073` `then` looks up `SpeciesConstructor(this, %Promise%)`; an intrinsic or null species keeps the internal derived promise; any other species gets a capability whose record the reaction settles. `finally` looks up the species before it checks `onFinally`.
- `da1198ec` `Promise.withResolvers` and `Promise.try` take their promise from the receiver's capability; `Promise.try` throws for a non-object receiver. An abrupt step during iteration keeps its reason before the close, because a throwing `return` would otherwise replace it.
- `098e7fab` the finally value thunk and thrower have length 0.
- `5a534f59` a bound function whose target is a constructor is a constructor. `new` on it, and `Reflect.construct` with it as new.target, construct the target with the bound arguments; when the bound function is the new.target, the target is used instead. One bind test that expected `new` on a bound function to throw is corrected: node constructs it.

Measured: `built-ins/Promise` (732 tests, oracle 642 passing): 585 at `4a2a8913`, 615 at `0068c9e9`, 626 at `0f894073`, 639 at `da1198ec`, and all 642 at `5a534f59`. `built-ins/Function/prototype/bind`: oracle 97, acro-ecma 81; the 16 gaps are the bound function's own `length` and `name` (for example `instance-length-*` and `instance-name-*`), the `length` argument handling (infinite and oversized targets), and the restricted `caller` and `arguments` properties (`15.3.4.5-20-*`, `15.3.4.5-21-*`, `BoundFunction_restricted-properties.js`).

Verification performed: `cargo test -p acro-ecma` on each commit (202 `language` tests at `5a534f59`); clippy with `-D warnings` and `cargo fmt --check`. Expected values came from node v25.9.0; the AggregateError `message` and the `Atomics.wait` results are the two deliberate differences from node, as above.

Verification not performed: `cargo test --release`; full measurements of other built-ins directories since `c8405220`, including `RegExp` and `TypedArrayConstructors`.

Superseded: the bind gaps listed above were closed by `0b91fc43`, which is measured in the next section; the `Iterator` work was done in `e90b9801`, `8f5726ad` and `8f20c194`. The target that followed was explicit resource management.

### Built-ins batches after the bind and Iterator work (2026-11-05)

Commits after `92d9bb64`, in order, each gated with the six-subset run (8182 of 8182, 0 regressions) and checked with `cargo test -p acro-ecma`, clippy `-D warnings` and `cargo fmt --check`: `0b91fc43` gives bound functions their own `length` and `name` (computed from the target as ECMA-262 specifies), and gives `Function.prototype` the `caller` and `arguments` accessors, which share one `%ThrowTypeError%`. Its commit message says the bind directory has 16 gaps left in the length-argument cases; that is wrong. `built-ins/Function/prototype/bind` passes 97 of 97 after this commit, and the 16 gaps were the length, name and restricted-property cases it closed. `d4d0c437` makes `instanceof` consult `Symbol.hasInstance` and adds `Function.prototype[Symbol.hasInstance]`. `e90b9801` adds `Iterator.concat`; a suspended helper now runs its close as a resumption, so a re-entrant call throws. `8f5726ad` adds `Iterator.zip` and `Iterator.zipKeyed`; padding is read when the zip is made. `8f20c194` keeps the reason when a helper's close throws and matches the argument rules of `Iterator` (abstract constructor, length 0 for `Iterator` and `toArray`, non-integral `skippedElements` is a TypeError, a finite `take`/`drop` limit above `Number.MAX_SAFE_INTEGER` is a RangeError while `Infinity` is accepted).

Measured with `--subset` per directory: `built-ins/Iterator` 653 of 653 (full parity; oracle 653, 654 in all); `Iterator/zip` and `Iterator/zipKeyed` 82 of 82; `Iterator/concat` 32 of 32; `built-ins/Promise` 642 of 642; `built-ins/Function/prototype/bind` 97 of 97; `built-ins/Function` (509 tests, oracle 495) 460 of the oracle's 495 at `d4d0c437`, the 35 remaining gaps being the constructor and call-site cases, `toString` detail and `Function.prototype` property order; `built-ins/Atomics` 204 of 205 (oracle 205). Explicit resource management is at 0 of 216 (`DisposableStack` 92, `AsyncDisposableStack` 103, `SuppressedError` 21 tests).

Node does not match every pinned case. Node does not throw for `take(Number.MAX_SAFE_INTEGER + 1)`, which Test262 requires to throw; node adds an own `message` to `Promise.any`'s AggregateError, which the specification does not. `Atomics.wait` throws here where node would block. The engine follows the pinned Test262 and the specification in each case.

Next bounded target: explicit resource management built-ins, `DisposableStack`, `AsyncDisposableStack` and `SuppressedError` (216 tests, all failing). Then the `using` and `await using` declarations in `language/statements/using` and `await-using`, which need the compiler and parser to dispose resources at block exit. Then `Float16Array` and the DataView float16 methods, `Uint8Array` base64, Proxy invariants, `JSON.rawJSON`/`isRawJSON`, and the first full measurements of `RegExp` and `TypedArrayConstructors`, which were not measured in this session. Invariants to keep: safe Rust only; `vendor/rquickjs` stays dev-only; the six-subset gate stays at 0 regressions, run with the same `--subset` flags; one concern per commit; no push, PR or hosted CI without explicit user authorization. Process note: a background job must not run `git commit` (that is how `f5a9b6e2` happened).

### Explicit resource management and the full language measurement (2026-11-05)

Commits after `f6e4b755`, in order, each gated (8182 of 8182, 0 regressions) and checked with `cargo test -p acro-ecma`, clippy and fmt: `57150988` adds `DisposableStack`, `AsyncDisposableStack` and `SuppressedError`. `built-ins/DisposableStack`, `AsyncDisposableStack` and `SuppressedError` pass 216 of 216 (oracle 216 of 219). The private record slot `DISPOSABLE_STACK` is a new engine name, so `DISPOSE` and `ASYNC_DISPOSE` moved to atoms 44 and 45. `dd7f32c7` applies the parameter early errors to function declarations and expressions, class and object methods, and accessors (duplicate names, a non-simple list with a `'use strict'` directive, getter and setter arity). Before this, only arrows checked duplicates.

Full `--subset test/language` measurement at `57150988` (23,726 tests, 817 skipped as modules): the oracle passes 22,351 and acro-ecma passes 20,059, a gap of 2,295, with 3 acro-ecma-only passes. The gap by directory: `expressions/dynamic-import` 531 (needs a module loader), `statements/class` 254 and `expressions/class` 198, `eval-code/direct` 177 (direct eval has no scope access), `expressions/object` 127, `statements/for-of` 82, `expressions/compound-assignment` 66, `statements/await-using` 64 and `statements/using` 46, `expressions/assignment` 42, `statements/function` 39, `expressions/async-generator` 37, `statements/if` 36, `statements/for-in` 34, `statements/for-await-of` 32. About 950 of the 2,295 are parser-side: 517 accept code that should be an early error, 186 expect a SyntaxError that is not thrown, and 246 reject valid code. The class gap is mostly early errors on private names (`delete this.#x`, `# x`, `#constructor`, `super.#x`, private names in object destructuring) and async generator private methods.

Next bounded target, in order: (1) private-name early errors in `crates/acro-ecma/src/parser.rs` (about 50 tests in `statements/class/elements/syntax` and `expressions/class/elements/syntax`); (2) the cover grammar: `({ a = 1 })` outside a pattern, and duplicate `__proto__` outside a pattern, in `expressions/object`; (3) strict reserved words as identifier references in strict code (`'use strict'; ({ implements })`); (4) `using` and `await using` declarations, which need a desugaring into `try`/`catch`/`finally` with an internal dispose instruction, since the compiler has no per-block disposal. Invariants to keep: safe Rust only; `vendor/rquickjs` stays dev-only; the six-subset gate stays at 0 regressions, run with the same `--subset` flags; one concern per commit; no push, PR or hosted CI without explicit user authorization.

### Parser early errors (2026-11-05)

Commits after `662abd62`, each gated (8182 of 8182, 0 regressions) and checked with `cargo test -p acro-ecma`, clippy and fmt: `bc7af884` rejects private names where the grammar forbids them (`delete` of a private member, `#constructor`, `super.#x`, a private name in an object pattern, whitespace after `#`); the class directories have 267 failures left of 8,379 the oracle passes, down from 452. `9fd33688` makes an initializer on a for-of binding a SyntaxError, where it was unsupported. The for-of and for-await-of gap fell from 114 to 96; the commit message says acro-ecma passes 1,870 of the oracle's 1,983, but the gap arithmetic gives 1,869 before and 1,887 after, so the message's "up from 1,870" is off by one. `8d7251d9` rejects `implements`, `interface`, `package`, `private`, `protected`, `public`, `static` and `yield` as strict-mode binding names, identifier references and object shorthand properties.

Later commits: `f16b0042` makes async and generator function declarations invalid as an if branch, loop body or label, and a plain function invalid as a loop body or in strict code (`statements/if`, `labeled`, `while` and `do-while` together: 127 of 160, gap 33). `d7d265af` makes a plain function in an if branch a block, which is Annex B.3.4's scoping; Annex B.3.3 (the `var` binding for a function declared in a block, and for a labelled function) is not implemented, so `{ function f() {} } f()` still throws a ReferenceError where node returns the function. A fresh full `test/language` run at `6c73704d` gives acro-ecma 20,408 of the oracle's 22,351, a gap of 1,946 (from 2,295), with `dynamic-import` 531, `eval-code/direct` 177, `statements/class` 160, `expressions/class` 107, `expressions/object` 81, `statements/for-of` 73, `expressions/compound-assignment` 66, `await-using` 64, `using` 46, `statements/if` 36, `expressions/assignment` 35, `statements/for-in` 34 at the top; its compound-assignment failures are runtime reference-order bugs (about 22 expect a TypeError and get a Test262Error), not parser work.

Not yet done, in order of size: the cover grammar, so that `({ a = 1 })` and a duplicate `__proto__` are errors outside a pattern (`expressions/object`, about 10 tests); completion values for statements (the `cptn-*` tests in `for-of`, `for-in`, `for`, `if`, `try`, `switch` and `while`, plus `Expected SameValue(«1», «undefined»)` failures, which is a compiler feature across statements); `using` and `await using` (110 tests); async generator private methods (24 tests in `statements/class/elements` and `expressions/class/elements`); optional chaining with a private name, `this?.#x`, which is valid syntax and is still rejected as unsupported; direct eval (177); and `dynamic-import` (531), which needs a module loader.

### Import of the conformance-expansion package

`acro-ecma-conformance-expansion-2026-11-03.zip` was source-only and never compiled by its author. Its complete source change is `handoff/ALL_SOURCE_CHANGES_FROM_61816fba.patch`. That patch applies to `61816fba` with `git apply --directory=crates` and reproduces the package's `acro-ecma/` sources exactly, except `Cargo.toml`, whose oracle path stays `../../vendor/rquickjs` in this repository. The package's three rounds (`REVISED_CHANGES`, `PRODUCTION_HARDENING_INCREMENTAL`, `CONFORMANCE_EXPANSION_INCREMENTAL`) chain exactly on `61816fba`, so each round is one commit.

### Commits created (local branch, not pushed, no PR)

- `cb1a5898` — `ecma: reject mixed nullish operators and fix primitive tags` (round 1)
- `d17013c3` — `ecma: cache array length reads and guard cyclic joins` (round 2)
- `c6f681a6` — `ecma: add array, string, number and math built-ins` (round 3)
- Plus the commit that records this handover.

### Changes made to the package, each verified

1. `builtins.rs` `Native::ArrayAt`: `f64::from(length)` does not compile, because `f64` has no `From<usize>`. Changed to `length as f64`, matching the line above it.
2. Formatting: the package code was not rustfmt-clean. `cargo fmt -p acro-ecma` was applied within each commit; the base was clean.
3. QuickJS differential list: removed the cyclic `join` cases and the `includes` case that coerces `fromIndex` while mutating the array. QuickJS-NG gives `RangeError` for cyclic join and `true` for that `includes` case. The engine matches V8 (`""`, `"1||3"`, `false`); the `includes` result also follows ECMA-262, which reads `length` before coercing `fromIndex`. `language.rs` asserts those values.
4. `Function.prototype.apply.call({}, null, [])` is now `(function () {}).apply.call({}, null, [])` in `language.rs` and `differential.rs`. The engine binds no global `Function`, so the original form raised `ReferenceError` before `apply` ran. The `TypeError` assertion is unchanged, and V8 gives `TypeError` for both forms.

### Verification actually performed

- Baseline at `61816fba`: `cargo test -p acro-ecma` 86 passed; `cargo clippy -p acro-ecma --all-targets -- -D warnings` clean; `cargo fmt -p acro-ecma -- --check` clean.
- After each commit: `cargo test -p acro-ecma --no-fail-fast` green, with 90, 95 and 101 tests passing; clippy and fmt clean.
- Final tree: `cargo test -p acro-ecma --release --no-fail-fast` 101 passed. The committed crate matches the triaged working tree except for one comment wording.
- Node v25.9.0 (V8) checked the disputed cases. `./scripts/assert-no-ci.sh` passed; `.github/workflows/` is absent.

### Verification not performed

- Test262 and any pinned oracle beyond the differential list; fuzzing; allocator fault injection; GC stress; benchmarks (no performance claim is made); browser and `acro-script` suites. `acro-ecma` has no dependents in this workspace.
- The package's `handoff/reference_probes.js` was not re-run.

### Not imported from the package

Root packaging files (`AGENT_BRIEF.md`, the `*HANDOFF*` files, `handoff/*.patch`, `acro-ecma.bundle`, `vendor/`), the package `Cargo.toml`, and its `NEXT_AGENT_PLAN.md`, which would delete the inherited sections as in the earlier import. Not imported: `handoff/CONFORMANCE_GAP_MATRIX.md` and the package's `docs/acro-ecma-audit-2026-11-03.md`. The existing `docs/evidence/acro-ecma-audit-2026-11-03.md` stays the audit record.

### Known risks

- No global `Function` constructor exists, so `Function.prototype.apply` is reachable only through function objects.
- Intrinsic property attributes are missing, so the new Number constants are writable. This comes from the package handoff and was not re-verified here.
- `map` and `filter` create plain arrays even when `constructor` is an object, because `@@species` is not modeled. A subclass or a species override is ignored, and a non-constructor function as `constructor` is accepted.
- Wrapper objects are partial. `defineProperty` on a String wrapper's index is not refused, and `delete` of one returns true where ECMA-262 says false. Writes to a String wrapper's index are ignored, which matches sloppy mode only, because strict-mode TypeErrors are not modeled.
- Cyclic `join` now follows V8 and differs from QuickJS-NG. Any oracle-based gate must keep that difference visible.

### Why this session stopped and the next bounded target

The six-subset gate stands at 8182 of 8182 oracle passes, parity gap 0. Nothing in the gate is blocked.


## Previous handover for `claude/acro-ecma-engine-2026-11-03` — 2026-11-03

This section is the handover for the pure-Rust engine workstream. The sections after it are inherited unchanged from the base branch `codex/product-readiness-css-js-2026-10-23` at `0c9ff415`, and describe that branch's separate CSS/DOM workstream.

### Repository state

- Branch: `claude/acro-ecma-engine-2026-11-03`, a local branch in the worktree `../acolium-dev-acro-ecma`, created from `0c9ff415986a225c703bf1e52d7296626e7f4e43`. It has no upstream and no pull request. No push or new PR is authorized.
- Another agent works on `codex/product-readiness-css-js-2026-10-23` in the main checkout. Do not switch that checkout's branch and do not touch its uncommitted files.
- Hosted CI is prohibited; `.github/workflows/` must remain absent (`./scripts/assert-no-ci.sh` passes).

### Target pursued

The user decided on a Rust-only path: an Acrolium-owned, clean-room ECMAScript engine with no further investment in QuickJS-NG. The frozen `vendor/rquickjs` is allowed as a test-only differential and benchmark oracle. Objectives: high performance, memory efficiency, robustness and small binary size; architectural changes are allowed. This session's bounded target was a working end-to-end staged engine slice, verified against the oracle and measured against it.

### Completed

- `crates/acro-ecma`: lexer, parser, scope-resolving register compiler, interpreter with inline caches, data-oriented heap with shapes, ropes and a compacting collector, staged built-ins, and all runtime limits. See `docs/architecture/07-acro-ecma-engine.md`.
- The oracle harness: 63 differential programs, a workload smoke test and a benchmark.
- Measured performance work, bringing the geometric-mean speedup over QuickJS-NG from 0.47× to 1.11× on seven workloads (`docs/evidence/acro-ecma-engine.md`).
- **Integration of an external review package** (`acro-ecma-revised-2026-11-03.zip`, written by another agent without a Rust toolchain):
  - Its static audit is now `docs/evidence/acro-ecma-audit-2026-11-03.md`, headed by a disposition table that maps each finding to a commit or open status.
  - Of its thirteen unverified edits, twelve were reproduced as failing tests on the unchanged engine, applied with tests and committed one concern per commit.
  - Two edits were corrected for ECMA-262 ordering: `indexOf` now reads the length before coercing `fromIndex`, and `hasOwnProperty` converts the key before checking the receiver.
  - One edit (`Math.round(-0.5)`) was not a bug; only its assertion was kept.
  - The package's 80-line `NEXT_AGENT_PLAN.md` was not adopted, because it would have deleted the inherited sections; this section was updated instead.
  - Its `handoff/reference_probes.js` (Node-only reference checks) and `REVISED_CHANGES.patch` were not added to the repository.

### Commits created

- `4dde2169` — `ecma: add staged pure-Rust ECMAScript engine`
- `b406b7b6` — `ecma: compare against the frozen QuickJS-NG oracle`
- `7b5b894d` — `ecma: add profiling switches to the engine benchmark`
- `6c81b174` — `ecma: cut interpreter instruction counts and call overhead`
- `4549ac4c` — `ecma: represent long concatenations as ropes`
- `22e7257c` — `ecma: fuse compare-and-branch and grow the stack monotonically`
- `1b4f0e4b` — `ecma: maintain heap byte accounting incrementally`
- `df3f1bf8` — `ecma: drop this-slot setup from plain calls`
- `efb4b0d1` — `docs: record acro-ecma architecture and evidence`
- `2ce0dd6e` — `docs: hand over the acro-ecma engine workstream`
- Review-package integration, each with its reproduction recorded in the commit message:
  - `5a3b5910` — `compiler: reject 65,535 parameters or arguments without overflow`
  - `0c4a223d` — `vm: restore the stack when a script entry frame is rejected`
  - `4c93d953` — `vm: debit each tick once and preflight interrupts`
  - `cfef6e4b` — `vm: release a caught exception from the GC roots`
  - `9f492437` — `compiler: bind duplicate sloppy parameters to the last argument`
  - `44760517` — `lexer: treat CR and CRLF inside block comments as line terminators`
  - `2e34dd7b` — `parser: reject lexical declarations in single-statement positions`
  - `7aae1595` — `builtins: make Array.prototype an array exotic object`
  - `690f4cc3` — `builtins: honor the fromIndex argument of Array.prototype.indexOf`
  - `b3a20d59` — `builtins: convert hasOwnProperty receivers as ECMA-262 requires`
  - `ffc902fc` — `builtins: reject new on natives that are not constructors`
  - `d48fdf24` — `heap: charge a string and its table growth as one allocation`
  - `5f29e13e` — `test: cover Math.round(-0.5) returning negative zero`
- `d3bfc0dc` — `docs: record the external acro-ecma audit and its disposition`
- `500804ba` — `ecma: walk and drop deep expression trees without native recursion`
- `f0468b49` — `compiler: emit long binary and logical chains iteratively`
- `5a56f151` — `docs: record the P0-01 deep-expression fix`
- `8e56b644` — `heap: charge atom interning against the hard heap limit`
- `6aa56867` — `docs: record the P0-03 atom-limit fix`
- `5e9fd087` — `heap: charge shape and dictionary extras with their arena growth`
- `f27e8732` — `docs: record the P0-04 combined-charge fix`
- `339147ff` — `builtins: charge native loop work to the tick budget`
- `bd4a5f00` — `compiler: poll termination and the deadline while compiling`
- `079c0db1` — `compiler: index large scopes to remove quadratic name lookups`
- `01420ca8` — `docs: record the P0-07 cancellation fixes`
- `f897c3de` — `vm: reclaim compiled code that can no longer run`
- `7852de30` — `docs: record the P0-05 code-reclamation fix`
- `5e3ad717` — `heap: make collection fallible and atomic under allocation failure` (P0-08). Reproduced with a failing allocator in a scratch crate (process abort), now skipped safely; fault-injection test covers every scratch reservation. Its first committed version was then measured about 40% slower in collection (packed-bitset marking); `53262548` reverted to byte flags and an interleaved A/B (10 pairs) shows parity: 8.58 ms against 8.48 ms before P0-08.
- `e763fec1` — `docs: record the P0-08 fallible-collection fix`
- `53262548` — `heap: mark with byte flags instead of a packed bitset`
- `b98856dd` — `docs: record the P0-08 collection-time measurement`
- `8aa136ad` — `string: seed and mix the engine hasher` (P0-10).
- `66b36781` — `docs: record the P0-10 hashing fix`
- `b68164bf` — `vm: charge retained compiled code against the heap limit` (P0-06).
- `601172bb` — `heap: charge atoms, dictionaries and transition tables by real capacity` (P0-06).
- `61edc58d` — `docs: record the P0-06 memory-accounting fix`
- `9bcda402` — `parser: lex tokens on demand instead of materializing them all` (P0-06 transient memory).
- `e652518d` — `ast: box rare large nodes to shrink the syntax tree` (P0-06 transient memory).
- The commit recording the compile-memory reduction in this handover.

### Verification actually performed

- At head `e652518d`, `CARGO_NET_OFFLINE=true cargo test -p acro-ecma` passes in debug and release:
  - 31 unit tests and 40 language tests, none ignored (the two 65,535-element boundary tests take about 0.1 s).
  - Six deep-nesting tests on a 2 MiB thread, which also pass with `--release`.
  - Seven interrupt tests: native-loop budgets, compile-time deadline and cross-thread termination, large declaration lists and indexed-scope duplicates.
  - The differential test, now 76 programs, matches QuickJS-NG.
  - The workload smoke test.
- P0-01 was reproduced before fixing: all six deep-nesting cases aborted the process with a stack overflow on the unchanged engine. After `f0468b49` the bench geometric mean was 1.13×, unchanged within noise.
- P0-03 was reproduced before fixing: 4,203,547 bytes used against a 3,145,728-byte limit at runtime, and 1,232,173 against 1,048,576 at compile time. After `8e56b644` both end in OutOfMemory within the limit. The bench geometric mean was 1.07× on a noisier machine (QuickJS's own times moved up to 7%); the two lower workloads never call the changed paths.
- P0-04 was reproduced before fixing: a successful shape transition ended 16 bytes over the limit, and dictionary conversion ended 448 bytes over. After `5e9fd087`, a property test holds usage within the limit for eight allocation kinds at every headroom from 0 to 8 KiB. Bench geometric mean 1.10×.
- P0-07 was reproduced before fixing:
  - String `indexOf`, Array `indexOf` and `join` each ran to completion on a 100,000-tick budget (10,000 for the array scan).
  - A 100,000-declaration compile took 60.4 s, ignoring a 50 ms deadline.
  - After the fixes all four stop as required. The large compile now takes 0.46 s (debug) and 0.14 s (release).
  - On a loaded machine (load average 9.7), an interleaved A/B on `closures` showed no regression: old 35.7–37.2 ms, new 33.8–36.0 ms.
- P0-05 was reproduced before fixing: 20,000 evaluations with unique string constants hit OutOfMemory in a 1 MiB heap at evaluation 4,276, and dropping a closure freed no code. After `f897c3de` the run completes, retaining at most the baseline plus 4 functions. Heap-free evaluations retain at most 2,056 functions; with the collection trigger disabled, all 10,000 were retained. An interleaved A/B on `closures` (load average 7.5) first showed a slowdown; after deduplicating closure code indices, 8 pairs gave medians of about 44.7 ms new against 48.4 ms old.
- P0-10 was reproduced before fixing with a scratch crate that replicates the old hasher: 20,000 property names sharing their low 15 hash bits (found in 683 million tries, about 65 s) compiled in 118.6 ms against 21.5 ms for ordinary names. After `8aa136ad` they compile in 21.9 ms against 22.0 ms. Seeding and mixing every table first cost `constructor_objects` 4–6% in interleaved A/B runs in both orders (the shape-transition lookup hashes an atom per property add). Atom-keyed heap tables therefore use a separate single-multiply `IdHasher`; after that, minimums were 42.84 ms old against 42.93 ms new, and `property_access` 41.38 ms against 41.24 ms (load average 9–12).
- P0-06 was measured with a counting global allocator in a scratch crate (`memcount`, outside the repository), comparing real live bytes with `used_bytes` on a 1 MiB limit:
  - Before: 400 reachable functions held 4,072,022 bytes while 35,904 were reported. A 20,000-key dictionary held 1,415,510 bytes. 5,000 objects with distinct property names held 1,151,586 bytes and reported success (1.10× the limit).
  - Replacing only the dictionary and transition estimates barely moved the gap (1.35× to 1.31×). The dominant undercount was the atom table: a flat 48 bytes per atom against a 40-byte `Rc` block plus amortized name-list and index growth.
  - After `b68164bf` and `601172bb`: live bytes are within 0.04% of `used_bytes` in all three cases (for example 1,040,540 against 1,040,184), and each stops with OutOfMemory at the limit.
  - Debug builds now recheck the code charge after every collection, and assert after every table insert that the table did not outgrow its charge. `table_growth_predictions_match_std` pins the hash-table growth model to std.
  - Interleaved A/B runs in both orders were at parity: `property_access` 41.00 ms old against 40.59 ms new, and `constructor_objects` 43.55 against 43.68. For `string_build`, the best of 200 evaluations took 830.6 µs new against 831.5 µs old.
- Before each review-package fix, its test was run on the unchanged engine and failed. The two boundary tests panicked with `attempt to add with overflow`.
- `cargo clippy -p acro-ecma --all-targets -- -D warnings` and `cargo fmt --all -- --check` pass.
- After integration, the benchmark geometric mean was 1.08×. Reruns of `property_access` (1.23–1.29×) and `closures` (0.86–0.87×) matched or beat the 1.30× and 0.82× recorded at `df3f1bf8`, so the first run's dip was noise.
- `CARGO_NET_OFFLINE=true cargo check --workspace --all-targets --locked` passed at the base commit and after adding the crate.
- `./scripts/assert-no-ci.sh` passes.
- `cargo bench -p acro-ecma --bench engine_vs_quickjs` was run after every performance commit; results are in the evidence document.
- Binary size was measured in a scratch crate outside the repository.
- The compaction-headroom regression was reproduced (67,231 collections, 132 s) and its test shown to fail without the fix.

### Verification not performed

- The full `./scripts/check-local.sh`, including the interactive-demo example tests, was not run on this branch. No existing crate changed apart from the workspace member list and `Cargo.lock`. The base branch records two timing-flaky demo tests.
- Test262 was not run through `acro-ecma`.
- No fuzzing, sanitizers, peak-RSS measurement or native app checks were run. Memory was measured with a counting allocator in a scratch crate, not as process RSS; allocation-failure injection covers only the collector scratch.

### Before/after observations

- Before: Acrolium had no Rust engine, and `acro-script` ran QuickJS-NG.
- After: `acro-ecma` exists alongside and is unused by browser crates. `Cargo.lock` gains only the `acro-ecma` entry, with `rquickjs` as a dev-dependency; there are no new external crates.

### Known limitations and risks

- The language subset and built-ins are deliberately small. Unsupported syntax fails as `Unsupported`; see the architecture doc for the list and the semantic limits.
- Throughput gates are not met. Below 1.0× QuickJS-NG are fib (0.68×), array push through a native built-in (0.90×) and closure-environment creation (0.82×). `string_build` timings are noise-dominated.
- Compiler internals still contain two `expect` calls on the function-state stack. They rely on an invariant (a state is always pushed before emission), but they are not yet `Result`-based.
- **Audit finding P0-01 is fixed** (`500804ba`, `f0468b49`). It was reproduced first: a 200,000-term chain aborted with a stack overflow on a 2 MiB thread, in all six cases tested. Syntax-tree drop and the analysis walkers are now iterative, and binary and logical chains are emitted with a loop. Deep member, index and call chains (for example 200,000 × `.b`) are still rejected by the emitter's stack guard as source errors rather than compiled; making that emission iterative is a compatibility improvement, not a safety fix.
- Atom interning is now limit-checked (P0-03), but atoms and shapes are still never collected (R-03). A script that churns unique property names reaches OutOfMemory permanently for that runtime.
- **Transient memory is not charged (rest of P0-06), but it was reduced.** Measured with the same counting allocator, splitting the peak by phase first: lexing alone peaked at 42.2 MB for a 900 KB script, because every 40-byte token was stored, and parsing at 82.6 MB.
  - `9bcda402` lexes on demand: 44.4 MB.
  - `e652518d` shrinks `Stmt` from 152 to 48 bytes and `Expr` from 48 to 32: 27.1 MB, about 30 bytes per source byte.
  - A 200 KB dense expression went from 20.1 MB to 15.9 MB to 12.7 MB, about 63 bytes per source byte.
  - Compilation also got faster in interleaved runs: 128–131 ms against 152–155 ms originally for the function-heavy 900 KB script.
  - A lexer error anywhere still takes precedence over a parse error (a unit test pins it). Collector scratch is proportional to the live heap (a 7% transient peak in the dictionary case). The register stack and frames are bounded by their own limits (8 and 40 bytes per entry), not by `heap_bytes`.
- The remaining open audit findings: the transient part of P0-06, plus the conformance gaps. All are listed with status in `docs/evidence/acro-ecma-audit-2026-11-03.md`.
- Memory and size comparisons are not like-for-like until built-in coverage grows.

### Why this agent stopped

The bounded target is complete. The engine slice is green, oracle-verified, measured and documented, and the external review package is integrated, with every applied edit reproduced and verified. The next milestones are larger than one session and are listed below.

### Next bounded target

Fix the process-safety findings first, then close the throughput gaps without regressing others, then broaden the language. In order:

0. **Safety first (audit P0):** P0-01, -02, -03, -04, -05, -07, -08, -09 and -10 are fixed, and the retained-memory part of P0-06 is fixed. Still open:
   - Transient compile memory (rest of P0-06) is now about 30 bytes per source byte (up to about 65 for dense expressions), so at most about 70 MB at the 1 MiB source cap. Remaining options, each to be measured with a counting allocator before and after:
     - Share identifier names: today each occurrence allocates a `Box<str>` in the lexer and then an `Rc<str>` in the parser.
     - Release each function's syntax tree once it is compiled.
     - Charge a compile budget derived from the heap limit.
1. **Calls:**
   - Cache the callee's code index and frame size in a per-call-site cache.
   - Avoid the `heap.object` lookup and `Rc` clone on cache hits.
   - Specialise argument-count matching.
2. **Native built-in calls:** a direct fast path for `Array.prototype.push` and a cheaper native-call ABI that avoids copying arguments.
3. **Closure environments:** allocate `CloneEnv` copies and closures without per-allocation limit checks once capacity is reserved.
4. **Language:** `switch`, `finally`, template literals, destructuring, spread and classes, each oracle-tested.
5. **Test262:** a runner through `acro-ecma` with an expectations ledger.

### Invariants to preserve

- `#![forbid(unsafe_code)]`, no dependencies, and no native recursion on script input.
- Exact heap accounting: the debug assertion in `Heap::collect` must keep passing.
- `IdMap` is only for keys the engine assigns densely (atoms); any key whose bits a script chooses (strings, numbers) must use the seeded `FastMap`.
- Everything retained must be charged: new tables that outlive an evaluation go through `charge_external` or the capacity-based table charges, and must keep the debug drift checks passing.
- Every optimization must keep `tests/differential.rs` green and must be measured with the bench before and after.
- `rquickjs` stays a dev-dependency only.

### Recommended first actions

1. Run `CARGO_NET_OFFLINE=true cargo test -p acro-ecma` and `cargo bench -p acro-ecma --bench engine_vs_quickjs` to re-establish the baseline on your machine.
2. Read `crates/acro-ecma/src/vm.rs` (`dispatch`, `invoke`, `push_frame`) and `compiler/emit.rs` (`operand`, `call`).
3. Profile one workload with `BENCH_ENGINE=acro BENCH_RUNS=1500 CARGO_PROFILE_BENCH_STRIP=none` and macOS `sample`.

### Do not assume

- That `acro-ecma` passes Test262 beyond the oracle programs, or is ready to replace QuickJS-NG in `acro-script`.
- That the speedups generalise beyond the seven synthetic workloads.

### PR / CI constraints

- Do not create a new PR or push without explicit human instruction.
- Do not add hosted CI without explicit human instruction.

