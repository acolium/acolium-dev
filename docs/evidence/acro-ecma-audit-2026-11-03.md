# Acrolium acro-ecma — Static Audit, 2026-11-03

## Disposition (added on integration, 2026-11-03)

An external agent wrote this audit without a Rust toolchain, and delivered thirteen unverified source edits with it. On integration, each edit was reproduced as a failing test on the unchanged engine (or shown not to be a bug), applied with its own test, and committed separately after `cargo test -p acro-ecma`. Clippy with `-D warnings`, `cargo fmt --check` and the workspace check passed at the end.

| Finding | Status | Commit |
|---|---|---|
| P0-01 unbounded native recursion over deep expression trees | Fixed. Reproduced: all six 200,000-term cases aborted with a stack overflow on a 2 MiB thread. Syntax-tree drop and the three analysis walkers now use worklists, and binary and logical chains are emitted iteratively. Deep member, index and call chains are rejected deterministically by the emitter guard. | `500804ba`, `f0468b49` |
| P0-03 atom interning bypasses the heap limit | Fixed. Reproduced: 4.20 MB used against a 3 MiB limit (one 2 MiB runtime key), and 1.23 MB against 1 MiB (8,000 long names at compile time). Interning is now fallible and charged; both cases end in OutOfMemory within the limit. Atoms are still never collected (R-03). | `8e56b644` |
| P0-02 16-bit parameter / call-window overflow | Fixed. Reproduced as debug overflow panics; the boundary tests run by default (about 0.1 s). | `5a3b5910` |
| P0-09 stack leak on rejected script entry | Fixed | `0c4a223d` |
| P0-05 permanent eval retention | Fixed. Reproduced: 20,000 evaluations with unique string constants hit OutOfMemory in a 1 MiB heap at evaluation 4,276, and dropped closures freed no code. Compiled code is now collected when no frame, live closure or enclosing live code can run it; slots are reused, and eval collects when code growth outpaces the live amount. Code, constants and feedback are charged to the heap limit since `b68164bf` (P0-06). | `f897c3de` |
| P0-08 infallible collector scratch | Fixed: collection reserves all scratch fallibly before mutating and skips safely on failure. Reproduced with a failing allocator (abort). Collection time measured at parity after byte-flag marking. | `5e3ad717`, `53262548` |
| P0-06 total-memory accounting | **Partial: retained memory fixed, transient memory bounded but uncharged.** Reproduced with a counting allocator on a 1 MiB limit: 400 reachable functions held 4.07 MB (3.88× the limit) while 35.9 KB was reported; a 20,000-key dictionary held 1.38 MB; and 5,000 objects with distinct names held 1.15 MB and reported success. Compiled code is now charged, and atoms, dictionaries and transition tables are charged by real capacity. Live bytes now match `used_bytes` within 0.04%, and each case stops with OutOfMemory at the limit. The stack and frames keep their own limits. Transient compile memory was then reduced but is still not charged. A valid 900 KB script peaked at 82.6 MB; after lexing on demand it peaked at 44.4 MB, and after shrinking syntax-tree nodes at 27.1 MB. Both steps also made compilation 7–9% faster. | `b68164bf`, `601172bb`, `9bcda402`, `e652518d` |
| P0-10 predictable hashing | Fixed. Reproduced: 20,000 property names precomputed to share their low 15 hash bits compiled in 118.6 ms against 21.5 ms for ordinary names. Content-keyed tables now hash from a per-process random seed with an avalanche finalizer (21.9 ms against 22.0 ms). Atom-keyed heap tables use a separate cheap hasher, because dense engine-assigned IDs cannot be made to collide cheaply; this keeps `constructor_objects` at parity. | `8aa136ad` |
| P0-07 incomplete termination | Fixed. The double tick credit is fixed and interrupts are preflighted (`4c93d953`). Native loops (string and array `indexOf`, `join`) now charge work to the tick budget; reproduced: each ran to completion instead of stopping on a 100,000-tick budget. Compilation polls termination and the deadline; reproduced: a 100,000-declaration compile took 60.4 s, ignoring a 50 ms deadline. Large scopes are indexed so that compile is now 0.46 s debug. Parsing and straight-line bytecode stay unpolled; both are linear in the 1 MiB source cap. | `4c93d953`, `339147ff`, `bd4a5f00`, `079c0db1` |
| R-01 caught exception stays a GC root | Fixed | `cfef6e4b` |
| P1-04 duplicate sloppy parameters bind first | Fixed; duplicate arrow parameters are a SyntaxError | `9f492437` |
| P1-08 CR in block comments | Fixed, including automatic semicolon insertion | `44760517` |
| P1-18 lexical declaration in a single-statement position | Fixed | `2e34dd7b` |
| P1-17 Array.prototype not array exotic | Fixed | `7aae1595` |
| P1-02 indexOf ignores fromIndex | **Partial.** Fixed, and the delivered version's ordering (fromIndex coerced before the length was read) is corrected. Inherited indexed properties are still open. | `690f4cc3` |
| P1-13 hasOwnProperty receivers | **Partial.** Fixed, and the delivered version's ordering (receiver checked before key conversion) is corrected. | `b3a20d59` |
| P1-10 new on non-constructor natives | **Partial.** Fixed; `new String` and `new Number` throw until wrapper objects exist (P1-11). | `ffc902fc` |
| P0-04 combined heap charges | Fixed. Strings were fixed first; then shape transitions (reproduced 16 bytes over the limit) and dictionary conversion (reproduced 448 bytes over). A property test now holds usage within the limit for eight allocation kinds at every headroom from 0 to 8 KiB. The per-entry and per-shape estimates were replaced by capacity-based charges in `601172bb` (P0-06). | `d48fdf24`, `5e9fd087` |
| P1-01 Math.round(-0.5) returns +0 | **Not a bug.** `(-0.5..0.0)` includes -0.5, so the existing code returns -0. The proposed change was not applied; the assertion was added. | `5f29e13e` |

