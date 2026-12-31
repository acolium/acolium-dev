# `acro-ecma`: Acrolium's pure-Rust ECMAScript engine

Status 2026-12-26: staged engine on branch `acro-ecma/engine-2026-11`, proposed for merge into `main` by pull request. The sections marked as the 2026-11-03 snapshot describe that date and are kept for history. `acro-script` still runs the frozen QuickJS-NG engine through `vendor/rquickjs`, unless it is built with the feature `acro-engine` (see [below](#in-acro-script)), which is off by default.

## Status 2026-12-30

- **Against QuickJS-NG,** both with the same features and the same kind of build, in 106 cells: the heap peak is lower in all (0.53 on average), and the run time in 85 (0.73). The peak memory of the process is not lower in 88 (1.12), because more of the program's code runs. See the [matched comparison](../evidence/acro-ecma-matched.md), the older [cells](../evidence/acro-ecma-cells.md) with `Intl` and `Temporal` built in, and the [decision](#process-memory-of-small-programs) on process memory.
- **Robustness:** all code was [audited](../evidence/acro-ecma-safety-audit.md) before the browser uses it. Lists that grow with a source or with what script gives a built-in are asked for room first (`string::can_grow`, `room`, `push_within`), because Rust ends the process when a plain `push` finds no memory. New code has to do the same. Native loops count their work (`charge_native_work`).
- **Built-ins** are made when they are first used, and their names are part of the program (`known_names.rs`). A new runtime takes 42 KB.
- **Collections** can look at new objects only. There is no write barrier: such a collection scans the older cells for references to newer ones.
- **Large buffers** are separate blocks (`blocks.rs`), outside the arena that the collector compacts. Half of the new bytes count toward a collection.
- **Accessors:** the frame of a setter or getter runs in the instruction loop of its caller. A cache site can hold an accessor.
- **Iterator helpers** over each other are stepped by one loop (`walk`), which looks at the chain once for up to 64 values and ends the batch early when a collection is due.
- **Call lists of errors** (`stack_trace.rs`): an error keeps an internal array of the functions that ran and their instructions, and the text is made when it is read. A built-in function has no frame, and is found as the callee of the call below it. `positions.rs` holds the source places of each function in some three bytes for each.
- **Promise jobs:** a host can schedule them itself.
- **Values of a host:** a host holds script values by `HostHandle` and never sees a raw value, which a collection may move. A handle can be an argument, a receiver or a result, and its properties can be read and assigned. A handle that was released, or is of another runtime, is refused. The host has to release what it keeps; `kept_handles` counts it.
- **Compiling:** the state of a function that is done (`FnState`) goes to the next one, emptied by `FnState::reset`. That names every field, so a new field does not compile until it is reset too. The parser keeps the current token and the next one outside its queue (`Ahead`). `new Function` compiles its function as a unit of its own, without a script around it. All direct evals in a scope share one list of what is visible there.
- **The instruction loop is sensitive to where its code lies.** An unrelated new instruction once made other loops up to 19% slower with the same instruction counts. Members of classes are therefore defined by one function outside it (`define_member`), and throwing is marked as cold. After a change to `Vm::dispatch`, compare times and also the instruction counts of loops that the change does not concern: one more instruction for defaults (`07149b3`, since removed) made the compiler use other registers, so that such loops ran 3 to 8% more machine instructions.

### In `acro-script`

`acro-script` has a module `engine` with the names that its bindings use. `engine/quickjs.rs` takes them from `rquickjs`. `engine/acro.rs` provides the same names over the host API of `acro-ecma`. A Cargo feature decides:

| Build of `acro-script` | Engine | QuickJS-NG in the program |
|---|---|---|
| default | QuickJS-NG | yes |
| `--features acro-engine` | acro-ecma | yes, but unused |
| `--no-default-features --features acro-engine` | acro-ecma | no, so no C code for script |

- **Host functions do not call script.** They get their arguments and make a result. Where the browser has to act, call listeners and act again (the click on a checkbox), two host functions have script between them. `cancel_unfinished_clicks` undoes the first if script was stopped before the second.
- **A handle lives as long as the Rust value that holds it.** Dropping the value puts the handle in a list, which is released at the next use of the engine. A value of another runtime is refused.
- **Limits:** the memory limit is that of the heap. An interrupt check counts for 10,000 ticks. The stack limit bounds the number of nested calls, and the native stack has the engine's own limit.
- **Differences that a page can see:** calls in tail position of strict code need no stack, as ECMA-262 asks, and `error.stack` is there to be read by the diagnostics.

## Status 2026-12-27

The sections after this one describe the dates in their titles and are kept for history.

- **Conformance:** acro-ecma passes all 54,022 files of Test262 `1ad4043dde692c50c4fe9da7501784ff1526f403`, including `intl402` and `staging`, with none skipped. No file or mode that QuickJS-NG passes fails. Results, digests and the runner's rules are in the [Test262 ledger](../evidence/test262-acro-ledger.md).
- **Annex B functions in blocks:** such a function gets a `var` binding unless a parameter has its name (B.3.2.1). `arguments` is no exception: only an explicit parameter named `arguments` prevents the binding. A `var arguments` starts as the arguments object, and evaluating the declaration assigns the function.
- **Modules:** `Runtime::eval_module_phased` returns `ModuleState::Pending` with a handle while a top-level await waits. A host with an event loop asks `Runtime::module_state` again afterwards. The handle has a type of its own, `ModuleEvaluation`, so it cannot be mixed up with a value handle.
- **Realms:** `Temporal` and `Intl` are built only when the host defines them. A further realm costs about 78 KB of the heap limit. The collector frees it, and its id is used again, once nothing alive belongs to it: no function, regular expression or `ShadowRealm`, no frame, and no native caller that returns to it. Native code must enter another realm through `Vm::in_realm`, which records the caller. Its modules are freed with it.
- **Heap layout:** an object record is 36 bytes. Environments are 16-byte records in an arena of their own. Closures of the same code share the cells for `length` and `name` until one of them changes. The bytes of an `ArrayBuffer` are in an arena of 8-byte words, which the collector moves without reading, so a byte costs a byte.
- **Names and shapes:** a collection also frees names, symbols and shapes that no object, compiled code, cache or registry uses. It does so when enough were added since the last sweep, when the host called `collect_garbage`, when most other data has gone and names are more than a quarter of the heap, or when the heap is over half its limit and they are more than an eighth. The lowest free places are used first, so that the tables can shrink. A symbol costs 9 bytes of table and its description.
- **Weakly held symbols:** a symbol as the key of a WeakMap or WeakSet, or as a target of a WeakRef or FinalizationRegistry, is treated like an object: it does not keep the entry, and a dead one is cleared. Collections look for live symbols only when such a reference exists.
- **Names below native code:** names, patterns and shapes that existed when a built-in called script are held in place like its other values, and newer ones are freed. A built-in that keeps property keys across a call passes them to `Vm::root_keys`.
- **Dictionaries:** a deleted property leaves a gap, so that the others keep their places. The gaps go when there are as many as properties, or when the object needs room. A dictionary finds a key through an index of its own, with four bytes a place.
- **Far keys:** 64 entries keep the results of searches that went far down a shape. They are forgotten when shapes are freed. Debug builds check every hit.
- **Function `prototype`:** the object is created on first use. Anything that lists, freezes or describes the properties of a function creates it first.
- **Inline caches:** each `Code` owns its constants and caches. A site can cache an own property, a property of a prototype, an added property, the place of a global in the global object's dictionary, or a binding of the script scope. Sites past 65,535 in one function share a spare cache that is reset at each use.
- **Lookups that end far up, or nowhere:** a cache site cannot hold a property two or more prototypes up, or one that is absent, as an option that is not set. `chain_lookup.rs` remembers where such lookups end, for up to five objects in a row. An entry holds the shape of each object on the way. A shape does not say which prototype an object has, so each use walks the prototypes and compares their shapes, and nothing has to be told when an object changes. Dictionaries, proxies and module namespaces have no entry. The table has 16 to 256 entries of 32 bytes.
- **Names from strings:** the engine remembers the names of the last 32 strings that were used as keys (`known_keys`), so that `o[key]` with the same string does not hash it again.
- **Removal:** an object with up to eight properties that loses one goes to the shape without it, not to a dictionary. The heap makes at most 1,024 shapes in this way between two collections.
- **Copies:** `Object.assign`, spread, `Object.entries` and the like read plain data properties without a descriptor for each. A getter, a proxy or a changed source goes the full way.
- **Collection:** it runs when garbage reaches half the live size, and compacts each arena in place. If only the heap size asked for it and marking finds at most an eighth dead, it stops there and moves nothing. Its scratch memory is one bit per record and cell, with ranks to forward handles, the mark stack, and tables for live WeakMaps.
- **Collection below native code:** script that a built-in called can be collected too. Everything that existed at the call stays in place, so raw values of the built-in remain valid, and only what is newer moves or is freed. Loops over callbacks keep their values as roots instead (`Vm::with_roots`, `Vm::call_unheld`), so nothing is held for them. An allocation that does not fit collects and is tried once more.
- **What belongs in the instruction loop:** the time of every instruction depends on how many values the compiler can keep in registers in `Vm::dispatch`. Long and rare work is therefore in functions that are never inlined, and a change of frame that they make leaves the loop with `Exit::Switch`. Moving more code out is not always faster, so measure each such change on several loops.
- **Generators in loops:** `for-of` and spread go on with a suspended generator in the loop that runs their caller, while `next` is the original method. Its frame returns to the `IteratorNext` instruction, and the value of the resumed `yield` is undefined. Neither that step nor the `yield` back leaves the loop, and neither does a step over a plain array.
- **Handlers:** a jump out of a `for-of` loop closes the iterator where the jump stands, although an error of the close belongs outside the loop. So each entry of the handler table has the depth of its nesting, and an entry with the target `Handler::CLOSE` marks such code: handlers that are nested deeper than the closed loop do not apply to it.
- **Getters:** a read caches the accessor of an ordinary object's prototype. A getter that is a script function gets a frame in the same loop (`Exn::Entered`). Only `GetNamed` may do this, because its result is just the accumulator.
- **Native stack:** `Limits::native_stack_bytes` (1 MiB by default) limits what native functions may use, counted from where the host enters. The host should set it to fit its thread: a thread of 1 MiB needs a smaller limit, and one of 8 MiB can have a larger one. `Limits::native_depth`, the number of nested native calls, is 10,000 by default, so the stack ends such recursion first. A native function that can call itself, also through others, as often as script or its data ask calls `Vm::check_native_stack` on each level, which throws a RangeError. The parser and the compiler count against the same limit (`StackGuard`). JSON.parse and the walks over modules and prototypes are loops instead.
- **Registers in use:** each frame records where the registers of it and of all frames below it end (`Frame::end`). What truncates the stack goes by the last frame alone, and arguments that are gathered above it (`f(...list)`) go when the call is made. A frame's own end is not enough: a small function can be called by one with more registers.
- **Forwarding calls:** `call`, `apply`, `Reflect.apply` and bound functions are resolved before a frame is made (`Vm::forwarded`), so a function that calls itself through them nests as deep as one that calls itself directly.
- **Errors in native code:** `Exn` and `Fault` are one word, a reference to a static `Failure`. A result that carries one stays in registers, and the frame of `Vm::dispatch` stays small.
- **Callback rounds:** `forEach`, `map`, `filter`, `reduce`, `sort` and their relatives, and the `forEach` of maps, sets and typed arrays, start one call of the callback. When the callback returns, the interpreter asks the built-in for the arguments of the next round (`Rounds`, `Vm::call_rounds`) and enters the function again, without leaving its loop. A round that the interpreter cannot start goes through an ordinary call.
- **Awaiting:** the reaction of a promise that a body awaits holds the async function or generator itself, not a function made for it. The kind of the job tells how the promise settled.
- **Direct paths:** the interpreter steps built-in iterators and generators without a result object while `next` is the original function. Reads and writes of typed arrays, array elements and characters of a string skip the property lookup when the prototype chain has no index names. A typed array element is found with one lookup of the array and one of its buffer (`Heap::typed_word`). An object literal keeps the shape it had last time. `for-in` keeps the shape of the object and asks about a key again only if it changed.
- **BigInt:** values that fit 48 bits are in the `Value` itself, and there is one form for each number, so that equal small values have equal bits. Other limbs have 64 bits and are packed in the arena of 8-byte words, where operators read them without a copy. Operands below 2^126 are computed in 128-bit integers. Longer division multiplies by a reciprocal of the divisor's first limb (Möller and Granlund, 2011).
- **Text:** Latin-1 text of up to 22 bytes is in the 24-byte record of the string and needs no block of its own. A template literal joins its parts in one instruction, and numbers go into the text without a string of their own. JSON is parsed and written at the width of its text.
- **Joined and cut text:** a long joined string is a node that refers to its two parts, and a cut of at least 512 units refers to its Latin-1 string if it is at least half of it. So a cut never keeps more than twice its own size. A read of one unit walks up to 32 nodes before it makes the string flat. All other uses make it flat first.
- **Growing arrays:** a full array gets twice the room. One of 16,384 elements or more that is last in its arena grows in place by a quarter, because each new cell is written at once. An array that is filled from its end starts as a dictionary and becomes dense once it has 256 elements and at least an eighth of its length (`Vm::pack_indices`).
- **Runs of elements:** built-ins that copy, move, fill or search arrays work on a run of present elements at once (`array_runs.rs`), and those of typed arrays on the words of the buffer (`typed_runs.rs`). A read of a present own element cannot run script. A run ends at a hole or at a value whose conversion could run script, and these are handled one by one. The length of a buffer is asked again after every conversion of an argument, and a run of nothing is allowed to start past the end.
- **Arrays as queues:** `shift` on a long array moves the start of its run (`Heap::take_first`). The heap remembers eight such queues, as a record only holds a rounded capacity, and moves the elements back when there is no room at the end. A collection forgets them.
- **Switches:** at least four constant cases, all whole numbers or all strings, get a table (`switch_table.rs`). `Instr::Switch` then jumps to the case directly.
- **Compiling:** a parenthesis can only start an arrow function if its first token can start a parameter, so most are not searched for `=>`. One walk of a function body finds its free names and its uses of `arguments`, `super` and `new.target`. Tokens and tree share the text of a word, and the uses of a name share it through the 64 names scanned last. The code of each function waits in a block of its own until it is installed.
- **Memory between cycles:** a collection leaves each arena about twice the room of what is alive. The arena of buffers also keeps up to 512 kB of what it had, because buffers often die all at once.
- **Text for a locale:** without `Intl`, `localeCompare` compares Latin-1 text as it is, because it always is in NFC. With `Intl`, ASCII text in the root order is compared in one pass, and the last locale tag keeps its order.
- **Joining:** every built-in that joins texts uses one buffer that the heap limit bounds, and counts the work.
- **Numbers in other radixes:** `radix_text.rs` gives the fewest digits that read as the same Number, the nearest of these, in exact arithmetic.
- **Maps and sets:** entries are in one array in the order they were added, a Set's without a value. A deleted entry leaves a gap. The live entries move to new arrays when the array is full and a quarter of it are gaps, or when three quarters of it are, and `clear` starts new arrays. An iterator holds the array that it walks. A replaced array keeps only a reference to its successor and a bit for each entry that moved, from which the iterator finds its place. The collection knows how many entries at the start are deleted, and a new iterator starts after them, so that the oldest entry is found at once.
- **RegExp:** a pattern becomes a list of operations (`regexp_match.rs`), run by a loop with a backtracking stack of its own on the text where it is, so neither long input nor nested patterns use native stack. A side of a branch that cannot match the next character is not put on that stack. The stack has at most 24 MiB. Each step counts as one tick, and only the budget and the deadline of the runtime limit them. A pattern that begins with a run of any length and has no back reference is not tried again from inside a run that failed. `replace`, `match`, `matchAll` and `split` skip the reads of `exec`, `flags` and `lastIndex` while the RegExp and its prototype are as they were made.
- **Memory outside `heap_bytes`:** static data (locales, collation, time zones, Unicode tables), the table of case variants (built once per process) and the date patterns kept for the last 8 pairs of locale and calendar. All are bounded by the data, not by script input. The large static tables hold no pointers (`packed.rs`, `normalization.rs`, `unicode_property.rs`): the loader writes every pointer of a table when a process starts, which makes the table private memory even if nothing reads it.
- **Generated data** is checked out with LF line ends (`.gitattributes`), because its indexes are byte offsets.

## Status 2026-11-05

Measured on this branch against the pinned Test262 revision `d53ebc8b1931d9f1541e43d59650776e4b766248`. The `test/language` figures are at commit `0281d19e`, unchanged from `7d1dd63f`, and the built-in table is at `29576666`, except RegExp. The oracle is QuickJS-NG `6d46d07d04041b40f4f49eaa7fdebe44c314c699`, the same engine as `vendor/rquickjs`, and its pass count is taken on the same tests. A gap is the number of tests the oracle passes and acro-ecma does not.

- Six-subset gate (Boolean, switch, Math, Array, Object, String): 8,182 of 8,182 oracle passes, 0 regressions.
- `test/language`: 23,726 tests, 817 skipped as module tests. The oracle passes 22,351 and acro-ecma passes 20,703, a gap of 1,652, measured at `7d1dd63f` (from 1,662 at `47493f19` and 1,730 at `29576666`). acro-ecma passes 4 tests the oracle does not.
- `test/built-ins`, measured one directory at a time:

| Directory | acro-ecma | Oracle | Gap |
|---|---|---|---|
| Promise | 642 | 642 | 0 |
| Iterator | 653 | 653 | 0 |
| Atomics | 204 | 205 | 1 |
| DisposableStack | 92 | 92 | 0 |
| AsyncDisposableStack | 103 | 103 | 0 |
| SuppressedError | 21 | 21 | 0 |
| Function | 488 | 495 | 7 |
| Map | 202 | 203 | 1 |
| Set | 380 | 382 | 2 |
| WeakMap | 140 | 140 | 0 |
| WeakSet | 84 | 84 | 0 |
| WeakRef | 28 | 28 | 0 |
| FinalizationRegistry | 46 | 46 | 0 |
| BigInt | 75 | 76 | 1 |
| JSON | 164 | 164 | 0 |
| Reflect | 153 | 153 | 0 |
| Proxy | 273 | 273 | 0 |
| RegExp | 1,577 | 1,866 | 289 |
| TypedArray | 1,254 | 1,316 | 66 |
| TypedArrayConstructors | 634 | 662 | 28 |
| Object | 3,410 | 3,410 | 0 |
| Array | 3,067 | 3,067 | 0 |
| ThrowTypeError | 12 | 13 | 1 |
| Date | 583 | 583 | 0 |

These are measured at commit `29576666`, except `RegExp`, which was measured at `0281d19e`. The RegExp directory now completes in one run; it did not before the repeat and rope fixes. Not measured as full directories: `DataView`, `ArrayBuffer`, `SharedArrayBuffer`, `Uint8Array`, `Float16Array`, and the other built-in directories not in the table, including `String`, `Number`, `Math` and `Error`. The six-subset gate covers part of `Object`, `Array`, `String` and `Math`, but it is a regression gate and not a per-directory measurement.

Known gaps, grouped by area. The language gaps are the ones the handover ranks by size. The built-in gaps are listed by directory in the table above and below.

- Modules and dynamic import: `expressions/dynamic-import` (531 tests) needs a module loader, and the module tests are skipped.
- Direct eval: `eval-code/direct` (177 tests) has no access to the calling scope. Of the 54 `test/language` gaps whose message is a `super`, `new.target` or private-name rejection, 50 are direct-eval tests: eval code is parsed as a script, so those forms are rejected inside it.
- Explicit resource management syntax: `using` and `await using` declarations (110 language tests) are not parsed. The `DisposableStack`, `AsyncDisposableStack` and `SuppressedError` built-ins are implemented.
- Annex B.3.3 function hoisting: `{ function f() {} } f()` throws a ReferenceError where node returns the function.
- Statement completion values: `47493f19` resets the completion at `if`, loops, `try` and `with`, and isolates `finally` blocks. One `cptn-*` test still fails, `statements/using/cptn-value.js`, because `using` is not parsed.
- Loop heads: `for-in` and `for-of` head early errors and the TDZ and fresh-binding cases in `for-in` heads. Roughly 96 `test/language` gaps have `for-in`, `for-of` or `statements/for/` in their path at `7d1dd63f`. Initialized `for-in` bindings and rest-element early errors are fixed (`d652eea9`, `7d1dd63f`).
- Cover grammar early errors: `({ a = 1 })` and a duplicate `__proto__` are accepted outside a pattern.
- Class private names: async generator private methods are unsupported, and `this?.#x` is rejected as unsupported syntax.
- Compound assignment reference order: `12183fb1` and `04520b52` fixed the `with` and removed-name cases. No `compound-assignment` test in `test/language` fails at `47493f19`.
- Built-ins: `Atomics.waitAsync` is not implemented (101 failing tests), and the agent-based `Atomics` tests need `$262.agent`. Float16Array, the DataView float16 methods and `Uint8Array` base64 are not implemented. `Function` has 7 gaps, `TypedArrayConstructors` 28 and `TypedArray` 66; their causes are not all analysed. `Set` has 2 gaps from set-like objects that mutate during the call. Proxy is complete for the pinned revision.
- Function source text is not kept. `Function.prototype.toString` returns the native form for every function, so the Test262 tests that check a function's source text fail: six of the seven `Function` gaps. Keeping the source needs parser spans, a per-code source reference, and a decision about how its bytes are charged to the heap.
- Methods and accessors are marked in compiled code (`f4b38921`), so they have no lazy `prototype` object and are not constructors.
- RegExp: 289 gaps at `0281d19e`. `prototype` 127: the `Symbol.match`, `Symbol.replace`, `Symbol.split`, `Symbol.search` and `Symbol.matchAll` protocol on generic receivers, and the order of `exec` and `flags` reads. `regexp-modifiers` 70: the `(?i:...)` modifier syntax is a SyntaxError. `unicodeSets` 39 and `property-escapes` 7 are all properties of strings in `v` mode, such as `\p{RGI_Emoji}`, which are a SyntaxError. `escape` 19: `RegExp.escape` is not implemented. `named-groups` 7, `lookBehind` 4, `Symbol.species` 4, `match-indices` 1, and 11 top-level tests.
- (Closed at `0e54a34`: the matcher no longer recurses.) Regular expression repeats: a repeat of one character loops over the input (`fae8b18f`). A repeat of a group still recurses once per iteration, and past `MAX_DEPTH` (8,000) an attempt fails silently and reports no match. This is a wrong answer, not an error, and it is open.

Deliberate differences from node: `Promise.any` rejects with an AggregateError that has no own `message`, which the specification does not require, while node adds one. `Iterator.prototype.take` and `drop` throw a RangeError for a limit of `Number.MAX_SAFE_INTEGER + 1`, which Test262 requires and node does not. `Atomics.wait` throws instead of blocking, because the engine runs on a thread that may not block. The engine follows the pinned Test262 and the specification in each case.

## Decision record

- **Rust only.** Acrolium replaces QuickJS-NG with an Acrolium-owned, clean-room engine written from ECMA-262 and Test262. No code from Boa, Nova, Brimstone, QuickJS or V8. These are architectural references only, consistent with the source-reference rule in `AGENTS.md`. Existing pure-Rust engines were assessed and rejected: each trails QuickJS-NG on throughput, and one relies on unsafe garbage collection.
- **Frozen QuickJS-NG.** `vendor/rquickjs` receives security fixes only until the switch. It is a dev-dependency of `acro-ecma`, used as a differential and benchmark oracle in tests and benches. It must never become a dependency of shipped code.
- **Objectives.** Beat QuickJS-NG on throughput, memory and robustness, and keep the binary small. Architectural changes are allowed; the implementation technique (interpreter tiers, caches, compilation) is chosen by these objectives alone.

### Process memory of small programs

Recorded on 2026-12-30. **State: the goal is not met.** acro-ecma takes more resident memory than QuickJS-NG in small programs. Built alike, it is 1.09 times as much on average over 106 cells, and not less in 88 of them; with the functions of both programs ordered, 1.02 and 87. The default build, which has `Intl` and `Temporal`, was at 1.33 in an earlier measurement. The gap is pages of the program file, not the JavaScript heap. The evidence has the [matched measurements](../evidence/acro-ecma-matched.md) and the [earlier analysis](../evidence/acro-ecma-cells.md#memory-of-the-process-for-small-programs).

**Decision, for now:**

- **`Intl` and `Temporal` are Cargo features** (`intl`, which needs `temporal`), on by default. The owner approved this. The engine is meant for a browser, where websites use `Intl`, and it targets all of Test262, which tests both, so the browser build keeps them. A host that builds with `default-features = false` gets a program of 3 million bytes instead of 10, and the same engine otherwise.
- **They stay hidden from scripts unless the host enables them** (`define_intl`, `define_temporal`). That saves their set-up, not their place in the file.
- **The layout scripts stay optional.** They need valgrind and LLD and a new order for every build. QuickJS-NG gains from the same step, so a comparison has to order both.
- **Higher process memory for small programs is accepted as a known limitation.** The heap, which grows with what a page does, is smaller in every cell. This does not say that the goal is reached, nor that it cannot be.

**The build that is compared with QuickJS-NG** leaves both features out, because QuickJS-NG has neither, and is made by `scripts/acro-ecma-matched.sh`. The [matched comparison](../evidence/acro-ecma-matched.md) lists what still differs, in both directions, and the results. On that build the gap in process memory is much smaller, and what remains is code: a typical cell executes 121 to 175 pages of the program, against 82 to 100.

**What would make us look at this again:**

- A host other than the browser, or one with little memory, is to use the engine.
- The switching gate for memory is taken to mean the whole process, not only the heap.
- The engine runs in the browser, and process memory measured there is higher than with QuickJS-NG.
- The browser runs many processes with programs that cannot share these pages, so that each pays for them.
- Locale, calendar and time zone data can be loaded when they are needed, or a way is found to place functions and constants together that needs no extra tools.

## Invariants

- `#![forbid(unsafe_code)]` in the engine crate. No C, no build script, no dependencies.
- Panic-freedom on script input:
  - Heap and register access go through checked lookups that return internal faults.
  - Release builds use `panic = "abort"`, so a panic reachable from script would be a process crash.
- No native recursion proportional to script input:
  - JavaScript-to-JavaScript calls use the VM frame stack.
  - The parser and compiler are bounded by a nesting count (256) and by a native-stack byte guard (768 KiB). Frame sizes differ greatly between debug and release builds, so the count alone is not enough.
  - Collector marking, rope flattening and prototype walks are iterative.
  - The parser builds left-associative chains (`1+1+…`, `a.b.c…`, `f()()…`) without recursion, so expression-tree depth is bounded only by source size. Every pass over expressions must therefore be iterative or stack-guarded: the syntax-tree `Drop`, the free-name, capture and assignment analyses, and binary and logical chain emission use worklists or loops. The remaining recursive emission (member, index and call chains) is stack-guarded and fails as a source error. `tests/deep_nesting.rs` checks this on a 2 MiB thread.
- **Resource limits** are enforced by the engine itself:
  - Heap bytes, counted exactly and incrementally, and checked against a full recount at every collection in debug builds.
  - Register-stack values, frames and native re-entry depth.
  - An instruction-tick budget, a wall-clock deadline, and a cross-thread `TerminateHandle`. The budget counts back-edges and calls, plus native built-in loop work at 64 units (an element visited, or a code unit compared or copied) per tick. Termination and the deadline are checked at every tick refill, during compilation (every 256 steps), and before parsing and running.
  - Interrupts and out-of-memory are uncatchable. Stack exhaustion is a catchable `RangeError`.
- **Staging is explicit.** Syntax outside the supported subset fails before execution with `SourceErrorKind::Unsupported`, never with silent misbehaviour.

## Architecture

| Layer | Module | Notes |
|---|---|---|
| Values | `value.rs` | 8-byte NaN-boxed words; heap handles are 32-bit indices tagged in the quiet-NaN space. |
| Strings | `string.rs`, `heap.rs` | Canonical Latin-1 or UTF-16 storage, so derived equality is JavaScript equality. Concatenations of 64+ units are rope nodes, flattened in place on the first content read. |
| Heap | `heap.rs` | Struct-of-records objects (36 bytes) with shared hidden-class shapes. Property slots and elements live in two contiguous slabs. Objects past 64 properties become dictionaries. |
| Collector | `heap.rs` | Exact mark-compact over all arenas, in place, with handle forwarding by bitmap ranks. Runs only at interpreter safepoints, and is inhibited while native code holds raw values. Compaction keeps bounded growth headroom (50%) so appends stay amortized O(1).  Compiled code is collected too: code with no active frame, live closure or enclosing live code is freed and its slot reused, and eval also collects when the code registered since the last collection exceeds the live amount (at least 1,024 slots). |
| Front end | `lexer.rs`, `parser.rs`, `ast.rs` | Hand-written lexer and recursive-descent parser with automatic semicolon insertion and deterministic error positions. |
| Compiler | `compiler.rs`, `compiler/emit.rs` | Static scope resolution. Bindings captured by nested functions live in heap environments; everything else is a frame register. Temporal dead-zone checks are skipped when a reference provably follows its declaration. Per-iteration `let` environments are supported. |
| Bytecode | `bytecode.rs` | 8-byte accumulator/register instructions. Fused compare-and-branch, in-place register increments, and call windows that become the callee frame without copying. |
| Interpreter | `vm.rs`, `ops.rs` | One dispatch loop that switches frames in place. Monomorphic inline caches cover own properties, depth-one prototypes and add-property transitions. Exception tables drive unwinding. |
| Built-ins | `builtins.rs` | Growing. The 2026-11-03 row listed the first staged subset; the measured directories are in the 2026-11-05 status. |

### Supported language subset (2026-11-03 snapshot, superseded)

This list is historical. The language gaps that remain are in the 2026-11-05 status.

- **Declarations and statements:**
  - `var`, `let` and `const` (identifier bindings), function declarations and expressions, arrow functions with lexical `this`, and named function expressions that bind their own name.
  - `if`, `while`, `do`-`while`, `for(;;)`, labelled `break` and `continue`, `return`, `throw`, and `try`/`catch` without `finally`.
- **Expressions:**
  - Object literals with methods and computed keys, and array literals.
  - All unary, binary, logical, conditional, assignment, compound-assignment and update operators except logical assignment.
  - `new`, `instanceof`, `in` and `typeof`.

Everything else is reported as `Unsupported`. That includes classes, `switch`, `finally`, destructuring, spread, templates, regular expressions, `for-in`/`of`, generators, async, modules and optional chaining.

### Known semantic limits of this stage (2026-11-03 snapshot)

Several of these limits were lifted after 2026-11-03: the handover's language batches record accessors, private accessors, `defineProperty` and `delete`, and most of the listed syntax is supported. The limits on atom and shape retention and on sparse-array `length` were not re-checked for 2026-11-05. The current gaps are in the 2026-11-05 status.

- Script-level `let` and `const` are visible only within the same script evaluation; cross-script lexical scope is not implemented.
- All properties are plain writable, enumerable and configurable data properties; there are no accessors, `defineProperty` or `delete`.
- Atoms and shapes were never collected at this stage (they are since `e9506a4`). Atom interning is charged against the heap limit and fails with out-of-memory when a new name does not fit. So a long session that keeps creating unique property names eventually reaches out-of-memory, and stays there until the runtime is discarded.
- The heap limit covers all retained memory except the register stack and frame list, which have their own limits. That includes atoms, shapes, dictionaries and compiled code (instructions, constants and inline caches). Hash-table charges follow std's table layout, and a unit test pins them to std's actual growth. A counting allocator measured live bytes within 0.04% of `used_bytes`. Transient memory during one evaluation is not charged: parsing and compiling peak at about 30 bytes per source byte for ordinary code (up to about 65 for dense expressions), and collector scratch is proportional to the live heap. Tokens are lexed on demand rather than stored, and `Stmt` (48 bytes) and `Expr` (32 bytes) box their rare large variants; compile-time assertions keep those sizes.
- Very sparse array writes are stored as named properties and do not update `length`.
- Collection is inhibited while a native built-in runs script code (for example `valueOf` during `+`).

## Migration plan

Progress against this plan is recorded in the 2026-11-05 status, not in the table. The E3–E4 built-in work has started, and its measured results are listed there.

| Milestone | Scope |
|---|---|
| E0 | Host contract extracted from `acro-script`, plus a recorded frozen baseline. **The contract is the module `engine` of `acro-script`, and both engines pass its tests.** No baseline was recorded. |
| E1–E2 | Core heap, collector, parser, compiler and interpreter. **The staged slice is implemented here.** |
| E3–E4 | Built-in library breadth, RegExp, Date, typed arrays, Proxy and modules. |
| E5 | Performance tiers. Inline caches and ropes are started here. |
| E6 | Native DOM host kinds behind the E0 contract. |
| E7–E8 | ES2026 long tail, hardening, fuzzing, and the full switching gates. |
| E9 | Switch `acro-script`, delete `vendor/rquickjs`, update `05-javascript-runtime.md`. **The feature `acro-engine` switches; the default has not changed.** |

Switching gates (all required):
- Every Test262 test QuickJS-NG passes also passes on `acro-ecma`.
- At least 1.3× QuickJS-NG geometric-mean throughput, with no workload below 1.0×.
- Peak heap at most QuickJS-NG's, and a clean result from fuzzing and fault injection. Fault injection is clean since the [audit](../evidence/acro-ecma-safety-audit.md). Fuzzing guided by coverage was not done.

See [`docs/evidence/acro-ecma-engine.md`](../evidence/acro-ecma-engine.md) for the measurements.