Every other finding below is still open. Their REF/RISK labels are the auditor's and have not been reproduced. The original audit text follows unchanged.

Input: acro-ecma-package.tar.gz (579 archive members); standalone Rust engine, first-party tests/benches/docs, QuickJS-NG test oracle and Git bundle. This is a source-level review, not a compilation or a full conformance certification. No original source was modified.

Verdict: **not ready to replace QuickJS-NG**. Fix resource-limit/panic-freedom defects before performance optimisation. SOURCE denotes source-proven control flow; REF denotes a source discrepancy corroborated with a JavaScript reference; RISK denotes a hypothesis needing a runnable reproducer; KNOWN denotes a documented staging gap.

## P0 — process safety and hard limits

1. **P0-01 [SOURCE, runtime reproduction required] Unbounded native recursion:** compiler.rs:201-247,297-394 and compiler/emit.rs:483-515 recursively walk ASTs without StackGuard. parser.rs:800-818 iteratively builds arbitrarily deep left-associated binary trees, so the parser guard does not bound tree depth. Free-name analysis is executed before guarded emission. Also audit recursive AST dropping. Repro: 100,000–400,000 `+1` operands below the 1 MiB source cap in child processes, both debug/release.
2. **P0-02 [SOURCE] 16-bit panic/wrap:** compiler/emit.rs:916-919 computes `argc + 1` when `argc=65535`; compiler.rs:551-564 computes `1 + params` when parameters=65535. Both inputs fit the source cap. Use checked arithmetic and typed source errors.
3. **P0-03 [SOURCE] Atom cap bypass:** heap.rs:99-109 interns without consulting the heap limit; called by compiler.rs:643-650 and ops.rs:365-400. Many unique identifiers/properties can grow `used_bytes` beyond `limit_bytes`. Make intern fallible, charge payload/capacity transactionally.
4. **P0-04 [SOURCE] Combined-charge cap breach:** heap.rs:321-333 checks string payload and arena growth independently against old `used`, then charges both. heap.rs:604-615 appends shape extras after capacity check; 771-798 separates dictionary charges. Reserve and check *combined* delta; assert limits after every successful allocation.
5. **P0-05 [SOURCE] Permanent eval retention:** lib.rs:165-203 appends compiled code/constants/feedback forever; VM roots all constants at vm.rs:173-180. Repeated `eval("'a'")` permanently roots strings; repeated numeric evals grow code outside the heap cap. Add bounded compilation-unit lifecycle/reclamation.
6. **P0-06 [SOURCE] Heap stats are not total-memory accounting:** heap.rs:275-286 excludes parser AST/tokens, compiled code, VM stack/frames, feedback, GC forwarding scratch and temporary buffers. Dynamic shape transition maps are estimated at a flat 16 B (heap.rs:208-209,604-632). Debug recount validates that same approximation, not true allocated bytes.
7. **P0-07 [SOURCE] Incomplete termination:** vm.rs:228-254 polls deadline/terminate only at tick refill, and 906-911/981-987 tick only loops/calls. lib.rs:138-143 parses/compiles before checks. A zero-budget, already-expired deadline or pre-requested termination may be ignored by straight-line scripts. Add preflight and periodic checks through parser/compiler/dispatch/native loops.
8. **P0-08 [SOURCE/RISK] Fallible GC missing:** heap.rs:875-1094 allocates mark vectors, forwarding tables and compacted arenas via infallible Vec allocation; memory pressure can abort instead of returning OutOfMemory. Use bounded fallible scratch and fault injection.
9. **P0-09 [SOURCE] Failed frame entry leaks stack:** vm.rs:469-475 pushes the top-level this-slot before `push_frame` but does not roll back on error, unlike call_value at 448-450. Repeated eval with `stack_values=0`, `frames=0` or too-small limits grows stack.
10. **P0-10 [RISK] Predictable hashing:** string.rs:120-164 explicitly describes FastHasher as non-DoS-resistant; script-chosen atom/dictionary keys use it (heap.rs:80-84,169-172). Check collision amplification; consider seeded/adversarially robust maps.

## P1 — nonconformance in apparently supported behavior

11. **P1-01 [REF] Math.round(-0.5) returns +0, not -0:** builtins.rs:548-561. Test `1/Math.round(-0.5)` -> -Infinity. Current differential sum hides the sign (tests/differential.rs:66).
12. **P1-02 [REF] Array.indexOf ignores fromIndex:** builtins.rs:389-400. `[1,2,3].indexOf(2,2)` -> -1, not 1; inherited indexed keys are also omitted.
13. **P1-03 [REF/KNOWN] Sparse arrays/length fail:** ops.rs:717-729,805-814; builtins.rs:321-335; heap.rs:823-864. `a.length=100000` should work without a huge dense run; `a[5000]=1` must set length=5001. Separate logical length and sparse indexed properties.
14. **P1-04 [REF] Duplicate simple sloppy parameters bind first, not last:** compiler/emit.rs:141-147 plus compiler.rs:727-732. `function f(a,a){return a} f(1,2)` -> 2.
15. **P1-05 [REF] Invalid ?? mixing accepted:** parser.rs:771-797. `1 ?? 2 || 3` -> SyntaxError; parens required.
16. **P1-06 [REF] Strict-mode directives ignored:** parser.rs:317-451; vm.rs:398-405 always applies sloppy this substitution. `'use strict'; function f(){return this} f()` -> undefined; strict early errors/assignment semantics also missing.
17. **P1-07 [REF] Lone-surrogate object keys corrupted:** parser.rs:1058-1061 uses `String::from_utf16_lossy`. A literal property key written as `\uD800` must still match a dynamic JS string containing the same UTF-16 surrogate. Preserve raw units.
18. **P1-08 [REF] Block-comment CR not counted as a line terminator:** lexer.rs:253-271. ASI example `let x=0/*\r*/x++` must parse.
19. **P1-09 [REF] Object-literal __proto__ is an ordinary data property:** parser.rs:1046-1108, compiler/emit.rs:635-663. `const o={__proto__:{a:1}};o.a` -> 1.
20. **P1-10 [REF] new accepts arbitrary native functions:** vm.rs:1121-1145, builtins.rs:277-568. `new Math.abs(2)` must throw TypeError. Track intrinsic constructibility.
21. **P1-11 [REF] Missing primitive wrappers:** builtins.rs:289-296,454-460,511-516. `typeof new String('x')` and `typeof new Number(1)` must be object; `Object(3)` must box.
22. **P1-12 [REF] Standard global properties absent:** builtins.rs:154-214 does not put `undefined`, `NaN`, `Infinity` on globalThis; compiler.rs:870-880 only special-cases bare names. Implement proper descriptors.
23. **P1-13 [REF] hasOwnProperty receiver conversion wrong:** builtins.rs:314-319. Calling with null must throw; `Object.prototype.hasOwnProperty.call('abc','0')` -> true.
24. **P1-14 [REF] Array.toString is a join alias:** builtins.rs:166-169,369-388. `let a=[1];a.join=()=> 'X';a.toString()` -> 'X'; array methods should support array-like receivers where specified.
25. **P1-15 [REF] Circular Array.join recurses until native-depth error:** builtins.rs:369-388. `let a=[];a.push(a);a.join()` -> empty string; add join-cycle guard.
26. **P1-16 [REF] Function.name and Function.length missing:** ops.rs:424-451, bytecode.rs:165-174. `function f(a,b){};f.length` -> 2.
27. **P1-17 [REF] Array.prototype is not Array exotic:** builtins.rs:145 gives Ordinary; `Array.prototype.length` -> 0 is required.
28. **P1-18 [REF] Lexical declaration accepted in single-statement position:** parser.rs:325-327,335-368. `if(true) let x=1;` must be SyntaxError; compiler/emit.rs:185-200 only allocates lexical bindings in block/function lists.

## P1/P2 — retention, runtime, packaging and evidence

29. **R-01 [SOURCE] Caught exception retains its value:** vm.rs:282-285,561-565 never clears `Vm.exception` after catch; it remains a GC root (`vm.rs:173`), holding the last caught object even after all JS references disappear.
30. **R-02 [SOURCE] Prototype inline-cache holders are strong GC roots:** vm.rs:180-190, ops.rs:561-571. Temporary prototypes can be retained solely due to previous cache observations; use weak feedback/invalidation.
31. **R-03 [KNOWN] Shapes and atoms never collected:** heap.rs:80-124,157-167. Needs lifetime management for long sessions.
32. **R-04 [SOURCE] Partial registration on failure:** lib.rs:169-203 can mutate globals/append tables before a subsequent allocation fails. Define rollback or explicit partial-state semantics.
33. **R-05 [SOURCE] OOM before GC retry in register:** lib.rs:176-183 allocates constants without collection; may reject despite reclaimable garbage. Safe retry requires rooted in-progress constants.
34. **R-06 [RISK] Large unchecked transient string buffers:** builtins.rs:369-388, string.rs:72-88 build vectors before charged result allocation. Preflight length and use fallible builders.
35. **R-07 [RISK] Growth edge arithmetic:** heap.rs:692-710,823-863 uses capacity math/extend_from_within/resize; prove boundary and post-allocation-failure integrity under u32/usize edges.
36. **R-08 [KNOWN] Native callbacks inhibit GC:** vm.rs:441-453,1142-1145. Implement rooted native handles.
37. **R-09 [SOURCE] Copied Cargo.lock is not standalone:** 253 packages and ~22 nonincluded Acrolium crates; AGENT_BRIEF.md:260-262 acknowledges lack of standalone build verification.
38. **R-10 [SOURCE] Git bundle needs Acrolium base clone:** bundle head `2ce0dd6e...` identified; cannot verify incremental history without base commit `0c9ff415...`; snapshot contains no .git or canonical NEXT_AGENT_PLAN.
39. **R-11 [SOURCE] Differential comparisons too narrow:** tests/differential.rs:6-32 compares String completions or thrown names, missing -0, descriptors, ordered side effects, error messages and cross-eval state.
40. **R-12 [SOURCE] Switching gates unproven:** only 22 language tests, 63 differential snippets and 7 synthetic workloads; no pinned Test262 ledger, fuzz/fault runs, browser host suite, peak RSS, startup or p99 GC evidence. Existing docs say throughput gate 1.3x/no workload below 1.0x is unmet.

## Features still to implement (planned, not necessarily bugs)

- Control/syntax: switch, finally, destructuring, spread/rest, defaults, template/regex literals, for-in/of, iterators, optional chaining, logical assignment, delete, holes, strict/Annex B, class syntax/private fields, super/new.target, generators, async and modules.
- Objects/functions: property attributes, accessors, defineProperty/freeze/seal, full prototype operations, function length/name, call/apply/bind, arguments object, eval, Proxy/Reflect, lexical global environment across multiple evals.
- Built-ins: Boolean, JSON, RegExp, Date, BigInt, Symbol, Map/Set/Weak variants, weak refs, ArrayBuffer/TypedArray/DataView, Promise, complete String/Array/Number/Object/Math/Error/Function implementations.
- Execution/host: Promise job queue/microtasks, async/await, iterator closing, module resolution and linker, engine-neutral acro-script host contract, DOM wrappers/listeners and browser event-loop binding.
- ES2026 long tail in brief: Math.sumPrecise, Iterator.concat, Array.fromAsync, Error.isError, Map getOrInsert APIs, Uint8Array base64/hex, JSON source-text features; pin edition and Test262 revision before acceptance.
- Safety/performance: Test262 runner, coverage ledger, differential fuzz/GC stress, allocation-failure injection, code/atom/shape reclamation, rooted native handles, call caches, polymorphic ICs, allocation hot paths, GC p99 and complete DOM/RSS/startup/throughput gates.

## Ordered local-agent execution plan

1. Reconcile source head in a compatible Acrolium clone; read root AGENTS.md, MASTER_AGENT_PLAN, NEXT_AGENT_PLAN and component contract. Establish compile/test baseline. Recreate standalone lockfile only after inspection; run cargo test, Clippy and fmt.
2. Reproduce P0-02 and P0-09 as failing tests; make one small, independently verified commit per fix.
3. Reproduce P0-01 under debug and release in child processes. Make analysis and AST drop iterative or bound AST construction; preserve no input-proportional native recursion.
4. Fix P0-03/P0-04 hard-cap checks with boundary tests; instrument the whole engine's retained and transient allocations; resolve P0-05/P0-06/P0-08, with fault injection and RSS measurements.
5. Enforce deadline/terminate/budget preflight and periodic checks; measure and prove bounded-latency cancellation.
6. Fix P1-01, -02, -04, -05, -07, -08, -12, -13, -18 as individual oracle-tested commits; then address larger structural work (arrays/strict/attributes/wrappers/constructors/metadata).
7. Add pinned Test262 runner and expectations ledger, multi-eval differential tests, GC fuzz, OOM injection and browser contract tests. Implement staged missing features in dependency order, then profile and optimise; do not switch engine until all gates have measured evidence.
8. Preserve pure-Rust/no unsafe/no normal oracle dependency, one coherent green commit, no hosted CI/new PR/push without explicit user permission; always update NEXT_AGENT_PLAN with actual checks and reasons for stopping.

## Test environment / limits

Inspected every first-party engine source module and test/bench, project docs and manifests, vendored oracle patch/security metadata and bundle head. Vendored third-party upstream QuickJS-NG/rquickjs was not independently recertified for all its own bugs or vulnerabilities; no live Acrolium repository was available for integration validation. No Rust toolchain installed; Rust build, tests, Clippy, fmt, benchmarks, Test262, fuzzing and browser checks NOT RUN. Node-based reference checks confirmed selected JavaScript results; source-level crash hypotheses require runtime reproduction before fixes are accepted.

Standards: https://tc39.es/ecma262/2026/ ; https://tc39.es/ecma262/multipage/numbers-and-dates.html#sec-math.round ; https://tc39.es/ecma262/multipage/indexed-collections.html#sec-array.prototype.indexof
