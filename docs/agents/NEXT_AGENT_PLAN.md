## Two errors fixed, and everyday patterns faster — 2026-12-31 (latest)

**Target:** gaps to QuickJS-NG outside the 106 cells. **State:** stopped, because the owner cleared the goal of further optimization. QuickJS-NG stays the default.

- **Two errors in correct script that the audit had missed** are fixed in `f0e963f`: see [the audit](../evidence/acro-ecma-safety-audit.md#found-after-the-audit).
- **Faster:** missing properties, `in`, deep methods, copies, `delete`, defaults and DOM calls (`fb37629` to `b5a8953`). How: [the architecture note](../architecture/07-acro-ecma-engine.md). 116 scripts for this are in `crates/acro-ecma/benches/patterns`.

**Verification** at `b5a8953`, on Linux x86-64: Test262 54,022 of 54,022, and 45,962 of 45,962 without `Intl` and `Temporal`; `acro-ecma` 1,378, 1,317 and 1,262 tests; `acro-script` 264 and 269; workspace 3,290; Clippy, format and Rust 1.87; 21,000 stress programs without a finding.

**Benchmarks** one commit earlier, medians not yet written up: mean run time 0.72 to 0.73 in the 106 cells, below in 86 to 88, heap below in all. Over the 116 patterns 0.86, after 0.95. Process memory is still higher in 88 cells.

**Not done:** [the evidence page](../evidence/acro-ecma-matched.md), the ledger and the text of pull request 19 still describe `78637b2`. The run with refused allocations at many levels was last made one commit earlier.

**Merged:** `main` at `b0e7ecb`, with [PR #21](https://github.com/acolium/acolium-dev/pull/21). It fixes the test `snapshot_only_wakeup_does_not_signal_capacity_retry`, which had failed once in a full run here, and the race in the form submission test that this branch had fixed in its own way. The version of `main` is kept, with two checks of this branch.

**Next target:** the macOS demo with `acro-script/acro-engine` on a Mac. The invariants, open decisions, and the rules for PR and CI of the section below still hold.

## Audit, and the engine in the browser, off by default — 2026-12-30

**Target:** what the owner asked for: check all code of the engine again for robustness and memory safety, then connect it to the browser, switched off by default. **State:** done. QuickJS-NG stays the default.

- [The audit](../evidence/acro-ecma-safety-audit.md): what was checked, what was found and fixed, and what is not covered.
- [The connection](../architecture/07-acro-ecma-engine.md#in-acro-script): `cargo test -p acro-script --no-default-features --features acro-engine` runs script with acro-ecma and has no C code for script in the program. For the macOS demo, add `--features acro-script/acro-engine`, which keeps QuickJS-NG in the program, unused.

**Commits** after `bb22cfa`, fast-forward on `acro-ecma/engine-2026-11`:

| Commit | Change |
|---|---|
| `6a8cdac` | Internal slots are not looked for along the prototypes |
| `978f977` | Fewer collections when the heap is nearly full |
| `250a573` | Long patterns and sources compile in linear time, and a long class of a `v` pattern no longer overflows the stack |
| `099ceb2` | `scripts/acro-ecma-stress.sh` |
| `37f4895` | Built-ins count their work and check large allocations |
| `a780d2b`, `cd7db01` | What a browser needs of the host API |
| `bf6efb9` | The click on a checkbox in two host calls, for both engines |
| `fbd3d9c` | The feature `acro-engine` |
| `78637b2` | The lists of the parser and compiler report that there is no memory, and `scripts/acro-ecma-alloc-levels.py` |

**Verification** at `78637b2`, on Linux x86-64:
- Test262: 54,022 of 54,022 with overflow checks and debug assertions, 45,962 of 45,962 for the matched release build. No parity gap, no regression.
- `cargo test -p acro-ecma` in the audit profile: 1,366 with both features, 1,250 with neither, 1,305 with `temporal`. Clippy in the three configurations, Rust 1.87.
- Stress: 6,000 random programs, 3,000 with a collection at every safepoint, 12,000 with refused allocations, 4,297 runs of long scripts with refused allocations. No finding.
- `cargo test -p acro-script`: 264 with QuickJS-NG, 269 with acro-ecma, also with both in the build, and in a release build. Clippy with `-A deprecated`, Rust 1.87.
- `cargo test --workspace`: 3,278. The speed gate on the matched build, 5 samples: 188 of 188.
- Connected engine and `acro-ecma`: `cargo check` for `aarch64-apple-darwin` and `x86_64-pc-windows-msvc`.
- [106 cells](../evidence/acro-ecma-matched.md), three runs. Before and after the audit: run time 0.73 and 0.73, heap 0.53 and 0.53, below in all 106 cells, process memory 1.09 and 1.12.
- `benches/pointermove`: 19.7 µs for each event with acro-ecma, 20.0 with QuickJS-NG. An evaluation 9.2 against 10.2 µs. `querySelector` of a near node takes 10.3 against 8.8 µs, and 16.4 against 13.9 with a sibling selector, so there acro-ecma is slower (medians of five, both noisy).

**Not verified:** the macOS demo and Windows, which were not run; the whole Test262 with forced collections after the last changes; fuzzing guided by coverage.

**Known risks:**
- An allocation of less than 64 KiB that fails still ends the process.
- `error.stack` is in the diagnostics with acro-ecma and not with QuickJS-NG. Calls in tail position of strict code use no stack.
- A host function cannot call script. A new binding that has to needs two host functions with script between them, as `beginCheckableInputClick` and `finishCheckableInputClick`.
- Two `fetch_update` calls in `acro-script` are deprecated in the installed Rust, but their replacement is newer than 1.87. This was so before.

**Why work stopped:** the target is reached.

**Next target:** run the macOS demo with `acro-script/acro-engine` on a Mac, for a while and with real pages of the fixtures. Then the slower `querySelector` path: most of its instructions in the engine are in `Vm::dispatch` and in making the wrapper of the node. Invariants: both engines pass the tests of `acro-script`, no unsafe code, QuickJS-NG stays the default. After that the cells of the section below.

**Waiting for the owner:** when acro-ecma becomes the default, and when `vendor/rquickjs` goes (E9).

**PR and CI:** do not open another pull request without being told to, do not force-push, and keep `.github/workflows/` absent.

## A comparison with QuickJS-NG, both built alike — 2026-12-30

**Target:** a build that can be compared with QuickJS-NG fairly, which still passes all of the Test262 that applies, and is below QuickJS-NG in every cell. **State:** the build exists and passes. It is below QuickJS-NG in every cell for the heap only.

| Metric | Mean ratio | Cells below 1.00 | Mean, both ordered | Cells below 1.00, both ordered |
|---|---:|---:|---:|---:|
| Run time | 0.73 | 87 of 106 | 0.72 | 87 of 106 |
| Run time with start-up | 0.71 | 90 of 106 | 0.70 | 90 of 106 |
| Heap peak | 0.53 | 106 of 106 | 0.53 | 106 of 106 |
| Peak memory of the process | 1.09 | 18 of 106 | 1.02 | 19 of 106 |

[Method, fairness, causes and all cells](../evidence/acro-ecma-matched.md). The 0.64 and the 101 cells of the section below were against a QuickJS-NG with assertions and GCC, which is slower. Do not quote them as the comparison.

**Commits,** after `a8881e7`, all fast-forward on `acro-ecma/engine-2026-11`:

| Commit | Change |
|---|---|
| `53f244b` | `SharedArrayBuffer[Symbol.species]`, which was missing |
| `c2c3dd8` | Features `intl` and `temporal`, on by default, and `scripts/acro-ecma-matched.sh` |
| `7ee5ada` | Large Unicode tables in a module of their own (`src/tables`), after the small constants |
| `7fd6a4c` | The cells start from the same page cache state for both programs |
| `aa923db` | Call built-ins from the interpreter without `invoke` |
| `749d209` | Cheaper conversions in DataView |
| `53be253` | `'a'[5]` reads `String.prototype[5]` |
| `8d297f8` | Compare and index strings without the general paths |
| `640183f` | Convert numbers to integers without library calls |
| `417a67d` | `scripts/acro-ecma-order.py`: order by feature, for both engines |

**Verification,** at `640183f` or later (later commits change scripts, an example and documents only):
- Test262: default 54,022 of 54,022. Without both features 45,962 of 45,962, with 8,060 excluded. No parity gap and no regression in either.
- A collection at every safepoint: 9,413 files of seven folders pass. Not the whole corpus.
- `cargo test --workspace`: 3,255 passed. `acro-ecma` alone: 1,343 with both features, 1,282 with `temporal`, 1,227 with neither.
- Clippy with `-D warnings` for `acro-ecma` in the three configurations, `cargo +1.87 check -p acro-ecma` with and without the features, `scripts/assert-no-ci.sh`, and the check of the generated Unicode tables (at `7ee5ada`): passed.
- The speed gate on the matched build, 5 samples: 188 of 188.

**Not verified:** Windows and macOS, the browser, fuzzing, allocation failures, the older Test262 baselines, the whole corpus with forced collections at this commit.

**Known limits and risks:**
- 19 cells are not below 1.00 in run time, 16 with start-up, and 88 in process memory.
- Single cells move by some 15% between builds of the same code. Count a win only after several builds.
- The order of the functions is an optional link step that needs valgrind and LLD.

**Tried and dropped:** optimization for size (−6% process memory, +25% time), level 2 and less inlining (−1 to −2%, +2 to +3%), testing a condition for a boolean first in the loop (1 to 3% slower).

**Why work stopped:** the target is not reached. What is left is either the cost of each bytecode in `Vm::dispatch`, or the amount of code that a script runs. Neither has a small fix left that was found.

**Next target:** the cells that are furthest behind, in this order: the initializer of class fields as a frame of the same interpreter loop instead of `call_value` (`class_fields`); the table of a Map or Set found by the shape of its object, as `view_shape` does for DataView (`map_only`, `weakmap`, `map_order`); the cost of a bytecode (`dataview`, `finally_return`, `array_backward`). Invariants: Test262 in both builds, no higher heap in any cell, collections only at safepoints, no unsafe code. For process memory, look for code of the parser and the compiler that is generated more than once.

**The owner agreed** to connect the engine to the browser, off by default. See the section above.

**PR and CI:** do not open another pull request without being told to, do not force-push, and keep `.github/workflows/` absent.

## Cells against QuickJS-NG — 2026-12-30

**Target:** the report on replacing QuickJS-NG (H1–H5, G1–G5 and its slow cells): below QuickJS-NG in every benchmark, for time and for memory. **State:** reached for the heap, not for time and not for the memory of the process. acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `1977a29`, with 0 skipped, 0 parity gaps and 0 baseline regressions.

A ratio is acro-ecma / QuickJS-NG, so that below 1.00 is better. There are 106 cells, each a script with a process of its own. [All cells, before and after](../evidence/acro-ecma-cells.md).

| Metric | Mean ratio before | Mean ratio now | Cells below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Evaluation time | 0.81 | **0.64** | 75 of 106 | **101 of 106** |
| The same with the creation of the runtime | 0.83 | **0.62** | 74 of 106 | **102 of 106** |
| Heap peak | 1.50 | **0.51** | 49 of 106 | **106 of 106** |
| Peak memory of the process | 1.39 | **1.33** | 16 of 106 | **16 of 106** |

**Commits** (67, fast-forward on `acro-ecma/engine-2026-11`, after `c38e634`):

| Commit | Change |
|---|---|
| `d3bf940` | Measure cells of one script in processes of one engine |
| `9d953d4` | Collect young entries without a write barrier |
| `5bb36f0` | Keep names in one list with an index of numbers |
| `8e3cb57` | Make built-in methods when they are first read |
| `4269332` | Find the extensions of a shape in one table |
| `b89836c` | Keep large buffers outside the compacted heap |
| `3742e95` | Step built-in iterators without result objects in helpers |
| `72c2a02` | Name the traps of proxies in advance |
| `7151382` | Access plain DataViews by the places of their slots |
| `b19c54c` | Keep the limbs of BigInt literals in the code |
| `2593dee` | Free garbage of small heaps sooner |
| `21f6b17` | Free compiled code as soon as it is most of what is new |
| `c6948d6` | Satisfy the lints on the collector's new code |
| `82494eb` | Clear the words of a large buffer when they are used |
| `f2157e9` | Drop the syntax tree while its code is made |
| `f4dbf41` | Take 24 bytes for an expression of the syntax tree |
| `1915a85` | Let a host schedule the promise jobs itself |
| `6e0ecb2` | Close the gaps of the replacement gate |
| `dec6a7e` | Enter a realm for a call only if it is another one |
| `154f009` | Give a proxy trap its key without a new string |
| `8f1746a` | Read names and punctuators by byte |
| `0592586` | Allocate less for each compiled function |
| `e3e1f56` | Let a nested script put off a collection once |
| `60c864b` | Open and close iterators over arrays without calls |
| `4b4f231` | Put off a full collection while the heap grows |
| `7781e57` | Flatten long ropes earlier |
| `d9124ed` | Keep short UTF-16 strings in their record |
| `315725f` | Move the entries of a map together in place |
| `55283de` | Look for map keys without a call for each entry |
| `d46a181` | Compile the built-in names into the engine |
| `089f1f7` | Count half of new buffers toward a collection |
| `ed288cc` | Keep the triggers of a caller only when they change |
| `74c8239` | Write ISO dates digit by digit |
| `0f66454` | Keep part of each hash in the link of a map entry |
| `cd21bd5` | Make the value of a large BigInt literal once |
| `f89894f` | Convert primitives to primitives without a call |
| `0f68cb3` | Reuse the lists of scopes between functions |
| `3a4a4b7` | Read the table of a collection once for a lookup |
| `7e62a78` | Read own values of plain objects without a walk |
| `11e0f13` | Enter the frame of a setter or own getter directly |
| `23a8d5a` | docs: a first version of this section |
| `0cfe920` | Remember the name of the last super property |
| `ee56afb` | docs: the cells at `0cfe920` |
| `758ab09` | Step chained iterator helpers in one loop |
| `23ce147` | Leave the buffers of eval code to the next unit |
| `b1756e4` | docs: the cells at `23ce147`, and an ordered program file |
| `aa0ef47` | List the calls in `error.stack`, with `captureStackTrace`, `stackTraceLimit` and `prepareStackTrace` |
| `e43e1cc`, `56fbd0a` | docs: the cells at `aa0ef47`, and what call lists cost |
| `8945f56` | Reuse what compiling a function allocates |
| `d787988` | Keep throwing out of the way of the instruction loop |
| `c516d14` | Look at a chain of iterator helpers once for many steps (1.23 → 1.02) |
| `69014ce` | Fill an array from its end with less looking up (1.04 → 0.89) |
| `16afdc1` | Share the scopes around a direct eval (1.06 → 0.98) |
| `97378fd` | Compile `new Function` without a script around it (1.06 → 0.79) |
| `fc53ded` | Define the methods of a class by their names (`large_class` 1.09 → 1.02) |
| `966fcbf` | Define class members outside the instruction loop |
| `b36f22d` | Convert numbers to 32 bits without asking for the sign (`bit_ops` 1.00 → 0.68) |
| `d4edb6a`, `a78d6b0` | docs: the cells at `b36f22d`, and the engine without `Intl` and `Temporal` |
| `511da92` | Let a host hold, read and build script values |
| `0005ee6` | docs: the cells with the values of a host |
| `4d5d0c2` | Scan plain text a byte at a time |
| `cad1699` | Make fewer short-lived lists in the compiler |
| `5519f3a`, `1977a29` | Add an optional link step that packs the functions that scripts run |
| `01bc448` | Keep the current token and the next one outside the queue |
| `882d659` | Reuse the state of the compiler from one function to the next |
| `ba3a711` | Reserve the tables of the first realm at once |

**Findings of the report:**
- H1–H3 (promise jobs, which the host now schedules) are done in `1915a85`, and G1–G5 (the replacement gate) in `6e0ecb2`.
- H4 (values between the host and the engine): the engine's side is done in `511da92`: `HostValue::Handle`, `Object` and `Array`, `keep_property`, `set_property`, `call_handle_task_kept`, `keep_host_function` and `HostCall::call`. `tests/host_values.rs` covers identity after collections, stale and foreign handles, and a hundred cycles of keeping and releasing. The browser's bridge does not use it yet.
- H5 (the lifetime of a page): timers can use `call_handle_task` with `Receiver::Global`. Releasing listeners, timers and wrappers on navigation is for the browser, and not done. Functions that a host defines stay until their runtime ends.

**Verification**, at `1977a29`:
- Test262, and the same with a collection every 97 allocations: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,340 passed, in debug and in release. The release tests were built without link-time optimization. The rest of the workspace: 1,912 passed. Examples: 31 passed.
- Clippy for `acro-ecma` with `-D warnings`, formatting of the workspace, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The speed gate, 188 of 188, two runs: 1.87 on average, lowest `string_characters` 1.15.
- 25,500 programs made by changing tokens of Test262 files and cells, some three quarters of them syntax errors: the same result, message and position as at `511da92`, and no crash. The lexer, the parser and the compiler changed in this work.
- 8,000 random chains of iterator helpers: the same results as at `511da92`. QuickJS-NG differs in 158 of them, in two ways, and the specification agrees with acro-ecma in both: `Iterator.from` returns the result object of `next` as it is, and `drop` does not read the `value` of what it skips.

**Fails, and is not from this branch:** Clippy for the whole workspace. With the installed version it rejects a deprecated `fetch_update` in `acro-image`. Its replacement `try_update` is newer than Rust 1.87, so the crate needs a decision.

**Not verified:** the two older Test262 baselines at this commit, the corpus of the replacement gate, fuzzing, allocation failures, Windows and macOS, the browser.

**Known limits and risks:**
- 5 cells are not below 1.00 for time, and 90 are not for the memory of the process. The [evidence](../evidence/acro-ecma-cells.md) gives the causes.
- `retained_nested_closures` takes some 15% longer than before, at half the time of QuickJS-NG, with a heap 20% smaller. More of its collections find enough dead to move the rest. Longer waits between them repaired it, but made other scripts slower or larger than they were.
- `loop_arithmetic` went from 0.52 to 0.59, `set_only` from 0.70 to 0.74 and `weakmap` from 0.87 to 0.94. All remain below QuickJS-NG.
- `try_catch_throw` went from 0.22 to 0.29 when errors began to note their calls, and a unit of many functions takes 1 to 4% more instructions to compile and 2 to 7% more heap, for the positions of its calls. That is the price of `error.stack`.
- `buffer_retained` is at 0.52, from 1.03 at the start, but was at 0.36 at `aa0ef47`. The engine executes the same instructions. The C allocator gives memory back to the system between runs, or not, by what lies at its top, and each run then takes 113 page faults instead of 43 (QuickJS-NG: 133).
- The time of loops depends on where the linker places `Vm::dispatch`. With the same instruction counts, `matrix` was at 0.50, 0.57 and now 0.51 in three builds, and `try_finally` at 0.68, 0.80 and 0.69. Stable Rust cannot set the place of a function, so a time ratio of such a cell is known to within some 15% between builds, although it repeats within 2% in one build. The gains of `matrix`, `try_finally`, `finally_normal` and `labelled_loops` since `511da92` are of this kind, not of the engine's work.
- `error.stack` has the calls, files, lines and built-in functions of QuickJS-NG in 106 of 111 probes. Columns can differ: they point at the name that is called. A call of an immediately invoked function gives the line where the function starts, a built-in function that another one calls is not listed, and an operator between two literals has the place of the code before it.
- Tried and dropped: `Held` in a stack of its own (`iterator_helpers`) and filling new buffers by copies (`buffers_full`), which gained nothing; other waits for full collections, which only moved the cost; one map entry for each bucket, which made `map_churn` 22% slower; marking the errors of the parser as cold, which made large functions slower; tests of old objects with fewer jumps in young collections, twice, which executed as many instructions; an allocator that never frees, which gained 5% at most; more code generation units; and grouping the large constant tables.

**Process memory of small programs:** not below QuickJS-NG, and accepted for now as a known limitation. The gap is pages of a larger program file, in which the functions and constants that run lie far apart. It is neither the heap nor private memory. `Intl` and `Temporal` stay in the build, and the layout script stays optional. Making them an optional build feature is recommended but **not approved**. Read the [cause and measurements](../evidence/acro-ecma-cells.md#memory-of-the-process-for-small-programs) and the [decision, with what would reopen it](../architecture/07-acro-ecma-engine.md#process-memory-of-small-programs). To measure an idle process, use `--idle 0`: with a number of seconds, the cell programs create runtimes in a loop.

**Why work stopped:** the target is not reached. Of the 5 cells, `map_only` is level, `buffers_full`, `buffers_untouched` and `iterator_helpers` are 3 to 7% behind, and `tiny_functions` is 35% behind in 20 microseconds, but 42% ahead with the creation of the runtime. Ordering the program file takes about 1.0 MB from a small process, but QuickJS-NG gains from it too and stays smaller. The attempts that remain are larger changes with an uncertain gain, see the next target. Two decisions are for the owner: whether `Intl` and `Temporal` should be optional (at `b36f22d` that took the memory of the process from 1.34 to 1.16), and whether the engine should be connected to the browser (E0, and with it the rest of H4 and H5).

**Next target:** freeing a large buffer before a collection finds it (`buffers_full`, `buffers_untouched`), for example one that provably never left its frame. Invariants: no use after free that a script can see, no write barrier that other code pays for, no higher heap peak, and collections only at safepoints. If that needs a count of references, measure `typed_array_bytes` first. Compiling functions at their first call is no way to win `tiny_functions`, all of whose functions run. It could make page scripts faster, which are ahead already.

**PR and CI:** do not open another pull request without being told to, do not force-push, and keep `.github/workflows/` absent.

## Twelfth review: the oldest entry of a Map or Set — 2026-12-29

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `511bf09`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. The review of `68fcf74` found no wrong result and no crash, and recommends the merge as a staged engine. Its two findings, both of low severity, are about speed. F1 is fixed. F2, a list of operations that are slower than in QuickJS-NG, is open.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commit:** `511bf09` (F1). The store of a Map or Set remembers how many entries at its start are deleted, and a new iterator starts after them. Before, each new iterator passed them one by one. The idea is the reviewer's.

Nanoseconds for one insertion and the removal of the oldest entry, the best of three runs:

| Entries | QuickJS-NG | Before | Now |
|---|---:|---:|---:|
| Map, 1,000 | 750 | 610 | 430 |
| Map, 10,000 | 580 | 2,220 | 570 |
| Map, 50,000 | 930 | 21,610 | 670 |
| Set, 50,000 | 970 | 19,530 | 600 |

A collection takes 8 bytes more for it.

**The description of [pull request 19](https://github.com/acolium/acolium-dev/pull/19)** was rewritten for the final state. It has the tables of speed and memory. Update it when one of its statements stops being true.

**Verification**, at `511bf09`:
- The three runs of Test262 above, and one with a collection every 97 allocations: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,285 passed, in debug and in release. The rest of the workspace: 1,912 passed. Examples: 27 passed.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- 3,000 random programs that change maps and sets under open iterators, also with forced collections: all 12,000 results match Node.
- The speed gate, three runs, 18 workloads: 1.79, 1.73 and 1.75 on average, lowest 1.12 (`fib_recursive`).
- `the_oldest_entry_is_found_at_once` fails without the change.

**Not verified:** Clippy 1.100, with which the reviewer reports one deprecated call in `acro-image`, a crate that this branch does not change. The whole workspace on 1.87. Windows and macOS.

**Known limits and risks:**
- **F2, zeroed buffers:** a new 64 kB buffer takes about five times as long as in QuickJS-NG. A profile shows the zeroing of memory that is not in the cache, and the collections. The arena uses the place of a dead buffer again only after a collection, and QuickJS-NG at once.
- See "Known limits" in the sections below.

**Why work stopped:** the target, F1 and the description, is complete.

**Next target:** as in the section below, the memory and time of compiling large scripts. Its invariants hold.

**PR and CI:** do not open another pull request without being told to, do not force-push, and keep `.github/workflows/` absent.

## Eleventh review fixed, large scripts — 2026-12-29

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `0f43ab8`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. F1, F2 and F3 of the review of `419a03f` are fixed. Of F4 (slow items) the ones listed under "Still slower" remain.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `419a03f`):

| Commit | Change |
|---|---|
| `8829014` (F1, F3) | The native stack limits recursion through built-ins, and the host sets it (`Limits::native_stack_bytes`) |
| `6201624` | Errors in native code are one word |
| `80d5c2c` | The parser counts against the same stack limit |
| `a80aa4d` (F2) | A frozen array asks its prototypes before it refuses a new element |
| `4629094` | Array built-ins copy, fill, move and search runs of elements |
| `ee599a0` | A full array made with a length is like any other |
| `c001b1b` | `switch` with four or more constant cases jumps through a table |
| `6511971` | Typed array built-ins work by the word |
| `dcbad57` | `shift` on a long array does not move the others |
| `11a8875` | `localeCompare` does not normalize plain text |
| `c43f1ef` | Compiling needs fewer allocations |
| `127dd87` | Every joining built-in keeps to the limits, and numbers join without strings |
| `0f43ab8` | A slice of nothing from past the end of a smaller buffer |

- `127dd87` fixes a defect that no review reported: the `join` of typed arrays and iterators and both `toLocaleString` methods grew a buffer that no limit covered, so a long separator could use up the memory of the process.
- `0f43ab8` fixes a regression of `6511971`, which the census found and no other test had.

**Recursion** (F1), levels before the RangeError, was 64 or fewer through a built-in: `call` 4,999 like a direct call, `toString` 840, getter 799, `map` 401, `replace` 374, `sort` 330. The reviewer's `tree_walk.js` and `frozen_setter.js` now give what Node gives.

**Speed**, second runs in ms, at the largest size of each, one shared 4-core machine:

| Workload | QuickJS-NG | `419a03f` | Now |
|---|---:|---:|---:|
| `switch` with thousands of cases | 483 | 777 | 9.5 |
| Array as a queue | 150 | 74 | 2.3 |
| `localeCompare` sort | 26.6 | 122 | 18.8 |
| `concat` in a loop | 26.3 | 18.6 | 3.7 |
| `indexOf` over an array | 4.3 | 10.2 | 3.4 |
| Typed array: fill and sum | 8.2 | 21.7 | 7.2 |
| Large array literal | 34.6 | 43.6 | 33.3 |
| Long function body | 20.9 | 22.4 | 18.8 |
| Script with thousands of functions | 35.7 | 57.3 | 53.2 |
| `new Function` | 10.1 | 15.5 | 13.6 |

`splice` from the middle of an array made with a length did not finish the largest size before, nor does it in QuickJS-NG. It takes 43 ms now.

- Groups of single operations against QuickJS-NG, before and now: 31 on typed arrays 0.35 → 0.90, 33 on arrays 0.63 → 1.44, small switches 1.15 → 1.56, joins 0.68 → 1.08.
- 130 ordinary workloads at several link placements: 1.5 % less time than after `6201624`, which itself took 2.2 % off. The slowest reads 1.07 of its old time (`short_for_of`), within what placement alone does.
- Instruction counts of 16 programs: 0.956 of those of `419a03f`, the highest 1.021.
- The speed gate, three runs, 18 workloads: 1.77, 1.78 and 1.77 on average, lowest 1.04 (`fib_recursive`). The round before read 1.73, 1.71 and 1.69.

**Memory**, exact heap peaks while compiling: 20,000 functions 57.6 → 50.2 MB, 8,000 longer ones 38.3 → 30.5, a class of 10,000 methods 19.9 → 16.8, 5,000 nested closures 14.2 → 10.8. Of 15 data workloads 13 are the same within 1 %. `objects` and `small_arrays` read 13 and 10 % more at their exact size. At seven other sizes each they are between 23 % lower and 9 % higher, mostly equal, so this is when the collector runs.

**Still slower than QuickJS-NG** (above 1 is faster): zeroed 64 kB buffers 0.18, scripts with thousands of functions 0.67, spread in a loop 0.74, `new Function` 0.75, Map add and delete 0.77, large classes 0.78, objects with many accessors 0.79, closures nested in one scope 0.80. A RegExp with a repeated group before `$` takes quadratic time in both. Compiling large scripts still takes 1.4 to 2.6 times the memory of QuickJS-NG, which makes no syntax tree.

Tried and dropped, each measured:
- Giving back the spare room of every list in the syntax tree: 6 % less memory, 4 % more instructions for small scripts.
- A cache of 256 recent names in place of 64: no gain for large scripts, 3 % slower for small ones.

**Verification**, at `0f43ab8`:
- The three censuses above, and one with a collection every 97 allocations: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,283 passed, in debug and in release. The rest of the workspace: 1,912 passed. Examples: 27 passed.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- 546 nesting cases on stacks of 512 KiB to 8 MiB: none ends the process or hangs.
- The reviewer's probes: all finish, with the four known differences from Node.
- Random programs against Node with new seeds, for arrays, switches, typed arrays, jumps and mixtures, and the older kinds. The remaining differences are V8's: `Object.isFrozen` is true for an empty array that is not extensible, and the wording of one error.
- 33,440 calls of typed array methods whose argument resizes the buffer: 116 differ from Node, for `includes(undefined, i)` and `with`. By the specification acro-ecma is right in both. The nearest Test262 case for `with` is `index-validated-against-current-length`.

**Not verified:** random programs with `using`, which the Node here does not parse. Clippy 1.100 is not installed. The whole workspace on 1.87. Windows and macOS.

**Known limits and risks:**
- **Native stack:** a host whose threads have less than about 1.25 MiB of free stack must lower `Limits::native_stack_bytes` (see `Limits::NATIVE_STACK_MARGIN`).
- **Runs over buffers:** a run helper must ask the length after the last conversion and accept an empty run that starts anywhere.
- See "Known limits" in the sections below.

**Why work stopped:** the findings are fixed, and what is left of the time and memory of compiling is the syntax tree itself.

**Next target:** the memory of compiling, for example by compiling each function when its body has been parsed and freeing its part of the tree. Invariants: Test262 stays at 54,022, early errors keep their order, and no run of `Vm::dispatch` gets slower by instruction count.

**PR and CI:** the work belongs to [pull request 19](https://github.com/acolium/acolium-dev/pull/19). Do not open another one without being told to, do not force-push, and keep `.github/workflows/` absent.

## Tenth review fixed, faster arrays, buffers and compiling — 2026-12-29

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `58e1b7d`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. F1 and F2 of the review of `b388176` are fixed and F3 (slow items) is improved. The threefold speed-up that was asked for is **not** reached: the geometric means of eight groups of workloads rise by 3 to 22 %.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `b388176`):

| Commit | Change |
|---|---|
| `b58cce3` (F1) | An error of an iterator close goes to the handler around the loop, not to a `try` inside it |
| `b8689b5` (F2) | Each step of a RegExp match costs one tick, not a quarter |
| `282bd00` | `for-of` steps over arrays and generators without leaving the instruction loop |
| `85e2c56` | A typed array element is found with one lookup |
| `1c8ab68` | Typed array elements are read through prototypes |
| `7331824` | A parenthesis whose first token cannot start a parameter is not searched for `=>` |
| `37d9a51` | The cells of a Map or Set are written directly |
| `d734927` | Arrays that are filled from the end become dense |
| `9697746`, `0412278` | One walk finds the names of a function, and functions share the implicit ones |
| `97275e7`, `a2a4dab` | Brackets are told by their byte; tokens and tree share the text of words |
| `58e1b7d` | The arena of buffers keeps up to 512 kB over a collection |

`1c8ab68` fixes a defect that no review reported: `Object.create(new Uint8Array([4]))[0]` was undefined.

**Speed**, second runs in ms, best of 3, one shared 4-core machine:

| Workload | QuickJS-NG | `b8689b5` | Now |
|---|---:|---:|---:|
| Arrays filled from the end | 3.6 | 8.8 | 2.7 |
| 1,600 zeroed buffers of 64 kB | 2.7 | 36–39 | 15 |
| `for-of` over arrays | 4.8 | 5.5 | 2.2 |
| `for-of` over generators | 5.7 | 7.1 | 5.3 |
| Script with 3,000 functions | 48 | 102 | 65 |
| `new Function`, 4,000 times | 14.3 | 30.0 | 20.5 |
| Typed arrays: bytes, floats | 45, 31 | 38, 29 | 32, 24 |
| Map: filled, churned | 138, 23 | 30, 23 | 22, 18 |
| set_only | 27 | 36 | 30 |

- Geometric means against QuickJS-NG, before and now: smem 1.36 → 1.55, more 1.34 → 1.40, more_b 1.33 → 1.36, more_c 1.26 → 1.31, ops 1.39 → 1.53, ops_b 1.29 → 1.36, perfjs 1.24 → 1.34, and a set of slow cases 0.76 → 0.93. The last commit is not in these; with it, the last set reads 1.01.
- The speed gate, three runs, 18 workloads: 1.73, 1.71 and 1.69 on average, lowest 1.06 (`fib_recursive`). The round before read 1.77, 1.72 and 1.76. Instruction counts of ten programs, recursive calls included, are 0.986 to 1.003 of the old ones, so that difference is code placement and noise.

**Memory**, exact heap peaks: script with 3,000 functions 42.4 → 25.1 MB, arrays filled from the end 5.1 → 1.2 MB. Of 15 other workloads 14 are the same within 1 %. `retained_nested_closures` reads 9,968 → 10,863 kB, but only at its exact size: with 0.5, 0.8, 1.25 or 1.5 times the closures both builds have the same peak.

**How to measure:** the same code of `Vm::dispatch` runs 15 to 20 % faster or slower depending on where the linker puts it. Comparing one build with another therefore misleads. Link the same objects at several offsets and compare medians, or compare instruction counts.

Tried and dropped, each measured:
- Aligning all functions to 64 bytes: no gain. Aligning blocks to 32: loops 7 % faster, but the program 5 % larger, and a build flag for everything.
- Waiting longer for the next collection when little was dead: 8 % faster, peaks 20 to 30 % higher.
- Rounds of callbacks inside `Vm::dispatch`, in two forms: callbacks 6 to 8 % faster, other loops 2 to 10 % slower.
- Sorting keywords by first letter: no gain.
- Keeping up to 512 kB for every arena over a collection: a little faster, but peaks up to 7 % higher. Only the arena of buffers does it.

**Still slower than QuickJS-NG** (above 1 is faster): zeroed buffers 0.18, `bigint_literal` 0.63, `new Function` 0.70, large scripts 0.73, small_arrays 0.78, `bigint_math` 0.81, `try_finally` 0.85, date_and_format 0.89, records 0.90, set_only 0.92, `object_iterator` 0.93.

**Verification**, at `58e1b7d`:
- The three censuses above.
- A census with a collection every 97 allocations, a name sweep in each and symbols traced in every second one: 54,021 of 54,022. The other file, `staging/sm/String/string-upper-lower-mapping.js`, hit the runner's limit of 10 seconds in one mode. It needs 7.5 to 10 seconds there, also with older builds, and 0.3 in a normal run. With a limit of 60 seconds it passed three times of three.
- `cargo test -p acro-ecma`: 1,246 passed, in debug and in release. The rest of the workspace: 1,912 passed. Examples: 27 passed. `parity_bench`: 188 of 188 cases.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's probes: all finish, with the four known differences from Node. 331 nesting cases on two stack sizes: none ends the process or hangs.
- Random programs against Node: 4,200 with new seeds for jumps, closes and mixtures, of which 11 results differ, and those shown differ in the wording of one error. 12,400 programs of the older kinds: the same differences as before.
- New tests: `for_of_close_errors.rs`, `typed_array_elements.rs`, `array_backward_fill.rs`, and more in `generator_loops.rs` and `arrow_head_lookahead.rs`.

**Not verified:** 1,000 random programs with `using` could not be compared, as the Node here does not parse it. Clippy 1.100 is not installed. The whole workspace on 1.87. Windows and macOS.

**Known limits and risks:**
- **RegExp:** the default budget now ends an exponential pattern after about as long as an endless loop. That is still long, so hosts should set a deadline.
- See "Known limits" in the sections below.

**Why work stopped:** the findings are fixed. What is left of compiling is spread over many small allocations of the tree, and what is left of small_arrays and records is mostly the collector.

**Next bounded target:** zeroed buffers (0.18). Each one is cleared, and eight of them start a collection. Memory that the system hands out is zero already, so large buffers could have blocks of their own instead of a place in the arena.
- Invariants: both Test262 gates green, no workload of the speed gate below 1.0, no higher heap peaks, no unsafe code in the crate, MSRV 1.87.

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand.

## Ninth review fixed, less memory for arrays — 2026-12-28

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `7bff7d9`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. F1, F2 and F3 of the review of `76e5b7b` are fixed. The reduction of memory to one third that was asked for is **not** reached: the peak falls by 5 to 16 % where arrays grow long, and hardly elsewhere.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `76e5b7b`):

| Commit | Change |
|---|---|
| `faf5451` (F1) | Chains of constructors, nested patterns and class heritages throw a RangeError or a SyntaxError instead of ending the process |
| `a686eb4` (F2) | A RegExp match has no fixed limit on its steps. The budget and the deadline of the runtime end it |
| `879b636` (F3) | `Number.prototype.toString` gives the shortest exact text in every radix |
| `a13d60e` | A long array that is last in its arena grows by a quarter instead of doubling |
| `7bff7d9` | A normal completion leaves a `finally` block after one test |

**F2 in detail:** four steps of a match count as one tick. A pattern that begins with a run of any length and has no back reference is not tried again from inside a run that failed, so `/\s+$/` is linear: 40,000 spaces before a letter take 7 ms, and Node needs 1.2 s.

**F3 in detail:** of 11,901 texts, checked with exact fractions, none reads as another Number, is longer than needed or has a nearer one of its length. In Node 4,724 of them read as another Number, so its texts are no oracle here.

**Memory:**

| Workload | Peak heap before, kB | Now | QuickJS-NG |
|---|---:|---:|---:|
| instances | 10,552 | 7,987 | 10,625 |
| objects | 13,106 | 11,287 | 15,769 |
| records | 18,768 | 16,922 | 19,605 |
| short_strings | 15,520 | 13,626 | 16,049 |
| map_only | 7,703 | 6,494 | 9,894 |
| set_only | 9,218 | 8,999 | 15,414 |
| small_arrays | 11,451 | 11,451 | 16,555 |
| json_rows | 4,443 | 4,383 | 7,378 |
| array_push_sum | 7,217 | 5,174 | 5,044 |
| closures | 14,181 | 13,946 | 21,283 |
| retained_nested_closures | 10,735 | 9,968 | 18,040 |
| live | 4,515 | 4,432 | 7,852 |
| constructor_objects | 665 | 665 | 210 |

- These are bytes requested from the allocator. Resident peaks fall less, because room that was never written takes no memory: 300,000 pushes 11.0 → 9.2 MiB, instances 12.9 → 11.6, objects 15.4 → 14.2, map_only 12.9 → 11.8. `closures` did not change (15.2 and 15.3).
- **Small programs cannot get much smaller.** An idle process has 400 kB of private memory (QuickJS-NG 356 kB). The other 5 MB of its resident size are clean pages of the program and of the C library. Start-up runs functions on 484 kB of the program's pages, and the kernel maps their neighbours too.
- Compare resident sizes only between program files of the same age. A copy of the old build that was just written reads 0.5 MiB more than the old file does.

Tried and dropped, each measured:
- Smaller steps for all arenas, and tighter trimming at collections: 4 to 8 % slower, no lower resident peak.
- First collection at 384 kB instead of 512 kB: higher peaks in five workloads.
- Collecting at a third of garbage instead of half: up to 2 MB less, but 10 % slower.

**Speed:** `try_finally` 16.8 → 13.7 ms (best of 11 runs; QuickJS-NG 12.5). The other sets did not change by more than two builds differ. Geometric means against QuickJS-NG: 1.35, 1.38 and 1.29, and 1.38 for the memory set. The speed gate, three runs, 18 workloads: 1.77, 1.72 and 1.76 on average, lowest 1.10 (`fib_recursive`).

**Still slower than QuickJS-NG:** 64 KB zeroed typed arrays 0.08, arrays filled from the end 0.41, `new Function` 0.47, small_arrays 0.72, set_only 0.77, records 0.78, getters 0.93, destructuring 0.94.
- Zeroed typed arrays: each one is filled with zeros, and about 256 kB of garbage starts a collection. Fewer collections would mean more garbage.

**Verification**, at `7bff7d9`:
- The three censuses above, and one with a collection every 97 allocations, a name sweep in each and symbols traced in every second one: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,231 passed, in debug and in release. The rest of the workspace: 1,912 passed. Examples: 27 passed. `parity_bench`: 188 of 188 cases.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's probes: all finish. `depth.py` finds no nesting below 60,000 that ends the process, on 2 or 8 MiB. 331 nesting cases on both stacks: none ends the process or hangs.
- RegExp: 20,000 random patterns that begin with a run give what Node gives. Of 24,583 results of the reviewer's generator, 4 differ, all where V8 starts a match inside a surrogate pair. Results where Node rejects the pattern (it does not know `(?i:…)`) and seven programs that did not end within 4 seconds are not compared.
- 2,000 mixed programs: 8 results differ, and those shown differ in the wording of an error. 12,400 programs of the older kinds: the same differences as in the eighth review.
- New tests: `nesting.rs`, `radix_text.rs`, and three in `regexp_matcher.rs`.

**Not verified:** Clippy 1.100 is not installed here. The whole workspace on 1.87. Windows and macOS.

**Known limits and risks:**
- **RegExp:** an exponential pattern now runs until the deadline or the budget ends it. A host without a deadline waits for the default budget of 2^32 ticks, as with an endless loop. Hosts should set a deadline. A backtracking stack over 24 MiB is still an error.
- See "Known limits" in the sections below.

**Why work stopped:** the findings are fixed, and the reductions that were found without a drawback are made. What is left of small programs is mapped program files, and what is left of large ones is mostly live data and the garbage between two collections.

**Next bounded target:** arrays filled from the end (0.41). Such an array becomes a dictionary at the first store. Keep it packed with holes while the gap is small, and measure the memory.
- Invariants: both Test262 gates green, no workload of the speed gate below 1.0, no higher private memory, no unsafe code in the crate, MSRV 1.87.

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand.

## Eighth review fixed, regular expressions and strings much faster — 2026-12-28

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `abf63c6`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. F1 and F2 of the review of `0b5ed7e` are fixed. F3 (speed) is improved. The threefold speed-up that was asked for is **not** reached over a whole set of workloads.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `0b5ed7e`):

| Commit | Change |
|---|---|
| `06347fb` | Names of bound functions share their text |
| `8b49076` (F1) | Native recursion stays inside its stack: deep data and nesting throw a RangeError instead of ending the process |
| `540a638` (F2) | `for-in` over a proxy lists inherited names too |
| `0e54a34` | RegExp matcher with a stack of its own |
| `a893339`, `f5470d8`, `abf63c6` | Generators step in the loop that runs their caller |
| `d987589` | BigInts in 64-bit limbs, without copies |
| `8680d47`, `6b9ad03` | Comparing strings without a conversion; sorted runs are recognised with one comparison |
| `bd8707a` | The bytes of a new buffer are filled once |
| `88e5ef4`, `0ea3b7c` | Spread of a plain Array is a copy; the length of typed arrays is cached |
| `ddc84dd` | Decimals are read and written without allocations |
| `7f17eb0` | Joined and cut strings are read without copying them |
| `79659d9` | Getters of a prototype are cached and run in the loop |
| `5971380` | Integers in radix 2, 4, 8, 16 and 32 are rounded once |

`5971380` fixes a defect that no review reported: `parseInt`, `Number` and literals could give the neighbour of the nearest Number when a text in such a radix had 54 bits or more.

**Speed**, warm iterations in ms, best of 4 runs, one shared 4-core machine:

| Workload | QuickJS-NG | `0b5ed7e` | Now |
|---|---:|---:|---:|
| regexp_text | 7.6 | 9.7 | 2.9 |
| regexp_callback | 8.2 | 11.4 | 3.9 |
| template_render | 10.4 | 14.1 | 4.5 |
| markdown_to_html | 4.0 | 6.1 | 2.4 |
| bigint_math | 0.40 | 0.84 | 0.41 |
| immutable_store | 33.2 | 28.8 | 17.2 |
| number_text | 25.5 | 26.5 | 16.9 |
| generators | 5.9 | 10.6 | 7.2 |
| grid_flood | 7.7 | 9.7 | 7.3 |
| try_finally | 13.4 | 18.3 | 15.6 |
| append to a string and read a unit, 32,000 times | 31.5 | 153 | 11.2 |
| `t = t.slice(1)` over 32,000 characters | 4.6 | 77 | 3.9 |
| sort of 32,000 sorted numbers with a comparison function | 12.0 | 10.7 | 5.3 |

- Geometric mean against QuickJS-NG: the 16 workloads of the sixth review 1.15 → 1.36, the 13 of the seventh 1.12 → 1.33, the 13 of the eighth 1.02 → 1.29.
- **Still slower than QuickJS-NG:** generators 0.82, try_finally 0.86, date_and_format 0.91, string_compare_sort 0.91, event_emitter 0.92, `custom_iterator` 0.96, bigint_math and class_methods 0.98. Of single operations: 64 KB zeroed typed arrays 0.07, arrays filled from the end 0.42, `new Function` 0.50, destructuring 0.94, a getter 0.96.
- **Measured slower than `0b5ed7e`:** event_emitter 16.4 → 16.9, sort_numbers 15.2 → 15.8, object_dictionary 6.4 → 6.7, typed_array_bytes 39.7 → 40.7, recursion_closures 8.5 → 8.7. Not analysed. They are within what two builds of the same code can differ by.
- This machine has two speeds: a run of any engine is sometimes 1.5 times slower. Compare best runs or instruction counts, not single medians.
- The speed gate (`parity_bench --samples 15`, three runs, 18 workloads): 1.62, 1.63 and 1.64 on average, lowest workload 1.09, 1.08 and 1.08 (`fib_recursive`). It was 1.60 to 1.63 before. Its workloads gain little, because none depends on what changed.

**Memory:** private memory of an idle process 400 → 404 kB. The resident peak reads 0.1 to 0.6 MB higher in most rows. In an idle process the difference is mapped pages of the program file, not heap. It was not split for each workload.

**Verification**, at `abf63c6`:
- The three censuses above, and one with a collection every 97 allocations, a name sweep in each and symbols traced in every second one: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,226 passed, in debug and in release. The rest of the workspace: 1,912 passed. Examples: 27 passed. `parity_bench`: 188 of 188 cases.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's probes, built against this tree: all finish, and `deep_data` ends in values or RangeErrors on 2 and 8 MiB of stack.
- 12,400 generated programs of the reviewer's kinds and 900 with promises against Node: every difference that is left is one the review attributes to V8, or V8 letting `Object.preventExtensions` succeed on a typed array whose length can change. One promise program differs in the wording of an error.
- `for-in-proxy.txt` differs from Node in line 4: a name that the object below the proxy inherits is listed here and not by V8. Listing it follows EnumerateObjectProperties.
- New tests: `native_stack.rs`, `regexp_matcher.rs`, `generator_loops.rs`, `array_fast_paths.rs`, `string_parts.rs`, `cached_getters.rs`, `exact_radix.rs`.

**Not verified:** Clippy 1.100 is not installed here. The reviews report that it rejects a deprecated call in `acro-image`, which this branch does not own. The whole workspace on 1.87. Windows and macOS.

**Known limits and risks:**
- **`Exn::Entered`** is not an error: it says that a frame was pushed for the running instruction. Only `GetNamed` may see it, and it must not go through `tri!`, which would write the caller's position into the new frame.
- **Generators in loops:** whoever resumes one must clear the accumulator. `f5470d8` forgot that, and `abf63c6` repairs it, so between the two a resumed `yield` gave a wrong value.
- **Cut strings** keep their parent, at most twice their own size. New code that reads text goes through `Heap::flat` or `Heap::unit_at`.
- **RegExp:** a match whose backtracking needs more than 24 MiB or 16 Mi steps fails.
- Tried and dropped: moving more cold instructions out of `Vm::dispatch` (globals, closures, object rest, `eval`) did not make it faster.
- See "Known limits" in the sections below.

**Why work stopped:** the findings are fixed, and the improvements that were found without a drawback are made. No single cost is left that would give a large gain everywhere. The interpreter itself runs loops and calls 1.0 to 2 times as fast as QuickJS-NG, and a multiple of that would probably need a compiler to machine code, which means unsafe code and a decision by the owner.

**Next bounded target:** arrays filled from the end (0.42). Such an array becomes a dictionary at the first store. Keep it packed with holes while the gap is small, and measure the memory.
- Invariants: both Test262 gates green, no workload of the speed gate below 1.0, no higher private memory, no unsafe code in the crate, MSRV 1.87.

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand.

## Seventh review fixed, cheaper callbacks, less memory — 2026-12-27

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `5b67c5d`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. F1 to F4 of the review of `a67778a` are fixed. Built-ins call script without a frame loop of their own for each call.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `a67778a`):

| Commit | Change |
|---|---|
| `7f433d1` (F4) | `message` of errors that the engine throws is not enumerable |
| `e7d70cb` (F1) | Deleting a dictionary property does not move the others |
| `8c71ebc` (F2) | Names, patterns and shapes are freed below any native caller |
| `7ac4496`, `803bf38`, `42da48f` | Loops of built-ins over callbacks stay in the interpreter |
| `d77630c` | Numbers as text without the exact expansion |
| `b3500c9` | `unshift` and `splice` move elements in one block |
| `37624e7` | Template literals are joined at once |
| `32785f7` | BigInts of up to 48 bits are held in the value |
| `711bbf7` | Keys found far down a shape are remembered |
| `3c7c6d5`, `494bba7` | Sorting text without copies, by its first 8 bytes |
| `1116eb7` | Text of up to 22 Latin-1 bytes is in the string record |
| `ca2787a` | JSON is read and written at the width of its text |
| `ef7c9d1` | String methods do not copy the receiver |
| `2b279e2` | Maps and sets give back deleted entries |
| `5d48256` | The reaction of an `await` names the body itself |
| `5b67c5d` | Arrays of the promise functions have their exact size |

`2b279e2` fixes a defect that no review reported: a map or set with entries added and deleted all the time grew without bound, and each `clear` cost as much as all entries it ever had. A program of such changes that ran for more than 120 s takes 0.32 s.

**Speed**, warm iterations in ms, median of 5 runs, one shared 4-core machine:

| Workload | QuickJS-NG | `a67778a` | Now |
|---|---:|---:|---:|
| `forEach` | 5.5 | 8.0 | 6.2 |
| `map` | 4.2 | 4.6 | 2.7 |
| `filter` | 3.1 | 4.7 | 2.9 |
| `reduce` | 2.5 | 3.0 | 1.9 |
| `sort` of numbers with a comparison function | 4.2 | 4.9 | 3.8 |
| array_methods | 10.6 | 14.6 | 9.3 |
| reduce_filter_chain | 17.3 | 14.0 | 10.6 |
| string_compare_sort | 10.1 | 15.6 | 12.0 |
| object_dictionary | 6.1 | 21.8 | 5.4 |
| number_text | 19.9 | 45.1 | 20.9 |
| string_build | 25.5 | 33.2 | 11.7 |
| json_round_trip | 61.0 | 49.6 | 33.1 |
| bigint_math | 0.34 | 0.97 | 0.71 |
| grid_flood | 5.9 | 9.9 | 7.2 |

- Geometric mean against QuickJS-NG: the 16 workloads of the sixth review 0.98 → 1.15, the 13 of the seventh 0.82 → 1.11, nine memory-heavy ones 1.10 → 1.35.
- **Still slower than QuickJS-NG by more than a tenth:** bigint_math 0.49, generators 0.53, regexp_text 0.70, `regexp_callback` 0.72, `try_finally` 0.72, small arrays 0.72, building a set of strings 0.73, records 0.80, grid_flood 0.82, string sort with a comparison function 0.84, `forEach` 0.89, `custom_iterator` 0.89. In single measurements also `new Function` (about 0.5) and large zeroed typed arrays (83 against 6 ms for 3,000 of 64 KB).
- **Measured slower than `a67778a`:** generators 7.5 → 8.2, linked_list 9.3 → 10.1, recursion_closures 6.3 → 7.1, objects 13.9 → 14.9, `custom_iterator` 5.4 → 5.7, small_arrays 18.5 → 19.3. Other runs had generators and recursion_closures equal. linked_list was compared with the build of `ef7c9d1` and executes the same instructions, so there it is the placement of code. The others were not analysed.
- The speed gate (`parity_bench --samples 15`, three runs, 18 workloads): 1.60, 1.63 and 1.62 on average, lowest workload 1.07, 1.07 and 1.09 (`string_characters` twice, `fib_recursive`).

**Memory**, peak resident MB:

| Workload | QuickJS-NG | `a67778a` | Now |
|---|---:|---:|---:|
| 100,000 strings in a Set | 18.5 | 20.7 | 13.0 |
| 200,000 short strings | 19.0 | 24.4 | 16.0 |
| Map of 50,000 records | 22.6 | 26.6 | 19.8 |
| class instances | 13.9 | 15.4 | 12.9 |
| rows of JSON | 10.9 | 11.1 | 9.1 |
| json_round_trip | 8.9 | 12.4 | 9.1 |
| small arrays | 19.5 | 14.4 | 14.0 |
| sorted strings | 5.9 | 8.2 | 7.3 |
| 50,000 pending async calls | not measured | 97.4 | 61.6 |

- Private memory of an idle process: 424 → 400 kB. WeakMaps and WeakSets with keys that come and go: highest charge 1.4–2.1 → 0.6 MB.
- **Not lower:** the older 14 workloads are the same within 0.3 MB. The allocated peak (Massif) of `closures` is 13.56 → 14.52 MB and of `retained_nested_closures` 10.85 → 10.99 MB, although their resident memory is not higher: the arenas double at other moments. `objects` 14.8 → 15.2 and `map_only` 12.5 → 12.8 MB resident. Small workloads read 0.1–0.4 MB higher in some rows, and lower in others. That is the mapped program file, not heap.
- QuickJS-NG still needs less for small programs (3.7 against about 5.5 MB) and for sorted strings.

**Verification**, all at `5b67c5d`:
- The three censuses above, and one with a collection every 97 allocations, a name sweep in each and symbols traced in every second one: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,202 passed. The same in release: 1,202 passed. The rest of the workspace: 1,912 passed. Examples: 27 passed. `parity_bench`: 188 of 188 cases.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's probes, built against this tree: all finish. 7,600 of the reviewer's kinds of generated programs and 1,800 new ones against Node 22: the heap programs have no difference, the F4 differences are gone, and every one that is left is of a kind the review attributes to V8.
- Own comparisons with Node (sorting, comparing, JSON, string methods, BigInt, maps that change while they are iterated): no difference.
- New tests: `sort_text.rs`, `collection_churn.rs` and those in the commits.

**Not verified:** Clippy 1.100 is not installed here. The review reports that it rejects a deprecated call in `acro-image`, which this branch does not own. The whole workspace on 1.87. Windows and macOS. The four-engine benchmark of the performance study.

**Known limits and risks:**
- **Callback rounds:** state of a built-in between two rounds is in roots, never in Rust locals. A new built-in that uses `Vm::call_rounds` must keep that, and pass property keys that it holds to `Vm::root_keys`.
- **Small BigInts:** each number has one form. Code that makes a BigInt must go through the constructor that chooses it, or equal values compare unequal.
- **Maps and sets:** code that holds an index into the entries across a call into script must follow the replaced array (`forward`).
- `t = t.slice(1)` in a loop still copies the text each time.
- See "Known limits" in the sections below.

**Why work stopped:** the findings are fixed and the requested work is done. What is left is slower for reasons that need larger changes.

**Next bounded target:** generators (0.53 of QuickJS-NG). Resuming one copies its saved registers back to the stack (`generator.rs`). Measure what share of the time that is before changing it.
- Invariants: both Test262 gates green, no workload of the speed gate below 1.0, no higher private memory or resident peak, no unsafe code in the crate, MSRV 1.87.

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand.

## Sixth review fixed, common operations faster — 2026-12-26

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `9e0f197`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. F1, F2 and F4 of the review of `4a1f50d` are fixed. F3 (common operations slower than in QuickJS-NG) is mostly closed; what is left is listed below.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `4a1f50d`):

| Commit | Change |
|---|---|
| `8c05751` (F4) | Number text: ties between two shortest candidates |
| `8d94d90` (F2) | Property names with an unpaired surrogate keep it |
| `1329d1c` (F1) | Garbage of script that native code called is collected while the native code still runs |
| `a50835b` (F1) | An allocation that does not fit collects and tries again |
| `9a63483` (F3) | Built-in iterators and generators step without a result object. It also fixes a bug: the `next` of one kind of built-in iterator accepted another kind |
| `c1a3676` (F3) | Strings, `for-in` keys and typed arrays are read without copies |
| `fcd8efa` | Literals keep their shapes. BigInt limbs are packed |
| `4f84e48` | RegExp matches and `join` do not copy the text |
| `cf5165b` | Arrays are iterated, filled and mapped through their elements |
| `d7a6dff` | Five of the new workloads are in the speed gate, which now has 18 |
| `9e0f197` | A call does less work: no receiver conversion if `this` is not read, and the new frame is not read back |

**Speed**, warm iterations in ms, median of 5 runs, one shared 4-core machine:

| Workload | QuickJS-NG | `4a1f50d` | Now | Factor to before |
|---|---:|---:|---:|---:|
| `for (k in o)` | 11.2 | 52.2 | 7.2 | 7.3 |
| `for (x of array)` | 3.5 | 31.2 | 5.7 | 5.5 |
| `charCodeAt` | 9.8 | 31.7 | 8.4 | 3.8 |
| char_scan | 14.1 | 53.0 | 14.5 | 3.7 |
| generators | 4.5 | 25.8 | 7.9 | 3.3 |
| typed_array_floats | 25.5 | 54.7 | 23.0 | 2.4 |
| destructure_spread | 54.6 | 90.2 | 41.0 | 2.2 |
| typed_array_bytes | 36.2 | 64.3 | 30.2 | 2.1 |
| bigint_math | 0.29 | 1.71 | 0.81 | 2.1 |
| object_keys | 7.1 | 15.5 | 7.8 | 2.0 |
| map_set | 50.6 | 103.8 | 54.2 | 1.9 |
| regexp_text | 5.6 | 14.4 | 7.7 | 1.9 |
| array_methods | 9.3 | 19.4 | 14.4 | 1.3 |
| json_round_trip | 54.5 | 57.7 | 46.5 | 1.2 |
| string_methods | 5.6 | 8.5 | 7.0 | 1.2 |
| matrix | 14.4 | 9.8 | 8.8 | 1.1 |
| sort_numbers | 13.1 | 19.0 | 18.1 | 1.05 |
| exceptions | 12.7 | 3.4 | 3.2 | 1.04 |
| class_methods | 25.4 | 25.3 | 25.6 | 0.99 |

- Geometric mean against QuickJS-NG: the review's 16 workloads 0.57 → 0.97, its single operations 0.79 → 1.35.
- **Still slower than QuickJS-NG by more than a tenth:** bigint_math 0.36, generators 0.58, `for (x of array)` 0.62, array_methods 0.65, sort_numbers 0.72, regexp_text 0.73, `forEach` 0.76, string_methods 0.80.
- The speed gate (`parity_bench --samples 15`, three runs, 18 workloads): 1.57 on average each time, lowest workload `fib_recursive` with 1.10, 1.11 and 1.11. Before `9e0f197` that workload was at 0.98–0.99 in three runs, although it executed no more instructions than at `4a1f50d`: a change anywhere in the dispatch loop can move it by 3%. The average cannot be compared with the 1.64 of the fifth review, because the workloads differ.
- The older 14 workloads: sum 225.9 → 221.4 ms. `fib_recursive` 6.3 → 5.7 and `live` 10.9 → 6.4 are faster. `regexp_churn` (0.66 → 0.68), `regexp_copy_churn` and `property_access` measured 2–4% slower, which is within the noise of this machine but not shown to be noise.

**Memory:**
- Private memory of an idle process: 440 → 420 kB. The allocated peak by Massif: `closures` 14.39 → 13.56 MB, `retained_nested_closures` 11.46 → 10.85 MB, `array_push_sum` and `constructor_objects` the same.
- **Not lower:** resident memory of the older workloads is 0.1–0.7 MB higher, already when idle. It is not heap. These are mapped pages of the program file, whose number depends on how the kernel cached the file: two copies of the *same* old program differed by 0.35 MB. The program itself is about 57 kB larger.
- A global or sticky RegExp keeps the code units of its last subject until the next collection. That is up to twice the string's size, for one string, and it is not charged to the heap limit.

**Verification**, all at `9e0f197` unless stated:
- The three censuses above, and one with a collection every 97 allocations, a name sweep in each and symbols traced in every second one: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,169 passed. The same in release (LTO off, 16 codegen units): 1,169 passed.
- `cargo test --workspace --exclude acro-ecma`: 1,912 passed. `cargo test --workspace --examples`: 27 passed.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's checks: `big_alloc` finishes every round that it did not at `4a1f50d`; surrogates and number text have no difference from Node. 7,600 generated programs and 10,000 arrow lines against Node 22: 6 differ, the same count per seed as in the review, which attributes them to V8.
- 30 MB of garbage made under each of about 80 kinds of caller (callbacks, getters, iterators, generators, jobs and others) with a heap of 16 MiB: all finish.
- New tests: `built_in_iterators.rs`, `direct_access.rs` and those of the F1, F2 and F4 commits.

**Not verified:** Clippy 1.100 (not installed). The whole workspace on 1.87. Windows and macOS. The four-engine benchmark. The reviewer's own forced-collection build (ours is a similar patch).

**Known limits and risks:**
- A large allocation in the arguments of another call can still fail once although old data could go: the unfilled receiver slot of the outer call keeps it. The next attempt works.
- **Native code and collection:** a value that native code holds is valid across a call into script only if it existed at that call (it is then held in place) or is a root (`Vm::with_roots`). `Vm::call_unheld` holds nothing, so after it only the roots are valid.
- `default_packed_array` and `try_store_plain` rely on the shapes of `Array.prototype` and `Object.prototype` having no index names. Code that adds a way to change a prototype must keep that check true.
- See "Known limits" in the sections below: held values of a FinalizationRegistry, default locale and time zone, word segmentation without dictionaries.

**Why work stopped:** the findings are fixed. What is left of F3 needs larger changes: calls from native code into script (`forEach`, `sort`, array methods), which now run a frame loop per call, and arithmetic on small BigInts without an allocation.

**Next bounded target:** one of these two, measured with the workloads above.
- Invariants: both Test262 gates green, no workload of the speed gate below 1.0, no higher private memory or allocated peak, no unsafe code in the crate, MSRV 1.87.

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand.

## Fifth review fixed, less memory — 2026-12-26

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `5a63610`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. All six findings of the review of `04401fa` are fixed.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `04401fa`):

| Commit | Change |
|---|---|
| `4323776` (F1) | A script's text belongs to its code, so it is charged once and released with it |
| `d341025` (F3) | The `length` descriptor of an array with gaps |
| `520f7fa` (F6) | `NaN` and `Infinity` after a dot are invalid typed array indices |
| `cce6f0d` | A function's `prototype` exists before a cached add. Found while fixing F6 |
| `9ffbe66` (F2, F5) | Names are freed when other data needs the memory. Weakly held symbols are collected. Symbols are charged in full, and cost 9 bytes instead of about 70 |
| `d05e30d` | Tables of text without pointers |
| `d5a62cd` | Eight bytes of a buffer in a word instead of four |
| `0ce155d`, `72d4642` (F4) | `'text' + integer` without a string of the integer. Fewer allocations for a new regular expression |
| `5a63610` | The collection trigger and marking are as cheap as before `9ffbe66`, nearly |

**Memory**, `04401fa` → now:

| What | Before | Now |
|---|---:|---:|
| Private memory of an idle process | 688 kB | 444 kB |
| Size of the benchmark program | 10.1 MB | 9.6 MB |
| `new Uint8Array(16 MiB)` and a copy, peak resident | 71 MiB | 38 MiB |
| 100,000 live symbols, charged | 10.7 MB | 2.6 MB |
| 80,000 distinct names dropped, left after two collections | 11.0 MB | 0.2 MB |

- Peak resident memory of all 14 review workloads is lower, by 0.1–0.3 MiB. That is mostly the idle part.
- **Not lower:** the bytes that the arenas *reserve* at the peak, measured with Massif. `closures` 13.56 → 14.39 MB, `retained_nested_closures` 10.56 → 11.46 MB, the other two measured the same. The arenas double at other sizes. The extra part is never written, so it is not resident.
- A started realm uses about 180 kB of heap. What remains of an idle process is program and libc pages, which processes share.
- Tried and not kept: a mark stack that grows as needed. It reserved 8–9% less at the peak, resident memory was the same, and collections were 4% slower. Packed mark bits were measured slower earlier (see `MarkBits`).

**Speed:**
- `regexp_churn` 0.90 → 0.69 ms, `regexp_copy_churn` 5.6 → 4.8, `regexp_flag_override_churn` 4.5 → 3.8 (warm, median of 9 runs). The 16 MiB buffer workload takes about a quarter less time.
- `closures` executes 1.4% more instructions than at `04401fa`: the collector has one more arena. Its time was 2–3% longer, within the noise of this machine. This is the one known cost.
- Against QuickJS-NG (`parity_bench --samples 15`, three runs): geometric mean 1.65, 1.64 and 1.63 over the 13 workloads. The lowest workload is `fib_recursive` with 1.02, 1.02 and 1.14, then `regexp_churn` with 1.30, 1.29 and 1.25. No workload is below 1.0, but the margin of `fib_recursive` is no larger than the noise. Three runs at `72d4642` gave it 1.02, 1.03 and 1.00.

**Verification**, all at `5a63610` unless stated:
- The three censuses above, and one with a collection every 97 allocations, a name sweep in each and symbols traced in every second one: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,139 passed. The same in release (LTO off, 16 codegen units): 1,139 passed.
- `cargo test --workspace --exclude acro-ecma`: 1,912 passed. `cargo test --workspace --examples`: 27 passed.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's checks: dead names, weak symbols, source charge, retained names; array lengths and typed array names at `72d4642`. 6,000 generated cache programs and 600 heap programs against Node 22: 7 differ. In six, V8 throws a ReferenceError that the specification does not ask for, as the review says. In one (`cache1/0415`), Node 22 seals a typed array with elements, which the specification and Test262 refuse; `04401fa` gave the same result as now.
- The changed generators (Unicode, CLDR, locale data, time zones) reproduce the files that are checked in, at `72d4642`.

**Not verified:** Clippy 1.100 (not installed). The whole workspace on 1.87. Windows and macOS. The four-engine benchmark. The reviewer's own forced-collection build (ours is a similar patch).

**Known limits and risks:**
- A FinalizationRegistry keeps the held value of a dead target until the host runs the cleanup task. A loop that registers and never lets it run fills the heap, by design.
- The spare room of the name tables is measured once per collection, so the next collection can come later by less than that room.
- Native code that keeps a name across a safepoint must keep it reachable from the roots. Native code that enters another realm and runs script must use `Vm::in_realm`.
- See "Known limits" in the sections below: default locale and time zone, word segmentation without dictionaries.

**Why work stopped:** the findings are fixed, and the measured candidates for less memory are used or ruled out.

**Next bounded target:** a margin for `fib_recursive` against QuickJS-NG (calls and returns), and a release policy that names the machine, the compiler and the number of runs, as F4 suggests. Whether to go further in speed with a compiling tier is still the owner's decision (see the section below).
- Invariants: both Test262 gates green, the resident peaks above not exceeded, no unsafe code in the crate, MSRV 1.87.

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand.

## Fourth review fixed, faster interpreter — 2026-12-26

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `5130062`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. The findings F1, F2, F3, F5 and F6 of the review of `aa3c83d` are fixed. F4 (speed) is improved but not finished: the sum of the benchmark times fell to two thirds, where the owner asked for one third.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `aa3c83d`):

| Commit | Change |
|---|---|
| `1b6e18a` (F1) | A function's `prototype` is created before own keys, freezing or a proxy can miss it |
| `f341fd1` (F2) | A literal after `await`, `yield` and an arrow's block body in arrow lookahead |
| `0a55260` (F6) | `containing` remembers segment boundaries for descending positions |
| `e9506a4` (F3) | Names, symbols and shapes that nothing uses are freed |
| `5df3f25` (F5) | Modules are freed with their realm |
| `bb6ba25`, `88e7352`, `e496eb2` | Interpreter: cheaper `%`, operands decoded in place, instructions with a small constant |
| `5199f3d` | Inline caches belong to `Code`. Global names and adds through ordinary prototypes are cached |
| `09b89b6`, `1c3948f` | Plain functions are constructed directly. A call's frame is written where it stays |
| `f625497`, `c2d28eb` | Fewer checks for arrays and environments. `a[i] += v` keeps the index a number |
| `7bd6447` | A collection stops after marking if at most an eighth of the heap is dead and only the heap size asked for it |
| `6ee8637`, `334a4bf`, `30e67a1` | String joins and global loads |
| `5130062` (rest of F3) | Creating a symbol or name counts as an allocation. A loop of only `Symbol()` ran out of memory before |

**Speed** against `bcedd28` (review workloads, one shared 4-core machine, median of 9 runs, warm iterations):

| Workload | Before, ms | Now, ms | Factor |
|---|---:|---:|---:|
| fib_recursive | 13.8 | 7.0 | 1.98 |
| live | 23.0 | 12.3 | 1.87 |
| polymorphic_named_reads | 32.4 | 17.6 | 1.85 |
| constructor_objects | 82.3 | 46.1 | 1.78 |
| closures | 26.6 | 17.0 | 1.57 |
| loop_arithmetic | 79.7 | 51.2 | 1.56 |
| array_push_sum | 22.8 | 16.1 | 1.42 |
| property_access | 44.2 | 33.4 | 1.32 |
| retained_nested_closures | 26.7 | 23.1 | 1.16 |
| regexp_copy_churn | 6.23 | 5.61 | 1.11 |
| regexp_flag_override_churn | 4.79 | 4.46 | 1.07 |
| string_build | 0.99 | 0.95 | 1.04 |
| closure_one_shot | 7.55 | 8.00 | 0.94 |
| regexp_churn | 0.90 | 0.99 | 0.91 |

- Geometric mean 1.35. Sum of the times 372 → 244 ms (1.53). Single results move by 10–20% between runs. An earlier run of the same comparison, at `6ee8637`, had the last two at 1.14 and 1.04, so neither a gain nor a loss is shown for them.
- `a[i] += v` on an array: 52 → 11 ms in a loop written for it. This is the only measured case above 3.
- Against QuickJS-NG (`parity_bench --samples 15`, three runs): geometric mean 1.57–1.59, was 1.13 in the review. The switching gate also wants no workload below 1.0. `fib_recursive` was 0.93–0.95 in these runs and 0.97–1.03 in earlier builds that differ only elsewhere, and `regexp_churn` 0.99–1.02. **That gate is not met.**
- `scripts/acro-ecma-pgo.sh` (needs the rustup component `llvm-tools-preview`) took another 11% off the total at `c2d28eb`. It is opt-in, and the numbers above do not use it.

**Memory:** peak of allocated bytes, measured with Massif, `aa3c83d` → `5130062`: `closures` 12.67 → 13.56 MB (+7%), `retained_nested_closures` 11.64 → 10.56 MB (−9%), `array_push_sum` and `constructor_objects` the same. The rise comes from `7bd6447`: the arenas then double at other sizes. Its commit message says that the peak is the same, which is true of the live heap at a collection but not of the allocated capacity. Limits of 1/16, 1/32 and 1/64 were tried; the peaks do not follow the limit, and 1/8 had the lowest sum. Idle private memory did not change (measured at `6ee8637`).

**Verification**, all at `5130062` unless stated:
- The three censuses above, and one with a collection every 97 allocations and a name sweep in each: 54,022 of 54,022.
- `cargo test -p acro-ecma`: 1,117 passed. The same in release (LTO off, 16 codegen units): 1,117 passed.
- `cargo test --workspace --exclude acro-ecma`: 1,912 passed. `cargo test --workspace --examples`: 27 passed.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's checks: function prototypes, loops of new names and symbols (2,000,000 each, default heap limit), memory kept after repeated actions (bounded), runner fixtures (right verdicts), and segment times (linear; at `334a4bf`).

**Not verified:** Clippy 1.100 (not installed). The whole workspace on 1.87. Windows and macOS. The four-engine benchmark. The Unicode regeneration check (no generated data changed). The reviewer's generated arrow expressions at the tip.

**Known limits and risks:**
- Native code that keeps a name across a safepoint must keep it reachable from the roots. Names of code that is compiled but not yet registered are held by `compiled_names`.
- Native code that enters another realm and runs script must use `Vm::in_realm`.
- See "Known limits" in the sections below: default locale and time zone, word segmentation without dictionaries.

**Why work stopped:** the findings are fixed, and the remaining cost of the interpreter is spread out: about 14 machine instructions to dispatch each bytecode, plus bounds checks and register reloads. No single change of the kind made here is left that would give a large factor.

**Next bounded target:** a decision by the owner on how to go beyond this. Three times the speed of `bcedd28` needs a compiling tier, and `#![forbid(unsafe_code)]` rules out generating machine code inside this crate. Independent of that decision:
- Get `fib_recursive` and `regexp_churn` above 1.0 against QuickJS-NG in every run: calls and returns, and the number of small allocations for each regular expression.
- Invariants: both Test262 gates green, the peaks above not exceeded, no unsafe code in the crate, MSRV 1.87.

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand.

## Third review fixed, memory use reduced — 2026-12-26

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `bcedd28`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. Every finding of the review of `dad51f0` (D1–D6, N10) is fixed. The two workloads that used most memory now peak at about a third.

| Corpus | Files | acro-ecma pass | Fail |
|---|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 |
| Historical baseline | 53,616 | 53,606 | 10 |

The failures of the two old corpora are the ones the ledger document lists: upstream has since reversed those tests. Do not "fix" them.

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `dad51f0`):

| Commit | Change |
|---|---|
| `466ad76` | The collector compacts each arena in place instead of copying it |
| `0957b1b` | Environments are 16-byte records in an arena of their own |
| `5388313` | Closures of the same code share their `length` and `name` cells |
| `57bc691` | The object record is 36 bytes (was 48) |
| `71df77d` | Handles are forwarded by bitmap ranks instead of tables |
| `c9ab218` | A collection starts when garbage reaches half the live size |
| `aaa2b22` | A program that does not compile leaves no names behind |
| `fce4f0b` | ArrayBuffer bytes are packed: 2 bytes of heap per byte (was 8). They are no longer visible as indexed properties |
| `99ca97e` (D1) | A host global that the realm refuses is an error |
| `e1696f7` (D2) | Pending module evaluations have a type of their own, `ModuleEvaluation` |
| `57e82ce` (D3) | A slash after a control head starts a regular expression in arrow lookahead |
| `03eeb67` (D6) | `Segments.prototype.containing` reuses the segment found last |
| `73c860b` (D5), `78a483a` (D4) | Runner: async modules must settle; quoted and indented metadata keys |
| `bcedd28` (N10) | Realms are freed when nothing alive belongs to them |

**Memory and speed** (review workloads, release build, median of 5 runs on this machine):

| Workload | Peak before, MiB | Peak now, MiB | Total before, ms | Total now, ms |
|---|---:|---:|---:|---:|
| closures | 50.1 | 14.8 (30%) | 293 | 206 |
| retained_nested_closures | 41.3 | 13.4 (32%) | 283 | 205 |
| array_push_sum | 15.7 | 10.9 (69%) | 165 | 169 |
| live | 13.9 | 9.4 (68%) | 26.5 | 25.2 |
| The other ten | 5.4–6.4 | 5.3–6.2 | | |

- A process that has only started the runtime uses 4.7 MiB, so the other ten workloads cannot reach a third.
- `new Uint8Array(10485760)`: 136 MiB before, 26 MiB now.
- 100 discarded realms: 40 KB of spare arena, no live objects. Before, 7.8 MB.
- `constructor_objects` executes 1.1% more instructions than before; its total was 0–4% longer in two runs, which is about the noise. This is the one known cost.
- Tried and not kept: growing a long array at the end of its arena by a quarter instead of doubling it. `array_push_sum` peaked 1.3 MiB lower, but `closures` 0.9 MiB higher.

**Verification**, all at `bcedd28` unless stated:
- The three censuses above.
- `cargo test -p acro-ecma`: 1,089 passed.
- `cargo test --release -p acro-ecma` (LTO off, 16 codegen units): 1,089 passed.
- `cargo test --workspace --exclude acro-ecma`: 1,912 passed. `cargo test --workspace --examples`: 27 passed.
- Clippy for the workspace with `-D warnings`, formatting, `scripts/assert-no-ci.sh`, `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The reviewer's runner fixtures all have the right verdict, and the reviewer's realm measurement is flat.
- 2,040 generated arrow heads agree with Node (196 differed before). The metadata reader agrees with PyYAML on all files of both pins.

**Not verified:** Clippy 1.100 (not installed). The whole workspace on 1.87. Windows and macOS. The four-engine benchmark on this tip. The Unicode regeneration check was not repeated, because no generated data changed.

**Known limits and risks:**
- Native code that enters another realm and runs script must use `Vm::in_realm`. With a bare `enter_realm` the caller's realm could be freed meanwhile. The remaining bare uses run no script or are inside `in_realm`.
- Realms that loaded a module were never freed. Fixed in `5df3f25`.
- The intermediate commits `466ad76`..`c9ab218` probably fail one test, `compile_time_names_are_charged…`, which passed before only by luck of the layout. `aaa2b22` fixes its cause.
- `await` or `yield` before a slash, inside a function within an arrow head, was read as an identifier. Fixed in `f341fd1`.
- `containing` called with descending positions in one long line rescanned from the start of the line. Fixed in `0a55260`.
- See "Known limits" in the sections below: default locale and time zone, word segmentation without dictionaries.

**Why work stopped:** the review and the memory target are done, as far as the process floor allows.

**Next bounded target:** the 4.7 MiB that an idle runtime uses.
- First measure how it divides between the binary's pages, the allocator, and the heap of the first realm. Change nothing before that.
- Invariants: no slower start, no slower first use of a built-in, both Test262 gates green.
- After that: let the host set the default locale and the system time zone (described in the sections below).

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand. MSRV 1.87.

## Test262 complete at the corrected pin, second review fixed — 2026-12-23

**State:** acro-ecma passes all 54,022 files of Test262 `1ad4043d` at `5bb0a2e`, with 0 skipped, 0 parity gaps (files and modes) and 0 baseline regressions. This is the new pin.

| Corpus | Files | acro-ecma pass | Fail | Skip | Oracle pass | File gap | Mode gap |
|---|---:|---:|---:|---:|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 | 0 | 44,771 | 0 | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 | 0 | 44,486 | 9 | 18 |
| Historical baseline | 53,616 | 53,606 | 10 | 0 | 44,487 | 10 | 19 |

- The corrected baseline (`d53ebc8b` with only the corrected Annex B file) passed 53,616 of 53,616 at `88e8334`. At `5bb0a2e` it fails nine files whose assertions upstream has since reversed or removed (`DataView` lengths, `\A` in unicode RegExps). The historical baseline also fails the old Annex B file. They are listed in the ledger document; do not "fix" them.
- Digests, commands and the order of evidence (specification first, frozen QuickJS-NG last) are in `docs/evidence/test262-acro-ledger.md`.

**Commits** (fast-forward on `acro-ecma/engine-2026-11`, after `302b1f1`):

| Commit | Change |
|---|---|
| `fcd6ed8` | Annex B: only a parameter named `arguments` stops a block function from binding that name |
| `4e60884`, `2076fcd`, `1c628e8`, `65fff27`, `2ba53cd` | The 28 files that failed at the new pin: arrow heads with templates, unicode-mode RegExp, iterator and DataView access, `PlainMonthDay` years, numbering systems |
| `6849318` (N01), `22252d0` (N09), `9fe30c1` (N05), `989e94f` (N03), `b2c23d5` (N04) | Review: restricted getter, segmenter deadline, list elements with lone surrogates, plural ranges, one `Intl` per realm |
| `143238a` (N02) | Review: `.gitattributes` keeps the CLDR data LF |
| `4004d11` (N06), `34458c8` (N07, N08) | Review: pending modules, exact metadata and message handling in the runner |
| `88e8334` (N10, in part) | Review: Temporal is built only when defined; a realm costs 78 KB instead of 110 KB |
| `d3ec91f` | The new pin; the gate scripts refuse a modified checkout |
| `a54273b` | The segmentation table is part of the regeneration check |
| `5bb0a2e` | Integers are converted to strings directly |

**Design note:** the Annex B fix does not add a separate "assign to the existing arguments binding" case. A block function `arguments` behaves like `var arguments`, which also covers parameter expressions with closures and arrow functions. 26 such cases match Node (`tests/annex_b_arguments.rs`).

**Verification:**
- The three censuses above, at `5bb0a2e`, with the corrected runner. The nine failing files were compared between both pins.
- The steps of `sh scripts/check-local.sh`, run one by one: no CI configuration, formatting, `cargo test --workspace` (2,976 passed), `cargo test --workspace --examples` (25 passed), Clippy for the workspace with `-D warnings`. All exit 0. `cargo check` was not run separately, because Clippy checks the same targets.
- `cargo test --release -p acro-ecma` with LTO off and 16 codegen units (otherwise each of about 150 test binaries is linked with LTO): 1,064 passed. The censuses used the normal release profile.
- `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- The metadata reader of the runner against PyYAML, all files of both pins: no difference.
- The reviewer's fixtures for the runner: every one has the right verdict.
- `scripts/acro-ecma-unicode-regen-check.sh` with the Unicode 17 package: every table reproduces.

**Benchmark of `302b1f1` supplied by the user** (four engines, 13 workloads). It named two workloads to profile:
- Dynamic RegExp construction: a sixth of the instructions converted small integers to strings. Fixed in `5bb0a2e`: 1.16 to 0.92 ms per 1,000. The rest is spread over many small allocations.
- 100,000 closures (peak 50 MB, QuickJS-NG 23 MB): not changed. Objects are already 48 bytes, so by estimate (not measured) the live data is about 10 MB, and the rest is garbage kept until the next collection and the copy that a collection makes. Less memory would mean more frequent collections or another arena layout, so it needs a measured decision.
- Its Annex B probe now returns 125000, as Node does.

**Not verified:** Clippy 1.100 (not installed). The whole workspace on 1.87. A run on Windows or macOS. The four-engine benchmark on this tip.

**Known limits:**
- Realms were never freed. Since fixed, see the section above.
- See "Known limits" in the next section: default locale and time zone, word segmentation without dictionaries.

**Why work stopped:** the target is reached: both Test262 gates and the review findings, except for freeing realms.

**Next bounded target:** free realms that nothing can reach.
- Realm ids are held by the kinds `Native`, `Wrapped`, `RegExp` and `ShadowRealm`, by `Code::realm`, by keys of the module map, and by callers on the native stack (`call_native_in_realm`, `run_entry`).
- Invariants: a realm id is never reused while anything holds it; a collection inside a nested realm entry keeps every realm on the native stack; exported wrappers and host handles keep their realm alive; both Test262 gates stay green.
- After that: let the host set the default locale and the system time zone (described in the next section).

**Constraints:** no new pull request, no `.github/workflows/`, no force-push. Generated files are never edited by hand. MSRV 1.87.

## Calendars, time zones and the whole Intl object: Test262 complete — 2026-12-22

**State:** acro-ecma passes 53,614 of the 53,616 files of Test262 at `9587ff4`. No file that QuickJS-NG passes fails here (file and mode parity gap 0), with 0 baseline regressions.

**Superseded:** this section said that two `staging/sm` tests about a block function named `arguments` cannot pass. They are right; the Annex B test that contradicted them was wrong, and upstream corrected it. See the section above.

**Corrections to the sections below:**
- About 30 `staging/sm` failures were called SpiderMonkey-only. That was wrong: all but the two files above were bugs of this engine, fixed in `1b53a62`..`a16b2db`.
- CLDR data and tzdata were called a blocker that needs a product decision. The data is now bundled: it is public domain (IANA) or under the Unicode License V3 that is already in `LICENSES`, and both globals stay opt-in. Size and update policy are described below, for the owner to overrule.

**Commits (fast-forward on `acro-ecma/engine-2026-11`, after `6da87a0`):**
- `1b53a62`..`a16b2db`: 14 fixes found by `staging/sm` (completion values, `new` callees, optional chains, class heads, dynamic functions, typed array copies, date strings, `caller` and `arguments`, and others).
- `f918f02`, `606d1b1`: every non-ISO calendar of Temporal.
- `77d8556`: IANA time zones.
- `ed159fc`: `Intl` with `Intl.Locale`. `6d6b6ed`: NumberFormat, PluralRules. `c7ea5e3`: ListFormat, RelativeTimeFormat, DurationFormat. `126866c`: DisplayNames. `4bc96cc`: Segmenter. `9852eec`: Collator. `c485c07`: `toLocale` methods of strings and numbers.
- `9587ff4`: DateTimeFormat, and the `toLocale` methods of Date and Temporal.

**Verification run at `9587ff4`** (the gate and the 1.87 check ran on the same code before the commit; only a docstring in `scripts/generate-time-zones.py` changed after):
- `sh scripts/check-local.sh`: exit 0. `cargo +1.87.0 check -p acro-ecma --all-targets`: exit 0.
- Full census: `test262 --subset test --check docs/evidence/test262-acro-pass.txt --check-scope subset --require-parity`: exit 0 (before this work: 50,300 passes).
- DateTimeFormat was compared with Node 22 (ICU 78, also CLDR 48):

| Compared | Lines | Different |
|---|---|---|
| Time zone names, 30 locales, every zone, 6 styles | 309,601 | 0 |
| 15 calendars, 26 locales, 19 option sets | 37,051 | 121 |
| Styles and resolved options | 8,086 | 49 |
| Random option sets, 55 locales | 66,001 | 397 |
| Ranges (after making U+202F a space) | 38,557 | 1,270 |

- The differences that were looked at are choices of ICU, not errors against ECMA-402: hour lengths in some calendars, `h12` instead of `h11` for `ja`, a zone that ICU drops, and ranges for which ICU computes a new pattern where ECMA-402 uses that of the format. Not every line was read.

**Not verified:** Clippy 1.100 (not installed). The workspace on 1.87 (`acro-layout` and `acro-platform-macos` failed there before, with code from main). `scripts/acro-ecma-es2026.sh` itself.

**Data and how to update it** (each script says how to get its input):

| Data | Source | Size in the source tree | Script |
|---|---|---|---|
| Locales, `src/intl/cldr` | CLDR 48.2.0 | 5.1 MB, 383 locales of 41 languages | `generate-intl-cldr.py` |
| Locale identifiers | CLDR 48.2.0 | 124 KB | `generate-intl-locale-data.py` |
| Collation, `src/intl/collation` | ICU 78 | 608 KB | `generate-intl-collation.py` |
| Time zones | IANA 2026e | 440 KB (about 150 KB in the binary) | `generate-time-zones.py` |
| Lunar calendars | computed, and Unicode data | 2 KB in the binary | `generate-lunar-calendars.py` |

- CLDR data must be of one version in all three scripts. IANA data should be updated a few times a year.
- To add a language, add it to `LANGUAGES` in `generate-intl-cldr.py`. Other languages fall back to the default locale.

**Performance** (release build, one run on this machine; Node 22 in parentheses):
- 200 new DateTimeFormats with styles: 1 ms (9 ms). The patterns of the last 8 pairs of locale and calendar are kept.
- 20,000 `format` calls with four fields: 55 ms (16 ms). With full styles and a zone name: 157 ms (39 ms).
- 5,000 `Date.prototype.toLocaleString`: 75 ms (6 ms).
- Without `define_intl` nothing of this is built. The locale data is static, so it costs binary size and no heap.

**Known limits:**
- The default locale is en-US and the system time zone is UTC. A host cannot set either yet.
- The segmenter has no dictionaries, so words of Thai, Chinese, Japanese and similar languages are split by the plain rules of UAX 29.
- `f.arguments` works only for functions that name `arguments` or read it through their own name.
- `Temporal` and `Intl` are opt-in (`define_temporal`, `define_intl`). `toLocale` methods are unchanged without `define_intl`.
- Realms are still never freed (see R19 below).

**Why work stopped:** every file but the two named above passed.

**Next bounded target:** let the host set the default locale and the system time zone.
- Scope: a setting on `Runtime` read by `DefaultLocale`, `SystemTimeZoneIdentifier`, `Temporal.Now` and the local-time methods of Date.
- Invariants: en-US and UTC stay the defaults so that tests are deterministic; an unknown value is refused when set; the full census does not change.
- After that: make repeated `format` calls cheaper. Zone names are looked up again for every call.

**Invariants:**
- Native ids of Intl start at 0x5000 and Temporal's at 0x4000. Both route by op range, so the order in `ops!` matters.
- `Zone::transition` must skip entries that change only daylight saving time.
- Generated files are never edited by hand. No let-chains (MSRV 1.87).

**Constraints that still hold:** do not open new PRs; keep `.github/workflows/` absent; push fast-forward only.

## Temporal: ZonedDateTime, Now, zoned relativeTo — 2026-12-19

**State:** every file in `test/built-ins/Temporal` passes (4,605/4,605). `Date.prototype.toTemporalInstant` passes 8/8.

**Full census at `ce4a1d1`:**
- acro-ecma passes 50,300 of 53,616 files; 0 baseline regressions; file and mode parity gap 0.
- No file went from pass to fail across this session's slices (each census was compared path by path with the previous one).
- What still fails:
  - About 3,280 intl402 files. They need CLDR locale data and non-ISO calendars (the blocker below). `intl402/Temporal` alone is about 1,960.
  - About 30 `staging/sm` files. They test SpiderMonkey-only behaviour (`Function.prototype.caller`/`arguments` returning null, legacy extensions, non-ISO Date parsing). QuickJS-NG fails them too.

**Commits (fast-forward on `acro-ecma/engine-2026-11`):**
- `c47c746` acro-ecma: trace each realm's %RegExp% as a realm handle.
  - A real GC bug, older than this session: `Realm::handles_mut` omitted `regexp_ctor`, so after a moving collection another realm's legacy RegExp statics and the `new.target` check saw a stale reference.
  - It surfaced once ZonedDateTime's extra realm allocations triggered a collection in `regexp_legacy_statics`.
  - The new regression test forces collections and fails without the fix.
- `8ae699b` ZonedDateTime, for UTC and fixed-offset zones (`temporal/zoned_date_time.rs`):
  - `Zone::{Utc, Offset(minutes)}`; slots are seconds, sub-second nanoseconds, zone and calendar.
  - Fixed offsets mean one instant per wall-clock time and 24-hour days, so disambiguation never chooses.
  - Includes `Instant.prototype.toZonedDateTimeISO` and `PlainDate`/`PlainDateTime` `toZonedDateTime`.
  - ZonedDateTime arguments are now accepted by the ToTemporal* conversions, `to_time_zone_identifier` and `calendar_of`.
- `3409dbd` `Temporal.Now` (`temporal/now.rs`): system clock in nanoseconds; the system time zone is UTC, because there is no tzdata to name the host's zone.
- `ce4a1d1` Duration `relativeTo` with a ZonedDateTime (`RelativeTo::{Plain, Zoned}` in `duration.rs`).
  - The relative rounding helpers in `relative.rs` take `zoned: Option<i128>`, the zone's offset.
  - With an offset: a day rounds as a calendar unit, the rounding window's instants are range-checked, time units use `nudge_to_zoned_time` (time rounds within its day), and there is no equal-times shortcut.

**Verification run at `ce4a1d1`:**
- `sh scripts/check-local.sh` (whole workspace: no-CI check, fmt, `cargo check --workspace --all-targets`, workspace tests and example tests, workspace Clippy `-D warnings` on 1.97): passed.
- `cargo +1.87.0 check -p acro-ecma --all-targets`: passed.
- Full Test262 census as above.
- New tests: `tests/temporal_zoned_date_time.rs` (ZonedDateTime, Now, zoned relativeTo), the realm-handle regression in `tests/regexp_legacy_statics.rs`, and unit tests in `zoned_date_time.rs`.

**Not verified:** Clippy 1.100 (not installed). Workspace MSRV still fails in `acro-layout` and `acro-platform-macos` code from main, as recorded in the review section.

**Blocker (user decision needed):** bundling CLDR data and tzdata (size, licence, update policy).
- intl402, non-ISO calendars and IANA time zones cannot be implemented to spec without that data.
- Every non-intl402 Temporal behaviour that needs no such data is implemented.

**Next bounded target, once the data decision is made:**
- A time zone provider behind `zoned_date_time::Zone` (offset lookups, possible instants and transitions). `interpret`, `epoch_for`, `start_of_day`, `nudge_to_zoned_time` and the `zoned` offset parameter become per-instant lookups.
- Then non-ISO calendars behind `calendar::Calendar`.
- Without the decision: nothing Test262-visible remains outside intl402 and the SpiderMonkey-only staging files.

**Invariants:**
- `temporal::dispatch` routes by op range (the order of ops in `ops!` matters).
- Keep `alloc`'s buffer at least as large as the largest class (10).
- Every `ObjRef` field of `Realm` must be in `handles_mut` (the `regexp_ctor` lesson).
- No let-chains (the 1.87 MSRV).
- Temporal stays opt-in through `define_temporal`, which also installs `Date.prototype.toTemporalInstant`.

**Constraints that still hold:** do not open new PRs; keep `.github/workflows/` absent; push fast-forward only.

## Temporal: Instant — 2026-12-19

**Commit:** `Temporal.Instant` and `Date.prototype.toTemporalInstant` (`temporal/instant.rs`), fast-forward on `acro-ecma/engine-2026-11`.
- Epoch nanoseconds are stored in two exact Number slots: whole seconds, and nanoseconds within the second.
- BigInt values are converted to and from i128 inside `instant.rs`.
- Instants round as if positive (`round_as_if_positive`). `round` uses `plain_time::RoundLimit::Day`, so the increment must divide a day, inclusive.
- Strings: `to_instant` checks ISODateTimeWithinLimits before applying the offset, as the current spec and Test262 `argument-string-limits` require. It does not use CheckISODaysRange.
- `toString`: `plain_time::string_precision_options` and `resolve_precision` split the option reading so that `timeZone` is read in spec order.
- `define_temporal` also installs `Date.prototype.toTemporalInstant` from the realm handle `date_to_temporal_instant`.
- Not done: `toZonedDateTimeISO`, which needs ZonedDateTime.

**Results:**
- Instant: 443/467. Every remaining failure needs ZonedDateTime: `toZonedDateTimeISO`, `argument-zoneddatetime`, and `instanceof Temporal.ZonedDateTime` in a harness helper.
- `Date.prototype.toTemporalInstant`: 8/8.
- Full census: 49,099 acro-ecma passes (from 48,649). No pass→fail files; 0 baseline regressions; file and mode parity gap 0.

**Verification run:**
- `cargo test -p acro-ecma`: all passed. New tests: `tests/temporal_instant.rs` and unit tests in `instant.rs`.
- Clippy `-D warnings` (1.97), `cargo fmt --check`, `cargo +1.87.0 check -p acro-ecma --all-targets`.
- Full census.

**Not verified:** Clippy 1.100 (not installed); `scripts/check-local.sh` (last run at `22cacf1`).

**Next bounded target:** `Temporal.ZonedDateTime` with UTC and fixed-offset zones only (named IANA zones throw RangeError until tzdata is decided). Then `Instant.prototype.toZonedDateTimeISO`, `PlainDate`/`PlainDateTime` `toZonedDateTime`, zoned `relativeTo` in Duration, and `Temporal.Now`.
- Helpers to reuse: `instant::date_time_at` / `offset_of` for wall-clock conversion and `to_time_zone_identifier`.
- Invariants are as in the section below.

## Temporal: PlainTime, PlainDateTime, PlainYearMonth, PlainMonthDay — 2026-12-19

**Commits (fast-forward on `acro-ecma/engine-2026-11`):**
- `6a61eaf`: `Temporal.PlainTime` and `Temporal.PlainDateTime` (`plain_time.rs`, `plain_date_time.rs`). PlainDate gains `toPlainDateTime`; Duration `relativeTo` accepts a PlainDateTime.
- `f773334`: `Temporal.PlainYearMonth` and `Temporal.PlainMonthDay` (`plain_year_month.rs`, `plain_month_day.rs`). PlainDate gains `toPlainYearMonth` and `toPlainMonthDay`. `plain_date::difference_settings` now takes the disallowed units (YearMonth disallows week and day).

**Results (release runner, per directory):**

| Class | Passing |
|---|---|
| PlainTime | 477/493 |
| PlainDateTime | 722/773 |
| PlainYearMonth | 503/509 |
| PlainMonthDay | 196/199 |
| PlainDate | 589/652 |
| Duration | 471/540 |

- Nearly all of the failures left in these directories need ZonedDateTime or Instant. Examples: `calendar-temporal-object`, the `*-invalid` tests that read `Temporal.ZonedDateTime.from`, `toZonedDateTime`, zoned `relativeTo`.
- Full census at `f773334`: acro-ecma passes 48,649 of 53,616 files (47,919 at `6a61eaf`). 0 baseline regressions; file and mode parity gap 0.
- Pass→fail compared with `6a61eaf`: three intl402 files, `PlainMonthDay/from/fields-missing-properties.js`, `PlainMonthDay/from/fields-underspecified.js` and `PlainYearMonth/from/one-of-era-erayear-undefined.js`.
  - They use a non-ISO calendar. They passed only because the class was undefined and something else threw a TypeError.
  - Now the unsupported calendar throws RangeError first, which is the spec order: the calendar is resolved before the fields.
  - They need CLDR calendars (see the blocker below).

**Verification run at `f773334`:**
- `cargo test -p acro-ecma`: all passed. New file: `tests/temporal_year_month_day.rs`.
- `cargo clippy -p acro-ecma --all-targets -- -D warnings` (1.97), `cargo fmt --all -- --check`, `cargo +1.87.0 check -p acro-ecma --all-targets`.
- Full Test262 census, run as above.

**Not verified:**
- Clippy 1.100 (not installed).
- `scripts/check-local.sh` (whole workspace) was last run at `22cacf1`; only acro-ecma changed since.

**Blockers:** unchanged. CLDR data for intl402 and non-ISO calendars, and tzdata for named time zones, need a product decision on bundling (size, licence, update policy).

**Next bounded target:** `Temporal.Instant`, then `Temporal.ZonedDateTime` with UTC and fixed-offset zones only, then `Temporal.Now` and `Date.prototype.toTemporalInstant`.
- Named IANA zones throw RangeError until tzdata is decided.
- Invariants:
  - Add each class to `CLASSES` and to the op-range routing in `temporal::dispatch`.
  - Keep `alloc`'s 10-slot buffer at least as large as the largest class.
  - Keep the global opt-in through `define_temporal`.
  - Compare each full census with the previous ledger, path by path, to find pass→fail files.

## Temporal: Duration and PlainDate — 2026-12-19

**Goal being pursued:** make `acro-ecma/engine-2026-11` (PR #19) pass all of Test262. After the review fixes, about 8,000 files still failed: built-ins/Temporal about 4,600, intl402 about 3,400, plus 16 others (8 `staging/sm/regress`, 8 `Date.prototype.toTemporalInstant`).

**Commits (fast-forward on `acro-ecma/engine-2026-11`):**
- `22cacf1`: opt-in `Temporal.Duration` without `relativeTo`.
  - `Runtime::define_temporal(name)` names the namespace. No global names it by default, because Temporal is incomplete; the Test262 runner defines it.
  - Temporal natives are ids from `0x4000`, dispatched by `temporal::dispatch`, so `builtins::ALL` stays ECMA-262.
  - Objects are `Kind::Temporal { class, data }`, where `data` is an internal array of Numbers (GC-marked and forwarded).
- `10ef53d`: `Temporal.PlainDate` (iso8601 calendar only) and Duration `relativeTo` with a PlainDate. New files under `crates/acro-ecma/src/temporal/`:
  - `mod.rs`: op table (`ops!` macro) and `CLASSES`; `Realm::temporal_protos` is indexed by class.
  - `iso.rs`: epoch-day date math, limits, calendar add/until.
  - `parse.rs`: the RFC 9557 grammar. It covers dates, times, offsets, annotations with critical flags, and the year-month, month-day and time forms, with the ambiguity rule.
  - `calendar.rs`: calendar ids, PrepareCalendarFields in alphabetical order, ISO resolution and regulation, ToTemporalTimeZoneIdentifier for UTC and offsets only.
  - `relative.rs`: DifferenceISODateTime, ComputeNudgeWindow with the shifted retry, NudgeToDayOrTime, Bubble, Total.
  - `plain_date.rs`.
  - It also fixed `alloc`'s slot buffer (8 slots, while a Duration has 10). That panicked and aborted the release runner; debug only failed the test.

**Results:**
- Test262 PlainDate: 539/652 (was 7, all of them accidental). Duration: 470/540 (was 0 at the start of the session).
- Every failure left in those two directories needs PlainDateTime, PlainTime, PlainYearMonth, PlainMonthDay or ZonedDateTime (`toPlainDateTime`, `toZonedDateTime`, zoned `relativeTo`, and so on).
- Full census at `10ef53d`: acro-ecma passes 46,678 of 53,616 files; 0 baseline regressions; file and mode parity gap 0.
- One intl402 file (`PlainDate/from/one-of-era-erayear-undefined.js`) went from pass to fail. It passed only because `PlainDate` was undefined, and it needs a non-ISO calendar.

**Verification run at `10ef53d`:**
- `cargo test -p acro-ecma`: 922 passed, 0 failed.
- `cargo clippy -p acro-ecma --all-targets -- -D warnings` (1.97), `cargo fmt --all -- --check`, `cargo +1.87.0 check -p acro-ecma --all-targets`.
- At `22cacf1`, `sh scripts/check-local.sh` (whole workspace) passed. An earlier failure in the `parity_bench` example came from unresolved merge-conflict markers in a working tree, not from committed code.

**Not verified:**
- Clippy 1.100 (not installed).
- `check-local.sh` was not re-run at `10ef53d`; only acro-ecma changed.

**Blockers and decisions for the user:**
- intl402 (about 3,400 files) needs CLDR locale data and non-ISO calendars. How to bundle that data (size, licence, update policy) is a product decision, not an implementation detail.
- Named time zones (ZonedDateTime with IANA zones) need tzdata, with the same bundling decision. UTC and fixed offsets need no data.

**Next bounded target:** `Temporal.PlainTime`, then `Temporal.PlainDateTime`, then `PlainYearMonth` and `PlainMonthDay`. Each is a class in `CLASSES` plus a `plain_*.rs` module, reusing `parse::parse_time`, `calendar::regulate_time` and `relative::difference_with_rounding`. After those come `Instant`, `ZonedDateTime` with UTC and offset zones only, and `Now`.
- Invariants: dispatch routes by op range in `temporal::dispatch`, so update it when adding a class. Keep `alloc`'s buffer at least as large as the largest class. Keep the Temporal global opt-in until the whole namespace exists.
- Run `--subset test/built-ins/Temporal/<Class>` with the release runner after each class, then the full census with `--check docs/evidence/test262-acro-pass.txt --check-scope subset --require-parity`.

**Constraints that still hold:** do not open new PRs; keep `.github/workflows/` absent; push fast-forward only.

## PR #19 technical review fixes (R01–R23) — 2026-12-19

**Task:** the user supplied a technical review of PR #19 at `d3d0183` (recommendation: request changes; findings R01–R23) and asked to check and fix it. Every finding was reproduced or checked against the code before it was changed, and each fix has a test that fails on the old code (except where noted). 29 commits, `d8aff88`..`bf2d176`, all fast-forward on `acro-ecma/engine-2026-11`.

**Findings and commits:**
- R01 (Rust 1.87 floor): `d8aff88` removes let-chains. `cargo +1.87.0 check -p acro-ecma --all-targets` passes. The *workspace* still fails on 1.87 in `acro-layout` (lib.rs, around line 7147) and `acro-platform-macos` (`interactive_demo.rs`, around line 11284); that code comes from main, not from this PR.
- R21 (Clippy `manual_slice_fill`): `eb18429`. Clippy 1.100 is not installed here; lint was run with 1.97.
- R02 (job queue replaced per checkpoint, splitting realms): `4a30a09`, `Heap::discard_element_prefix` in `drain_jobs`.
- R03/R04 (waiter records not tied to their agent; async waiters leaked on drop): `69ef206`, `SharedBlock::remove_waiter` matches `Arc::ptr_eq`, `impl Drop for Vm` removes async waiters, rollback when `wait_result` fails.
- R05 (`Duration` overflow panic): `1674780`, `Duration::try_from_secs_f64` plus `checked_add`; an unrepresentable timeout waits without a deadline.
- R06 (stale or foreign host handles): `37ba23a`, `HostHandle { runtime, slot, generation }`; a released slot bumps its generation, `u32::MAX` retires it.
- R07 (retrying a failed graph load skipped loaded modules): `60796c1`.
- R10/R11 (`delete` on primitives; keys converted twice): `481285e`.
- R12 (read-only array `length` converted before refusing): `1561fab`.
- R08 (destructured parameters bound out of order; defaults ignored): `e2b74b5`, in `compiler/emit.rs` (`parameter_pattern_names`, separate body scope when a pattern exists). It also fixed a body direct-eval `var` that parameter closures could see.
- R09/R14 (runner concatenated the harness with the test, so strict tests ran the harness in strict mode): `16b5ed1`, `Prepared { setup, script, module }`; both engines evaluate setup first. All 13 `staging/sm/strict` files now pass in both engines. The old handover's claim that they fail by design was wrong.
- R13/R16 (negative tests not checked for phase or constructor; a pending module counted as a pass): `b8c6404` adds `Runtime::eval_module_phased`, `ModulePhase`, `ModuleState` and `last_thrown_constructor`. `b3b8e3f` adds `Phase`/`Negative`/`TestOutcome`, checks phase and constructor, and fails pending modules in non-async tests.
- R23/R15 (file-level verdicts hid mode gaps; loose baseline checks): `ee62917`.
  - The ledger is now `path oracle acro modes detail`. `modes` holds `mode=oracle/acro[+retry]` entries, and `detail` escapes backslash, tab, CR, LF, U+2028 and U+2029.
  - The summary prints the mode parity gap; `--require-parity` fails on it.
  - `--check` fails on baseline paths that did not run, duplicate lines and an empty comparison, unless `--check-scope subset` is given.
  - `scripts/acro-ecma-test262-progress.sh` counts mode gaps and treats removed baseline rows as failures. `scripts/acro-ecma-test262-gaps.sh` reads the detail from column 5.
- Engine bugs that the stricter runner exposed:
  - `9087487`: unsupported import attributes fail while loading (resolution phase), not at parse.
  - `eced94a`: `let undefined` at script top level throws at GlobalDeclarationInstantiation (runtime), not as an early error.
- Oracle phase classification, so that QuickJS-NG is held to the same rule:
  - `8d5456f` and `949e471`: an empty or location-only stack means parse. A missing stack, such as a `Test262Error`, means runtime. An error located in another module during `Module::declare` means resolution.
  - The remaining oracle-only failures are genuine QuickJS-NG deviations: `decl-lex-restricted-global`, `json-invalid`, `import-defer-of-syntax-error-fails` (no `import defer` syntax), and the two `export-expname-*-unpaired-surrogate` tests.
- R22 (regenerating the property tables deleted hand-written helpers): `9ac817d` moves `contains`/`binary` to `src/unicode_property.rs`. `48346d6` adds `scripts/acro-ecma-unicode-regen-check.sh`, which regenerates, compares, compiles and restores.
- R20 (module traversal and normalization bounds):
  - `f3989c3`: a real bug found while measuring. Module init code was not a code-collection root, so with about 400 modules a collection between creating and linking a module freed it, and linking failed with "pc out of range".
  - `278568f`: link and evaluate walk explicit frames instead of recursing. Before it, a debug build overflowed a 2 MiB thread at about 760 chained modules and a release build at about 5,600, and the process aborted. A 100,000-module chain now works; `export *` chains of 20,000 pass in debug.
  - `8b899ec`: canonical reordering is a stable sort per run of non-starters. 80,001 marks took 4.4 s before and take 3 ms now.
- R18 (retained source text not charged): `b08aae1`.
  - `register` charges each shared text once and releases it if registration fails.
  - Freeing the last code that holds a text (`source_release`: both reference counts are 1) releases the charge.
  - `code_charges` counts each distinct text, so the collector's `debug_assert` covers it.
- R19 (template cache kept the objects of dead sites): `1ae7be1` removes a freed code's template-site entries; the objects go at the next collection unless script holds them.
- R17 (Unicode version mix):
  - `f14fa2e`: the lexer and StringToBigInt used Rust `is_whitespace`, which includes U+0085, so `1\u0085+ 1` evaluated. They now use `string::is_js_whitespace`.
  - `10ceb28`: case mapping and regexp folding use generated Unicode 17 tables (`scripts/generate-unicode-case.js` → `src/unicode_case_data.rs`, applied by `src/unicode_case.rs` with Final_Sigma from the Cased and Case_Ignorable tables). Every code point now gives identical results on 1.87, on 1.97 and in Node; 1.87 differed before.
  - `14beccc`: regexp flags use `is_id_continue`.
  - `bf2d176`: normalization data is generated from Unicode 17 via the `unicodedata2` package. All four forms match Node for every code point; NFD, NFKC and NFKD differed with the 15.1 data.

**Performance observations** (release builds, same machine, best of three):
- Case conversion of 1 MB strings, 20 upper and lower rounds: ASCII 77 → 40 ms; mixed Greek 415 → 282 ms.
- Normalization: see R20 above.
- No other hot path changed.

**Verification actually run:**
- At the tip: `cargo test -p acro-ecma` (906 passed, 0 failed), `cargo clippy -p acro-ecma --all-targets -- -D warnings` (Rust 1.97), `cargo fmt --all -- --check`, and `cargo +1.87.0 check -p acro-ecma --all-targets`.
- `scripts/acro-ecma-unicode-regen-check.sh` with `PYTHON` set to a venv holding `unicodedata2==17.0.1`.
- Every behaviour fix was confirmed to fail on the old code (revert, run the test, restore).
- Full Test262 censuses (53,616 tests): at `8d5456f`, `b08aae1` and `bf2d176`. Results are summarised below.
- Gate subsets at `8b899ec`: 30,496/30,496 acro-ecma passes, with file and mode parity gaps both 0.

**Full census at `bf2d176`:**
- 53,616 tests, 0 skipped. acro-ecma passes 45,613; the oracle passes 44,487.
- Parity gap 0 at file level and 0 at mode level (102,994 modes). acro-ecma alone passes 1,126 files.
- 20 modes needed the large limits.
- The gate paths are 30,496/30,496 acro-ecma passes.
- Against the `d3d0183`-era ledger (45,600): +13 strict-mode files from R09, no acro-ecma regressions.
- Against `b08aae1`: no verdict changes.

**Not run:**
- `scripts/check-local.sh` (workspace). No other crate depends on acro-ecma; the workspace fmt check was run.
- `scripts/acro-ecma-es2026.sh` itself. Its gate awk was run on the new ledger format, and the gate paths were counted from the full census.
- Clippy 1.100, which is not installed.
- A regeneration check of `unicode_sequence_data.rs` (needs the npm package path).

**Intermediate commits:**
- Between `b3b8e3f` and `eced94a`, the stricter runner reported 9 acro-ecma Test262 failures that `9087487` and `eced94a` then fixed. Crate tests and Clippy were green at every commit.
- No local commit was pushed before its checks; two lint and format slips were amended into their own unpushed commits.

**Known risks and deferred work:**
- Realms are still never freed (R19, second half). A ShadowRealm loop holds every realm's intrinsics until the heap limit, which bounds it because realm objects are heap-charged. Reclaiming realms needs realm records traced from their objects, wrappers, jobs and module maps instead of being roots; a creation quota is a product decision and was not added.
- The `\p{...}` property aliases still come from `vendor/rquickjs/sys/quickjs/unicode_gen_def.h` (R17). Replace them with pinned PropertyValueAliases data before the vendor tree is removed.
- `resolve_export`, `exported_names`, `ready_for_sync_execution` and `gather_async_dependencies` still recurse, and `exported_names` uses `Vec::contains`. `export *` chains of 20,000 were measured fine in debug; deeper graphs were not tested.
- The template-object fix keeps a dead site's object for one more collection.
- With only the standard library's `unicodedata` (Python 3.13 has 15.1), the regeneration check refuses to run instead of producing 15.1 tables.

**Next bounded target:** Temporal remains the largest failing area (about 7,000 tests). A `Temporal.Duration` work-in-progress is stashed locally as `stash@{0}` "temporal duration WIP", with backups at the session scratchpad `temporal-wip.patch` and `temporal-wip-new.tgz`. It is unverified and was not committed, so treat it as a sketch only. The bundling decision for time zone and CLDR data from the previous section still applies.

**Invariants:**
- Keep `Instr` at 8 bytes and rare paths out of the dispatch loop.
- Diff the full ledger per change: compare per-mode columns and both oracle and acro verdicts, since a file-level verdict can hide a mode.
- Every generated Unicode table must stay at one Unicode version (17.0 now), checked with the regeneration script.

**Constraints for the next agent:** no hosted CI; `.github/workflows/` stays absent. No new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`.

---

## PR #19 full Test262 at oracle parity, source text, staging fixes — 2026-12-18/19

**Goal in force:** the user asked that PR #19 pass all tests. The strict gate still passes, and the whole Test262 tree now has **no test that the QuickJS-NG oracle passes and acro-ecma fails**. What still fails is mostly unimplemented subsystems (Temporal, Intl, ShadowRealm); see below.

**Verification run at `eeb577d`:**
- `bash scripts/acro-ecma-es2026.sh` exited 0: `total=30496 pass=30496 fail=0 skip=0 invalid=0` (evidence in `target/acro-es2026-gate`).
- `sh scripts/check-local.sh` exited 0: workspace fmt check, `cargo check --workspace --all-targets`, `cargo test --workspace`, `cargo test --workspace --examples`, and clippy `-D warnings`.
- Full Test262 census (`--subset test`, all 53,616 tests): acro-ecma passes 45,409; the oracle passes 44,478. **Parity gap 0.** acro-ecma alone passes 931.
- Staging (`test/staging`, 1,483 tests): parity gap 0. It was 40 in `staging/sm` at the start of the session.
- Every code commit had `cargo clippy -p acro-ecma --all-targets -D warnings`, a full `cargo test -p acro-ecma`, and the gate subsets (`full262.sh`, 30,496 pass, no regressions) before it was pushed.

**Broken intermediate commits.** Both are pushed and cannot be rewritten (no force-push). The branch tip is green.
- `edafb15` includes `tests/bind_and_default_names.rs`, whose `default_parameters_name_anonymous_functions` test passes only after `39e946a`.
- `a74bfc3` does not compile on its own. `git add -p` put the `FnState.fields_hoisted` field declaration in it, but its initializer landed in `958bd0b`. Bisecting across it needs `958bd0b`.
- After these, each split commit was checked with `cargo check` in a detached worktree before it was pushed.

**Commits since `262247f`**, oldest first, each with tests:
- Annex B: `872a6a0` (block functions as vars), `4cb166e` (HTML-like comments), `a57ed5b` (String HTML methods, trimLeft/trimRight), `74e488b` (escape/unescape), `631355a` (Date setYear/toGMTString), `874966f` (RegExp compile), `f442163` (`\c` in classes), `6f0a74d` (for-in var initializers), `d6f03ca` (eval redeclaring catch parameters).
- Built-ins and iterators: `40c36dc`, `92523de`, `b28d32e`, `7698ca3`, `4a91a44`, `4a42252`, `8ffdea0`, `8b49e15`, `634b335`, `15982a8` (ArrayBuffer/SharedArrayBuffer edge cases).
- GC: `0beded3` (a frame's generator is a root), `39f9ba6` (promise reactions and async bodies collect).
- Realms: `e9e98c9`. Errors and the sloppy `this` come from the spec realm (`throw_error_in_realm`, `code_realm`, `caller_frame_realm`).
- RegExp: `70e7637` (legacy static properties `RegExp.$1`, `input`, `lastMatch` etc., with the subclass and cross-realm disabling), `fcadc01` (RangeError for oversized replacements), `6b8a6a3` (generic `test`/`toString` protocol), `02c761c` (simple case folding exceptions), `4bc8abe` (unicode back-references by code point), `cb7a1e6`.
- Strings: `a538fd4` (lone surrogates in case mapping).
- Compiler limits: `af946cd` (`LdaConstWide`, array literals over 1,024 elements use the append path).
- Runner: `8f7cb35` (cases that hit OutOfMemory or SourceTooLarge are rerun with `LARGE_LIMITS`).
- Generators and stack depth: `f0b3aca` (a suspended generator's environment stays traced; it was a dangling handle), `2a19cf3` (generator and async resumes count against the native re-entry limit), `39a7485` (default `native_depth` is 64).
- Heap: `4ed2b6b` (`remove_property` rebuilds the dictionary index in place; it used to overrun its accounted charge).
- Semantics: `e80ad83` (`Array.from` on a string goes through `@@iterator` unless it is unmodified), `cd02025` (Set intersection visits the receiver live), `edafb15` (bind asks proxies for `length`), `39e946a` (parameter defaults name anonymous functions), `3d5c849` (`super[index]`), `47b2fb8` (super references as assignment targets), `3f8e118` (logical-assignment keys are converted once), `284401b` (`await a ** b` is a SyntaxError), `429c604` (early errors for parenthesized nested patterns and for `{a = 0}.x` inside patterns), `79b2968` (reserved words as labels), `2c9da5b` (for-in over primitives), `a74bfc3` (`eval` called through a local binding is a direct eval: the `BOUND_EVAL_CALL` free-name marker in `compiler.rs`), `958bd0b` (fields initialize before constructor defaults), `5192b30` (`Instr::SuperConstructor`: `super(...)` reads the parent before its arguments), `c0658c7` (`function let(){}` in sloppy code), `a9e10ef` (field initializers are parsed outside the async context), `41d83e2` (precise `Math.atanh`), `eeb577d` (a proxy on the global prototype chain answers unresolved global names).
- **Function source text, `e56434e`:**
  - Tokens carry `end`. The parser tracks `prev_start`/`prev_end`, including after regexp and template rescans.
  - `FunctionNode.source: Option<SourceSpan>` holds the function's span. A class constructor spans its whole class. Functions the parser makes up have no span.
  - `CodeTemplate.source` → `Code.source: Option<FunctionSource>`, which holds an `Rc<str>` of the compiled source shared by its functions. `function_source()` copies the text only when some function needs it.
  - `Function.prototype.toString` returns the text. Bound functions, natives and proxies keep the NativeFunction form.
  - Dynamic functions are parsed as `(function anonymous(...` with the name unbound.

**Commits after the `eeb577d` verification** (2026-12-19), each with a crate test, clippy `-D warnings`, a full `cargo test -p acro-ecma` and the gate subsets (`full262.sh`: 30,496 pass, no regressions) before the push:
- `8f95d19`: `Promise.allKeyed` / `Promise.allSettledKeyed` (`promise.rs` `keyed_combinator`/`keyed_steps`/`keyed_result`; bound native `PromiseKeyedResult`). `built-ins/Promise` passes 732/732.
- `0f959d2`: `Promise.try` returns a promise of the same constructor without re-wrapping it (`is_promise_of`, shared with `Promise.resolve`). **Open question:** the capability is still created before the callback runs. The two avoids-wrap tests pass, but whether the proposal creates it after the callback was not settled. Check the spec text before relying on the order.
- `58e5e45`: Annex B call assignment targets. In sloppy code `f() = x`, `f() += x`, `f()++`, `--f()` and `for (f() in/of ...)` parse (`Parser::is_simple_target`), call `f`, then throw ReferenceError (`Instr::ThrowCallAssignment`) before the right side. Strict code, `&&=`/`||=`/`??=`, destructuring and `import(...)` (callee named with the internal `%` prefix) stay early SyntaxErrors.
- `dd2b0e0`: `[[IsHTMLDDA]]`. `Runtime::define_html_dda(name)` (`HostGlobal::HtmlDda`) makes a callable object (`Native::HostHtmlDda`, returns null) with the heap flag `Object.html_dda`. `Vm::is_html_dda` reads the flag only once `Vm.html_dda_exists` is set; `to_boolean`, `type_of` and `loose_equals` use it. The runner exposes it as `$262.IsHTMLDDA`, guarded with `!== undefined` because it is falsy. All 42 IsHTMLDDA tests pass (the oracle passes 15). Matched release builds of a truthiness/typeof/`== null` microbenchmark were within noise (best of three: 3,357 vs 3,347 ms for `if (o)`). An earlier comparison against the incremental main-tree build showed a spurious 7% gap in unrelated paths too: compare builds made the same way.
- `0cb7815`: the runner breaks frontmatter lines at a bare CR (YAML line breaks), so `line-terminator-normalisation-CR.js` loads its includes. Both engines now pass it; the other 46 CR-containing tests still pass.
- `9ae46b8`: TypedArray `[[PreventExtensions]]` returns false unless IsTypedArrayFixedLength (`typed_array::is_fixed_length`): length-tracking views and views of resizable ArrayBuffers refuse; fixed-length views of a growable SharedArrayBuffer do not. The 3 staging tests pass.
- `78ecbf8`: the module map is keyed by realm (`module::ModuleMap`, key `(key, type, realm)`). Before it, a second realm that imported a module got the first realm's instance, bound to the first realm's globals; `tests/module_map_realms.rs` fails on the old code. Host-registered module sources stay shared under `module::ANY_REALM` (`u16::MAX`), which `create_realm` now never hands out.
- `bfe343e`: ShadowRealm (`src/shadow_realm.rs`). `Kind::ShadowRealm { realm }` holds the evaluation realm. `Kind::Wrapped { target, realm }` is the wrapped function exotic object: callable (`is_callable`, `call_value`, `invoke` → cold `invoke_wrapped`/`call_wrapped`), never a constructor, `function_realm` gives its realm, GC traces and forwards its target. `evaluate` parses in the caller's realm, then runs with `ScriptKind::Eval` in the evaluation realm: PerformShadowRealmEval uses EvalDeclarationInstantiation, so lexical declarations are per call and `var`s are configurable globals (`globalthis-config-only-properties.js` checks this). A thrown value never crosses: `boundary_error` turns `Exn::Thrown` into a TypeError of the receiving realm and passes OOM and interrupts through. `importValue` runs `import_call` in the evaluation realm, then chains the bound native `ShadowRealmImportFulfilled` and the caller's %ThrowTypeError%. All 64 `built-ins/ShadowRealm` tests pass; `tests/shadow_realm.rs` covers the boundary, wrapping and per-realm module instances.

**Full census at `3de43b8`** (after the commits through `9ae46b8`): 53,616 tests; acro-ecma passes 45,536, the oracle 44,479; **parity gap 0**; 127 tests went from fail to pass against the `eeb577d` census, and none regressed. `scripts/acro-ecma-es2026.sh` exited 0 at `3de43b8` ("ES2026 gate passed"). ShadowRealm (`bfe343e`) then added 64 passes; the full census was not rerun after it, only the gate subsets (`full262.sh`, 30,496 pass), clippy and the crate tests.

**What still fails.** The oracle fails all of these too:
- Temporal: about 7,000 tests (`built-ins/Temporal`, `intl402/Temporal`). Not implemented.
- Intl (`intl402`, not Temporal): about 1,100 tests. Not implemented.
- 49 `staging/sm` tests. They fail identically on the oracle. Checked this session: the `staging/sm/strict/*` group (13) carries no `noStrict` flag, and its harness (`sm/non262-strict-shell.js`) evaluates sloppy-only code. Every assertion passes in the sloppy run and fails in the strict run, so no conforming engine passes them. The rest expect SpiderMonkey behaviour (`fn.caller` returning `null`, older Set-method results, `try` completion values). Check each against the spec before changing the engine.

**Known limitations:**
- Retained source text is not charged to the heap budget. It is bounded by `Limits.source_bytes` per compiled unit, and lives as long as any function of that unit.
- Source text built from a string with lone surrogates shows U+FFFD in their place: offsets are into the converted `str`.
- Generators resumed from bytecode still run with GC inhibited.
- `caller_frame_realm` approximates the caller realm.
- A debug build can hit the native re-entry budget earlier than release; one test tolerates RangeError under `cfg!(debug_assertions)`.

**Not run:** `scripts/check-local.sh` (workspace-wide) since `eeb577d`, and the official gate script and full census since `bfe343e`.

**Known limitation added:** realms are never freed. `new ShadowRealm()` makes realm creation reachable from script, so a loop that creates realms holds every realm's intrinsics until the heap limit (or the 65,535-realm id space) is reached. Collecting unreachable realms needs realm records traced from their objects rather than kept as roots.

**Next bounded target:** Temporal is the largest remaining area (about 7,000 tests, most in `built-ins/Temporal`). Start with a self-contained piece that needs no time zone or locale data, such as `Temporal.Duration` or `Temporal.PlainDate` with the ISO 8601 calendar. Before any Temporal or Intl work that needs a time zone database or CLDR data, decide how that data is bundled and bounded (size, licence, update path); that is a product decision to record, not an implementation detail. Invariants: keep `Instr` at 8 bytes, keep rare paths out of the hot dispatch arms, diff the full ledger for every change, and run `cargo check` on each split commit before pushing.

**Constraints for the next agent:** no hosted CI, and `.github/workflows/` stays absent. No new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`.

---

## PR #19 strict gate green: shared memory, agents, host functions — 2026-12-16

**Goal in force:** the user asked that PR #19 pass all tests, the strict Test262 gate included (zero fail, zero skip). **That is now met:** `bash scripts/acro-ecma-es2026.sh` exited 0 at `1d1c30e` with `total=30496 pass=30496 fail=0 skip=0 invalid=0` (evidence in `target/acro-es2026-gate`).

**Commits** (each fast-forward on `acro-ecma/engine-2026-11`, with tests):
- `c3826f0`: SharedArrayBuffer bytes live in a thread-shared block (`src/shared_memory.rs`: `SharedMemory(Arc<SharedBlock>)`, `Vm.shared_blocks`, charged as external bytes and freed after a collection when no buffer holds them). `typed_array.rs` `buffer_len`/`allocate_buffer`/`read_bytes`/`write_bytes` handle shared blocks. Test file: `tests/shared_memory.rs`.
- `66c753f`: Atomics across agents. Each block has a FIFO waiter list; `notify` wakes other agents through their `AgentSignal`, and RMW operations run in one critical section (`SharedBlock::update`). Runtime API: `global_shared_memory`, `define_shared_array_buffer`, `has_async_waiters`, `wait_for_notification`. Test file: `tests/agents.rs` (threads).
- `8c3f2ba`: host-defined functions (`src/host.rs`): `Runtime::define_host_function(name, closure)`, `HostCall` argument accessors, `keep_function` handles, `call_handle` and `release_handle`. Test file: `tests/host_functions.rs`.
- `7656039`: the promise job loop offers a GC safepoint after each job. Before it, a chain of short reaction handlers never collected and hit OutOfMemory (300,000 jobs did so under default limits). Test: `promise_retention.rs` `long_job_chain_collects_between_jobs`.
- `3adf256`: `call_handle` runs a script callback with collection allowed (`Vm::call_value_from_host`; the closure path of `call_value` moved to an always-inlined `call_closure` that takes the inhibit amount). Before it, a long callback inhibited GC for its whole run. Test: `host_functions.rs` `a_called_handle_collects_its_garbage`.
- `7ff2d05`: the Test262 runner implements `$262.agent`. Each `start` runs on its own thread with its own `Runtime` and the test deadline. The runner provides `broadcast`/`receiveBroadcast` (with acknowledgement), `report`/`getReport`, `sleep` and `leaving`. A guard terminates and joins the agents at the end of a test. The main event loop waits for agent notifications as well as waitAsync timeouts.
- `1d1c30e`: native-to-script re-entry also throws the RangeError after 1 MiB of native stack since the outermost re-entry (`NATIVE_STACK_BUDGET`, `Vm::native_stack_exhausted`). A debug interpreter frame is about 60 KiB. 33 levels of `valueOf` recursion overflowed the 2 MiB test thread and aborted the `language` test binary, and `forEach` recursion aborted too. This had been broken since `90c13f2`; the margin before that was 3 KiB. A release build uses about 180 KiB at the default depth, so its behaviour is unchanged.

**Verification run here:**
- `bash scripts/acro-ecma-es2026.sh` (fmt check, check, the listed focused tests, `cargo test -p acro-ecma --all-targets`, clippy `-D warnings`, `assert-no-ci.sh`, and the pinned Test262 gate subsets) exited 0 at `1d1c30e`.
- Before `1d1c30e`, my own gate grep missed the `language` binary's stack-overflow abort: it printed "test failed", which the grep did not match. The official script caught it. Use the script, not a grep, as the final check.
- The 109 agent tests passed in three repeated runs with no flakes.
- Cachegrind: native-to-closure calls cost +0.14% instructions for `3adf256` (layout noise) and +0.23% for `1d1c30e`. fib/sum was unchanged for both.
- Not run: `scripts/check-local.sh`, workspace-wide tests, `--full-test262`.

**Known gaps outside the gate:**
- 36 `createRealm` tests: Intl, ShadowRealm, staging, annexB legacy RegExp, and errors that should come from the callee's realm.
- `test/built-ins/SharedArrayBuffer` (9) and `test/built-ins/ArrayBuffer` (5) failures. These are unchanged from before the shared blocks.
- `run_job` still calls reaction handlers with GC inhibited. A single handler with a long allocating loop can reach the heap limit. Fixing it needs `derived` and the handler rooted across the call.
- The stack budget's base is recorded at the outermost `call_value`. Generator-resume and construct entries do not record it (see the doc comment).

**Next bounded target:** widen the gate, e.g. `--full-test262`, or the SharedArrayBuffer/ArrayBuffer subsets above, and fix what it finds. Invariants: keep `Instr` at 8 bytes, keep rare paths out of the hot dispatch arms, and diff the ledger for every change.

**Constraints for the next agent:** no hosted CI and no new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`.

---

## PR #19 modules, Atomics.waitAsync, tail calls, import defer, source phase, auto-accessors, decorators, realms — 2026-12-16

**Goal in force:** the user asked that PR #19 pass all tests, the strict Test262 gate included (zero fail, zero skip).

**Commits** (each fast-forward on `acro-ecma/engine-2026-11`, with tests):
- `47fba84`, `8aeae7a`: ES modules with a host loader (`Runtime::set_module_loader`, `eval_module`), and Test262 module tests run with a file loader. Test file: `tests/modules.rs`.
- `e23fb0f`, `3eb150f`: `Atomics.waitAsync`, a suspendable `Atomics.wait` (`Runtime::set_agent_can_suspend`, `next_async_wait_timeout`, `run_async_wait_timeouts`), and a runner main agent (`getReport`, `monotonicNow`, `sleep`) with a waitAsync event loop. Test file: `tests/atomics_wait.rs`.
- `dd6163d`: proper tail calls in strict code (`TailCall`, `TailCallEval`, `TailCallUndefined` in separate cold arms; the hot `Call` arms are unchanged and fib/sum benchmarks were at parity). Test file: `tests/tail_calls.rs`.
- `124bc17`: drops the compile-time global VarNames check; the runtime check stays. Test file: `tests/global_declarations.rs`.
- `6c1b76b`, `5875d4e`: `Runtime::define_script_evaluator` and `$262.evalScript`. Test file: `tests/script_evaluator.rs`.
- `0945887`: text and bytes module types (`ModuleSource.source` is now `Vec<u8>`).
- `feee1b6`, `2053c0b`, `f2d4ae2`: namespace re-exports become indirect exports; a rejected async module rejects its own promise before its parents; every Test262 run has `print`.
- `de6553d`: `import defer` and `import.defer()` (deferred namespaces, GatherAsynchronousTransitiveDependencies, ReadyForSyncExecution with IsModuleSCCEvaluated). Namespace objects are non-extensible on the heap.
- `2d003d6`, `97b840b`: module requests carry an `ast::ImportPhase`; `import source` / `import.source()`; `%AbstractModuleSource%`; `Runtime::define_module_source(key, class_name)` and `define_abstract_module_source(name)`. The runner resolves `<module source>` and sets `$262.AbstractModuleSource`.
- `c2b0634`: auto-accessor fields (`accessor x = v`), expanded in `parser.rs` `expand_auto_accessors`. Test file: `tests/auto_accessors.rs`. They are non-enumerable, as in the proposal README and other engines, although the decorators spec PR (tc39/ecma262#2417, Feb 2024) writes `[[Enumerable]]: true`.
- `6512d1c`: decorators (no `context.metadata`). The parser keeps undecorated classes unchanged; a decorated class compiles through `compiler/emit.rs` `decorated_class_body`, which builds element records with engine intrinsics (`ast::Intrinsic`, `Instr::LdaIntrinsic` in a cold arm) implemented in `src/decorators.rs`. A field initializer runs its own value first, then the decorator initializers in application order. This follows the proposal README; the spec PR text would put them before the value. Test file: `tests/decorators.rs`.
- `90c13f2`, `4b1857f`: several realms in one runtime, and `$262.createRealm`. `Code.realm` and `Kind::Native(id, realm)` say which realm a function runs in. The interpreter switches realm (`Vm::enter_realm`, in `src/realms.rs`) on a change of code in `load_top!`, at dispatch entry, around a built-in of another realm (`builtins::call_native_in_realm`), and back when `run_entry` returns. GetFunctionRealm (`Vm::function_realm`) picks the prototype fallback of constructors (`intrinsic_in_realm_of`, `translate_intrinsic`), of generator objects and of lazily made `prototype` objects. ArraySpeciesCreate ignores another realm's `%Array%`, and another realm's `eval` is an indirect eval. `Runtime::define_realm_creator(name, setup_script)` replays the host globals into each new realm. Inactive realms are GC roots and share the job queue. Realms are never freed. On a microbenchmark of cross-function and native calls, instruction count rose 0.75% (cachegrind); fib/sum timings did not change. Test file: `tests/realms.rs`. Across all of Test262, 248 of the 284 `createRealm` tests now pass. Of the 36 left, all outside the gate, some errors should come from the callee's realm: a class constructor called without `new`, a derived constructor's return checks, and the sloppy `this` of a cross-realm call.

**Verification run here:**
- Gate subsets (`full262.sh` equivalents) at `4b1857f`: **30,387 pass / 109 fail**, no regressions at any step (`6512d1c`: 30,320 / 176; `c2b0634`: 30,300 / 196). At `a587745` the same subsets had 726 failures and 817 skipped module tests; modules now run.
- Each code commit passed `cargo fmt`, `cargo clippy -p acro-ecma --all-targets -D warnings`, `cargo test -p acro-ecma`, and `cargo test -p acro-ecma --example parity_bench`. `feee1b6`, `2053c0b` and `f2d4ae2` had focused checks only; the following full gates covered them.
- Not run this session: `scripts/check-local.sh`, `scripts/acro-ecma-es2026.sh`, workspace-wide tests.

**Remaining failures (109): all are Atomics tests that use `$262.agent`** (`Atomics/wait`, `notify` and `waitAsync`, BigInt variants included). They need:
1. SharedArrayBuffer bytes in a thread-shared block (today a buffer's bytes are heap elements, one `Value` each), reached through `typed_array.rs` `read_bytes`/`write_bytes`/`buffer_len` and the direct element loops in `typed_array_builtins.rs` (slice, copy, resize, grow).
2. A waiter list per shared block, so that `Atomics.wait`/`notify`/`waitAsync` work across agents; an async waiter notified by another agent must wake its own agent's event loop.
3. A host-function API that lets a host keep a callback (`receiveBroadcast`) and pass a shared block between runtimes.
4. In the runner: one thread per agent, `start`/`broadcast`/`getReport`/`report`/`receiveBroadcast`/`leaving`, and a main-agent `setTimeout` (used by `getReportAsync`).

**Next bounded target:** step 1 then 2, each its own commit with tests, then 3 and 4. Invariants: non-shared buffers keep their current speed; a shared block is freed when no buffer of any agent holds it.

**Constraints for the next agent:** no hosted CI and no new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`, and diff the ledger for every change.

---

## PR #19 oracle parity reached — 2026-12-15

**Commits** (each fast-forward on `acro-ecma/engine-2026-11`, each with tests unless noted):
- `8243921` evaluates `import()` to a rejected promise (no module loader yet).
- `3a2db7a` gives the Test262 runner a host `$262` (`global`, `gc`, `detachArrayBuffer` via `ArrayBuffer.prototype.transfer`) in `examples/test262.rs` `HOST_PRELUDE`. Ledger +273.
- `b5988cd` runs ToIndex(length) before the detach check in typed array construction from a buffer.
- `13a9437` describes a nameless thrown object by its constructor name, in `describe_thrown` and in the runner's oracle side.
- `89ffa5b` adds `Instr::HasGlobal`: a strict assignment to an undeclared global resolves the reference before evaluating a non-inert value. The handler is a non-inlined `has_global`; release timing was within noise.
- `6b0587f` ends a `get`/`set` field at a newline before `*`, and rejects generator/async accessors.
- `310f3d0` converts computed destructuring keys with ToPropertyKey right after evaluation, and resolves `with` names before reading the value.
- `0e37f2b` rechecks `with`-object writes with HasProperty in both modes (throws only when strict).
- `8600b3e` adds immutable ArrayBuffers (`transferToImmutable`, `sliceToImmutable`, `immutable`), the typed array/DataView/Atomics write rejections, and the `TypedArray.from` ordering. Test file: `tests/immutable_array_buffer.rs`.
- `dfe4c20` truncates relative slice positions before counting from the end.
- `ea16048` keeps lone surrogates of eval and `Function` source in literals (`JsStr::to_source_text`, `Lexer::with_lone_surrogates`).
- `a587745` supports properties of strings in v-flag RegExps. `scripts/generate-unicode-sequences.mjs` generates `src/unicode_sequence_data.rs` from the MIT `@unicode/unicode-17.0.0` package. Class-string repetition is iterative. Test file: `tests/regexp_properties_of_strings.rs`.

**Verification run here:**
- Ledger at `a587745`: **28,953 pass / 726 fail / 817 skip**, up from 28,408 / 1,271 / 817 at `c3aa280`. No regressions at any step.
- **Oracle parity gaps: 0.** No test passes in QuickJS-NG and fails in acro-ecma.
- Each commit passed fmt, clippy `-D warnings` and `cargo test -p acro-ecma`.
- `sh scripts/check-local.sh` exited 0 at `a587745`.
- `bash scripts/acro-ecma-es2026.sh --no-test262` exited 0 at `a587745`.

**Remaining failures (all also fail in the oracle):**
- dynamic `import()` and module loading: about 435 (needs module records and a runner host loader);
- Atomics tests needing `$262.agent`: about 112 (needs threads/agents);
- `$262.createRealm`: about 67, and `$262.evalScript`: about 10 (need a host-function API, which acro-ecma lacks);
- proper tail calls: about 34;
- decorators: about 25;
- `grammar-field-accessor`: 2;
- `RegExp/prototype/Symbol.replace/coerce-global.js` (uses `print`).
- 817 module-flag tests are skipped by the runner.
- Outside the gate's subsets, `test/built-ins/ArrayBuffer` still fails `isView` with DataView (3), `data-allocation-after-object-creation` and `resize/coerced-new-length-detach`.

**Next bounded target:** a native host-function API, so the runner can define `$262.evalScript`/`createRealm`; or module records with a runner host loader for `import()` and module-flag tests. Invariant: keep `Instr` at 8 bytes and keep rare-path code out of `Vm::run`'s hot arms.

**Constraints for the next agent:** no hosted CI and no new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`, and diff the ledger for every change.

---

## PR #19 using declarations and direct eval — 2026-12-15

**Commits** (each fast-forward on `acro-ecma/engine-2026-11`, each with tests):
- `524a312` attaches a label to a `for`-`in`/`for`-`of` loop itself, so `continue L` naming that loop works. It was a SyntaxError before; Test262 had not exercised it.
- `1157a14` implements `using` and `await using` (blocks, function bodies, `for (;;)` and `for`-`of` heads):
  - the parser takes `Dispose` on declarators and `ForInStmt`;
  - the compiler shares a protected-region helper (`protected`) with `try`/`finally` and adds `with_disposal`/`dispose_resources`;
  - the VM adds `UsingScope`, `AddDisposable`, `DisposeStep`, `DisposeError` and `DisposeEnd`, with records in `disposable.rs`.
  - Test file: `tests/using_declarations.rs`.
- `9394cdc` parses strict direct eval code as strict code.
- `2b70e14` runs direct eval in the caller's scope, in sloppy and strict code.
  - The free-name analysis decides which functions may call eval. In those (`FnState::captures_all`), every binding lives in the environment and the implicit bindings (`this`, `%home`, `%new.target`, `arguments`) always exist.
  - Each `eval(...)` call site records a `compiler::EvalScope`: the flattened visible bindings, `with` scopes, var scope, strictness and the parser's `ast::EvalContext`. It is stored by pc in `Code::eval_scopes`.
  - At runtime, `CallEval` calls `lib.rs direct_eval`. That function compiles the source against the snapshot as one enclosing synthetic function (`emit.rs direct_eval_code`), then runs it with `Vm::run_eval_code` on the caller's environment.
  - Sloppy eval `var`s go to one of three places: the global object; an existing var or parameter binding; or a per-function null-prototype object (`%evalvarsN`, `CreateVarObject`/`DeclareEvalVar`). That object is looked up as a `with` scope positioned at the var scope, so the function's own bindings never check it. Only functions that call eval directly in their own body get it.
  - EvalDeclarationInstantiation SyntaxErrors are implemented: a `var` over a lexical declaration; a redeclared parameter or `arguments` in parameter-default eval code.
  - `new.target`, `super` and `arguments` in class fields, and private names, follow the call site.
  - The old `strict_direct_eval` flag and `ScriptKind::StrictEval` were removed.
  - Test file: `tests/direct_eval.rs`.
- `c3aa280` makes `eval(...spread)` a direct eval (`CallEvalArray`).

**Verification run here:**
- Ledger: **28,408 pass / 1,271 fail / 817 skip** at `c3aa280`, up from 28,002 / 1,677 / 817 at `8e4bd11`. No regressions at any step.
- `language/eval-code`, the `using`/`await-using` statements and class elements are at full oracle parity.
- `sh scripts/check-local.sh` exited 0 at `c3aa280`. `bash scripts/acro-ecma-es2026.sh --no-test262` exited 0, but it ran during the `c3aa280` edit: its build may have mixed `2b70e14` with partial edits.
- Each commit passed fmt, clippy `-D warnings` and `cargo test -p acro-ecma`.
- Release timing of a global `var` loop that never calls eval (5 runs each): about 1% slower than `9394cdc`, within run-to-run noise. Before the eval paths moved into non-inlined `Vm::call_direct_eval`/`declare_eval_var`, the gap was a consistent 4%, so keep new rare-path logic out of the interpreter loop.

**Known gaps:**
- Eval source passes through `to_rust_string`, so a lone surrogate in eval source becomes U+FFFD. This breaks four `literals/regexp` tests that eval surrogate code units; a fix needs WTF-16 source.
- `(eval)(src)` is not treated as a direct eval.
- Eval `var`s in parameter defaults go to the eval-var object of the function scope, not a separate parameter environment.
- The Annex B catch-parameter exemption for eval `var` is not modelled.

**Remaining oracle-pass failures (231):**
- dynamic import and modules: 157;
- RegExp v-flag property strings: 46;
- immutable ArrayBuffer: 26;
- RegExp eval surrogates: 4.

Beyond parity, about 1,040 tests fail in both engines. Most are Atomics, TypedArray/DataView and `language/expressions`; a ledger breakdown by directory is the next survey.

**Next bounded target:** module records and dynamic `import()` (the largest remaining parity block), or the RegExp v-flag property-of-strings tables. Invariant: keep `Instr` at 8 bytes and keep rare-path code out of `Vm::run`'s hot arms.

**Constraints for the next agent:** no hosted CI and no new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`, and diff the ledger for every change.

---

## PR #19 global declarations, import syntax and script scope — 2026-12-15

**Commits** (each fast-forward on `acro-ecma/engine-2026-11`, each with a test file):
- `8b9e709` rejects `import`/`export` declarations in scripts as SyntaxErrors.
- `714cdd0` parses `import(...)` calls and checks their early errors. Examples: no specifier, spread, three arguments, an assignment or update target, `new import(...)`, and `import.meta` in a script. A script that has no early error still fails as `Unsupported: modules`; the parser defers that error (`Parser::unsupported_import`) so that any SyntaxError wins.
- `a30e82a` implements GlobalDeclarationInstantiation and EvalDeclarationInstantiation for the global object, in `lib.rs` `declare_globals`:
  - CanDeclareGlobalFunction/Var throw a TypeError before any binding is created;
  - indirect-eval bindings are configurable;
  - a configurable global is redefined by a function declaration;
  - strict indirect eval keeps its `var`s and functions local (`ScriptKind`);
  - templates list function names first (`CodeTemplate::global_functions`).
- `497d3b0` adds a script scope. A script's top-level `let`/`const`/`class` now live in the global declarative record: slots of the realm's `script_scope` object, mapped by `Vm::global_names` (`compiler::GlobalNames`).
  - The compiler resolves free names against it (`Loc/Source/Resolved::Script`, new `LdaScript`/`StaScript`).
  - `LdaGlobal`/`TypeofGlobal`/`StaGlobal`/`DeleteGlobal` check it first, for code compiled before the declaration.
  - Clashes are SyntaxErrors: let/let, let/var and var/let across scripts, and eval `var` against a script lexical. So are lexicals over non-configurable globals.
  - **Behaviour change for embedders:** redeclaring a top-level `let`/`class` in a later `Runtime::eval` on the same runtime is now a SyntaxError, as in browsers. Three `tests/language.rs` tests that reused one runtime now use a fresh runtime per eval.
  - VarNames are never removed on `delete` (a known gap).
- `6d2df3d` makes `eval(...)` in strict code that reaches %eval% run strict eval code (new `Instr::CallEval`, `Vm::strict_direct_eval`). The caller's scope is still not visible, so direct eval remains unsupported otherwise.
- `8e4bd11` raises RegExp nesting from 128 to 256 levels (255 groups). The deepest accepted patterns are tested to compile, match and drop on a 2 MiB stack in debug and release builds.

**Verification run here:**
- Pinned gate-subset ledger at `8e4bd11`: **28,002 pass / 1,677 fail / 817 skip**, up from 27,583 / 2,096 / 817. Each commit was ledger-diffed.
- Two pass→fail changes are recorded in the commit messages. Both tests had passed only because the engine lacked spec semantics:
  - `eval-code/direct/var-env-gloabl-lex-strict-caller.js` lost its pass at `497d3b0` and regained it at `6d2df3d`;
  - `eval-code/direct/global-env-rec-eval.js` lost its pass at `6d2df3d`. Its strict run needs a nested direct eval to see the outer eval's `var`, which only real caller-scope direct eval can provide.
- At `6d2df3d`, `bash scripts/acro-ecma-es2026.sh --no-test262` passed and `sh scripts/check-local.sh` exited 0. Every commit passed fmt, clippy `-D warnings` and `cargo test -p acro-ecma`.
- Rough timing of `497d3b0` against its parent on one machine (release `zz_eval`, two runs each):
  - a top-level `let` accumulation loop took 0.34 s, previously 0.44 s;
  - a function loop with a script lexical present took 0.20 s, previously 0.29 s;
  - a `var` loop that the change does not touch took 0.95 s, previously 1.34 s.
  - So part of the gain is codegen or layout noise; no slowdown was seen.

**Remaining oracle-pass failures (624).** All of them use subsystems this PR has not implemented:
- direct eval: 279;
- modules and dynamic import: 157;
- `using`/`await using`: 116;
- RegExp v-flag property-of-strings: 46;
- immutable ArrayBuffer: 26.

The DisposableStack built-ins already exist, so `using` syntax is the most contained next target. Direct eval needs caller-scope compilation and dynamic `var` injection, which is an architecture decision for the user.

**Constraints for the next agent:** no hosted CI and no new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`, and diff the ledger for every change.

---

## PR #19 in-scope Test262 parity fixes, second pass — 2026-12-15

**Scope:** the same rules as the section below. These are oracle-parity fixes outside direct eval, modules and dynamic import, and `using`. Each is its own fast-forward commit on `acro-ecma/engine-2026-11` with a regression test under `crates/acro-ecma/tests/`. The commits are `db6f49b`..`0196b55`, excluding the docs commit `563819a`.
- **Iteration and generators:**
  - an `instanceof` primitive is checked before `prototype` is read;
  - a lazy function `prototype` is created on its first write;
  - a sync `yield*` passes inner results through unread (`YieldRaw`, `DelegateCheck.raw`);
  - an iterator's `next` method is read once when it is opened. `GetIterator { record }` stores the iterator and `next` in `record`/`record + 1`, `IteratorNext` and `ArrayPatternStep`/`Rest` read `record + 1`, and native loops use `iterator_next_method` + `iterator_step(iterator, next)`.
- **Scoping and TDZ:**
  - a lexical binding stays in the TDZ through its own initializer (`Declarator.end`, `Decl.initialized_at`; pattern bindings in catch and for-in/of heads are always checked);
  - a for-in/of head is evaluated in a TDZ scope of the loop names;
  - the class name is in the TDZ during the heritage and computed keys;
  - `for (let …)` copies its environment before the first iteration;
  - a script lexical declaration of `undefined`/`NaN`/`Infinity` is a SyntaxError (compile-time; other non-configurable globals are not checked across scripts).
- **`with`:**
  - a call through a with-provided name gets the object as `this` (`load_name_with_receiver`);
  - assignments and `var` initializers resolve the reference before the value (`resolve_reference`);
  - reads recheck HasProperty (new `Instr::WithGet`).
- **Parser:**
  - `new tag\`x\``;
  - `async`<newline>`function`;
  - a parenthesized assignment target does not name functions (the value is wrapped in a one-element `Sequence`), and `({}) = 1` is rejected (`last_parenthesized` span);
  - `obj?.#x` (`Expr::OptPrivateMember`).
- **Classes:**
  - a class `prototype` is read-only;
  - private and computed field initializers name anonymous functions;
  - a default derived constructor forwards `%args` without iterating;
  - object pattern targets are evaluated before the property read;
  - `Symbol` has a throwing [[Construct]].
- **Runtime:**
  - an abrupt `finally` completes with its own value;
  - property sets on a primitive base go through the prototype chain (`put_primitive`);
  - destructured parameters give an unmapped `arguments`;
  - `ArrayBuffer.prototype.slice` uses SpeciesConstructor. This adds a generic `Vm::species_constructor` and a `realm.array_buffer_ctor`, which is traced.
  - PromiseResolve reads `constructor` (`resolve_value`).

**Verification run here:**
- At `0196b55`, the pinned Test262 gate subsets (14 subsets, 30,496 cases) were ledger-diffed after every commit with zero pass→fail regressions. Result: **27,583 pass / 2,096 fail / 817 skip**, up from 27,520 / 2,159 / 817.
- At `945206e`, and again at `f5ec092`, `bash scripts/acro-ecma-es2026.sh --no-test262` passed and `sh scripts/check-local.sh` exited 0. Every later commit was checked with fmt, `cargo clippy -p acro-ecma --all-targets -D warnings` and `cargo test -p acro-ecma`.
- Outside the gate subsets, before/after ledgers showed:
  - `test/built-ins/ArrayBuffer` + `SharedArrayBuffer`: +9 pass, no regressions;
  - `test/built-ins/Promise`, `AsyncFromSyncIteratorPrototype`, `AsyncGeneratorPrototype` and `Array/fromAsync`: +3, no regressions.

**Remaining oracle-pass failures, nearly all out of scope:**
- direct-eval based tests;
- module/import tests;
- `using`;
- RegExp property-of-strings and the RGI emoji sets;
- immutable ArrayBuffer;
- `$262.agent` Atomics;
- deep RegExp nesting (`S15.10.2.8_A3_T15/T16`, which hit the parser nesting limit);
- lone surrogates in eval'd RegExp sources (the source is UTF-8, so a WTF-16 source path is needed).

**Constraints for the next agent:** no hosted CI and no new PRs. Push fast-forward only to `acro-ecma/engine-2026-11`, and diff the ledger for every change.

---

## PR #19 in-scope Test262 parity fixes (parser, scoping, destructuring, classes) — 2026-12-15

**Scope:** fixes for cases the QuickJS-NG oracle passes and acro-ecma did not, excluding the subsystems the PR declares out of scope: direct eval, modules and dynamic import, and `using`/`await using`. Each fix is its own fast-forward commit on `acro-ecma/engine-2026-11` with a regression test file under `crates/acro-ecma/tests/`. Commits `1098e51`..`0a95c54`:
- **Parser early errors and sloppy identifiers:**
  - escaped contextual keywords and reserved `enum`;
  - statement-position declarations, and labelled functions now hoist;
  - class static block `await`, `return` and label rules;
  - strict-body retroactive parameter and name checks;
  - loop-head, catch, `delete`, arrow and async-method early errors;
  - sloppy `let`, `yield` and `let:` as identifiers, shorthand properties and arrow parameters;
  - `super` in method parameter defaults;
  - template `\1`-`\9` and `\0<digit>` (SyntaxError untagged, cooked `undefined` tagged);
  - CoverInitializedName and duplicate `__proto__` as deferred cover errors.
- **Function scoping:**
  - parameters with defaults are bound in order, with a TDZ (`BindingKind::Param`);
  - bodies of functions with defaults get their own var scope (`has_separate_body_scope`);
  - `var arguments` keeps the arguments object;
  - async functions reject their promise on parameter errors (`AsyncStart` now precedes parameter initialization);
  - suspended frames keep TDZ holes across `yield`/`await` (generator.rs `restore_frame`).
- **Destructuring:**
  - nested `[{} = v] = ...` defaults;
  - array-pattern iterators close on a generator `return()` (a pattern `JumpContext` with `skip_when_closing`);
  - property targets are evaluated before each iterator step.
- **Classes and objects:**
  - DefinePropertyOrThrow for methods and accessors (static `['prototype']` throws);
  - derived-constructor result checks moved to an epilogue outside the body's handlers;
  - private elements are rejected on non-extensible objects and on reinitialization;
  - named function expression bindings are immutable;
  - `SetFunctionName` for computed keys and `get `/`set ` accessor names;
  - `__proto__: v` uses [[SetPrototypeOf]] via `SetLiteralPrototype`, while shorthand and method `__proto__` are own properties.
- **Runtime:**
  - `delete` with a nullish base throws;
  - legacy `caller`/`arguments` apply only to plain sloppy functions;
  - `==` uses the ToPrimitive hint `"default"`.

**Verification run here at `0a95c54`:**
- `bash scripts/acro-ecma-es2026.sh --no-test262` printed `ES2026 gate passed`.
- `sh scripts/check-local.sh` exited 0.
- Pinned Test262 (`d53ebc8b`, the gate's 14 subsets, 30,496 cases) was run with `cargo run --release -p acro-ecma --example test262 -- --test262 target/test262 --subset ... --ledger`. The ledger was diffed after every commit, with zero pass→fail regressions. Result: **27,520 pass / 2,159 fail / 817 skip**, up from 27,145 / 2,534 / 817 at `6e6fdd8`. The strict gate remains red, because the remaining failures are dominated by the out-of-scope subsystems above, the RegExp property-of-strings data, and cases the oracle also fails.

**Not performed:** the A39 benchmark, fuzzing, and a run of the strict gate script itself. The ledger measurement above uses the same runner and subsets.

**Known remaining in-scope gaps (next bounded targets):**
- sync `yield*` must pass the inner result object through without reading `value`: add a raw-yield variant and a sync mode in `delegate_check`;
- OrdinaryHasInstance must return false for a primitive before reading `prototype`;
- the generator default prototype when `g.prototype` is not an object;
- `with`-object method calls must use the object as `this`;
- `new tag\`x\`` precedence;
- a global `let undefined` must throw SyntaxError (restricted global);
- an anonymous function in a static private field is named `#field`;
- `obj?.#m`;
- RegExp literals with lone surrogates;
- `for (let ...)` per-iteration copies (`scope-body-lex-open`);
- parenthesized assignment targets (`(f) = function(){}` must not name `f`), which needs a parenthesization flag in the AST.

**Constraints for the next agent:** do not add hosted CI, do not open new PRs, and keep fast-forward pushes to `acro-ecma/engine-2026-11`. Measure each change with a ledger diff against the previous ledger, and accept no pass→fail regressions.

---

## PR #19 first toolchain-verified gates: compile repair, three engine test fixes, workspace test/lint fixes — 2026-12-15

**Why this pass:** earlier handovers on this branch were written without a Rust toolchain. With `cargo 1.97.0` available here, the head `77ef742` **did not compile**. Commit `6b37535` inserted the `Error.prototype.stack` accessors between `pub(crate)` and `fn create_error`, which left a syntax error and made `create_error` private. Nothing claimed for that range had been compiled.

**Commits (fast-forward on `acro-ecma/engine-2026-11`):**
- `6e5bc4a` restores `pub(crate) fn create_error`. The internal SuppressedError (disposal) and AggregateError (`Promise.any`) builders now call `create_error_with_prototype`, so they never consult a stale native newTarget.
- `fcf2d0f` is a rustfmt-only sweep (`builtins.rs`, `ops.rs`, `parser.rs`, `promise.rs`).
- `31575c4`: the generic native construct path (`Vm::construct_on_stack` → `adopt_prototype`) re-read `newTarget.prototype` after constructors that already perform GetPrototypeFromConstructor. The second read was observable (`pmcp` instead of `pmc`, and SuppressedError called the getter twice). The new `builtins::resolves_own_prototype_id` exempts the Error family, AggregateError, SuppressedError, DataView, Promise, (Async)DisposableStack and Object.
- `9df92ab`: a mapped arguments index made non-enumerable or non-configurable lives as a named property but stays mapped. `arguments[i] = v` updated only the slot, so mapped reads returned the old parameter value. The write now updates the binding first (ECMA-262 10.4.4.4).

- `efac31d` (`acro-script`, pre-existing on `main`): `stack_limit_turns_recursion_overflow_into_an_engine_error` assumed `recurse(16)` overflows a 32 KiB QuickJS stack. With rustc 1.97 those frames fit. The test now recurses 10,000 deep and asserts `RangeError: Maximum call stack size exceeded`.
- `5bbe350` (`acro-browser`, pre-existing on `main`): `worker_publishes_form_submission_with_task_and_generation_bound_nodes` shut down as soon as the form submission arrived. The worker publishes that before the task checkpoint, so under full-suite load it reported `discarded_active_task: true` (it failed 3 of 3 full-suite runs on `main`). It now also waits for the task's dispatch result (6 of 6 full-suite runs pass).
- `style: satisfy clippy 1.97 question_mark lint` (`acro-style`, pre-existing on `main`): three `else if let Some(..) .. else { return None }` chains became `?`, with unchanged order. Workspace clippy `-D warnings` was red without it.

**Before:** `cargo fmt --check` failed with a parse error, and `cargo check` failed with E0425/E0603. Once it compiled, `cargo test -p acro-ecma --all-targets --no-fail-fast` had 3 failures: two in `error_stack_accessor` and one in `mapped_arguments_descriptors`.

**After (run here):** `bash scripts/acro-ecma-es2026.sh --no-test262` printed `ES2026 gate passed`. That covers fmt, check, all 21 targeted suites, `cargo test -p acro-ecma --all-targets` with 0 failures (105 lib unit tests, 268 language tests and the rest), `cargo clippy -p acro-ecma --all-targets -- -D warnings`, and `assert-no-ci.sh`. `cargo test --workspace` passed (88 test binaries, 0 failures), as did `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`. The full `sh scripts/check-local.sh` then passed end to end (exit 0, 96 test binaries ok, clippy clean). `cargo test --workspace --all-targets` also runs the browser layout benches in debug mode. That is very slow, so it was stopped after 64 binaries had passed and was not used as evidence.

**Pinned Test262 gate, run here at `6e6fdd8` (Test262 `d53ebc8b`, 30,496 cases):** **27,145 pass / 2,534 fail / 817 skip**, up from 26,857 / 2,822 / 817 in the last user ledger. The strict gate remains red (exit 1). Of the non-passes, 1,479 failures are cases the QuickJS-NG oracle passes. The other 1,055 failures and all 817 skips (the `module` flag; the runner cannot execute module tests) are cases the oracle does not pass either. Largest parity gaps: dynamic import 531, direct eval 177, class statements 98 and expressions 54, `await-using` 64 and `using` 46 (the inventory dates these to ES2027), object expressions 57, for-of 46, RegExp unicodeSets 39. Reaching the strict zero-fail/zero-skip gate needs whole subsystems: a module loader and dynamic import, direct eval, `$262.agent` for Atomics.wait/waitAsync/notify, and explicit resource management. It also needs a decision on whether cases the oracle fails and post-2026 proposals belong in the bar.

**Not performed:** the A39 release benchmark, fuzzing and OOM fault injection.

**Next bounded target:** close oracle-pass gaps by root cause, starting with direct eval (177) or the module loader plus dynamic import (531). Measure with `bash scripts/acro-ecma-es2026.sh --test262 target/test262`. Keep the gate strict, do not add hosted CI, and do not open new PRs.

---

## PR #19 verified +52 Test262 improvements and DataView constructor follow-up — 2026-11-08 (latest)

**Received and verified evidence:** user-run `Archive(1).zip` and transcript at `b027dee`: all Rust source gates, formatting, 6/6 TypedArray resize locale, full all-target tests and Clippy passed. Test262 now **26,857 pass, 2,822 fail, 817 skip** (same 30,496 cases); exactly 52 former failures passed and no new failures. New A39 HTML reports 183/183 correctness pass; approximate per-suite ratios: 170 differential fresh-runtime `0.807×`, 13 workload `1.069×` (QJS/Acro). Performance/peak-RSS/replacement readiness still not certified.

**Root-cause-confirmed next fix:** `DataView` constructor omitted observable `newTarget.prototype` access, so two pinned Test262 tests that resize the buffer in that getter did not throw expected RangeErrors. Fix reads prototype, uses it for the resulting view, revalidates offset/byteLength after potential shrink/detach, and maintains GC-traced temporary roots for buffer/prototype/result during native allocations. Added `data_view_newtarget` integration tests and gate routing; Rust confirmation pending user rerun. Browser integration stays excluded. Do not weaken the strict Test262 gate.

Run:
```bash
git pull --ff-only
cargo test -p acro-ecma --test data_view_newtarget
bash scripts/acro-ecma-es2026.sh --no-test262
bash scripts/acro-ecma-es2026.sh --test262 target/test262
bash scripts/acro-ecma-es2026.sh --no-test262 --with-benchmark
```

---

## PR #19 TypedArray resize regression correction — 2026-11-08 (latest)

**User-run result:** Four of five tests in `typed_array_resize_locale` passed; `index_of_and_last_index_of_skip_absent_typed_array_indices` returned `false` because its assertion incorrectly expected `array.includes(undefined)` to be `true` **after** a length-tracking TypedArray's resizable buffer was reduced to zero. ECMA-262 2026 §23.2.3.16 explicitly returns `false` when current `len` is zero. This is a **test expectation defect**, not evidence that `indexOf`/`lastIndexOf` was wrong.

The follow-up commit corrects the final assertion, makes `indexOf` and `lastIndexOf` use *independent* buffers so each conversion genuinely triggers its own resize, and adds a positive `includes` test for shrink *during* `fromIndex` conversion (initial length remains 4; absent entries are subsequently read as undefined). No engine semantics or runtime allocation paths changed.

Run:
```bash
cargo test -p acro-ecma --test typed_array_resize_locale
bash scripts/acro-ecma-es2026.sh --no-test262
```

Strict pinned Test262 and release benchmark remain unverified against the post-fix head. Stay on `acro-ecma/engine-2026-11`; no branch switching or hosted CI.

---

## PR #19 post-Test262 differential source fixes — 2026-11-08 (latest)

**Branch retained:** `acro-ecma/engine-2026-11`, no checkout/merge. The user-supplied `Archive.zip` pinned to Test262 `d53ebc8b1931d9f1541e43d59650776e4b766248` contains 30,496 cases (Acro 26,805 pass, 2,874 fail, 817 skip); 1,819 Oracle-pass/Acro-fail, 1,055 both fail, eight Acro-only passes. These numbers are **baseline at `b6bbfc5a`**, not new post-fix measurements.

Four fast-forward source commits address confirmed cross-cutting defects:
- `c2927ae`: IteratorClose original-error preservation, reentrant and moving-GC roots, Map/Set cleanup regression tests.
- `3ad95ec`: TypedArray `toLocaleString` element hooks and exceptions, resize-aware `join`/index searches, five new regression tests.
- `07b749a`: Abstract %TypedArray% constructor has [[Construct]], `.with` index checked after value coercion against current view, five regression tests.
- `038a93d`: Validate TypedArray iterator receiver and buffer bounds before creating entries/keys/values iterators, three regression tests.

A reproducible `scripts/acro-ecma-test262-gaps.sh` report and `docs/evidence/acro-es2026-test262-gap-inventory-2026-11-08.md` inventory are being added in the final documentation commit. In the managed environment **Rust/cargo were unavailable**, so new code is not claimed compiled; `bash -n` and archived ledger reporter were locally verified.

Run in order on the existing PR branch:
```bash
git pull --ff-only
bash scripts/acro-ecma-es2026.sh --no-test262
bash scripts/acro-ecma-es2026.sh --test262 target/test262
bash scripts/acro-ecma-test262-gaps.sh target/acro-es2026-gate/test262-ledger.tsv
bash scripts/acro-ecma-es2026.sh --no-test262 --with-benchmark
```

Keep the gate strict, do not claim completion: 966 dynamic-import, 177 direct-eval, 290 class, remaining TypedArray/Object/RegExp, 433 `$262`-mentioning harness cases and 817 skips are unresolved at baseline; browser integration excluded. Future-edition `using`/`await using` and stage-2.7 immutable ArrayBuffer are documented separately, not suppressed. Production memory/RSS, fault injection, interrupt safety, release A39 parity and whole-suite correctness still need evidence. See the machine-readable inventory and preserve the user's new ledger for the next root-cause pass.

---

## PR #19 pinned Test262 subset routing correction — 2026-11-08 (latest)

**User-reported blocker:** The source gate was green, but `bash scripts/acro-ecma-es2026.sh --test262 target/test262` stopped before the conformance runner with `Missing required Test262 subset: test/built-ins/Float16Array`. This was a **test script path error**, not an engine failure. Test262's Float16 coverage is represented by the generic `test/built-ins/TypedArray` and `test/built-ins/TypedArrayConstructors` suites and the `DataView`/`Math` feature tests, rather than a `Float16Array` root directory. The official Test262 `WEB_FEATURES.yml` `float16array` record lists `DataView/prototype/getFloat16`, `setFloat16`, and `Math/f16round`, and notes that generic typed-array constructor tests cover constructors in parallel.

Commit `f3b0982d57243b8ad988ce0e661997340900e9b9` replaces the nonexistent Float16Array path with the generic typed-array suite paths. It also makes `scripts/acro-ecma-es2026.sh` record any genuinely missing Test262 directories in `target/acro-es2026-gate/test262-missing-subsets.txt`, run all **available** subsets, emit the regular TSV ledger and summary, then fail the strict readiness gate if a required directory is missing or any case fails/skips. This prevents silent scope loss while preserving useful diagnostics in one run. The script passed `bash -n` locally and was fetched back exactly from GitHub; full Test262 execution must be confirmed by the user.

**Next local command on the existing PR branch:**

```bash
git pull --ff-only
bash scripts/acro-ecma-es2026.sh --test262 target/test262
```

Collect `target/acro-es2026-gate/test262-ledger.tsv`, `test262-summary.txt` and `test262-missing-subsets.txt` even if the strict gate is red. No branch switch, hosted CI, or ES2026 conformance certification.

---

## PR #19 source gate green — user-run evidence on 2026-11-08 (latest)

The user supplied the complete rerun of `bash scripts/acro-ecma-es2026.sh --no-test262` after commit `f130fcca`. The script completed successfully with the final line `ES2026 gate passed. Evidence: target/acro-es2026-gate`. It passed `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, the four targeted regression suites (`uint8_coding` 5/5, `float16` 3/3, `set_mutation` 3/3, `reflect_get_receiver` 1/1), `cargo test -p acro-ecma --all-targets` (including 105 library unit tests and the remaining integration/example suites shown in the log), `cargo clippy -p acro-ecma --all-targets -- -D warnings`, and `bash scripts/assert-no-ci.sh` (`no hosted CI configuration present`). The standalone Clippy command also completed without warnings/errors. **No code fix is required for this new log.**

The 13-workload debug test bench still reported **0.46x** geometric mean (all cases slower than QuickJS-NG), with larger Acro managed-heap figures in that bench. This is **not** the optimized release A39 parity benchmark; do not promote this result to a release readiness claim. The pinned Test262 subset/full ledger, module/agent harness and A39 HTML/evidence were not included in this log. Release obligations on conformance, native memory, runtime fault safety and performance remain open.

**Next local execution:**
```bash
bash scripts/acro-ecma-es2026.sh --test262 target/test262
```
The checkout must be pinned at `d53ebc8b1931d9f1541e43d59650776e4b766248`. The suite intentionally fails on any skipped or nonpassing Acro case. For an independent optimized A39 measurement, use `bash scripts/acro-ecma-es2026.sh --no-test262 --with-benchmark` and inspect `target/acro-es2026-gate/acro-a39-es2026.html`. These gates must not be considered complete until the user returns their execution evidence. Browser integration remains excluded; existing PR branch unchanged.

---

## PR #19 local Rust gate results and strict Clippy remediation — 2026-11-08 (latest)

**User-executed evidence:** The corrected `uint8_coding` integration tests passed 5/5. The source gate passed `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, the four targeted regression suites (`uint8_coding` 5/5, `float16` 3/3, `set_mutation` 3/3, `reflect_get_receiver` 1/1), and `cargo test -p acro-ecma --all-targets` (the full unit/integration/example/bench target run shown in the attached log). The standalone `test262` example emitted six dead-code warnings for its reusable parity-report interface. The 13-workload bench target reported a **0.46x geometric-mean speedup relative to QuickJS-NG** (i.e. slower), with all 13 workloads <1.0x; these figures are from a debug-profile `cargo test --all-targets` execution and **do not establish the A39 optimized performance gate**. No full Test262 or A39 HTML result was supplied.

The gate stopped at `cargo clippy -p acro-ecma --all-targets -- -D warnings` with three strict lint errors: two manual multiple-of-4096 checks in `uint8_coding.rs`, and seven `Option<&mut T>::as_deref_mut()` uses in `lib.rs` (Clippy reported one site). Commit `f130fcca80c1fe5a841ff4a29045c45fa6e35b4c` changes all relevant 4096 checks to equivalent power-of-two bitmasks, uses `Option::as_mut()` for reborrowed profiler access, and narrowly suppresses dead-code warnings on six shared Test262/HTML report items in the standalone example. All three source files were fetched back exactly from GitHub. No engine JS semantics were intentionally modified. **This patch is not Rust-run in the agent environment**, which has no Rust toolchain.

**Next on the same PR branch:**
```bash
git pull --ff-only
cargo clippy -p acro-ecma --all-targets -- -D warnings
```
If clean, continue `bash scripts/acro-ecma-es2026.sh --no-test262`, then the selected/full Test262 ledger and A39 release benchmark. Do not merge or declare ES2026/production readiness: modules, eval, agents, RegExp string properties, GC/OOM, full conformance, 1.3x geomean and per-case performance/memory remain open. No browser work or hosted CI was attempted.

---

## PR #19 Uint8 conversion regression correction — 2026-11-08 (latest)

**User-reported targeted Rust test gate:** `cargo test -p acro-ecma --test uint8_coding` compiled and ran five tests; three passed and two failed. Failures were **incorrect test expectations**, not observed engine misbehavior. For `setFromBase64('Zm9v!')`, a destination of length three is completely filled by `Zm9v` and deliberately stops before examining `!`; it must return `{read:4,written:3}`. A destination of length four instead throws a `SyntaxError` after partially writing `666f6f00`. For resizable buffers, `new Uint8Array(buffer)` is length-tracking and valid but empty after a shrink to zero; `new Uint8Array(buffer,0,2)` is fixed-length and becomes out of bounds, so `toBase64` must throw `TypeError` after the option getter shrinks the buffer.

Commit `b2efb60eb92aedcf7916b4cf769be64a8e9a5975` fixes both expectations and adds affirmative regression tests of the corresponding successful behavior, preserving the existing branch and engine semantics. The test source was read back exactly from GitHub. This agent environment lacks Rust tooling, so the revised cases need execution by the user.

**Next command (existing branch):**

```bash
git pull --ff-only
cargo test -p acro-ecma --test uint8_coding
```

If green, continue the complete source gate `bash scripts/acro-ecma-es2026.sh --no-test262`. No hosted CI, benchmark, or Test262 evidence was generated in this correction pass.

---

## PR #19 first local gate result and formatting correction — 2026-11-08 (latest)

The user ran all four commands from `scripts/acro-ecma-es2026.sh`; every invocation stopped at the **same first gate**, `cargo fmt -p acro-ecma -- --check`. The attached local log contains 18 distinct formatting hunks across six files; no Rust compilation, tests, Test262 or benchmarks executed after this failure.

Commit `ce07ee8497156ccba381584f205e7c2738937798` applies **all 18 exact rustfmt changes** from the local log, changing `collections.rs`, `typed_array.rs`, `typed_array_builtins.rs`, `uint8_coding.rs`, `tests/float16.rs`, and `tests/uint8_coding.rs`. All files were fetched from GitHub after the commit and matched the expected formatted content exactly. This agent environment does not have `cargo`, `rustc` or `rustfmt`; the formatting correction is therefore source-verified, not yet locally executed.

**Next action on the existing branch only:**

```bash
git pull --ff-only
bash scripts/acro-ecma-es2026.sh --no-test262
```

If the source gate passes, run the other Test262 and benchmark commands recorded below. No branch switch or hosted CI was performed.

---

## PR #19 ES2026 implementation and local validation handover — 2026-11-08 (current)

**Branch:** `acro-ecma/engine-2026-11` (unchanged; no branch switch or hosted CI). **Scope:** language/runtime/standard library; browser integration explicitly excluded. **Status: implementation partial, NOT production/ES2026 ready and NOT Rust-verified.** The user's final benchmark is pending. This environment has no `rustc`, `cargo` or `rustfmt`; no Rust test, Clippy, Test262, OOM or A39 performance evidence was produced here. The newly added shell gate passed `bash -n` only. GitHub read-back confirmed exact source content after writes. Node cross-check of the Float16 rounding algorithm exercised 99,952 test inputs and matched its DataView implementation, but is not a substitute for compiled engine tests.

### Completed focused commits on the existing PR

- `73eaadf`: repair numeric-key `Reflect.get` explicit receiver forwarding; add regression.
- `b17c729`: repair Set membership operations under live mutation; no full snapshot; add regressions.
- `80a99fb`: implement six ES2026 Uint8Array Base64/hex conversion methods, option order, strict/loose/stop tails, partial writes, native work charging, and `tests/uint8_coding.rs`.
- `7affcfd`: implement Float16Array, IEEE-754 binary16 conversion, DataView getFloat16/setFloat16, non-atomic classification, and `tests/float16.rs`.
- `8c6006b`: add `scripts/acro-ecma-es2026.sh`, refusing wrong branches and providing source/targeted/full tests, Clippy, pinned Test262 ledger with fail-on-skip and fail-on-nonpass, optional A39 benchmark, provenance.
- `cb678c9`: bound temporary Base64/hex buffers and output string allocation to heap ceiling; avoid native Vec overgrowth past budget.

### Run on the exact existing branch

1. `bash scripts/acro-ecma-es2026.sh --no-test262` — formatting, compilation, targeted regression tests, full Rust target tests, Clippy; **expected first step** for catching source-only errors.
2. `bash scripts/acro-ecma-es2026.sh --test262 target/test262` — runs selected suites, produces `target/acro-es2026-gate/test262-ledger.tsv`, fails if any case fails or is skipped. The checkout must be at `d53ebc8b1931d9f1541e43d59650776e4b766248`; `test/language` is intentionally included.
3. `bash scripts/acro-ecma-es2026.sh --full-test262 --test262 target/test262` — all language and built-in cases. This will remain red until the module and agent harness support and remaining semantic gaps are complete.
4. `bash scripts/acro-ecma-es2026.sh --no-test262 --with-benchmark` — A39 report even if the current conformance gate remains red; this is the user-run final benchmark.

**No source gate has been run successfully in this environment**; do not interpret code presence as test success or production certification. In particular, source-level changes must be adjusted if the user's first `cargo fmt`/`cargo check` reports errors.

### Remaining P0/P1 gaps (must not be marked complete)

- Full native ECMAScript module graph, import/export/link/evaluate/live bindings, dynamic import, top-level await, import attributes and JSON modules, and module Test262 harness.
- Direct eval caller-scope binding; language grammar/early errors/private-class edge cases; Function source-text preservation/constructor parsing; Annex B semantics.
- Atomics.waitAsync and shared-memory agent wait/notify queues and the Test262 `$262.agent` host.
- RegExp `v` Unicode string properties; backtracking complexity/correctness; unresolved RegExp and TypedArray parity.
- Exact memory budgets and failure-safe cleanup for compilation/GC scratch, Promise jobs, weak refs, atom/shape lifetime, and native stack; full fuzz/GC fault injection.
- Full current-head Test262 and differential measurements, no unexplained skips, and the stipulated 1.3x geomean, >=1.0x per-case QuickJS-NG throughput, heap and RSS measurements.

**Next execution rule:** remain on the PR branch, first run the source gate and correct any failures; then measure current-head Test262 and benchmark. Do not merge or assert full ES2026 readiness while these blockers remain.

---

## PR #19 ES2026 readiness corrections and verification blocker — 2026-11-08 (latest)

**Target:** Implement the attached ECMAScript 2026 gap-closure program on the existing PR #19 branch `acro-ecma/engine-2026-11`, excluding browser integration, while preserving correctness, robustness, memory limits and throughput. No new branch, PR, hosted CI or shipped-engine switch. **Outcome:** two bounded, source-reviewed correctness fixes; **the full readiness target is not complete or verified**. Do not label this work an ES2026 conformance handover.

**Repository and commits:** The reviewed starting head was `e02d22a6487eb7c45599c951641b9edefd3d6c84`. The following commits were applied by fast-forward, with readback from GitHub matching the intended full files:

1. `73eaadfde6cae2abcd2b6ab4f51c3efaf7578ada` — `ecma: forward Reflect.get receiver for numeric accessors`. A numeric `Key::Index` now uses the existing prototype-aware `Vm::get_with_receiver` path, so indexed own/inherited accessors receive the explicit receiver. The existing named-key fast path remains unchanged. New `tests/reflect_get_receiver.rs` covers numeric accessor, prototype, data-index and transparent Proxy cases.
2. `b17c729cd5c622b5f7812ea9558d9090119f5fa7` — `ecma: visit live Set data during set-like mutation`. `isSubsetOf` and the receiver-iterating arm of `isDisjointFrom` now walk live SetData slots, skipping tombstones and observing appended entries through callbacks. They avoid allocating a full element snapshot, and `union` avoids a redundant Vec clone. New `tests/set_mutation.rs` covers inserted and removed entries.

**Evidence actually obtained:** GitHub connector readback matched both edited Rust files and both new test files; prior and proposed property traversal were statically inspected. Node.js v24.22.1 reference probes returned `42` for own/inherited numeric Reflect getters and confirmed `isDisjointFrom=false` and `isSubsetOf=true` with observed callback sequence `1,2`; removal was skipped as expected. The published A38 gate predates these changes. No browser integration was attempted.

**Verification not performed / exact blocker:** This managed executor contains neither a local checkout of this private repository nor `cargo`, `rustc`, or `rustfmt`. GitHub access exists through the connector but the shell has no authenticated Git clone, and no Rust toolchain or approved package installer is present. Therefore **neither new integration test was compiled or run**, and no post-change formatting, Clippy, Test262, differential, A39, fuzzing, allocation-fault, peak-RSS or throughput run is claimed. The project's proof rule forbids certifying broad behavior-changing architectural work from source-only review. Earlier A39 engine changes also remain Rust-unverified on this executor.

**Before / after and risks:** Before, Reflect numeric-index access discarded the explicit receiver; after, it forwards it through the generic `[[Get]]` traversal. Before, the two Set predicates used a stale Vec snapshot of the receiver; after, live entries are visited and that snapshot allocation is absent. New code is deliberately narrow and uses existing GC-owned handles; callback-driven Set iteration can still grow unboundedly under adversarial user mutation, so interrupt/tick behavior must be exercised when Rust is available. There are no measured speedups or memory deltas.

**Next bounded target and first commands:** On a host with Rust >=1.87, stay on `acro-ecma/engine-2026-11` and run:

```sh
git fetch origin acro-ecma/engine-2026-11
git pull --ff-only origin acro-ecma/engine-2026-11
cargo fmt --all -- --check
cargo test -p acro-ecma --test reflect_get_receiver --test set_mutation
cargo test -p acro-ecma --all-targets
cargo clippy -p acro-ecma --all-targets -- -D warnings
bash scripts/acro-ecma-a39.sh
```

Resolve any concrete compilation, formatting, semantic or benchmark regression before further P0 changes. Then continue all applicable items in the user-attached ES2026 gap analysis as one sustained program with separate verified commits: all six Uint8Array Base64/hex APIs; Float16Array/DataView; host-independent modules, dynamic import, top-level await and import attributes/JSON; direct eval; Atomics.waitAsync and agents; Unicode RegExp string properties; remaining grammar/function-source/typed-array/collection gaps; native-memory and GC/PROMISE-OOM hardening; full applicable Test262 inventory/fuzzing and QuickJS-NG throughput/peak-memory gates. Each needs normative tests and bounded allocations; do not infer conformance from existence of registrations.

**Why stopping:** Without executable Rust verification this environment cannot safely certify or merge the broader changes demanded by the attached plan; two small source-level corrections were the independently justifiable scope. This is an explicit verification/resource blocker, not an assertion of completion. The user will provide the final benchmark after a green source gate. Keep the PR open, do not create another PR, do not switch branch, and keep hosted CI absent. The shipped engine remains QuickJS-NG.

---

## PR #19 A38 -> A39 QuickJS-NG hot-path follow-through — 2026-11-08 (latest)

**Goal and stopping boundary:** Continue the existing PR #19 branch `acro-ecma/engine-2026-11` from the clean A38 source checkpoint `23c6bfd3ffc286ed3758c852a1a39b43d9fd4aa6`. Compare the Acro paths to the pinned QuickJS-NG v0.17.0 implementation and implement the safely provable reductions in RegExp string/copy overhead and the remaining JavaScript call/closure hot paths. Retain exact GC roots, moving-collector forwarding, frame/stack limits, interrupt ticks, exceptions, this/prototype behavior, uncatchable OOM semantics and native-memory charges. Never create a new PR, switch the production QuickJS-NG engine, add a JIT/unsafe frame stack, or force a broad GC/value rewrite.

**Observed A38 user-host gate:** Formatting, all-target compilation and full `cargo test -p acro-ecma --all-targets` passed, including the previously failing language cases, async-generator regressions and shared-shape cache tests. A38 parity reported **170/170 differential + 11/11 named workloads (181/181)**. A38 warm Acro/QuickJS ms (ratio QJS/Acro): Fibonacci 11.067/7.471 (0.675x), retained closures 35.497/27.663 (0.779x), unique RegExp churn 0.994/0.777 (0.782x), retained nested closures 32.536/30.599 (0.940x), polymorphic named reads 26.009/25.038 (0.963x). Arithmetic, monomorphic property reads, constructor allocation and string building were at parity or better. A38 is the **pre-change baseline**, not a measurement of A39.

**Implementation commits, in order:**
1. `ca3ca75b3fb6a2d48bb7f6e0530b9a5a50172927` — RegExp primitive-string input reads the already flattened JsStr directly into one checked UTF-16 buffer, eliminating a boxed-string clone; RegExp-to-RegExp copies with unchanged flags instantiate a new object pointing at the already-compiled entry, preserving fresh own lastIndex and the observable Symbol.match Get.
2. `26b910b7cdee3d15e7e06ee82a818531bdf9fa19` — add regression tests for copy identity, distinct lastIndex descriptors, unchanged/overridden flags, observable Symbol.match getters, Unicode strings and 128 unique anchored patterns.
3. `767d9fb4b4f63bb910b1d41afe427910332868dd` — inline shallow environment resolution for depth 0, 1 and 2 with the same missing-parent errors and generic checked fallback for deeper captures; on call/return handoffs load only code/base/pc and the constructor fallback needed, instead of copying whole Frame values.
4. `9872168ea44c73bc9791d94e80422001ead3e50d` — nested environment identity, cross-depth reads/writes, recursive calls, exception unwinding and retained-loop-closure regression tests.
5. `26c98c6f510517422792eab063e6be6975358efb` — RegExp copies with explicit replacement flags feed existing native UTF-16 buffers to the compiler/cache directly, bypassing two temporary heap strings and repeated conversions. Generic input retains the original coercion path and cache collision checks.
6. `314ea86996f713cad2c473e3a94d492f40cb5f72` — add two checksum-matched, QuickJS oracle benchmark workloads: repeated RegExp copy and repeated flags override. The original 11 workloads are unchanged.
7. `b7b7816a1604b0a4532b93e2efaf4a94bd6076d3` — add one fail-fast A39 gate with formatting, all-target compilation, focused language/async/IC/RegExp/env tests, the complete all-target suite, and 11-sample 183-case parity HTML.
8. The final handover documentation commit records exact verification scope and the one host command.

**Why these changes are bounded and safer than the broader alternatives:** Pinned QuickJS-NG uses direct-dispatch C opcodes, alloca-backed frames, lazy var refs and RegExp bytecode, whereas Acro uses checked Vec frames, GC-forwarded environment objects and retained native RegExp entries. The remaining Fibonacci difference spans about 242,785 recursive calls for fib(25), but cannot be attributed exclusively to entry/return without exclusive profiling. The depth-0/1/2 optimization performs no allocations and preserves both the parent-error checks and arbitrary-depth fallback; frame handoffs preserve root lifetimes, constructor return substitution and code reference-count handoff. The RegExp paths eliminate redundant data movement without altering observable ToString, Symbol.match Get, flags validation, cache keys, native payload charging or the literal/general matcher. The copied regexp entry remains owned by the VM until existing GC reclamation; there are no borrowed native pointers across a safepoint.

**Conservative decisions:** A new compact captured-binding arena would require a coordinated moving-GC root/forwarding protocol and identity semantics; a directly indexed closure environment would otherwise risk stale handles. Global PIC overflow for unrelated receiver shapes would introduce heap charges and weak-cache invalidation despite A38 polymorphic accesses being within about 4% of QuickJS. Neither change can presently be proven Pareto-improving, so neither was introduced. Existing PGO infrastructure is opt-in (`scripts/acro-ecma-pgo.sh`), not enabled in the default release or parity comparison. Avoid equating source-level instruction reductions with a measured speedup.

**Source checks completed here:** All modified implementation files, the two new integration suites, benchmark workload table and A39 script were fetched back from the GitHub branch; implementation text matched the intended changes. `bash -n` passed on A39. The old A38 all-target evidence is clean, but the **new A39 Rust code has not been compiled, formatted or executed here**: no `cargo`/`rustc` is installed in this executor. No A39 throughput, Test262 expansion, fault-injection OOM, GC-stress, peak RSS or browser integration result is claimed.

**One uninterrupted user-host gate** (repo root, no new PR):

~~~bash
git fetch origin acro-ecma/engine-2026-11
git switch acro-ecma/engine-2026-11
git pull --ff-only origin acro-ecma/engine-2026-11
bash scripts/acro-ecma-a39.sh
~~~

Expected report: `target/acro-a39.html`, with **170 differential + 13 named benchmark cases = 183**. Return that HTML **and the entire terminal output**, including formatter or failed test diagnostics if any. A39 must pass before treating these commits as release-ready. Compare shared 11 A38/A39 workloads separately from new RegExp copy/override workloads; control toolchain, heap limit, sample order and benchmark host. Run PGO separately only after a clean default gate; record peak RSS and low-memory GC/OOM behavior before claiming a performance/memory Pareto improvement.

**Next agent handover / reason to stop:** The source-level optimizations and focused regressions are committed; further reduction of retained-closure allocation size and the recursive frame entry/return cost requires compiled profiling and GC-invariant review. This environment cannot execute the Rust gate and the user offered to run the final benchmark. If A39 reports any errors, fix only the exact diagnostics as individual commits, preserve the old tests and source semantics, rerun the entire gate, and update this handover with the verified outcome. PR #19 remains open and the shipped QuickJS-NG backend is unchanged.

## PR #19 A37 host feedback, four language failures and A38 full gate — 2026-11-08 (latest)

**Goal, branch and stop condition:** Continue the existing PR #19 branch `acro-ecma/engine-2026-11` from `ee78c341e03a8f246d4907cf065d1b1aaf02e5b7` after inspecting both user-supplied `acro-a37.html` and full A37 macOS terminal transcript. Correct actual source failures, preserve ECMAScript semantics, memory budgets, interrupts, GC and test expectations; keep all changes in the existing branch as separate commits. No new PR, unsafe Rust, hosted CI or production QuickJS-NG switch. Hand over a single complete A38 host gate only when source edits and the exact known evidence have been reviewed.

**Observed user-host A37 source gate:** `cargo fmt -- --check` and `cargo check --all-targets` passed; the two corrected async-generator tests and two new shape-family property tests both passed; `cargo test --all-targets` passed 105 library tests and several integration groups, but **stopped with four failures in `language.rs`: 264 passed / 4 failed**. A37 therefore is **not** a clean full-target test pass. The six unused-report warnings in `examples/test262.rs` are not build failures. The attached A37 HTML exists, but the script did not reach its benchmark step; do not present it as output of the successful complete gate.

**A37 benchmark input (warm evaluate+conversion medians; Acro/QuickJS ms; ratio QJS÷Acro):** `polymorphic_named_reads 26.081/25.230 = 0.967×`, versus A36 `37.893/25.201 = 0.665×`: Acro's time fell **31.2%**, consistent with the bounded shared-shape-prefix IC. Other A37 work: Fibonacci `11.035/7.544, 0.684×`; retained closures `36.380/27.437, 0.754×`; nested retained closures `31.379/29.659, 0.945×`; monomorphic property `44.810/51.719, 1.154×`; RegExp churn `1.012/0.772, 0.763×`. A36/A37 are **separate-run**, not alternating source A/B, so the ~6% monomorphic and ~8% closure-time increases must be repeated before attributing a regression. No peak RSS/full conformance conclusion.

**Commits in this A38 repair pass:**
1. `8718e3aea1cd576c45d4eb3979e3eacfd5561f78` — `Function.prototype.bind` now performs observable `Vm::prototype_of_object` for callable Proxies rather than reading the internal Proxy's heap proto, preserving the target's `getPrototypeOf` trap and the inherited `.bind` method on newly bound functions.
2. `41ea247d9aa7581bdd4995d3b9777c3139781933` — add iterative match for capture-free literal character sequences of length 2–32 under RegExp repetition. This removes proportional native recursion depth for `/(?:ab)+/` without allocating or changing the generic capture/alternative matcher. Matching direction, /u, /i, greedy/lazy continuation and native work accounting are preserved.
3. `67d7d1f4aefb1622cbe829d95c53a70ad19f8894` — repair two incorrect language assertions and extend regressions: inherited `Boolean.prototype[Symbol.split]` accessors are observable, duplicate private names are preflight `Source(Syntax)` errors, Proxy binding sees `getPrototypeOf`, simple 20k fixed-string repetitions and lookbehind/backtracking succeed, while ambiguous 20k alternatives still trigger a deterministic RangeError.
4. `b424091dfdf7de941fd849d732d825fc064292e1` — make the lazy literal repeat match result explicit to avoid a hard-to-read nested `match if`.
5. `b5d0763fa8e25a98b0f359af84cf22426c5771d8` — add `scripts/acro-ecma-a38.sh` with formatting, all-target compilation, targeted `language`, async-generator and shape-family suites, complete all-target tests, and 11-sample parity output to `target/acro-a38.html`.
6. `44a355dc0bbdf67628b5e803140562f4e1f68a3d` — architecture note records exact A37 evidence and the four failure diagnoses.
7. This required handover update is the final commit.

**Four root causes and exact resolutions:**
- `array_index_accessors_grow_length_and_primitives_read_no_symbols`: original expected `'atruebtruec'.split(true)` to ignore a throwing inherited `@@split` getter. ECMA-262 and Node.js require invoking it; Acro correctly threw, so keep a fallback test without the getter and a separate assertion of its thrown value. This does **not** suppress a runtime failure.
- `deeply_bound_calls_preserve_this_and_argument_order`: after one `bind` on a callable Proxy, a second `.bind` was absent because `FunctionBind` inherited the Proxy's **private** proto, not `[[GetPrototypeOf]]`. Use the existing Proxy-aware helper and assert trap count, bound prototype and argument order.
- `group_repeats_past_the_depth_limit_throw_instead_of_failing_silently`: `/(?:ab)+/` recursively matched each two-character literal group until 512 KiB native-stack protection tripped even at 100 repeats. Iteratively matching fixed literal sequences now supports 20k without extra stack. Keep generic fallback and a separate 20k ambiguous-alternatives test for explicit complexity-error protection.
- `large_class_private_names_and_captured_fields_remain_correct`: duplicate private identifier was already rejected correctly as `EvalError::Source(Syntax)`; the test incorrectly used the helper for catchable runtime `Thrown`. Use the early-error variant with the existing `SourceErrorKind::Syntax` check.

**A38 exact user-host command from the current PR branch root:**

~~~bash
git fetch origin acro-ecma/engine-2026-11
git switch acro-ecma/engine-2026-11
git pull --ff-only origin acro-ecma/engine-2026-11
bash scripts/acro-ecma-a38.sh
~~~

Attach `target/acro-a38.html` **and the entire terminal output**. The script fails fast on formatter, compiler, language, async, shape, all-target and oracle parity errors; do not weaken assertions or mask diagnostics. If `cargo fmt` reports a specific hunk, apply only that mechanical fix, then rerun the complete gate. If language or RegExp fails, inspect the exact test and reconfirm expected behavior against Node.js/ECMA-262 before modifying semantics. For performance conclusions, compare matched A37/A38 release runs with alternating order, repeated samples and peak RSS, including 100 and 20k group repeat cases as well as polymorphic/monomorphic IC, closures, Fibonacci and RegExp churn.

**Verified in this workspace:** The exact failure snippets were extracted from the A37 log; Node.js oracle checks established the `@@split` inherited getter throw, Proxy nested bound-call result and `getPrototypeOf` trap count, 100/20k literal repetition, non-greedy, lookbehind and duplicate private-name SyntaxError. Edited `builtins.rs`, `regexp.rs`, `tests/language.rs`, and the A38 shell gate were fully fetched back from GitHub and matched the intended source. `bash -n` passed on the gate. **Not verified:** Rust formatting, compiler/tests after A38 changes, full Test262, fault-injected OOM/weak GC, balanced speedups, native peak RSS or browser integration because no `cargo`/`rustc` is installed in this environment.

**Next technical priorities once A38 is green:** (1) First confirm zero conformance regressions from iterative RegExp repetition across captures, Unicode, /i and lookbehind; profile retained/native payloads, stack and work charging. (2) Do controlled A/B around the A37 shared-shape fastpath to establish whether the apparent 31.2% polymorphic gain is attributable and whether monomorphic/closure changes are noise. (3) Profile remaining Fibonacci call/return and retained-closure costs before changing frame/GC representation; existing properties and constructors have leading throughput. (4) Only after evidence, explore lazy, exactly budgeted PIC overflow for *unrelated* receiver shapes, with weak-GC forwarding and per-site caps. (5) Analyze unique RegExp churn, opt-in LLVM PGO, six-subset pinned Test262, OOM/peak RSS and browser engine-host integration. Avoid introducing broad adaptive quickening, JIT, generational GC, persistent bytecode or uncharged scratch work without a proven invalidation and rollback protocol.

**Why stopping/handover:** All four *observed* A37 language failures now have source-level resolutions, with two genuine engine changes and two corrected spec/API expectations. These changes are narrow and preserve fallback paths. The next decisive check is the user-supplied Rust host A38 full gate; source-only reasoning cannot establish a clean compiler/Test262/benchmark outcome. PR #19 stays open and the shipped QuickJS-NG remains unchanged.

## PR #19 A36 failure analysis, shape-family IC and A37 host handover — 2026-11-08 (latest)

**Target and scope:** Continue one pass from G03/A36 evidence on `acro-ecma/engine-2026-11`, preserving the current PR #19, default QuickJS-NG engine, no unsafe Rust, no hosted CI and no unbudgeted native allocations. The user's A36 HTML and terminal output were analyzed, including the extra full all-target test run. The changes below were made as individual commits, with complete readback of edited code from GitHub.

**Commits in order:**
1. `db1912610b4fbe2babceb34bc5f6e307a0fffbd9` — repair **test scheduling**, not JavaScript semantics: retain the inherited `then` getter through the first async-generator promise reaction, and additionally assert that reentrant `return` actually occurred.
2. `05dd4dc25c96de9f485e632286ca047212672943` — add allocation-free, at-most-three-parent shared-shape ancestry guard in `Heap`, only for non-dictionary shapes.
3. `3b6d391425676e11088f9ef9f3c4ea8441b8fe4f` — let `GetNamed` reuse an own-data slot through a bounded descendant shape; inherited holder, virtual length, proxy, unrelated shape and dictionary sites continue to fall back.
4. `4eeab30d9264be443d072a104ed337ef0d4afdf6` — regression for three shape-family layouts, accessor redefinition, property delete/inheritance, and inherited-property shadowing.
5. `041e1106369c5057d0441e55a7b027744272a2b4` — add `scripts/acro-ecma-a37.sh`: formatter, all-target check, the two targeted suites, **full all-target tests**, then 11-sample 181-case parity report.
6. `9b1fbf8de8e272909a99ea1ecfe67ad91908748e` — add real A36 results and source invariants to the architecture audit, and repair its malformed A34 RegExp table row.
7. This mandatory handover commit.

**A36 measured evidence at the previous head `5d81d60ca83e06d486f508101091ce9d8b176281`:** formatter, all-target compile, 105 lib tests, several targeted integration tests, 13 parity-example tests and **181/181 benchmark cases** passed with zero oracle failures. A separate `cargo test -p acro-ecma --all-targets` **did not pass**: the two `async_generator_completion_atomicity` cases expected an inherited `then` getter that each test deleted synchronously before async `yield` completion. The unmodified scripts behaved the same way in Node.js: the getter was never observed. With the getter retained until the first `.then` reaction, Node.js produced both expected sequences (`getterCalls=1; firstSeen=10; secondSeen=20` and `reentered=true; yielded=1; returned=99; returnDone=true`). The corrected tests have **not yet** been executed on Acro.

A36 evaluate+conversion medians (Acro/QuickJS ms, QuickJS÷Acro) show the new performance target: `polymorphic_named_reads 37.893/25.201, 0.665×`, `fib_recursive 10.782/7.406, 0.687×`, `regexp_churn 1.000/0.773, 0.774×`, `closures 33.690/27.803, 0.825×`, `retained_nested_closures 30.211/29.561, 0.978×`. Existing monomorphic property reads are faster, `42.300/51.473, 1.217×`. These are measurements **before the new shape-family guard**; no new speedup is claimed. A36 and A35 were not matched A/B runs.

**Why the new guard is bounded and GC/memory safe:** Shape transitions only append immutable named data-layout nodes; existing slot indices remain stable in descendants, whereas delete/attribute redefinition uses dictionary mode. The new guard accepts only an existing own-slot cache entry with non-dictionary ancestor and receiver shapes no more than three links apart. It cannot reuse an inherited/proxy/accessor cache entry or make a virtual array length into a real slot; any miss takes the existing generic path and update logic. There are **no new heap buffers, code bytes, GC roots, weak holder references or memory charges**. New integration cases exercise semantic changes after cache warming, with independent Node.js oracle output. Acro build/test/GC/OOM/profile evidence remains mandatory.

**One exact next host command from the repository root:**

~~~bash
git fetch origin acro-ecma/engine-2026-11
git switch acro-ecma/engine-2026-11
git pull --ff-only origin acro-ecma/engine-2026-11
bash scripts/acro-ecma-a37.sh
~~~

The gate stops at the first formatter, compile, async-generator, shape-family, all-target, or parity failure. Attach **`target/acro-a37.html` and the entire terminal output**. On any failure, fix the exact diagnostic in a small commit; do not weaken regression expectations. Only after a clean gate compare A36 and A37 under matched workload/toolchain/heap/sample conditions and repeat the polymorphic-read test enough to check for noise. Explicitly include monomorphic property throughput, peak RSS and heap-limited OOM so a faster family path is not mistaken for a general Pareto improvement.

**Remaining G03 priorities (next pass, ordered by A36 evidence):** (1) verify the bounded shared-shape guard quantitatively; if unrelated-shape polymorphism still dominates, profile misses before exploring lazily allocated, **exactly budgeted** PIC overflow with non-allocating OOM fallback and GC weak forwarding. (2) Quantify Fibonacci call/return costs and closure retention with exclusive timings; maintain full `this`/arguments/TDZ/GC invariants. (3) Profile unique RegExp program compilation/caching and retained native payloads. (4) Run isolated opt-in LLVM PGO A/B using the existing script, noting that missing coverage for a profiling training binary does not itself fail the default parity gate. (5) Full pinned Test262, adversarial GC/OOM, browser integration and process peak-RSS before any production replacement. Do not attempt general adaptive quickening/unsafe computed gotos/generational nursery or persistent bytecode without their full invalidation, fault and accounting proofs.

**Verified here:** All five changed source/gate files were fetched back from GitHub at the resulting branch and contents matched or were read back; `bash -n` passed for the A37 script; the corrected asynchronous scenarios and new shared-shape semantic cases were checked under Node.js. **Not verified here:** `rustfmt`, Rust build/tests, the new Acro performance, low-memory behavior, full Test262, and peak RSS, because there is no `cargo`/`rustc` on this runtime. This is the explicit reason for handing the A37 gate to the user; PR #19 stays open, with QuickJS-NG unchanged as the shipped backend.

## PR #19 G03 implementation follow-through — opt-in PGO + A36 definitive handover, 2026-11-08 (latest)

**Requested outcome, branch and stop condition:** Continue all safely applicable G03 next targets in one pass on the existing `acro-ecma/engine-2026-11` branch, with no PR creation or production QuickJS-NG switch. Implement low-risk AOT/PGO infrastructure and missing benchmark coverage; challenge speculative adaptive/GC work against exact accounting, monomorphic performance, weak GC forwarding, exception PCs, stack limits and runtime stability. Hand control to the user **only** with one exact final verification/benchmark command and explicit evidence gaps. This handover follows source commits from `be815c5135779ea61da89d958affb51f8a2625b9`.

**Completed commits:**
1. `05b470b1753d9168987e1bf51a438ed06168955f` — `perf(acro-ecma): add Acro-only representative PGO training example`. New opt-in `examples/pgo_train.rs` runs twelve bounded independent JS scenarios from Acro itself (no QuickJS oracle) across calls/closures, polymorphic property access, constructors, arrays, typed arrays, strings/JSON, RegExp, inherited properties, Promise microtasks and proxies. Training costs apply only to the expressly launched example.
2. `03d2302842b1f50f5dda6b1292f10733c166a105` — `build(acro-ecma): add opt-in isolated LLVM PGO experiment runner`. New `scripts/acro-ecma-pgo.sh` detects host target and matching LLVM profiler, builds ordinary baseline, instrumented training binary and PGO-optimized benchmark binary in independent new target directories, validates nonempty raw profiles and prints exact A/B binary paths. No release profile edits, unsafe code, new dependencies, deleting previous profiles, or CI.
3. `02165ac00c0ad8aac1fba0de17051e97280c0166` — `bench(acro-ecma): cover polymorphic reads and retained nested closures`. Two new source-differential benchmarks, automatically included in `tests/workloads.rs` small-size oracle check. A36 will have **181** selected parity cases (170 differential plus 11 named benchmarks), versus A35's 179.
4. `463ce0820a33a709d93a7735520e616243ceb789` — add a truthful implementation/evidence update to `docs/architecture/acro-ecma-jitless-aot-pgo-adaptation-2026-11-08.md`.
5. `c5c1ef62e8efd034105b024d7aa8ffd57657cb62` — `test(acro-ecma): add single-command A36 source and parity gate`. New `scripts/acro-ecma-a36.sh` runs the formatter, all-target compile, library and targeted integration tests including new smoke workloads, and `--samples 11 --profile-phases` parity.
6. This mandatory handover commit closes the pass.

**What we can prove in this environment:** `bash -n` passed for both new scripts; targeted source files were fetched back from GitHub and reviewed for exact paths, expected APIs, control-flow and security boundaries. The PGO experiment uses documented stable Rust/LLVM `-Cprofile-generate`/`-Cprofile-use` flags rather than G03's C++ Clang examples. The default build and shipped engine remain untouched. A35, supplied before this pass, had 179/179 selected parity PASS, `cargo check --all-targets` and 105 lib tests PASS, with previously repaired one rustfmt hunk and unused helper warning. **No Rust toolchain is installed here**, so new Rust training code, new benchmark cases, actual PGO profile generation and all post-change tests remain **unverified** until the user's host run. There is no claim of measured PGO gain, PIC gain, peak RSS improvement or full Test262 readiness.

**One exact final user gate — run from the root of the existing branch on the macOS Rust host:**

~~~bash
git fetch origin acro-ecma/engine-2026-11
git switch acro-ecma/engine-2026-11
git pull --ff-only origin acro-ecma/engine-2026-11
bash scripts/acro-ecma-a36.sh
~~~

Attach `target/acro-a36.html` and the full command output. Stop on any nonzero format, compiler, test, parity or oracle failure; resolve without weakening expected results. This is the default unprofiled source gate, independent of the opt-in PGO experiment. When it is green, also assess the G03 build-time variant with `bash scripts/acro-ecma-pgo.sh` on the same host (install `llvm-tools-preview` if the script reports it missing); compare the printed baseline/PGO binaries with identical flags/workloads and alternating orders. Keep raw profiles in their automatically isolated directory. PGO output does **not** replace the normal A36 gate.

**Architectural bound rather than an unfinished promise:** Acro already has AOT Rust/LLVM, monomorphic GC-aware IC, eight-byte bytecode, guarded arithmetic fallback, static PC-preserving superinstructions and direct ordinary-frame fast paths. Adaptive 3-tier feedback, lazy bounded PIC, code-cache verifier/persistence, source-level register liveness elimination and generational GC are separate runtime semantic/memory changes; neither G03 nor A35 demonstrates a provable net benefit for them. All must have a validated side-table protocol (per-code epoch + GC weak forwarding + exact fallible memory charge + same-PC generic fallback), representative polymorphic/closure tests and before/after profile before merging. In particular, four IC entries per cold site or unbarriered nursery writes would violate existing memory/GC objectives. Preserve the current implementation as fallback until such evidence exists. The complete per-feature decision and future experiments are in the linked G03 architecture note.

**Why stopped / why handover is now appropriate:** All **safe build-time and evidence changes** that can be implemented without altering the runtime correctness model are committed. The added scripts are syntactically verified, normal release behavior is unchanged, new polymorphic and nested-capture benchmarks are set up for the user's actual Rust environment, and one single-command gate is ready. Do not extrapolate A35 to new code. Major runtime/GC redesigns await the A36 and PGO reports, so that no speculative regression undermines PR #19. User explicitly offered to run the final benchmark. No hosted CI, PR creation, branch rewrite, unsafe Rust or production default switch was performed.

## PR #19 A35 / G03 architecture intake — PGO and adaptive-interpreter decision, 2026-11-08 (latest)

**Goal and scope:** Review the attached `js-engine-g03.md` against actual PR #19 Rust interpreter/IC/GC implementation and supplied `acro-a35.html` plus macOS console log. Fix any objectively reported code defects first; make source-backed decisions on AOT/PGO, feedback quickening, superinstructions, polymorphic ICs, bytecode verification, lazy parsing and generational GC. Keep one continuous task on the existing `acro-ecma/engine-2026-11` branch, **no new PR, hosted CI, unsafe Rust or production QuickJS-NG switch**.

**Commits added in this pass:**
1. `2c29017e68a7cafbf1e87f9d8c5dd5acaebf6c15` — apply the one exact `rustfmt` difference in `vm.rs` from the A35 Mac log.
2. `febc195d7375f13c49863b5d198d3aae706e2759` — mark `initialize_closure_function` test-only. Only the heap's in-module unit tests still use this older validator; the release VM uses `alloc_closure_with_shape`, so the A35 new lib dead-code warning and unused release code can be removed without deleting the test coverage.
3. `b7e237ef20a7ee5ecf71bddc752015a53b3a99a0` — add `docs/architecture/acro-ecma-jitless-aot-pgo-adaptation-2026-11-08.md`, a source-specific G03 decision, complete adoption/defer matrix, A35 baseline, opt-in **Rust** PGO experiment, stable feedback/GC invalidation protocol, memory caps, fallback invariants and phased gates.
4. This handover documentation commit concludes the pass.

**A35 validation observed on the user's macOS host, all BEFORE this pass:** `cargo check -p acro-ecma --all-targets` passed with a new dead-code warning for `initialize_closure_function` and six existing `examples/test262.rs` unused-report warnings. Library unit tests 105/105; RegExp cache 2/2, weak GC 6/6, closure retention 5/5, parity benchmark example 13/13. Release benchmark built and ran 179/179 selected parity tests PASS with 0 oracle failures. The single `cargo fmt --check` hunk has now been corrected, but the full formatter has **not** been rerun since the fix.

**A35 warm medians (Acro ms / QuickJS-NG ms / QuickJS÷Acro):** Fibonacci `11.098 / 7.804 / 0.70×`; retained closures `36.059 / 27.632 / 0.77×`; one-shot closures `11.378 / 13.919 / 1.22×`; RegExp churn `1.084 / 0.839 / 0.77×`; array push/sum `19.965 / 21.190 / 1.06×`; arithmetic `78.668 / 85.795 / 1.09×`; property access `42.426 / 52.310 / 1.23×`; constructors `58.487 / 67.913 / 1.16×`; string building `0.903 / 1.658 / 1.84×`. A34 and A35 are separate runs, **not** balanced source A/B, and A35 cannot attribute gains to specific recent changes; no peak RSS or full conformance corpus. The new commits have not yet been compiled or benchmarked.

**Architecture outcome:** The existing engine already AOT-compiles the Rust interpreter and builtins, uses eight-byte register/accumulator `Instr`, monomorphic shape feedback with GC weak forwarding, a precomputed frame-entry guard, and static PC-preserving fused instructions with numeric generic fallbacks. It **does not** yet implement a complete 3-tier adaptive controller, lazily allocated polymorphic IC, durable validated bytecode cache, Rust/LLVM PGO training pipeline, generational GC or JITless Wasm. G03's Clang/C++ PGO commands are not the Rust build commands. Its direct-threading suggestion cannot be applied as a portable, safe-Rust computed-goto without reviewing the no-unsafe constraint.

**Next bounded actions, ordered:**
1. Run on a Rust host: `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, `cargo test -p acro-ecma --lib`, `cargo test -p acro-ecma --test simple_frame_fastpath`, `cargo test -p acro-ecma --test quickening_superinstructions`, `cargo test -p acro-ecma --test closure_environment_retention`, `cargo test -p acro-ecma --test weak_gc`, `cargo test -p acro-ecma --test regexp_cache_reuse`, `cargo test -p acro-ecma --example parity_bench`. Inspect and fix concrete errors, then six-subset pinned Test262, targeted GC/OOM/exception tests, and A36 `--samples 11 --profile-phases`; measure cold bootstrap, retained closures, Fibonacci and true process peak RSS. Preserve normal dev/release configuration.
2. Run a **no-source-semantics-change** opt-in PGO prototype following `doc.rust-lang.org/rustc/profile-guided-optimization.html`. Build baseline/instrumented/PGO binaries with identical toolchain, flags, target and isolated paths; train an Acro-only mix of representative JS/browser patterns rather than training solely on parity/oracle scripts. Merge raw profiles with matching `llvm-profdata`; hold out disjoint scripts; compare alternating ≥11 sample medians, tails, binary size, memory and compile time, including ordinary `--release` and thin-LTO comparison. Do not ship flags until measurements support them.
3. Next **runtime** experiment: optional bounded non-allocating counters to measure shape/site stability and guard miss rates. Only if cost/benefit holds, implement a per-code, exactly charged, GC-safe side table of precompiled primitive specialization IDs, with tag checks on **every** execution, generic same-PC fallback and saturation/disable on instability. Do not mutate `Rc<Code>::instrs` or copy raw GC indices.
4. Add 2–4-entry PIC overflow storage **lazily** for sites proven polymorphic, preserving the receiver, prototype holder, accessor, proxy, extensibility and GC forwarding guards. Include a strict memory cap and generic path on OOM. Only after proven benefit; current A35 property access already beats the oracle.
5. Profile existing eight-byte fixed-PC superinstructions before adding generated combinations; protect direct branches into suffix instructions, exception PC, loop ticks and GC. Validate bytecode/early errors before any persistent cache; generational GC, direct threading and native handler generation are research items, not immediate rewrites.

**Why stopped:** A35's two objectively observed source hygiene issues are repaired; the comprehensive G03 design review and next exact gates are committed. This cloud runtime has no `cargo`, `rustc` or `rustfmt`, and no same-host balanced A/B/profiling evidence. Adopting multiway caches, generational GC, persistent bytecode or a computed-goto interpreter now could regress memory or observable ECMAScript semantics; the highest-value safe next experiment is build-time PGO and bounded feedback measurement, not an unproven semantic rewrite. No performance gain is claimed from the present pass.

## PR #19 A34 continuation — compact closure factory and per-realm atom cache, 2026-11-08 (latest)

**Target and permitted scope.** Continue the existing `acro-ecma/engine-2026-11` branch at `9fdfa0d86a77bef52adbb1c66dab3e039f6a2327`, using the user-provided `acro-a34.html` and macOS transcript. Repair observed format differences, then make only bounded, semantics-preserving changes along call/return, repeated retained-closure creation and realm initialization. Preserve independent captured bindings, configurable function descriptors, GC forwarding, non-native-memory limits, interrupt ticks, OOM failure atomicity, exact JavaScript `this` semantics and full builtin descriptor order. No unsafe Rust, new dependencies, new PR, production QuickJS-NG switch, hosted CI, branch rewrite, or merge.

**Commits pushed to existing PR #19 (in order):**

1. `b55c549b1b3a514a80427f1ce13f088e96b7c766` — format the inline lexical environment assertion exactly as A34 `rustfmt --check` requested.
2. `ed43e4d008a6089d8d50056334484c0de5d82e8f` — format the long anchored-literal RegExp unit test exactly as A34 `rustfmt --check` requested.
3. `fdf80f584e93272c13b6069cc4622e948a638af4` — add an atomic, two-slot, prevalidated closure factory in the heap, with descriptor/GC/accounting regression.
4. `4b54112806bcda9d04bab9da7e07cfb83298535b` — invoke that closure factory from bytecode and skip repeated native-inhibited safepoint pressure computation.
5. `01717f54b31d60248784a622208a435865cec1c2` — add a collision-verified, fallible, fixed-size **realm-local** ASCII property-atom cache in the builtin builder, plus collision and Unicode tests.
6. `1f9bb13a274f31e4d01af7ce28e80093a946c76c` — document A34 evidence and the proof boundary in the source architecture audit.
7. This handover is the final commit in the pass.

**Measured A34 input, BEFORE commits 1–7:** 179/179 selected parity PASS, 0 oracle failures. Warm median Acro ms / QuickJS-NG ms / QJS÷Acro: Fibonacci `10.778 / 7.612 / 0.71×`, retained closures `36.354 / 28.242 / 0.78×`, one-shot closures `11.038 / 13.995 / 1.27×`, RegExp churn `1.081 / 0.840 / 0.78×`, array push/sum `19.970 / 21.052 / 1.05×`, arithmetic `80.193 / 79.102 / 0.99×`, property access `41.116 / 52.456 / 1.28×`, constructors `60.280 / 68.660 / 1.14×`, string building `0.902 / 1.656 / 1.84×`. Separate diagnostic reports Fibonacci's 10.6819 ms dispatch and only 0.0256 ms parse+compile; this points to execution overhead, not the compiler, but cannot isolate call-entry cycles. A33 and A34 are not a balanced A/B and cannot prove benefit or regression from the A33 source commits. Native memory buckets are partial; no peak RSS was provided.

**Actual A34 host verification:** `cargo check -p acro-ecma --all-targets` passed with six **warnings**, not errors, in `examples/test262.rs` about unused report helpers. `cargo test -p acro-ecma --lib` passed 104; `regexp_cache_reuse` passed 2; `weak_gc` passed 6; `closure_environment_retention` passed 5; parity-bench example tests passed 13; release parity benchmark built and selected 179/179 passed. `cargo fmt --check` had only two identified differences, now fixed in commits 1–2. These successes apply to the **older** head `9fdfa0d8`, not the newly committed fast paths.

**Static verification of new code:** Reviewed heap object/slot arena reservation, immutable closure shape guard, first-closure generic initializer, independent function property mutation, marked/forwarded values and stored code/env identity. Confirmed the per-realm atom cache always verifies full Latin1 bytes on hits, does not cache failures, and falls back to the original interner for non-ASCII. Checked that GC-inhibit early exit preserves the allocation trigger and RegExp collection threshold. The three source files were fetched from the connected GitHub branch after commits 3–5 and matched the reviewed local versions byte for byte; the RegExp formatting repair was fetched as well. The new tests are committed **but not run**.

**Unverified and next mandatory verification gate:** This execution environment has no `cargo`, `rustc` or `rustfmt`. From this new branch head run, in order:

```bash
cargo fmt -p acro-ecma -- --check
cargo check -p acro-ecma --all-targets
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test simple_frame_fastpath
cargo test -p acro-ecma --test quickening_superinstructions
cargo test -p acro-ecma --test closure_environment_retention
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --test regexp_cache_reuse
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- --samples 11 --profile-phases --no-open --output target/acro-a35.html
```

Resolve any compiler, formatter, panic, conformance or OOM failure before further optimization. Also execute the pinned six-subset Test262 gate and targeted descriptor/receiver/closure/RegExp cases; collect peak RSS separately. The six prior report-helper warnings may be addressed separately if strict warning enforcement is required; do not suppress the tests or make unrelated speculative edits.

**Next source targets, bounded by new evidence:** (1) A/B alternating matched builds from `9fdfa0d8` and this head, 11+ samples, cold bootstrap, retained vs one-shot closures, Fibonacci, diverse native callbacks, unique short and long RegExps, and matched heap limits; reject or revert only conclusively measured regressions after accounting for noise. (2) Instrument exclusive call-site tick/safepoint, receiver classification, register clearing, frame preparation, return reload and GC work; only skip register initialization if a proven whole-CFG definite-assignment and exception-path analysis preserves GC roots, TDZ and `undefined`. (3) Before promoting a full bootstrap blueprint, verify per-realm atom name frequency and whether the new cache actually saves creation time; prove object identity, prototype chain, descriptor insertion order, exact native-memory charges and OOM rollback. (4) Only then profile RegExp constructor/source/flag allocation, program cache costs and compiler work beyond the already inlined short anchored literal. (5) Longer-term full Test262, fuzzing, fault injection, peak RSS, browser integration and production replacement gates remain unmet.

**Stop condition and reason:** The user-authorized bounded optimizations and observed formatter repairs have been committed. Unverified large-scale register-liveness elision, closure/environment coallocation and reusable mutable realm images would risk semantics, GC forwarding and OOM; do **not** claim these are done. Their next safe step is measured profiling on a Rust host plus conformance and GC/OOM tests. No post-change throughput improvement or overall Pareto guarantee is claimed. PR #19 remains open.

## PR #19 A33 continuation — repair compiler/format errors and inline hot data, 2026-11-08 (latest)

**Target and baseline:** Continue the authorized `acro-ecma/engine-2026-11` PR #19 branch from `5f06f6adf156ef1afb5d040c7d8e4ae2885798f6`. The supplied macOS A33 log includes 179/179 selected parity passes, 11-sample warm workloads and failed `cargo fmt -- --check`/`cargo check --all-targets`/`cargo test --lib`. Fix those concrete source defects first, then target the remaining retained-closure and unique-RegExp costs without changing GC identity, stack, OOM or observable JS semantics. Do not switch production away from QuickJS-NG or create another PR.

**Exact commits completed in this pass, each on the existing PR branch:**

1. `b33d60bf871cf5e0e3cd759e909ff4cd50dea032` — `acro-ecma: import regexp node type in compact-path tests`: imports private `Node` into its own test module, addressing the three reported `E0433` diagnostics.
2. `4098b1e4a5fe965e05547003715e2696b49b9b2d` — `style(acro-ecma): apply reported rustfmt output`: applies 27 formatter hunks across six files exactly as supplied in the macOS transcript, with all replacement contents verified mechanically against that log.
3. `0bf61df842865665327ff50f3c94147174d35c67` — `acro-ecma: inline single captured bindings in traced environment objects`: `Kind::Env` now has an `inline` mode for size-one declarative environments. Uses the otherwise-unused, already traced/forwarded `Object::proto` Value rather than one append-only slot cell. Coordinates allocation, cloning, env get/set, slot compaction, marking via the existing proto trace and parent forwarding. Zero/multi-slot layouts remain unchanged. Added unit regressions for slot capacity avoidance, distinct mutable cloned captures, GC forwarding of captured objects, nested parent-chain reachability, empty environments, and exact heap recount.
4. `b3caaf955b5067588391182c711c88473ce5cefd` — `acro-ecma: inline short anchored ASCII regexp programs`: eligible one-to-eight-unit ASCII `^literal$` compiles to a fixed inline array, avoiding per-pattern Vec allocation. Generic, long-literal, /i and /m fallbacks remain; both fast and general matcher fallback have identical exact-byte semantics, work-budget charging and native payload accounting. Extended representative compact-vs-generic tests.
5. `e6d1ef8376bf623f6a1bd046fc9521166b6ec2ec` — `docs(acro-ecma): analyze A33 and bounded inline representations`: architecture audit now includes exact A33 warm workload medians, changes, proof boundaries and high-value remaining targets.
6. This handover update is the final documentation commit on top of those five exact commits.

**Observed A33 pre-change warm medians (Acro ms / QuickJS-NG ms, QJS/Acro):** fib `10.697 / 7.338, 0.686×`; retained closures `30.841 / 26.995, 0.875×`; array push/sum `19.689 / 20.566, 1.045×`; regexp churn `0.995 / 0.758, 0.762×`; arithmetic `77.564 / 76.461, 0.986×`; property access `42.350 / 51.556, 1.217×`; constructors `58.520 / 67.697, 1.157×`; string building `0.798 / 1.545, 1.937×`. These are separate pre-change runs, not causal proof of this pass. The html's Test262 corpus is absent. Native payload categories are partial and are not peak RSS.

**Verification actually performed:** Inspected the user-provided macOS terminal log and A33 report. Confirmed its three build errors share one unimported `Node` type; its 27 format hunks were reproduced exactly. Scanned all other 32 non-generated engine source modules for `Kind::Env` pattern usages; found none outside `heap.rs` (the generated Unicode data tables were excluded). Traced `Object::proto` through existing strong GC mark and forwarding, `Heap::compacted_runs`, clone, env access and parent forwarding. Inspected complete two-file diffs; `git diff --no-index --check` produced no whitespace diagnostics. GitHub fast-forward commits succeeded; exact `heap.rs` and `regexp.rs` content was fetched from final code SHA `b3caaf95` and matched locally reviewed files byte-for-byte. The supplied macOS log independently reports 2 RegExp-cache, 6 weak-GC, 5 closure-retention and 13 parity-benchmark unit tests passed before this pass.

**Verification unavailable/unperformed:** This attached environment has no `cargo`, `rustc` or `rustfmt`; Git clone of the private repo is not locally authenticated. Therefore the newly committed inline Env and inline RegExp changes have **not** been compiled, formatted by a real Rust formatter, dynamically executed under Acro, evaluated by full Test262, fault-injected at OOM sites, tested in browser host bindings, or measured for runtime speed/peak RSS. The earlier macOS test successes do not cover these new commits. The predicted saved slot cells and per-pattern buffer allocations are source-level facts; no benchmark win or total Pareto superiority has been established.

**Risks to check first:** An inline Env reuses `Object::proto` only because declarative environments are unexposed internal records. Every strong GC mark and compact forwarding already visits that field; `Kind` remains bounded by its 12-byte layout assertion. However multi-slot lexical accesses gain an extra tag branch, and heap/GC tests must verify no stale handles or unexpected OOM/accounting changes. The new RegExp node variant should not increase the enum's maximum variant footprint, but its dispatch code and long-pattern fallback need compilation, runtime and size checks. Test-level `Node` import and mechanical rustfmt repairs also need a fresh full gate result. No tests were suppressed or expected outputs weakened.

**Why stopped:** Concrete reported errors/formatting and two tightly scoped high-value representation changes were committed and audited. The next requested targets—further call/return state reduction and a static realm-bootstrap blueprint—cannot be safely completed from source-only reasoning without an executable compiler, allocation/GC tests and exact per-phase A/B timings. Do not rush them into unverified runtime semantics.

**Next bounded target and first actions:** (1) Run from this exact PR head: `cargo fmt -p acro-ecma -- --check`; `cargo check -p acro-ecma --all-targets`; `cargo test -p acro-ecma --lib`; `cargo test -p acro-ecma --test simple_frame_fastpath`; `cargo test -p acro-ecma --test quickening_superinstructions`; `cargo test -p acro-ecma --test closure_environment_retention`; `cargo test -p acro-ecma --test weak_gc`; `cargo test -p acro-ecma --test regexp_cache_reuse`; `cargo test -p acro-ecma --example parity_bench`. Fix any new compile/fmt errors atomically before claiming success. (2) Measure balanced alternating `--release` A/B against `5f06f6a`, with at least 11 samples and identical memory/workload limits, including isolate creation and matched warm microbenchmarks for one-slot closures, multi-slot environments, short/long anchored regexps, and recursion. (3) If regressions are absent and gains established, profile call dispatch/tick/stack local clear and realm builder's native atom/string/descriptor work; then design a validated call/return tier and a per-realm blueprint with independent mutable object identity, exact fallible native reservation and descriptor order. (4) Full pinned Test262, OOM/GC, peak-RSS and browser-host readiness remain required before changing production.

**Invariants/constraints:** Keep arbitrary script semantics, closure/environment identity and aliasing, GC root/forwarding, interrupt ticks and call stack bounds, precise OOM, no unsafe engine code, no additional dependencies, no hosted CI, no merge/force-push/new PR without human instruction. PR #19 remains the sole authorized destination; existing PR #20 work is outside scope.

## PR #19 continuation — native callback frames and closure metadata, 2026-11-08 (latest)

**Target and scope:** Continue the existing `acro-ecma/engine-2026-11` branch at `14149f4d12b06e37065caae734b7b2bf431db0aa`. Target the demonstrable redundant work in ordinary JS callback entry and retained-closure creation. Preserve ECMAScript `this` conversion, class-call errors, argument/rest materialization, distinct per-iteration captures, frame/stack bounds, GC roots and OOM paths. No QuickJS-NG substitution, no new PR, merge, force-push or hosted CI.

**Completed commits on PR #19, in order:**

1. `0b905685d0a0b887fb4c80de2d08efa93af2264e` — `acro-ecma: use simple frames for guarded native callbacks`. `Vm::call_value` now uses the already-implemented compiled-code `FrameEntry` fast tier for qualifying plain or sloppy object/nullish receiver closures, with the same generic fallback as bytecode `Call`. Existing stack limits, local clearing, frame commit, native-depth/GC inhibition, error unwind and primitive-receiver boxing remain. One Code lookup now supplies both class-constructor rejection and entry classification. Two JS regression tests were added.
2. `0986ad9e2b5a54195ace99955d7dc94938e21228` — `acro-ecma: avoid refcount churn for cached closure names`. Clone the immutable Code's `Rc` name only on the first name-cache miss, not on every retained closure created from the same Code.
3. `2d71ae2a7e94505a4298dc37f65c964b94dbbf92` — `acro-ecma: resolve closure metadata once per creation`. `Instr::Closure` uses one checked child-Code lookup for its parent environment requirement, exact function-prototype category and length, and conditionally clones the name on cache miss. An additional test exercises generator/async prototype categories and independent captures.
4. `0fe5a78bb48bf39c1a99e6442528f6ab34c88dc2` — `docs(acro-ecma): record callback and closure-path optimizations`. The performance deep audit now records this pass's invariant argument and proof limits.
5. This handover update is the final documentation commit following those four exact commits.

**Verification actually performed:**

- Fetched and inspected the exact PR head and relevant `vm.rs`, `heap.rs`, `bytecode.rs`, `lib.rs`, compiler and integration-test source at the starting SHA. Compared code edits against the original source, including a complete `vm.rs` diff and the test diff.
- Node.js v24.22.1 evaluated all eight `simple_frame_fastpath.rs` JavaScript snippets to boolean `true` (8/8). This establishes the independent expected JS results, **not** Acro runtime correctness.
- GitHub fast-forward commits were accepted without force. Fetched final `vm.rs` and `tests/simple_frame_fastpath.rs` at `2d71ae2a` and verified both contents byte-for-byte against the locally reviewed source; the resulting blob SHAs were `f1e3f112...` and `79567123...`.
- No unrelated crate, production `acro-script` engine selection, CI workflow, separate PR or branch history was changed.

**Verification not performed:** The attached environment contains neither `cargo`, `rustc` nor `rustfmt`, and direct Git clone of this private repository requires credentials unavailable to the local git client. The connected repository API supported source inspection and commits. Thus no Rust compile, `cargo fmt`, Acro regression execution, Test262, OOM/GC fault-injection, browser integration, randomized same-host benchmark or peak-RSS evidence was obtained. The source-level improvements have **no proven numeric speedup**. Pre-change A32 workload timings remain historical and must not be attributed to these commits.

**Before/after static observation:** Before, native-to-JS callback `call_value` always used generic `push_frame`; after, Code-qualified callbacks may use the identical bounded simple-frame tier already used by direct calls. Before, each `Instr::Closure` made three child-Code metadata reads and cloned the immutable name `Rc` even when a cached JS name was available; after, child metadata is read once, and `Rc::clone` occurs only when the cached name is absent. Function prototype categories, capture ownership and rooted JS name values remain unchanged by construction. Unmeasured CPU cache, inlining and native allocation effects remain possible.

**Why stopped:** The bounded redundancies with local source-level equivalence arguments are committed. Larger inline captured-binding layouts, more aggressive call/return changes, realm bootstrap blueprints and new RegExp specializations need executable Rust + adversarial GC/OOM and same-machine A/B evidence to satisfy the repository proof rule. The unavailable toolchain is a verification blocker, not a claim of source correctness.

**Next bounded target:** First obtain a usable Rust toolchain and complete private checkout in a properly authorized execution environment, and run `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, `cargo test -p acro-ecma --lib`, `cargo test -p acro-ecma --test simple_frame_fastpath`, `cargo test -p acro-ecma --test packed_native_calls`, and existing closure/weak-GC/RegExp suites. Compare the exact `14149f4d` baseline against the present head with randomized balanced release iterations of native callbacks, retained closures, fib recursion and cold realm setup under equal limits. Investigate deviations; repair any compile/test regression atomically. Then profile allocation/CPU distribution before attempting an inline one-slot captured-environment representation with coordinated environment get/set, cloning, GC mark/compact, per-iteration identity and OOM accounting.

**Invariants and constraints:** Treat `FrameEntry::General`, sloppy primitive receiver boxing, class constructor errors, interrupt ticks, active-frame stack roots, exact OOM failure and separate environment/closure identities as non-negotiable. No unsafe code, new dependencies, hosted CI or new PR; keep production QuickJS-NG. PR #19 remains the only authorized destination. Do not consider selected Node.js oracle checks, source-level review or old A32 timings as Acro-ECMA runtime verification.

## PR #19 next pass — compact RegExp, charged-capacity reuse and packed-array store, 2026-11-08 (latest)

**User objective:** Continue substantive, benchmark-targeted work in one autonomous pass; critically review each optimization's CPU benefit and memory/semantic effects. Preserve the existing PR #19 branch \`acro-ecma/engine-2026-11\`; do not create a PR, merge, force-push, or switch production QuickJS-NG.

**Baseline correction:** Re-read the user's original \`acro-a32.html\` file, not its prior summaries. Exact warm workload medians (Acro / QuickJS-NG, milliseconds): \`fib_recursive\` **15.556 / 9.878** (0.635×); \`closures\` **45.932 / 36.025** (0.784×); \`array_push_sum\` **30.479 / 27.703** (0.909×); \`regexp_churn\` **1.370 / 1.015** (0.741×); \`loop_arithmetic\` **113.681 / 112.487** (0.989×); \`property_access\` **60.787 / 68.507** (1.127×); \`constructor_objects\` **80.668 / 89.456** (1.109×); \`closure_one_shot\` **16.283 / 18.106** (1.112×); \`string_build\` **1.193 / 2.050** (1.718×). The A32 report is **pre-change**, and has only 179 selected parity passes, not a full Test262 release gate. No current-head speedup or peak-RSS improvement is proven.

**Do not duplicate existing optimizations.** Current branch before this pass already contained \`FrameEntry\` simple function-call entry, direct guarded native Array.push/pop, one-slot \`CloneEnv\` specialization, and in-place slot/element arena growth. Previous audit has removed ineffective arithmetic quickening. This pass adds:

1. **Compact anchored ASCII RegExp program** — \`regexp.rs\` \`Node::AnchoredAscii(Vec<u8>)\` stores bytes for \`^literal$\` cases (3–128 UTF-16 source units, alphanumerics/underscore, **not** \`/i\` or \`/m\`). The direct \`Compiled::exec\` path keeps source-level exact-match, capture and native-work tick semantics; \`/i\` and \`/m\` retain the previous general sequence fallback. Native-retained-memory accounting charges the byte capacity, and failed compact-buffer reservation falls back instead of manufacturing a SyntaxError. Regression covers compact versus equivalent generic regexps, Unicode flags, casefold/multiline, budget and native payload. Commits: \`0a34d6c\`, \`681022d\`, \`b28b8a8\`, \`7c1f5d5\`.
2. **Function slot-arena capacity reuse** — \`Heap::initialize_two_slot_function\` now calls \`reserve\`/memory recomputation only when fewer than two already-charged \`Value\` slots remain; typical function allocation pushes \`length\`/\`name\` directly. On retained closures this occurs ~100,000 times. This preserves the exact GC-reachable slots and allocation-failure path. Commit \`eb36435\`.
3. **Guarded packed Array write** — \`Vm::try_append_packed_array\` uses \`Heap::store_element\` after \`default_packed_array\` proves a genuine ordinary \`Kind::Array\`. This bypasses \`set_element\`'s mapped-Arguments synchronization (needed only for mapped \`Kind::Arguments\`), without changing sparse fallback or capacity accounting. Commits \`dacd21c\` and \`81b1807\`; existing \`packed_native_calls\` regression suite covers mutation and exotic fallbacks.
4. **Immutable closure-layout invariant** — \`Heap::initialize_closure_function\` no longer rewalks the cached length/name shape's immutable two-node ancestry for every allocated function in release builds. Shape correctness remains a debug assertion; per-object \`Kind::Closure\`, root shape and empty slot-run checks remain. VM populates the cache only from the first verified standard closure, and shapes are immutable/non-reclaimed. A 300-closure descriptor independence test was added. Commits \`9c0d648\` and \`4903903\`.
5. **Bootstrap native-function shape** — cached `native_shape` is set only after initial standard function installation and shared shapes are immutable; replace per-native repeated shape-count lookup with a debug assertion while retaining receiver-object type/root-shape/slot-cap checks. Commit `b24568f`. This is a bounded cold-start cleanup, not a complete realm blueprint.
6. **Static code review and evidence correction** — architecture report \`docs/architecture/acro-ecma-performance-deep-audit-2026-11-08.md\` corrects the exact A32 benchmark data and records the code edits and remaining gates. Commit \`16a3173\`. Source-only formatting commits \`86b3ba4\`, \`7c1f5d5\`.

**Engineering prediction:** these are positive, localized reductions in source-level operations. The compact regexp avoids O(m) full AST nodes for an m-byte literal while retaining one O(m) byte buffer and source/flag cache; cached native payload falls materially. Function initialization avoids re-evaluating charge/reserve on most 2-slot writes, and avoids 2 shape-table lookups in release; per-loop native Array pushes avoid the mapped-Arguments branch and record read. **Do not invent speedup percentages**; no Rust compiler/formatter/benchmark runner is available in this environment. Compiled conformance, OOM, GC, runtime timing and peak-RSS remain unverified.

**Next architectural targets after these source fixes, with hard invariants:**

- **P0 call/closure execution:** The direct simple-frame path is already implemented; analyze and reduce remaining \`Call\` tick/safepoint, frame clear, stack window and caller-return reload costs *without skipping ticks, roots, frame bounds or \`this\` conversion*. Any capture-size-specific **inline environment** must be a *coordinated* change to \`Heap::env_get/set\`, \`CloneEnv\`, object storage, mark/compact GC and code's \`needs_parent_env\` semantics; a memory microfix cannot simply place captured Values in unused object fields and omit tracing. Distinct per-iteration lexical bindings and WeakRef lifetime are mandatory.
- **P1 cold-start:** Static descriptor/atom/shape blueprint and correctly charged per-realm bulk reservation; maintain distinct mutable realm object identities and getter/setter observable behavior. Fresh runtime bootstrap dominates 170 short cases, but uncharged preallocation or lazy missing globals is not acceptable.
- **P1 array loops:** The guarded one-element push path now avoids the extra argument-copy and Arguments-mapping branches; future specialization should reduce only proven hot work while maintaining prototype, sparse, length and allocation semantics.
- **P2 RegExp:** Compact anchored ASCII is implemented for unique plain patterns; other regexp syntax/flags still require general parser and matching. Evaluate broader compact candidates against Unicode and Test262; do not enlarge caches for 1,000 unique patterns or add unbounded native memory.
- **P3 protect existing wins:** 8-byte Values, shared hidden classes/monomorphic ICs, object construction, one-shot closures and rope strings already win selected workloads. No wholesale representation rewrite without compelling evidence.

**Release validation (required before promotion, not delegated to user):** \`cargo fmt -p acro-ecma -- --check\`; \`cargo check -p acro-ecma --all-targets\`; \`cargo test -p acro-ecma --lib\`; \`cargo test -p acro-ecma --test packed_native_calls\`; \`cargo test -p acro-ecma --test simple_frame_fastpath\`; \`cargo test -p acro-ecma --test regexp_cache_reuse\`; closure/weak-GC suites; balanced randomized same-host release A/B against exact pre/post SHAs; full pinned Test262; deterministic OOM/GC, browser integration and peak RSS. These gates have not run here; no claim of runtime proof.


## PR #19 continuation: direct script calls, packed native calls and lexical clones — 2026-11-08 (latest)

**Goal:** Continue benchmark-targeted architecture after the adversarial audit at `a3899fa` while retaining ECMAScript behavior, fallible heap bounds, exact GC reachability, interrupt ticks, checked prototype semantics, and the shipped QuickJS-NG default. All work stays on the existing `acro-ecma/engine-2026-11` branch; no new PR, merge or force-push.

**Targeted implementation completed (static, not compiled here):**

- `vm.rs`: direct `Kind::Closure` execution now checks per-Code `FrameEntry` and enters `push_simple_frame` for simple strict/arrow or safe sloppy receiver calls. All implicit binding materialization and boxing cases use generic `push_frame`; class constructors still reject calls without `new`. Identical per-call frame/stack limits, checked reservations, local clearing, tick/safepoint and error unwind. Key commits `7e95835`, `e53809a`, `6d52a17`, `131f12f`.
- `vm.rs`: recognized real native `ArrayPush` with one argument and `ArrayPop` with zero arguments bypass the generic native argument-copy and dispatch layer **only** when the preexisting guarded packed helper accepts the receiver. Ordinary function replacement, Proxy, bound functions, generic receiver and altered prototype/descriptor fall through. One callee-kind lookup is reused by closure and native paths; `u16` argument-index overflow guarded. Key commits `de4ac80`, `9b5aa4a`, `1a3a8a0`, `5f0a6e3`.
- `heap.rs`: one-slot lexical environment cloning and one-slot arena initialization are now single-`Value` pushes; cloning does not re-enter charged reservation unless arena capacity is exceeded. Persistent environment object identity and isolated capture slots are retained. Key commits `856cd3b`, `11f7ccd`.
- Test coverage: `tests/packed_native_calls.rs` (`a125f10`, `88ea9d5`), `tests/simple_frame_fastpath.rs` (`688df92`), and inline `heap.rs` lexical clone accounting/identity tests (`651d668`).
- Architectural report: [source-grounded changes, fallback invariants and next Pareto opportunities](../architecture/acro-ecma-performance-deep-audit-2026-11-08.md).

**Benchmark basis:** User-provided `acro-a32.html`, **pre-change**, 179/179 selected parity passes, no full Test262. Warm workload median examples: Fibonacci Acro/QuickJS **15.556 / 9.878 ms**, retained closures **45.932 / 36.025 ms**, packed array push/sum **30.479 / 27.703 ms**; property access, constructors, strings already lead the oracle. The new code cannot be credited with any specific measured gain. No independent `cargo`/`rustc`/`rustfmt` in this execution environment; GitHub readback only.

**Next high-value work:** (1) true capture-size-specific storage/GC to address retained closure heap+slot-run allocation, (2) simplified register/local state and frame-return path without skipping observable initialization, (3) bootstrap shape/atom/function descriptor blueprint with distinct per-realm identities and exact memory charges, (4) unique short anchored RegExp compilation, (5) only demonstrated hot-site specialization. Avoid broad changes to shapes, rope strings or 8-byte Values absent new evidence.

**Repository gate at final readback:** PR #19 is open, but GitHub currently reports `mergeable: false` and zero commit-status checks on the current head. No merge or rebase was attempted; the cause of GitHub's mergeability result has not been established. Resolve independently of these performance changes before considering promotion.

**Release gates:** `cargo fmt -p acro-ecma -- --check`; `cargo check -p acro-ecma --all-targets`; `cargo test -p acro-ecma --lib`; `cargo test -p acro-ecma --test packed_native_calls`; `cargo test -p acro-ecma --test simple_frame_fastpath`; existing closure/weak-GC/RegExp/benchmark tests; pinned Test262, OOM/GC/peak RSS and browser integration; randomized balanced `--release` before/after benchmark against exact commit hashes. Do not promote to QuickJS-NG replacement without these. The architecture is statically credible, not yet verified as a runtime win.


## PR #19 adversarial audit: correct ineffective quickening, prioritize real benchmark bottlenecks — 2026-11-08 (newest)

**Current goal and immutable invariants:** Improve Acro-ECMA performance without changing ECMAScript-observable behavior, interrupt timing guarantees, GC rooting/compaction, OOM failure atomicity, or code/heap memory accounting. Work only on existing PR #19 branch \`acro-ecma/engine-2026-11\`. Do not merge, force-push, create another PR, or switch \`acro-script\` from QuickJS-NG.

**Primary detailed deliverable:** [Architecture source audit and ranked optimization roadmap](../architecture/acro-ecma-performance-deep-audit-2026-11-08.md). Read that document before any further optimization. It challenges quickening, call frames, environments, packed Array methods, bootstrap shape/allocation work, RegExp construction, bytecode fusion, shape ICs, memory representation and GC.

### Evidence and source-level finding

The user-supplied A32 report (179/179 selected pass, no full Test262) has 170 differential cases, 164 below QuickJS (median rounded per-case QJS/Acro ratio 0.82×). A32 includes Fibonacci 15.677/9.985 ms, retained closures 46.116/36.154 ms, packed-array push/sum 30.616/27.836 ms and RegExp churn 1.495/1.131 ms (Acro/QuickJS). Property access, object construction, one-shot closures and string building are faster than QuickJS: preserve those good paths. Fresh-runtime Acro/QuickJS paired setup medians across 170 cases are ~0.101/~0.083 ms; separate Acro realm/bootstrap median ~0.098 ms, explaining most cold-start overhead. These A32 timings **cannot be attributed to the current source head**, because the report does not include an exact current commit SHA or matched A/B comparison.

Confirmed architectural defect: \`LdarArith\`, \`LdarArithNumber\` and \`LdarArithGeneric\` all matched **the same handler** and did the same numeric checks, arithmetic and fallback; only instruction marker writes differentiated them. This was not a meaningful specialized CPU path. Three isolated commits removed the dead opcode states, instruction rewrites, and unnecessary \`Cell<Instr>\` interior mutability, retaining the dispatch-saving fused \`Ldar+arithmetic\` implementation:

- \`5d67d31c9ddf53e6dd5716ca0161e362e3a92b5d\` — simplify the \`Instr\` variants and restore immutable \`Code.instrs\`.
- \`61edb6a18879faadad9e203bc707b05289460282\` — register immutable instruction boxes.
- \`ef87af432a245fe0ac608ac30f93eaabed7505fa\` — remove ineffective fused quickening writes/branches and load instructions immutably.
- \`28470de259b512e76876f6cd32f9e5886ecb1025\` — publish the audit and ranked architecture plan.

**Source-level checks:** Full GitHub file readback and cross-module references confirm there are no remaining \`LdarArithNumber\`, \`LdarArithGeneric\`, or \`code.instrs[..].set(..)\` paths. Original PC-preserving fused dispatch and branch-target second opcodes remain. Bytecode is statically asserted to stay eight bytes. No Rust toolchain in this environment; the source edits, new tests and release gates have **not** been compiled or executed here, and GitHub reported no checks on the latest audit commit.

### Clear next architectural implementation order

1. **Ordinary JS call fast entry/return tier**: preserve callee-code/environment identity, \`this\` coercion, arguments/rest, class/generator/proxy fallback, tick/safepoint, OOM. Fibonacci's 242,785 call entries bound plausible workload impact; 10 ns/call saved would translate to 2.43 ms workload saving under ideal assumptions.
2. **Retained lexical closure allocation**: one-slot cloned \`let\` environments and two-slot function objects; reduce allocation bookkeeping/copy and peak memory without sharing distinct iteration bindings. Keep one-shot closure gains.
3. **Native Array.push call-site intrinsic**: identity+prototype+receiver guard; reuse packed append and preserve mutation/Proxy/accessor/length fallback.
4. **Realm bootstrap metadata blueprint**: precomputed shape/atom/descriptor metadata, fallible bulk reservation, per-realm *distinct* mutable JS function and prototype identities. Aim at observed ~18 µs fresh-start deficit without sharing objects between realms.
5. **RegExp short anchored literal construction**: the 1,000 patterns are distinct so existing hash cache does not help; cut miss-time compiler and UTF-16 overhead while preserving flags, lastIndex, GC/memory budgets.
6. Only after those, **measured hot opcode superinstructions** where dispatch count materially decreases; no fake quickening states, general op sprawl or value-layout rewrite. Shapes/monomorphic ICs and ropes already win measured scenarios.

**Stop boundary for this audit:** The user requested to *find* the true high-value required changes. The audit diagnoses and ranks, and implements the provably useless state-machine removal; it does not claim uncompiled changes are safe to ship or that the wider architectural redesign is already implemented. A future code-equipped execution environment must run Rust compiler, formatting, tests, pinned Test262, GC/OOM and randomized paired release benchmarks at exact commit SHAs before any replacement-readiness claim. Do not ask the user to supply manual test labor.


## PR #19 follow-up: effectiveness assessment and lean fused execution — 2026-11-08 (newest)

**User directive:** When precise post-change timing is unavailable, make an engineering judgment rather than deferring indefinitely. Review both exact executed instruction costs and the supplied A32 report, prefer credible Pareto improvements, preserve all correctness invariants and existing PR #19 branch.

**Evidence / attribution:** The user-supplied `acro-a32.html` has 179/179 selected parity passes, no Test262 corpus, and 11 samples/case. The median of unrounded per-case QJS/Acro ratios for 170 differential cases is **0.8163×** (v9 **0.8051×**). A32's arithmetic loop is **0.989×** (v9 **1.051×**), property accesses **1.127×** (v9 **1.181×**), recursive Fibonacci **0.637×** (v9 **0.641×**), closures **0.784×** (v9 **0.803×**). The reports omit an exact source commit ID for the measurement, so no improvement/regression is attributable to these new commits solely from those comparisons. The supplied terminal log `Pasted markdown(1).md` verifies an older 77-lib-test run, *not* this latest branch.

**Static CPU-cost verdict:** Standalone `AddNumber/SubNumber/MulNumber/DivNumber` quickening had no credible steady-state win: each variant still performed the original `as_number()` guards and the same arithmetic/fallback calls, while adding opcode cases and write-on-first-hit. Remove those states. Keep 8-byte `Cell<Instr>` only to support **fused** arithmetic quickening, in which the preceding `Ldar` and arithmetic execute with one interpreter dispatch rather than two. This is a genuine reduction in dispatch count per eligible pair, but not a guarantee of large whole-program speedups; the fused handler still performs type checks, fetches registers and potentially runs generic coercion. Small scripts are dominated by startup/parse/compile; Fibonacci and closure workloads need call-frame changes more than an additional numeric opcode. Static analysis predicts modest benefit for hot eligible pairs; no new empirical speedup has been claimed.

**Follow-up commits:**

1. `f3760e4` + `dab8c00`: Remove redundant standalone numeric quickening vocabulary/VM arms; restore original minimal `Add/Sub/Mul/Div` numeric fast paths. Fused `LdarArith*` quickening and its deopt-before-coercion protocol remain intact.
2. `8442737` + `2a97907`: Fuse `LdaConst + Star` into `LdaConstStar { index, dst }`, retaining both original instruction indices and the original `Star` for direct branches. Increment the interpreter PC only after successful constant lookup and before the store, preserving error-PC semantics. No extra per-site memory or code length.
3. `83b1e22`: Extend integration coverage to string and floating-point constants.

**Verification status:** Source-level review and GitHub readback only. This execution environment does not have `cargo`, `rustc` or `rustfmt`. The new tests are authored but not executed. Do not claim a measured speedup, a zero-regression proof, or QuickJS replacement readiness. The frozen QuickJS-NG production runtime remains unaffected, and no new PR was created.

**Mandatory host checks:** Run `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, `cargo test -p acro-ecma --lib`, `cargo test -p acro-ecma --test quickening_superinstructions`, existing weak-GC/closure integration tests and the parity-bench example test. Capture one precisely identified before/after head (with the same machine, release flags and randomized A/B order) using `cargo run --release -p acro-ecma --example parity_bench -- --samples 11 --profile-phases --no-open --output target/acro-parity-after-lean-fusion.html`. Any parity failure or reproducible slowdown is a blocker to promotion. The next architectural work with a credible chance of larger gains remains runtime startup/bootstrap, high-frequency call frames/closures and property-path specialization.

## PR #19 bytecode quickening and superinstructions — 2026-11-08 (newest)

**Scope:** Implement both requested architecture priorities on the existing PR #19 branch. Do not change production QuickJS-NG or merge/create another PR. The most recent user-supplied `acro-parity-after-isnan-bootstrap_v9.html` has **179/179** selected passes, **167/170** differential cases slower than QuickJS-NG and a **0.80×** median differential speed ratio. Workload QJS/Acro ratios: recursive Fibonacci **0.64×**, arithmetic loop **1.05×**, property access **1.18×**, constructor objects **1.11×**, array push/sum **0.91×**, closures **0.80×**, string building **1.76×**, one-shot closures **1.15×**, RegExp churn **0.77×**. These are **pre-change measurements** with no Test262 corpus and no peak-RSS comparison.

### Implemented architecture

- **Same-size numeric quickening:** `Add`, `Sub`, `Mul`, `Div` specialize to `*Number` after the first numeric pair; a nonnumeric pair permanently changes a specialized site to `*Generic` *before* any coercion, callback or exception. All variants retain full generic ECMAScript semantics. No repeated deopt/reopt thrashing; no new per-site sidecar or metadata. The instruction cell is eight bytes, charged by the existing code byte limit.
- **PC-preserving superinstructions:** The compiler folds adjacent `Ldar+Star`, `LdaSmi(i16-range)+Star`, `LdaUndefined+Star`, and `Ldar+(Add/Sub/Mul/Div)` into one first opcode. The original second opcode remains in the stream at its exact index and is executed if targeted by a branch or handler. When entered from the first opcode, the interpreter executes both operations and skips the second, reducing one dispatch per fused pair. No jump offset or exception table is rewritten. Large `LdaSmi` values remain unfused to preserve the **exact eight-byte `Instr` invariant**.
- **Fused arithmetic quickening:** `LdarArith` becomes `LdarArithNumber` when numerically stable and deoptimizes to `LdarArithGeneric` on a type mismatch. It advances the saved PC to the original second opcode's successor before any potentially throwing conversion, preserving exception-handler ownership. No emitted branch displacement changes.
- **Regression coverage added:** `bytecode::quickening_tests` checks instruction size, direct-target preservation, and large-literal safety; `tests/quickening_superinstructions.rs` checks numeric-to-object/string deopt, observable `valueOf` exactly once, thrown error propagation, loop arithmetic, register stores, and large literal values.

**Commits in order:** `56e07d7`, `117a166`, `f43b8a9`, `bec7aa1`, `9b9313f`, `4ecdb77`, `791384b`, `695e4fe`, `5583c6a`. They modify the existing PR branch, not a new PR. The first pass was statically checked across compiler, bytecode, VM, library registration, generator, promises, builtins and heap. The environment has **no Rust compiler**, so `cargo check`, `cargo fmt`, runtime regression suites, Test262 and before/after performance/RSS measurements are **not verified** in this pass. Do not report performance speedups until measured; bytecode fusion is expected to reduce dispatches for matching patterns but changes startup and instruction-cache behavior, which require data.

### Release gates and invariant checks for next execution environment

```sh
cargo fmt -p acro-ecma -- --check
cargo check -p acro-ecma --all-targets
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test quickening_superinstructions
cargo test -p acro-ecma --test closure_environment_retention
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- --samples 11 --profile-phases --no-open --output target/acro-parity-after-quickening.html
```

Check no selected parity regression, compare paired warm execution plus fresh-runtime timing and compiled-code memory, then run the pinned Test262 superset gate and fault-injection/GC stress. If a regression arises, revert only its isolated commit after a reproducer; **never silently disable correctness gates**. The complete replacement gate still requires complete Test262, browser integration, fuzzing and peak RSS evidence; PR #19 is staged and not used by shipped code. A future speed optimization should first identify the dominant unfused opcode pairs from profiling, while keeping the exact PC and allocation semantics.

# Next Agent Plan

## PR #19 v8 continuous architectural pass: prototype-safe ICs and dense slots — 2026-11-08 (newest)

**Scope:** Existing PR #19 only, `acro-ecma/engine-2026-11`. The user requested all applicable changes across hidden classes, monomorphic IC, specialized arithmetic, bytecode quickening, arrays, superinstructions and efficient value representation in one autonomous pass. Preserve the branch history, separate PR #20 and production QuickJS-NG. Never force-push, merge or create a new PR without instruction.

### Latest supplied evidence before these edits

`acro-parity-after-isnan-bootstrap_v8.html` passes **179/179 selected cases**; short differential cases below QuickJS-NG **167/170**, median ratio **0.81×** (v7 **0.82×**, also 167 below parity). Workload speed ratios: `fib_recursive` **0.64×**, `loop_arithmetic` **1.04×**, `property_access` **1.19×**, `constructor_objects` **1.27×**, `array_push_sum` **0.94×**, `closures` **0.78×**, `closure_one_shot` **1.11×**, `regexp_churn` **0.78×**, `string_build` **1.67×**. Sample/run drift makes v7→v8 changes noncausal. These are selected parity and workload cases, not full replacement evidence.

### Commits delivered

1. **`66f07c7b34c73439fef21e4b1d52431a4da8a6f9` — share the immutable post-bootstrap Object.prototype shape snapshot.** The existing `Vm::clean_array_proto_shapes` records both Array/Object prototype shapes, checks prototype-chain topology and indexed pollution, and already guards packed-array optimizations. Expose this existing Option within the crate for safe named-store IC decisions; no new runtime field or allocation.
2. **`e067ccd28e43e846f82b70b7a83a1f2088feeb2c` — prototype-sensitive cached-add correctness.** The `ADD_TRANSITION` IC previously guarded receiver shape and nonextensibility but not its prototype. An extensible same-shaped receiver with a different prototype could bypass an inherited setter, read-only data property or proxy trap. Keep the cached-add path only for null-prototype objects or receivers whose direct prototype is the built-in `Object.prototype` and whose immutable baseline shape and null tail prototype still match. All custom/changed proto chains fall back to `put_named`, retaining observed setters/strict errors/Proxies. Added regression for two same-shaped objects with different prototypes and for mutation of Object.prototype after cache warmup. **Tradeoff:** Custom-prototype constructor writes can lose cached-add acceleration until a fully guarded, memory-budgeted per-site prototype identity/shape IC exists. This is a correctness fix; do not claim a Pareto performance improvement without measurement.
3. **`536fddb39ffe0fbbc81b44b639fd8575645be789` — reduce dense-element dispatch.** `Heap::element` now directly returns present non-HOLE slots for all non-`Kind::Arguments` objects, skipping a redundant `mapped_argument` call and kind check; mapped arguments continue the original environment-aliasing path. Added a heap test for Array/Ordinary present and sparse-hole reads. The user-observable indexed fast paths and prototype fallback in `vm.rs` were not changed.

4. **`efc6e6348522ade09fe8f920f60f8f78753045bb` — avoid publishing unusable add IC entries.** `Vm::cached_add_prototype_stable` centralizes the exact safety predicate used at both cache hits and cache publication. Custom/changed-prototype writes still take the generic path, but no longer overwrite a useful monomorphic entry with a transition that will immediately fail its own guard on subsequent accesses. No extra per-site metadata or heap allocation is added.

### Seven architectural priority outcomes

| Priority | Existing architecture / safe decision | Next bounded target |
|---|---|---|
| Hidden classes | Immutable shared shape transitions and max-64 prefix walks remain; no extra native table without strict charging. | Profile misses/prototype polymorphism, then evaluate a small bounded shape lookup index with explicit space cost and GC invariants. |
| Monomorphic IC | Own-slot and first-prototype read caches retained; cached writes now guard identity/topology for supported prototype cases. | Add opt-in per-site prototype identity+shape feedback with GC forwarding, mutation invalidation and exact memory accounting. Test setter, readonly, Proxy, `preventExtensions`, `setPrototypeOf`, accessor redefinition and GC. |
| Arithmetic | Number-specialized dispatch, ToUint32 and string-conversion shortcuts from prior v6 retained. | Phase-separated Number/BigInt/ToPrimitive benchmarks; no unsafe assumption that operations are side-effect-free for generic objects. |
| Quickening | Feedback uses `Ic`, but interpreter bytecode is not dynamically patched across guards. | Define deopt protocol, generation/shape invalidation, atomic patch publication, memory budget and low-frequency interpreter fallback before implementation. |
| Arrays | Existing dense element fast paths preserved; new internal bypass for non-Arguments. | Measure packed versus holey/sparse transitions, prototype indexed setters, typed-array detach and mapped arguments; guard any new arrays tier. |
| Superinstructions | `JumpUnlessCompare`, `IncReg`/`DecReg`, `CallUndefined` already fuse common work. | Instrument opcode pair frequencies, branch target rewrites, exceptions and interrupt/GC safepoints before introducing more. |
| Values | Eight-byte NaN-boxing, 32-bit handles, compact Latin-1/UTF-16 strings are already present. | Keep representation stable unless a measured improvement justifies GC, IEEE-754 and memory-accounting costs. |

**Verification:** Source readback matched all three changed code files after the sequential commits. No Rust/Cargo/rustfmt executables exist in this cloud workspace; new regressions have not been compiled or run. No new measured speedup, peak RSS, full Test262 or browser/host compatibility claim is made. The correctness guard may trade constructor throughput for correct JavaScript property semantics; quantify before enabling a richer guarded IC.

**Stop reason:** Completed all statically safe bounded source changes identified in this pass, recorded the architectural proof obligations and preserved existing branch history. The remaining adaptive compiler tiers/shape indices require profiling and dynamic conformance to prove benefit and no hidden memory or runtime regression. The user is not asked to execute routine commands.

## PR #19 v7 priority review: shapes, ICs, arrays, quickening — 2026-11-07 (newest)

**Scope:** Existing PR #19, `acro-ecma/engine-2026-11`, only. User prioritized (1) hidden classes, (2) monomorphic inline caches, (3) arithmetic specialization, (4) bytecode quickening, (5) array specialization, (6) superinstructions and (7) value representation. Continue autonomous, narrow source changes; preserve PR #20, branch history and the production QuickJS-NG selection. Do not open/merge PRs or broaden the behavioral envelope on static evidence.

### V7 baseline, before these edits

The attached `acro-parity-after-isnan-bootstrap_v7.html` passes **179/179** selected rows; **167/170** short differential cases are below QuickJS-NG, median ratio **0.82×** (v6 0.79×, 168 slower). V7 workload ratios: `property_access` **1.17×**, `constructor_objects` **1.27×**, `loop_arithmetic` **0.99×**, `array_push_sum` **0.93×**, `fib_recursive` **0.64×**, `closures` **0.79×**, `string_build` **1.81×**, `closure_one_shot` **1.11×**, `regexp_churn` **0.76×**. Cross-report timing drift prevents causal attribution to the v6 operator commits. The short-case ratio remains heavily influenced by cold realm setup.

### Static architecture review and bounded changes

| Priority | Verified current architecture | Scope decision |
|---|---|---|
| 1. Shapes | `heap.rs` shares immutable transition nodes keyed by property atom and descriptor bits; dictionary mode begins at 64 named properties. Shape lookup is linear in the prefix depth when not cached. | Keep representation and GC/accounting stable; avoid a second hash index without a peak-memory proof. |
| 2. Monomorphic IC | `ops.rs` already caches own data slots, direct-prototype reads, virtual array length and add-property transitions; shape and receiver/prototype guards handle reads. | `74e89a5`: remove duplicate object-record lookup on cached named writes, and reject cached add transitions on non-extensible receivers even if another object's shared shape matches. |
| 3. Arithmetic | `vm.rs` has Number-specialized arithmetic/relational paths and prior v6 equality/bitwise work. | Preserve signed-zero/NaN/BigInt semantics, no unmeasured rewrite. |
| 4. Quickening | Existing opcode- and IC-site specialization, but no robust adaptive opcode rewrite/deopt generation contract. | Defer self-modifying bytecode tiers until invalidation, GC and code-budget invariants are defined. |
| 5. Arrays | `GetKeyed` and `SetKeyed` have guarded dense existing-slot paths; holes/proxies/exotic receivers fall back. | `74e89a5` + `04f52d4`: share a precise numeric-index check based on truncating cast + f64 roundtrip instead of `fract()`, including the upper-bound exclusion; preserve all existing hole/prototype guards. |
| 6. Superinstructions | Interpreter already has `JumpUnlessCompare`, `IncReg`/`DecReg`, `CallUndefined`, `LdaSmi`. | No speculative new fused opcode; measure opcode pairs and GC/interrupt safepoint placement first. |
| 7. Value representation | `Value` is already an eight-byte NaN-boxed word; heap strings use Latin-1/UTF-16, objects use 32-bit handles. | Do not add an alternate representation without a measured correctness and memory win. |

**Commits:**
- `74e89a54e973f7c8865cc35db94fd5656550748e` — `ops.rs` shared numeric index classification, cached named-write receiver-record reuse, non-extensible `ADD_TRANSITION` guard. Added tests for integer/fractional/signed-zero/nonfinite/2^32-1 boundaries and shape-sharing non-extensible writes.
- `04f52d4c4bc2a694af2683f0253eef596aa6f2cf` — both keyed bytecodes use the shared `index_of_number` helper instead of duplicated `fract()` classification; existing fast element read and overwrite behavior unchanged.

**Review invariants:** Key `2^32-1` is not an array index; `-0` is index zero; fractional/negative/nonfinite keys retain generic property conversion. No fast path may bypass holes, accessors, prototype setters, Proxies, typed arrays, strict writes or array-length effects. Shared shape identity does not encode per-object extensibility: cached adds now check `non_extensible`. Inline-cache entries must be invalidated when a prototype/shape assumption ceases to hold; never mistake identical receiver shapes for equivalent prototype behavior.

### Remaining risks and next agent target

1. **Prototype-sensitive cached adds:** `ADD_TRANSITION` entries currently guard receiver shape and per-object extensibility, but do not encode receiver prototype identity or ancestor descriptor mutation. A receiver with the same shape and a different/mutated prototype may have an inherited setter or read-only property. Define a proven prototype-version/identity guard with exact GC forwarding and OOM behavior; build a failing regression for same-shape/different-prototype writes before enabling or preserving a wider cached-add fast path. Do not add memory-heavy per-site metadata without benchmark evidence.
2. **Shape lookup complexity:** Prefix walk is O(P) until the dictionary threshold 64. Prioritize an experimentally proven small-shape lookup index/shape-local side metadata only if total charged bytes and invalidation remain correct. Read ICs already perform well on v7 synthetic property access; do not destabilize this path with speculative megamorphic caches.
3. **Array specialization:** Existing dense slots only. Typed-array detach/length semantics, sparse holes, mapped arguments, proxies and prototype numeric accessors need explicit guards before any further quickening.
4. **Adaptive quickening / superinstructions:** First measure opcode frequencies/pairs, allocation and deadline safepoints, deopt/rewrite atomicity and inline-cache mutation under GC. Preserve full Interpreter fallback and per-site feedback budget.
5. **Release evidence:** Full pinned Test262, browser/DOM integrations, framework workloads, deterministic OOM, process peak RSS and compiling the added regressions. Do not claim QuickJS-NG replacement readiness.

**Verification and stop reason:** Reviewed `heap.rs`, `ops.rs`, `vm.rs`, `bytecode.rs`, `compiler.rs`, `value.rs`, `builtins.rs` and v7 HTML; final edited Rust files were fetched back and matched precisely. This cloud workspace has no Rust toolchain, so no newly compiled tests, benchmark, crash/OOM or peak-RSS evidence exists. Stopped after the two bounded low-risk commits and documented the larger architectural invariants; no user test handoff is requested.

## PR #19 v6 operator hot paths: bounded static fixes — 2026-11-07 (newest)

**Scope:** Continue only existing PR #19, branch `acro-ecma/engine-2026-11`. The user requested operator-focused performance work in one autonomous pass. Preserve prior history and PR #20; do not create a PR, merge, force-push, enable Acro as the shipped engine or use unproven semantic shortcuts.

### Intake evidence

User-supplied `acro-parity-after-isnan-bootstrap_v6.html`: **179/179 selected PASS**, **168/170** short differential cases slower than QuickJS-NG, median speed ratio **0.79×** (v5 approximately 0.825×; 168/170 slower). V6 synthetic ratios: `fib_recursive` **0.64×**, `closures` **0.82×**, `regexp_churn` **0.78×**, `loop_arithmetic` **0.98×**, `array_push_sum` **0.94×**, `property_access` **1.16×**, `constructor_objects` **1.25×**, `string_build` **1.82×**, `closure_one_shot` **1.05×**. Reports are from different runs and do not isolate code effects; v6 was measured before the changes below.

### Implemented operator-path commits

1. **`a90cdde704c0ef86ce66da1ad6f352e4400e7b3e` — fast VM Number equality and bitwise NOT.** `Instr::StrictEq`, `StrictNe`, `Eq` and `Ne` now compare two Number-tagged values directly, preserving ECMAScript `NaN` inequality and `+0/-0` equality; loose equality of two Numbers has no coercion, so it no longer writes frame PCs or takes a fallible generic path. `Instr::BitNot` directly applies `to_int32` for Number-tagged values; BigInt, objects and all coercion-sensitive cases retain the old `numeric_unary` path and stack-PC checkpoint. A regression covers NaN, signed zero, numeric and mixed equality, user `valueOf` side effects, bitwise boundaries and a loop.
2. **`f7fdaf7fb94c65c921abcc641a1a147e4279f261` — allocation-free Latin-1 StringToNumber.** Trim ECMA whitespace by directly indexed UTF-16 code units, then parse an existing Latin-1 ASCII byte slice with zero temporary Vecs instead of first cloning all units and then allocating a second ASCII Vec. Non-ASCII interior code units still produce NaN; the Utf16 arm retains one bounded-slice conversion (rather than two full copies). The parser itself and coercion order are unchanged. Regression covers blank strings, hex/exponents, negative zero, Infinity, Unicode whitespace, non-ASCII digits, unpaired surrogates, and both storage variants.
3. **`7d849f640fa537c18905f2cff06f356c960a8f76` — bounded ToUint32 fast path.** For finite values in `[0, 2^32)`, truncating `as u32` is equivalent to the ECMA wrap; for `(-2^32, 0)`, truncating to `i64` then casting to `u32` gives the same modulo result. Other values follow the old `trunc().rem_euclid(2^32)` code, with NaN/Infinity mapped to zero. This accelerates all Number bitwise shifts/operations (and `~`) without changing the out-of-range algorithm. Regression cross-checks against the old formula on boundaries, fractions, negative numbers, 2^53, infinity, NaN and 8,193 deterministic small values.

**Source review:** Focused on `ops.rs` coercions, relational/strict/abstract equality and bitwise operation semantics; `vm.rs` bytecode dispatch and fused compares; `bytecode.rs`/`compiler.rs`; `bigint.rs` Number/BigInt unary parity; `value.rs` NaN-boxing; and `string.rs` conversion helpers. Existing arithmetic and relational Number fast paths were retained. All changed sources were read back byte-for-byte from the branch. There is no `cargo`, `rustc` or `rustfmt` executable in the current workspace. The added source tests are **not compiled or executed**; there are no new measured throughput or RSS results.

### Remaining operator risks, next bounded work and stop reason

- Measure Number equality/bitwise/ToNumber microbenchmarks separately from fresh-realm startup before claiming a win; v6 short-case results remain startup-dominated. Guard against signed zero, NaN, `ToPrimitive` callback order, BigInt and Symbol throws, proxy getters and error PC attribution in conformance.
- Deep mixed BigInt/String comparisons, long rope-string ordering, string-to-number UTF-16 conversion, exponentiation/remainder edge paths and primitive boxing remain candidates, but there is no static proof justifying a large rewrite. Preserve exact overflow/2^32 wrapping, IEEE-754 semantics, resource limits, OOM error paths and GC reachability.
- Full pinned Test262, browser/host integration, reentrant operator behavior, deterministic OOM, adversarial memory and process peak RSS still gate any QuickJS-NG replacement claim.
- **Stop reason:** Completed a bounded, operator-specific static pass, three sequential source commits, targeted source regressions and GitHub readback. Changes are uncompiled and unbenchmarked in this environment. Do not ask the user for routine testing or approval; continue only when new evidence/toolchain is available, and leave production QuickJS-NG selected.

## PR #19 v5 one-pass static review: JSON output and UTF-16 allocation paths — 2026-11-07 (newest)

**Scope and guardrail:** Existing PR #19 only, branch `acro-ecma/engine-2026-11`. The user explicitly requested static review and fixes in a single autonomous pass without local-testing handoffs. Keep commits linear, retain all prior history, leave PR #20 and the production QuickJS-NG selection untouched; neither merge nor open a new PR.

### Baseline supplied before this pass

`acro-parity-after-isnan-bootstrap_v5.html`: **179/179 selected parity rows pass**; **168/170** short differential cases below QuickJS-NG throughput, median QuickJS/Acro speed ratio approximately **0.825×** (v4 166/170 and approximately 0.82×). Paired setup medians **0.103 ms Acro / 0.085 ms QuickJS**; separately instrumented Acro realm/bootstrap **0.09855 ms**, compile **0.00285 ms**, dispatch **0.0017 ms**. Workload ratios: `fib_recursive` **0.65×**, `closures` **0.75×**, `regexp_churn` **0.78×**, `array_push_sum` **0.97×**, `constructor_objects` **1.27×**, `property_access` **1.16×**, `string_build` **1.84×**, `closure_one_shot` **1.12×**, `loop_arithmetic` **1.02×**. These are run-to-run snapshots, **not causal evidence** of individual changes. The selected report is not Test262/browser-host/peak-RSS validation.

### Three additional focused code commits, after the v5 measurement

1. **`9ae707d25a2da642b5931b1010c5d32b2b642375` — direct JSON string quoting.** A generic code-unit walker quotes `JsStr::Latin1` and `JsStr::Utf16` without allocating an intermediate UTF-16 copy per string. Four-digit `\\uXXXX` escaping now writes six UTF-16 units directly instead of allocating a formatted Rust String for each control character/lone surrogate. Existing surrogate-pair handling, escapes and property callback behavior are preserved. Two pure unit regressions cover Latin1/surrogate quoting and lowercase four-digit escaping.
2. **`07695970f3d53a10272884b5028c134661a39c91` — direct atom key encoding.** JSON member names are quoted directly from the atom table, avoiding Rust String and temporary UTF-16 Vec allocations. Reviver key lookup obtains UTF-16 directly with a checked reservation, and `toJSON`/replacer key arguments clone the canonical `JsStr` directly. This also corrects a real well-formedness bug: the previous atom-name path used lossily decoded Rust UTF-8 and could replace an unpaired surrogate in a JSON object key. A JS regression covers `JSON.stringify` on an unpaired-surrogate key.
3. **`3f621b96126b251fb93c4156b258bc91e2cce06e` — streaming JSON containers.** Array elements now append directly to the output buffer, without a per-element Vec; object property values keep at most one temporary value buffer at a time, are emitted immediately and are not retained in a `Vec<Vec<u16>>` of members. Repeated deep `indent.clone()` snapshots were replaced with length bookmarks and `truncate`. When pretty-printing, comma/newline/indent order matches the former `close()` routine. Omitted object properties are still evaluated **before** their keys are emitted, and array omissions still serialize as `null`. A JS regression checks nested arrays, omitted keys and two-space formatting.

**Static verification state:** Final `json.rs` was fetched from the PR branch and matched the submitted source exactly; all three commits were fast-forward contents updates on the existing branch. No `cargo`, `rustc` or `rustfmt` toolchain/checkout is provided in this cloud workspace. The four added tests were written but **not executed**. Do not report a measured speedup, fully enforced native memory bound, complete ECMAScript conformance or host readiness without execution evidence.

### Remaining work, priority and stop reason

- **Highest performance gap:** Cold realm creation dominates short cases (approximately 0.09855 ms median in the v5 diagnostic); 168/170 short cases remain below QuickJS-NG, with recursive calls/closures/RegExp also below parity. Additional optimization of bootstrap initialization and call-frame allocation needs equivalently configured, paired benchmarks and full semantic/GC regression coverage. No speculative lazy-prototype or calling-convention rewrite is justified by static evidence alone.
- **Remaining potentially superlinear paths:** JSON.stringify `stack.contains` detects cycles in O(depth) per nested object; `property_list` deduplicates replacer keys with `Vec::contains` (O(N²) in adversarial lists); JSON.parse with reviver linearly searches source-member names. A dedup/index redesign must define hash-collision, key normalization, allocation-failure, GC and reentrant callback invariants before implementation.
- **Memory accounting:** Charges for RegExp payloads are partial; cache-table overcapacity, compiler scratch, transient JSON strings/output, native call stacks and independent peak RSS are not proven to fit a single exact budget.
- **Release gates:** Full pinned Test262 (including complex RegExp/TypedArray), browser/DOM host integration, deterministic OOM fault injection, application frameworks and peak RSS. Keep QuickJS-NG as production default until explicit readiness evidence meets the architecture gate.
- **Stop reason:** Completed the bounded one-pass static source changes, three isolated commits, tests-as-source and documentation. Safe semantic and performance claims require an executable Rust/toolchain and representative host data; the user is **not** being asked to run additional commands as part of this pass.

## PR #19 v4 follow-up: object-rest indexing and JSON lookup efficiency — 2026-11-07 (newest)

**Scope:** Existing [PR #19](https://github.com/acolium/acolium-dev/pull/19), branch `acro-ecma/engine-2026-11`. The user wants one autonomous static pass, focused commits and an explicit handover—not another routine command/test handoff. Preserve branch history, the separate PR #20, and production QuickJS-NG selection. Do not open a new PR or merge on static evidence.

### Latest user-supplied evidence, before this follow-up's edits

`acro-parity-after-isnan-bootstrap_v4.html` reports **179/179 selected PASS**, **166/170** short differential cases below QuickJS-NG speed parity, median short-case QuickJS/Acro ratio **0.82×** (v3 also 0.82×; 167/170 below parity). Paired runtime/context setup median: **0.109 ms Acro / 0.090 ms QuickJS** (v3: 0.100 / 0.083 ms). Separate Acro realm/bootstrap diagnostic median **0.1078 ms** (v3: 0.0960 ms), parse **0.00655 ms**, compile **0.0029 ms**, dispatch **0.0018 ms**. Workloads: recursive Fibonacci **0.63×**, closures **0.82×**, regexp_churn **0.78×**, array_push_sum **0.97×**, loop_arithmetic **1.00×**, property_access **1.18×**, constructor_objects **1.28×**, string_build **1.82×**, closure_one_shot **1.08×**. Both engines' sampled setup costs moved between runs; do not infer a regression or optimization win from these run-to-run differences. The HTML has no independently verified commit fingerprint, and all results are selected tests, not Test262 replacement evidence.

### Three isolated bounded code commits

1. **`6857671012972c8dd31f42042e5ab31f693afd0e` — realm bootstrap name-cache rebalance.** The existing 16-entry `Builder::frequent_names` array now caches `get [Symbol.species]`, constructed by seven standard species accessors, instead of the three-use `from`. The primitive getter-name text and property descriptors are unchanged. The array stays the same size, while static direct registrations predict four fewer duplicate heap-string entries per realm. Do not attribute a measured startup win until equivalent host runs exist.
2. **`6b7847aa79acb316fe248d5b0326ad668d8285b9` — object-rest excluded-key search.** For more than eight converted exclusions, the VM sorts/deduplicates its *existing* temporary `Vec<Key>` in place using a collision-free `u64` rank that distinguishes `Atom`, `Index`, and `Absent`; `copy_data_properties` then binary-searches that explicitly marked sorted slice. The small-list linear path and ordinary object-spread no-exclusion path remain unchanged. Every potentially observable `ToPropertyKey` conversion occurs before sorting, so conversion/getter/proxy order is preserved; membership rather than exclusion order determines CopyDataProperties. Large excluded-key work becomes O(K log K + M log K) comparisons instead of O(K·M), with no added lookup container. Growth of the temporary exclusion Vec is now `try_reserve`/OOM-checked before push. A regression evaluates an 11-key object-rest pattern and property order. Native scratch capacity itself is still not charged to a strict global budget.
3. **`9e873dcfaaf0981eb354793b3ebc4371d6a49f22` — JSON.stringify `toJSON` key reuse.** A serializer lazily interns the immutable `toJSON` atom once and uses the normal `Vm::get_by_key` property-get path for each nested value; an internal literal `rawJSON` lookup likewise avoids allocating a disposable JS String. This does **not** cache a property value or skip getters, proxies, callbacks or reentrant `toJSON` invocations. Atom identifiers stay stable across GC and are local to each runtime. The new regression checks repeated nested `toJSON` calls and exact output.

**Static verification:** The four changed code files (`builtins.rs`, `vm.rs`, `lib.rs`, `json.rs`) were fetched by exact final code commit and matched their generated replacements byte-for-byte. No Rust toolchain (`cargo`, `rustc`, `rustfmt`) or checkout is present in this cloud workspace; therefore **no compile, conformance, dynamic OOM, benchmark, browser-host or independent peak-RSS claim is made for these new edits**. The PR is still open.

### Remaining gaps, guardrails and stop reason

- Short fresh-runtime cases still trail QuickJS-NG, mainly due to realm/bootstrap setup; recursive dispatch and closures remain below parity. Only 4/170 v4 short cases reach 1.0×. Broad lazy built-in initialization, shared mutable prototypes, or calling-convention/JIT rewrites cannot be proven safe from static inspection alone. Keep resource limits, object identity/descriptors, GC reachability, failure atomicity and observable property access semantics as invariants.
- Source sweep from the prior pass covered 37 non-generated engine Rust modules. Remaining adversarial candidates: `json.rs::Serializer::stack.contains` is linear at every nested object, and `JSON.stringify` replacer-key deduplication uses a linear scan. Addressing these via new hash/sort structures requires native scratch budgeting and careful behavior across user-defined JS callbacks/GC. Those are **not** covered by the bounded atom-cache change. Continue RegExp memory/cache accounting, full Test262, hostile-input/OOM and process peak RSS work before considering replacement.
- **Why this pass stopped:** Three source-level changes have strong local equivalence arguments and were committed/read back. Further large structural changes need an executing Rust environment to establish correctness and Pareto benefit, which is unavailable here. Continue autonomously with that evidence when possible; do not treat the user as a test runner or merge without authority. Earlier handover content remains below, intact.


## PR #19 v3 follow-up: slot-arena reuse and wide source sweep — 2026-11-07 (newest)

**Current scope and intent:** Continue [PR #19](https://github.com/acolium/acolium-dev/pull/19) on `acro-ecma/engine-2026-11`, preserving existing history, open PR, PR #20 and QuickJS-NG production selection. The user requested a single autonomous static pass with no further routine benchmark/test handoff.

### Supplied v3 evidence (not causal proof)

The new attachment `acro-parity-after-isnan-bootstrap_v3.html` reports **179/179 selected PASS**, with **167 of 170 short differential cases below QuickJS-NG parity** and median QuickJS/Acro ratio **0.82×** (v2: 0.79×). Median paired setup is **0.100 ms Acro / 0.083 ms QuickJS** (v2: 0.105 / 0.083 ms). The separate opt-in Acro startup phases have a realm/bootstrap median **0.0960 ms** (v2: 0.1008 ms), parse **0.0061 ms**, compile **0.00245 ms**, and dispatch **0.0015 ms** on the selected differential cases. Workload ratios: fib_recursive **0.64×** (v2: 0.61×), closures **0.85×** (v2: 0.76×), loop_arithmetic **0.99×**, array_push_sum **0.93×**, regexp_churn **0.77×**, property_access **1.18×**, constructor_objects **1.25×**, string_build **1.82×**, closure_one_shot **1.09×**. Different benchmark runs vary, and the HTML does not establish a code-commit fingerprint; do **not** assign numerical wins causally to an individual source edit or infer full conformance.

### Additional source commits and proof boundaries

1. **`23f6b0ddfdc8f363fa2fc4bf62ddaee63c391b80`** (`heap.rs`) — `ensure_slot_capacity` now grows an object's property slot run *in place* when the run already owns the tail of the append-only slot arena. As with the preexisting dense-element tail optimization, every reference is an offset, so the Vec allocation may move without exposing an invalid pointer. Only the additional `new_cap - old_cap` cells are reserved and charged; old property values remain at the same offsets, eliminating a redundant copy and superseded arena run. Interleaved objects still take the previous copy path. Capacity doubling uses `saturating_mul`, and resulting ends are checked against the `u32` slot address limit before mutation. Two regressions cover tail growth, interleaved non-tail growth, independent values, completed GC and exact arena recount.
2. **`76a2b89ec78f5744f9907db3fe4685ec0b025dd7`** (`heap.rs`) — common lexical-environment/element slab reservations skip the allocation helper when already-charged Vec capacity suffices, while out-of-range `u32` ends reject before reserving. Heap-string metadata also skips a no-op reservation when table capacity is available, but still charges every string payload against the configured limit before publication. Growth, accounting, OOM handling and observable values remain on the same paths.

**Readback and verification:** Fetched `heap.rs` at the second exact commit SHA; it matched the intended replacement byte-for-byte. The cloud workspace has no `cargo`, `rustc` or `rustfmt`; no compiled execution or post-commit benchmark is claimed. The source edits are semantically bounded but not dynamically validated. Keep full Test262, browser-host integration, injected OOM, sanitizer, representative framework cases and independent peak RSS as hard readiness gates.

### Expanded static review, remaining performance work and why stopped

- Fetched and mechanically scanned **37 non-generated `acro-ecma/src` Rust modules**, excluding the two static generated Unicode data tables. Also inspected the relevant heap, VM, compiler, built-in, RegExp and JSON code around reported matches. This is broad **pattern-oriented static coverage**, not a formal proof of every engine algorithm.
- `json.rs` uses linear `Serializer::stack.contains` cycle checks at each nesting level (potential quadratic behavior on deeply nested acyclic objects) and `keys.contains` while deduplicating a long stringify replacer property list. `builtins.rs::copy_data_properties` tests each own key against a linear excluded-key list. These remain candidate adversarial input costs. Adding hash/sort scratch state could increase uncharged native allocation, alter exception timing or interact with JS callback/GC forwarding. No unconditional mutation was made without a bounded design and conformance proof. Prior large-string RegExp `v` set improvements remain in place.
- Structural speed gap persists: 167/170 short cases slower than QuickJS-NG; recursion and closure workloads trail; full realm initialization still dominates startup. Profile exclusive phases and safe stack/object lifecycle paths in an autonomous Rust-equipped environment before considering calling-convention, direct-JIT, lazy-realm or prototype sharing changes. Do not burden the user with repeated test commands.
- **Stop reason:** The verified static slot/arena opportunities were committed in sequence. Remaining candidates require a testable native-memory and JS-observability contract; further speculative changes could undo conformance, robustness or memory efficiency. Continue from this handover when build/CI execution is available; do not merge or declare QuickJS-NG replacement readiness.


## PR #19 bounded follow-up: v2 benchmark and static hot-path reductions — 2026-11-07 (newest)

**Branch and instruction:** Continue the existing PR #19 on `acro-ecma/engine-2026-11`. The user requests a single uninterrupted static review and does **not** want another routine test-command handoff. Preserve prior commits, PR #20, the shipped QuickJS-NG runtime, and the existing PR; never create a new PR or merge on this basis.

### Most recent supplied evidence (before these commits)

The attached `acro-parity-after-isnan-bootstrap_v2.html` selected **179/179 PASS**, with **167/170** short differential cases slower than QuickJS-NG; median short-case QuickJS/Acro ratio **0.79×**. Median paired setup was **0.105 ms Acro / 0.083 ms QuickJS**. The separate opt-in Acro startup phases were approximately **0.0030 ms heap / 0.1008 ms realm / 0.0003 ms VM**, still dominated by full realm bootstrap. Workload ratios: fib_recursive **0.61×**, closures **0.76×**, regexp_churn **0.76×**, property_access **1.17×**, constructor_objects **1.22×**, string_build **1.82×**. The preceding report (`acro-parity-after-isnan-bootstrap.html`) had a 0.76× short-case median, 0.110 ms paired Acro setup, fib 0.64× and closures 0.83×; this is run-to-run evidence, **not** a proven change attributable to an individual commit. These are selected correctness and timing observations, not full Test262, browser, OOM or peak-RSS evidence.

### Isolated implementation commits and static proof

1. **`91f1659`** — `vm.rs`: added `reserve_stack_additional` to skip a `Vec::try_reserve` call when already-charged register-stack capacity accommodates a frame/constructor/native argument window or spread. On a growth event it calls the same checked reservation and maps its failure to `OutOfMemory`; the frame-size, call-depth, stack-value, closure, constructor, proxy and tick semantics are untouched. Recursion with reusable spare capacity is the motivating hot path.
2. **`c5c0b0b`** — `heap.rs`: object allocation calls the arena-growth helper only when the object vector is full. A fresh native/script closure with validated two-property shape now appends its own `[length, name]` slot pair directly after the same charged two-value reservation, removing general-path zero initialization and two slot lookups. The shape validation, per-function slot ownership, `allocated` marker, capacity accounting, OOM failure-before-publication, and later property growth remain intact; relevant existing tests were extended to assert exact two-slot append and `accounted == recount()`.
3. **`f24bf0d`** — `compiler.rs` and `compiler/emit.rs`: reuses the `arguments` free-name analysis for mapping and register creation, and analyzes all three hidden bindings (`%home`, `%function`, `%new.target`) together. The hidden names are inaccessible as source identifiers. For each one, removing the other two from the initial outer binding set does not change whether that name is free; the resulting flags and declarations are unchanged, while up to three full syntax-tree traversals collapse into one. This targets parsing-adjacent compilation of deep/large framework functions; runtime dispatch is unaffected.

**Readback:** The resulting GitHub commit `f24bf0d7fde4fd814ef8a2e90a1a8f51c64f5598` was inspected by fetching the four modified source files at that exact SHA; all four matched the generated replacements byte-for-byte. GitHub reported no status entries or check runs at inspection time. There is **no Rust toolchain or source checkout in this cloud execution workspace**, so none of these new commits has a local `cargo check`, `rustfmt`, Test262, benchmark, browser integration, injected-OOM, sanitizer, or independent peak-RSS result. Avoid attributing measured speedups to them or claiming replacement readiness.

### Remaining work and safe stopping boundary

- The startup gap is still realm/bootstrap work; broad lazy initialization or cross-realm sharing is **not statically proven safe** for JS function identity, descriptors, mutability, roots, accounting and OOM. Do not ship an unmeasured architectural rewrite.
- Fib/closure ratios still demand exclusive CPU profiling of dispatch, stack windows, environment and return paths. Profile compile phases independently of the paired QuickJS benchmark before changing calling conventions or closures. The new capacity guard and native initialization should be measured by CI or an available autonomous Rust environment; do not offload routine tests to the user.
- Native scratch and RegExp cache-capacity charging, complete Test262/host conformance, representative framework workloads, strict heap limits and process peak RSS remain non-negotiable QuickJS-NG replacement gates. Keep production on QuickJS-NG until proven otherwise.
- Stop here because the bounded source-level optimizations with straightforward invariants were applied and published; further speculative dispatch or lazy-bootstrap changes exceed what can be validated statically without an executing Rust environment. Continue autonomously when verification capabilities become available. Preserve every prior handover section below.


## PR #19 one-pass static performance review — 2026-11-07 (latest)

**Scope:** Existing [PR #19](https://github.com/acolium/acolium-dev/pull/19), `acro-ecma/engine-2026-11`. The user explicitly requests independent static performance review and commits without asking them to act as a local test runner. Do **not** ask the user for another routine Mac command batch. Preserve branch history, PR identity, separate PR #20 work and the shipped QuickJS-NG runtime.

### Intake and evidence at starting head `464cc08db7d69058bfbab67164e86ebbf93bd1f7`

- The attached 11-sample balanced-order `acro-parity-after-isnan-bootstrap.html` contains **179/179 selected PASS**. Differential median QuickJS/Acro ratio **0.76×** (167/170 below parity), median setup **0.110 ms Acro / 0.084 ms QuickJS**. Separately instrumented Acro startup medians: **heap 0.0032 ms, realm 0.10525 ms, VM 0.0003 ms**. Workload ratios: recursion 0.64×, loop 1.02×, property access 1.17×, constructors 1.22×, array push/sum 0.92×, closures 0.83×, string build 1.82×, closure-one-shot 1.04×, RegExp churn 0.77×. This does not prove replacement readiness or isolate exclusive CPU call costs.
- The source review included `builtins.rs` bootstrap and name cache, `heap.rs` atom allocation/shape transitions and native slot initialization, `vm.rs` dispatch and call-frame setup, `regexp.rs` Unicode sets and its matcher, and `string.rs`/value storage. Normal heap and script limits are not a hard cap on all native scratch allocations.

### New isolated commits and static complexity proof

1. `dd0463f8dd4ab3d224c988d14c27cd42e06c9c12` — for Unicode RegExp `v`-mode **string sets larger than eight elements**, replace nested linear membership scans with lexicographic in-place sort/dedup for union and sorted binary search for intersection and difference. Large union is now O((n+m) log(n+m)) comparisons versus O(n·m), and intersection/difference become O(m log m + n log m) versus O(n·m), aside from string-comparison cost. Existing small-set linear paths remain unchanged; no extra large heap lookup table is introduced. The completed class still sorts alternatives by descending matched-string length. Internal Rust regressions test large and small unions, intersections and differences. This is a bounded worst-case algorithm improvement, **not** an expected speedup to the supplied simple-pattern RegExp churn workload.
2. `179aa9202c277472b3c0cb17d5d1047892ab02ff` — formatting-only cleanup of new RegExp assertion expressions.
3. `4769c631806ac69536900d61fcad7f517a4cce78` — keep the 16-slot bootstrapping function-name cache the same size while replacing cached `parse` (two direct method usages) with `set` (four direct method usages), as counted from 426 direct/literal-loop method registrations. This should avoid two duplicate heap-string allocations per fresh realm with no cache capacity increase and unchanged string/name semantics; it is not a measured latency claim.

### Remaining fundamental performance blockers and audit conclusions

- The **~0.105 ms realm/bootstrap phase** dominates short-script startup, with several hundred native methods/accessors installed per fresh realm. Broad lazy initialization, cross-realm shared objects and object-template copying could materially change function identity, descriptors, GC roots and OOM semantics; **do not** implement such architecture without full dynamic proof. The Date and global `isNaN` redundancies are removed; direct duplicate registration scan and four simple method tables found no further exact duplicates.
- Recursive Fibonacci at **0.64×** and closure workloads at **0.83×** are dispatch dominated. VM call/frame initialization, environment walk, stack and local initialization remain high-priority for **exclusive CPU profiling**. Do not alter instruction tick accounting, exception unwinding, parameter semantics, sloppy/strict `this`, class/bound/proxy behavior or GC liveness speculatively.
- RegExp `v`-mode set construction previously had repeated `Vec::contains` membership scans. The new large-set approach is statically better asymptotically, but transient vector growth, compiler `Vec<u32>` materialization, Unicode AST allocations, and exact cache capacity charging remain unresolved. Full Unicode-set/Test262 behavior requires conformance runs before declaring substitution.
- The supplied benchmark's result is **selected parity only**. Full unfiltered pinned Test262, real browser scheduling/integration, injected OOM, fuzz, independent RSS/peak memory, security and production benchmark gates remain incomplete.

### Verification and handover without burdening user

The shared cloud executor has GitHub source/read/write access, but **no checked-out Rust workspace and no `cargo`, `rustc` or `rustfmt`**. These new source commits are **uncompiled and unbenchmarked**; static readback and reasoning cannot replace runtime proof. Do not claim the end-to-end Acro/QuickJS ratio changed. An agent with a preconfigured Rust environment can perform formatting, full tests, the selected parity comparator, adversarial large-`v` set tests, Unicode conformance, peak RSS and profiler runs autonomously in a single pass, recording any failure and fixing it in a focused commit. Do not turn those steps into a new user testing request. Preserve existing PR and commit a fresh next-agent handover upon stopping.

## PR #19 clean Date-bootstrap verification and global isNaN cleanup — 2026-11-07 (latest)

**Existing PR/branch:** [#19](https://github.com/acolium/acolium-dev/pull/19), `acro-ecma/engine-2026-11`. No merge, force-push, new PR, hosted CI or shipped-runtime switch. This pass began at `acaccdbcc49bfcdf673fabff4cc1f725ba72368e`; user supplied `Pasted markdown(2).md` and `acro-parity-after-date-bootstrap.html`.

### Verified Mac host outcome at `acaccdb`

- `cargo fmt -p acro-ecma -- --check` **passed with no formatting diffs**. `cargo check -p acro-ecma --all-targets` passed with the same six standalone Test262-example `dead_code` warnings.
- Library **78 tests passed**, RegExp cache **2**, weak-GC **6**, closure environment **5**, benchmark example **13**: **104/104 selected tests passed**.
- Release 11-sample alternating-order parity with opt-in phase diagnostics: **179/179 selected PASS**, zero skipped and zero oracle failures. Full Test262, browser integration, OOM/fuzz and peak RSS not established.
- Differential median QuickJS/Acro ratio approximately **0.76×** (168/170 below 1×), paired setup Acro **0.112 ms** versus QuickJS **0.086 ms**. Differential startup-phase medians on the separate Acro diagnostic: heap **0.0034 ms**, realm/bootstrap **0.10765 ms**, VM **0.0003 ms**; realm remains about **96.7%** of these phases. `fib_recursive` **0.64×**, closures **0.80×**, regexp churn **0.77×**, property access **1.18×**, constructors **1.26×**, string build **1.83×**.
- The prior balanced-order run had startup realm median **0.1044 ms**, now **0.10765 ms**. Three Date-method duplicate registrations removed in `41b4117` provably save three native-function allocations per realm, but the available benchmark does **not** establish a latency win. Variation in clock, CPU thermals and measurement noise must not be misattributed.
- `regexp_churn` still reports completed GC releasing **235 compiled entries / 100,580 charged native RegExp payload bytes** to zero; this is partial retained accounting, not process peak RSS.

### Additional confirmed static improvement, pushed after this host run

- `af879c338b94de55c3ae76fdd1cecd8e4dc671b0` — `builtins::create_realm` was registering the global `isNaN` twice: first with `Native::IsNaN`, then immediately with `Native::GlobalIsNaN`, the latter overwriting the former before any JavaScript ran. Removed the first redundant `b.method(global,...)`, preserving the final coercive global `isNaN` implementation. A new library test asserts `isNaN('not a number')`, `!isNaN('12')`, `!Number.isNaN('not a number')`, `Number.isNaN(NaN)` and the global function name. One native-function object and associated property initialization are avoided per realm. A scan of direct method registrations and four simple method tables found no other exact duplicates. **Not compiled or benchmarked after this commit**.

### Continuous next-agent work and proof boundary

1. On the host run `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, `cargo test -p acro-ecma --lib`, the RegExp/weak-GC/closure test binaries and `cargo test -p acro-ecma --example parity_bench`. Validate the new `isNaN` test and ensure no style changes. Fix failures in isolated commits.
2. Rerun release 11-sample balanced-order `parity_bench --profile-phases --no-open --output target/acro-parity-after-isnan-bootstrap.html`. Use multiple runs for startup; attribute no numerical speedup until the variation excludes measurement noise.
3. The largest measured short-case cost is **realm/bootstrap**, but broad lazy-intrinsic, shared-object or identity-changing rewrites are unsafe without full conformance/GC/host evidence. Profile exclusive costs of native function allocation, shape transitions and atom interning; pursue only bounded, semantics-preserving changes with before/after proof. Explicitly preserve independent per-realm function identity, property descriptors, OOM atomicity and GC rooting.
4. For long workloads, CPU-profile recursive calls and closures before changing frame setup or environment capture. RegExp compiler scratch, Unicode-set work, hash slack, peak RSS, full Test262 and browser task scheduling remain unresolved. The final replacement gate is **not met**.
5. Continue preserving existing history and updating this plan. Cloud workspace has GitHub source access but no Rust compiler/toolchain; the new `isNaN` commit is static-proof only until host verification. This is the current stopping reason for further behavior changes.

## PR #19 balanced-sampling host proof and Date bootstrap cleanup — 2026-11-07 (latest)

**PR/branch:** existing [#19](https://github.com/acolium/acolium-dev/pull/19), `acro-ecma/engine-2026-11`; preserve open PR, history, commits, and the shipped QuickJS-NG binding. This pass began at `e02ea7ab989e88b14646be754f43f85530e3c6ad`. The user supplied `Pasted markdown(1).md` (Mac terminal output) and `acro-parity-after-startup-phases.html` (11-sample report) and requested one continuous best-effort pass.

### New host evidence (applies to `e02ea7a`, not to commits below)

- `cargo check -p acro-ecma --all-targets` passed. Six standalone Test262-example dead-code warnings remain. `cargo test -p acro-ecma --lib`: **77 passed**; RegExp cache test **2**, weak-GC test **6**, closure retention **5**, benchmark example tests **13**: **103/103 selected tests passed**.
- Release parity with `--samples 11 --profile-phases --no-open`: **179/179 selected PASS** (170 differential scripts + nine workloads). Full Test262, host integration, injected OOM, real peak RSS and replacement gates are **not** established.
- `cargo fmt -p acro-ecma -- --check` failed solely for two formatting hunks in `examples/parity_bench.rs`: the two `measure(...)` closure bodies and the paired-order test assertion. No other formatter differences were reported.
- Balanced-order short-case median QuickJS/Acro ratio **0.76×** (167/170 below parity); median paired setup Acro **0.109 ms** versus QuickJS **0.083 ms**. Recursion **0.63×**, closures **0.81×**, RegExp churn **0.76×**, property access **1.18×**, constructors **1.23×**, string build **1.81×**. Do **not** claim a performance regression against the earlier grouped-sampling series because benchmark order and local clock conditions changed.
- Separately instrumented startup phase medians over 170 short cases: heap construction **0.0032 ms**, built-in realm/bootstrap **0.1044 ms**, VM creation **0.0003 ms**. Realm bootstrap accounts for about **96.7%** of these Acro-only diagnostic startup phases; this is one separately instrumented sample per row, not a breakdown of each uninstrumented median. This identifies the next optimization target without implying that individual bootstrap methods dominate.
- RegExp churn still reclaimed **235 retained entries / 100,580 charged bytes** to zero after a completed GC. These counters exclude transient compiler allocations, allocator overhead and process peak RSS.

### Focused commits pushed in this pass (no local Rust build available)

1. `4d4176db04450c99268f40ecd348ad9bdeb1a7b6` — exact host-rustfmt transformations for two remaining benchmark hunks. Formatting-only; **requires fresh `cargo fmt` verification**.
2. `41b4117908f8bc2b71e1fd5653b4efde3686cec1` — remove three immediately repeated Date constructor registrations (`now`, `parse`, `UTC`) in `builtins::create_realm`. Each `Builder::method` call allocated a new native function, defined the same own property and installed name/length; the second set overwrote the first before any JavaScript ran. Removing it avoids exactly three redundant native-function objects and property initialization passes in every fresh realm while retaining the same Native IDs, names and descriptors. An ordinary-runtime unit regression checks the visible methods' callability, names and stable property retrieval. This is a logically safe small bootstrap/memory improvement, **not a measured end-to-end speedup**.

### Next continuous agent plan and stop condition

1. On the Mac host, run `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, `cargo test -p acro-ecma --lib`, the three targeted test binaries and `cargo test -p acro-ecma --example parity_bench`. Verify the new Date test and that no formatter differences remain; fix any discovered failures immediately as isolated commits.
2. Run `cargo run --release -p acro-ecma --example parity_bench -- --samples 11 --profile-phases --no-open --output target/acro-parity-after-date-bootstrap.html`. Compare like-for-like with the supplied balanced-order report (not the older grouped-order baseline). If the measured gain is within timing noise, do not ascribe a numerical speedup to this commit; this change has static allocation-count proof but not process-RSS or latency proof.
3. Do **not** jump to lazy builtin creation, shared realm objects, global object templates or reordered bootstrap without a full conformance/identity/GC/host proof. The next likely opportunities are measured exclusive costs of creating native functions, shapes and atoms during realm bootstrap. Obtain CPU sampling or opt-in per-bootstrap-group diagnostics before pursuing them. Maintain independent realm identity and OOM fault atomicity.
4. Profile `fib_recursive` and closure-heavy workloads for dispatch/call frame costs before rewriting VM paths. Preserve nested environment capture, arguments, `this`, constructor/proxy/bound function behavior and GC roots.
5. Continue compiler/RegExp scratch and cache capacity budgeting, explicit OOM/fuzz, full pinned Test262, browser job/task scheduling and independent peak RSS. Do not claim replacement readiness. No new PR, merge, force-push, hosted CI or runtime switch.
6. Preserve a fresh handover at every stop. This cloud executor still has no cargo/rustc/rustfmt and no checked-out repository; the new changes are statically reviewed and GitHub-readback verified but **uncompiled after the supplied host run**. This is the stop boundary for additional behavior-changing optimization without new host proof.

## PR #19 11-sample Mac evidence, startup phases and balanced sampling — 2026-11-07 (latest)

**PR/branch:** Existing [#19](https://github.com/acolium/acolium-dev/pull/19), `acro-ecma/engine-2026-11`; preserve history, keep the PR open and do not switch `acro-script` away from QuickJS-NG. This pass began at `aa97f95c97ac9300cf79acac0f6f3e2538cd36b2` after the user supplied `Pasted markdown.md` (host command output) and `acro-parity-after-rustfmt.html` (11-sample report).

### Observed host verification (pre-new-changes)

- Engine-only `cargo fmt -p acro-ecma -- --check` still reported exactly one difference: one trailing blank line at the end of `crates/acro-ecma/src/promise.rs`. `cargo check -p acro-ecma --all-targets` succeeded, with the same six dead-code warnings from the standalone Test262 example.
- `cargo test -p acro-ecma --lib`: 76 pass; `--test regexp_cache_reuse`: 2 pass; `--test weak_gc`: 6 pass; `--test closure_environment_retention`: 5 pass; `--example parity_bench`: 12 pass. Total **101 pass / 0 fail** among the requested targets.
- Release `parity_bench --samples 11 --profile-phases --no-open` reported **179/179 selected PASS** (170 differential, nine workload) and correctly stated that full replacement readiness is not established. No Test262 corpus was supplied.
- Differential median total QuickJS/Acro ratio: approximately **0.78×**, versus 0.80× in the previous seven-sample report; **168 of 170** short cases below 1×, versus 166 previously. Median setup Acro 0.102 ms and QuickJS 0.079 ms; median evaluate+conversion Acro 0.011 ms and QuickJS 0.008 ms. Separately instrumented median Acro phase times: parse 7.2 µs, compile 3.3 µs, registration 1.4 µs, dispatch 2.0 µs. These diagnostic clocks are outside benchmark samples and cannot simply be summed or compared to QuickJS internals.
- Workloads (QuickJS/Acro speed ratios): `fib_recursive` 0.64×, `closures` 0.80×, `regexp_churn` 0.75×, `property_access` 1.16×, `constructor_objects` 1.25×, `string_build` 1.80×. `fib_recursive` dispatched for approximately 15.14 ms in a separate diagnostic; execution and the call path remain the priority there.
- Differential #126 had ratio 0.22× in this run versus 0.81× before, with Acro elapsed min/median/max 0.134/0.402/1.078 ms versus prior 0.104/0.110/0.119 ms. It is a large unsteady measurement outlier and must not be called a code regression without repeated isolated samples and host CPU context.
- `regexp_churn`: charged retained compiled-RegExp payload 100,580 bytes / 235 entries before completed diagnostic GC and 0 bytes / 0 entries afterward. This is one charged retained category, not process peak RSS or full transient/native allocation budgeting.

### New commits in this pass — read/compile status

1. `b2fc4281b64aba069eacf686d10e83257396a8c0` — remove the single remaining `promise.rs` trailing blank line. Exactly matches the host's last rustfmt diagnostic; no runtime code behavior changed. **Not yet rechecked on host**.
2. `2a21ba2090b0434f2aae2854c2d14f6a7cdbf5e0` — add an opt-in `Runtime::new_profiled` returning `RuntimeInitProfile { heap, realm, vm }`; render those categories in the separately instrumented `--profile-phases` HTML diagnostic. The production `Runtime::new` path and comparative timing samples are left untouched. Added a test that checks ordinary/profiled completion parity and low-heap OOM parity. **Static review only, no Rust toolchain**.
3. `1029145000945902bd6e8c226b1f766aedf13aa1` — change differential/workload/custom benchmark sampling from all-Acro then all-QuickJS to alternating Acro/QuickJS, QuickJS/Acro per item; preserve fresh-runtime isolation and paired setup+execution medians via the existing aggregator. Add order/median/heap regression test, and document the order in the HTML. This is a **measurement methodology change**; new ratios must not be assumed comparable to the prior grouped-sampling run. Test262 variant sampling remains separate. **Static review only, no Rust toolchain**.

### Required continuous next steps and invariants

1. On a Rust host, run `cargo fmt -p acro-ecma -- --check`; `cargo check -p acro-ecma --all-targets`; the five test targets above. If the new profiling/sampling code needs rustfmt correction or has a compile/test failure, fix it as an isolated commit before optimization. Do not conflate engine-only formatting with unrelated browser crate changes visible under `cargo fmt --all`.
2. Run an 11+ sample release matrix after the balanced-order change, with `--samples 11 --profile-phases --no-open --output target/acro-parity-after-startup-phases.html`. Record startup heap/realm/VM timing distributions. The diagnostic has one separate sample per case: repeat in controlled conditions before optimizing built-in initialization. Check that 179 selected cases retain agreement; do not interpret ratios across changed sampling methodology as code speedups.
3. Run isolated release-mode CPU flamegraphs for recursive Fibonacci, closure construction/calls and RegExp churn. Establish precise dominant call-frame, dispatch, closure-environment, cache and GC sites before behavioral rewrites. A speed gain must preserve strict/sloppy `this`, lexical scope, arguments, class call guards, proxies, bound functions, GC liveness, exception semantics and termination/stack bounds; require before/after runtime proof.
4. Address OOM/peak-RSS gates independently: include RegExp compilation transient UTF-16/u32 vectors, Unicode-set AST scratch and set operations, compiler arenas, cache slack, native frame reservations and collector scratch. Make failure atomic and fully tested. The reported retained matcher charge is not an exact native allocator budget.
5. Full pinned/unfiltered Test262, browser-host integration (including Promise job and FinalizationRegistry task scheduling), fuzz/OOM, multiple machines, peak RSS and size/throughput criteria remain blocked. Do not replace QuickJS-NG in shipped code or claim full conformance.
6. Continue one coherent commit per change and update this handover. The cloud executor has GitHub source access but **no cargo/rustc/rustfmt**, so these three commits were not compiled/benchmarked after being pushed. Stop further behavior-changing optimization at that proof boundary if local execution remains unavailable.

## PR #19 host benchmark intake and engine-only rustfmt — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11` in existing [PR #19](https://github.com/acolium/acolium-dev/pull/19); do not merge, force-push, open a new PR, run hosted CI or change the shipped QuickJS-NG runtime. This pass started from verified branch head `1ccf369220c10150dfb2df2f284a24a70c9fe2a2` and received the user's Mac benchmark report `acro-parity-with-native-phases.html` and terminal output `Pasted text(3).txt`.

### Verified host results from the user's attached run (on the pre-format head)

- `cargo check -p acro-ecma --all-targets` succeeded. Six `dead_code` warnings arose in the standalone Test262 example's report helpers; no compilation error.
- `cargo test -p acro-ecma --lib`: **76 passed**; `--test regexp_cache_reuse`: **2 passed**; `--test weak_gc`: **6 passed**; `--test closure_environment_retention`: **5 passed**; `--example parity_bench`: **12 passed**. **101/101 passed across these commands**.
- Release parity benchmark: **179/179 selected cases passed** (170 short differential scripts and 9 longer workloads). This is selected parity, **not** full Test262, browser-host integration, OOM/fuzz proof or a QuickJS-NG replacement gate.
- `cargo fmt --all -- --check` **failed**. The host rustfmt output included many engine changes plus unrelated `acro-dom`, `acro-gpu-wgpu`, `acro-text` and `acro-platform-macos` formatting diffs.

### Atomic format-only commit

- `8dd4a570963094ad84b4c1a8617bd55f6634ac51` — `style(acro-ecma): apply verified rustfmt output to engine only`. Reconstructed **330 unique** engine formatting hunks across 27 files from the supplied host diagnostics, matching original full source before replacing it. Duplicate `examples/test262.rs` diagnostics were applied only once. The trailing-EOF contexts were normalized against the checked-in file; the resulting Git blobs were published as **one atomic tree commit** without touching other crates. Representative files were read back and matched the submitted contents. No engine behavior change was intended.
- The formatter and tests **have not yet been rerun on `8dd4a57`**. The previous successful tests and benchmark apply to `1ccf369`. The cloud workspace still has no Rust toolchain. **Do not claim post-commit build success or full-workspace formatting success.**

### What the phase profile actually says

- Short differential median QuickJS/Acro end-to-end ratio: approximately **0.80×** (166/170 below parity). Median paired context/setup: Acro **0.105 ms**, QuickJS **0.085 ms**; median evaluate/conversion: Acro **0.011 ms**, QuickJS **0.008 ms**. Parsing **6.7 µs**, compilation **3.0 µs**, registration/GC **1.3 µs** and dispatch **1.9 µs** are median *separate instrumented Acro runs*, **not additive subdivisions of a single benchmark median**. Startup/realm creation remains an important short-case cost.
- Long workloads (QuickJS/Acro throughput ratio): `fib_recursive` **0.64×** with approximately 15.1 ms instrumented dispatch; `closures` **0.84×** (separately measured dispatch approximately 48.2 ms); `regexp_churn` **0.78×**. `property_access` **1.15×**, `constructor_objects` **1.26×**, and `string_build` **1.63×**. Do not attribute differences from older reports to a single commit without controlled A/B repetitions.
- The `regexp_churn` diagnostic retained 235 compiled RegExp entries / 100,580 charged native payload bytes before an explicitly successful GC, and **0 entries / 0 bytes afterward**; all 179 diagnostic GCs completed. This establishes that this retained-payload charge was reclaimed in these runs, **not exact live native allocation accounting or process peak RSS**.

### Next agent: continuous prioritized work with proof boundaries

1. **Run host verification after the format commit:** `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, the above five test commands, and the release benchmark with `--samples 11 --profile-phases --no-open --output target/acro-parity-after-rustfmt.html`. Retain output and compare to the provided baseline; expect no semantic or meaningful performance change from formatting. A full workspace `cargo fmt --all -- --check` can remain red from unrelated crates; do not pull browser PR #20 files into this branch without targeted authorization.
2. **Profile hot dispatch paths on the host:** sample CPU stacks for `fib_recursive`, `closures` and `regexp_churn` separately in release mode. Investigate direct ordinary closure invocation, frame initialization, environment capture, reference-counting/heap barriers, and RegExp cache behavior in proportion to measured exclusive/inclusive costs. Keep constructor/proxy/bound-function semantics, lexical `this`, strict mode, arguments, class guards, and GC roots invariant. Do not rewrite calls speculatively based on the end-to-end ratio alone.
3. **Split startup costs if justified:** use opt-in diagnostic sampling around heap, realm, built-in bootstrap and VM creation; leave normal eval timing unchanged. Avoid overlapping clock costs in comparative samples. Benchmark repeated process-start versus warm-runtime behavior separately and report distinct metrics.
4. **Finish native memory-budget coverage:** compiler temporary UTF-16/u32 vectors, RegExp Unicode-set AST intermediates and set operations, cache table capacities, frame/stack growth and allocator capacity effects. Add fallible bounded allocations and release accounting with checked error paths only where precise ownership and tests prove no double charging/leaks. Validate injected OOM and independently sampled peak RSS, not only charged heap counters.
5. **Close release gates before substitution:** full unfiltered Test262 with pinned revision, host/browser integration and Promise job scheduling, real browser use, security/OOM/fuzz and independent RSS/binary measurements. The shipped `acro-script` binding must remain QuickJS-NG until explicit criteria are met.
6. **Maintain agent handover and commit discipline:** one isolated, tested change per commit; document invariant, risks, before/after and missing evidence. Preserve concurrent work, branch history and existing PR. If no runtime/toolchain is available, stop behavior-changing optimization at the static-proof boundary and explicitly request the host traces.

## PR #19 diagnostic reliability and native/host boundary audit — 2026-11-07 (latest)

**Existing PR:** [#19](https://github.com/acolium/acolium-dev/pull/19), branch `acro-ecma/engine-2026-11`. This pass started at `eed10df66ba5c69005a595de4c3f9978c7e6a75b`, preserving the profiler, RegExp payload accounting and native-memory diagnostics. Keep the PR open; do not create another PR, merge, rewrite history or switch the shipped engine.

### Focused commits pushed and read back

1. `18c9b16d404af1acae61caf9e3ec5ff70633d959`: checkpoint preflight, parse, compile and registration **before propagating their errors**. The previous profiler omitted failed parse/compile/register time and displayed zero even when that phase had consumed time. Normal `Runtime::eval` still uses no phase clocks; no production timing speedup is claimed. The existing parse-error regression now also checks that its failed parse was timed and compile was not reached.
2. `734028ae083145cb5ca81c42659f0202e1d4bd81`: diagnostic before/after native-memory output checks the heap's successful collection counter and explicitly says whether its requested GC **completed** or was **skipped/failed**. The previous wording could suggest a successful compacting GC even after its fallible preparation failed. The HTML test checks the normal successful case.

Both replacements were read back from the remote branch and matched their exact submitted UTF-8 contents. No Rust build, test, benchmark or peak-RSS run was possible in this cloud executor: it has no `cargo`, `rustc` or `rustfmt`, and no checked-out repository. Treat even these narrow patches as **uncompiled** until the next host run. The existing 179 selected PASS measurements predate this pass.

### Additional static audit (not fixed by these commits)

- **Native compile scratch remains unbudgeted.** `src/regexp.rs` converts UTF-16 source to a `Vec<u32>` with infallible `collect` (around lines 367–375); `ClassV::union/intersection/difference` uses ordinary `Vec` growth and `Box::new`. `src/parser.rs` builds many boxed AST nodes and vector contents without `try_reserve`; `src/compiler.rs` creates free-name indexes, code templates and scope vectors with normal `collect`/`push`. The bounded source size and compile cancellation checks do **not** prove a process-wide OOM bound. Native RegExp matcher `Rc::new` is also infallible before payload charging. Distinguish syntax errors from allocator failures when implementing fallible RegExp compilation.
- **Retained RegExp payload charge is partial by design.** The iterative `Compiled::native_payload_bytes` tree walk accounts owned payloads, but cache hash buckets, excess `Vec` capacity, allocator metadata/alignment and temporary GC-remapping scratch are outside the charge. `Vm::reclaim_unused_regexps` prepares live flags, a survivor vector, a lookup table and an index mapping **while retaining the old cache**, so peak transient memory can exceed the reported retained charge. Never describe `Limits.heap_bytes` as an exact native allocation limit or add charged fields twice to `HeapStats`.
- **Deep Unicode-set cleanup deserves a stack-safety test.** The new size traversal is iterative, but a deeply left-associated `CharSet::Intersection/Difference` still owns recursively nested `Box<CharSet>` values. Normal Rust drop of such a `Compiled` when a dead cache entry is reclaimed may recurse through that chain. Create a subprocess or bounded-stack regression and design an allocation-safe iterative teardown before claiming deep-expression robustness; do not apply an untested destructor rewrite.
- **Browser task integration is a separate E0/E6 gate.** `crates/acro-script/src/lib.rs` still constructs a `rquickjs` runtime and pumps QuickJS jobs through `execute_pending_job()` (around line 1658); its timeout task calls require a microtask checkpoint. `acro-ecma` exposes `has_pending_finalization_cleanup` and bounded `run_finalization_cleanup_task`, but no shipped host calls them. Extract and test a task-source/engine-neutral host contract before changing shipped scheduling, and ensure finalizer callbacks are deduplicated per agent, run as later JS-engine tasks, and respect realm teardown/error/microtask ordering.

### Next executable gate (do in order, repair failures before further optimization)

```sh
cargo fmt --all -- --check
cargo check -p acro-ecma --all-targets
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test regexp_cache_reuse
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --test closure_environment_retention
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --profile-phases --no-open \
  --output target/acro-parity-with-native-phases.html
```

Then acquire multiple same-host profiler samples and isolated-process **peak RSS**, compare Acro and the pinned QuickJS-NG oracle, and only target measured frame/closure or compiler hot spots. Run pinned full Test262, browser task-ordering, GC, forced-OOM and adversarial Unicode-set tests before any replacement claim. Keep a fresh handover and preserve one-commit-at-a-time bisectability.

**Stop reason:** Diagnostic correctness was repaired with two source-readback commits. The larger exact-budget allocator and browser-host work remains blocked on an executable Rust checkout, integration tests and an explicit host-contract change; a speculative rewrite would not meet the project's demonstrated-no-regression rule.

---

## PR #19 instrumented phases and retained native RegExp payloads — 2026-11-07 (latest)

**Existing PR:** [#19](https://github.com/acolium/acolium-dev/pull/19), branch `acro-ecma/engine-2026-11`, based on prior head `81d8cb9a365e061f0509eaffddafcfa10eee9c0b`. Preserve all intervening commits. No new PR, main merge, hosted CI or forceful history rewrite was requested. This is a *bounded implementation* of the next prioritized architectural work, not proof of complete browser replacement or process-wide native OOM safety.

### New user benchmark baseline (before these changes)

Source: attached `acro-parity-after-fingerprint-direct-calls.html` compared with `acro-parity-after-regexp-shortcuts.html` on the user's host. Both have **179/179 PASS** among selected cases; full Test262 and browser-gate evidence are absent. The latest has **167/170** differential fresh-runtime ratios below 1.0×, median reported ratio **0.78×** (prior approximately 0.80×). Workload QuickJS/Acro ratios: `fib_recursive` **0.63×**, `loop_arithmetic` **0.99×**, `property_access` **1.16×**, `constructor_objects` **1.23×**, `array_push_sum` **0.94×**, `closures` **0.75×**, `string_build` **1.81×**, `closure_one_shot` **1.08×**, `regexp_churn` **0.75×**. Do not attribute tiny changes to the last optimization without repeated same-host profiling. The prior fast closure-dispatch change did **not** demonstrate a broad benchmark speedup. Managed post-GC Acro heap around 0.12 MiB vs QuickJS around 0.09 MiB is **not process RSS**.

### Commits in this pass

1. `3d3dfaca3052513e4ff40309b4f104663796b7e5` — `Runtime::eval_profiled` records preflight, parser, compiler, code registration/pre-run GC, dispatch, Promise-job checkpoint, and completion conversion in an optional `EvalPhaseProfile`. Ordinary `Runtime::eval` takes the same logic without phase clocks; the benchmark's new `--profile-phases` switch runs a separate diagnostic Acro sample for each differential/workload/custom row, **excluded** from its timed median and parity comparison. Normal result, thrown result, and early parse errors get regressions.
2. `c4407a1821e8147b74eaf4a8ca74ae277fa7fe44` — account retained native RegExp payloads (Rc-allocated `Compiled`, `Node`/`CharSet`/class-set tree, owned name/string/vector data and source/flags buffers) against `Heap::external`. Traversal is iterative and reserves scratch fallibly to avoid stack overflow on deep left-associated `v`-set expressions. Simple anchored ASCII patterns use constant-time size accounting. Charge before cache publication, release after any initialization failure, and release dead entries after successful GC remap. Test OOM rollback, GC release, and charge invariants. **This is not a comprehensive native heap cap**: hash-table slack, some allocator overhead and compiler/parser transient allocations remain outside exact accounting.
3. `76ef5e673f1fab2e509ca66009f022f40902cf7f` — add `Runtime::native_memory_stats` for charged code, charged RegExp payload, cache entry counts/capacities and native stack/frame reserved bytes. With `--profile-phases`, HTML includes these before/after an explicit **separate** GC, clearly labeled as partial native accounting, not peak RSS.
4. Documentation handover (this entry); record its SHA from the following docs commit.

### Read-back architecture and semantic requirements

- **RegExp ownership:** Cache miss compiles once; an entry holds the only owned source/flags buffers and Rc matcher, plus a collision chain checked against both full UTF-16 strings. The per-entry `charged_bytes` remains immutable after publication. Cache hits do not double-charge shared compiled data. The initialization transaction releases a charge if JS object creation or `lastIndex` setup fails. If GC scratch allocation fails, the old cache and its charges remain intact; if compaction succeeds, survivors remap indices and dead entry charges are released exactly once. This is consistent with the separation between internal RegExp matcher state and observable constructor/instance behavior in [ECMA-262](https://tc39.es/ecma262/2025/multipage/text-processing.html).
- **Profiler semantics:** Preflight, parse, compile, registration (including optional GC), bytecode dispatch, Promise-job drain, completion conversion have explicit boundaries; early failures produce partial data. Instrumented runs never replace uninstrumented parity samples. HTML escaping is preserved. Compiler and Promise-work timing **within QuickJS** is not available in the same process and is not inferred from Acro internals.
- **Finalization host:** ECMAScript's HostEnqueueFinalizationRegistryCleanupJob is a host hook; the [HTML Standard](https://html.spec.whatwg.org/multipage/webappapis.html) requires callbacks to run in JavaScript-engine tasks, not in the active synchronous evaluation or as Promise microtasks. The engine already exposes `has_pending_finalization_cleanup()` and bounded `run_finalization_cleanup_task(max_callbacks)`. The browser must deduplicate queued tasks per agent, set/reset its pending flag at task execution, recheck after a batch, handle realm teardown and report callback errors, while preserving the HTML microtask checkpoint's `ClearKeptObjects` ordering. **This PR does not yet wire the browser task source or prove browser-host scheduling.**
- **Limits honesty:** `Limits.heap_bytes` is a charged engine-resource limit, *not* a process-wide allocator cap. The `NativeMemoryStats` cache capacities and stack/frame reservations are diagnostic categories, not all allocator bytes; avoid double-counting the charged code/RegExp fields already inside `HeapStats::external_bytes`.

### Required tests/benchmark and exact interpretation

The current cloud executor has **no `cargo`, `rustc`, `rustfmt`, full Test262 checkout, browser event-loop executable, or comparable process RSS measurements**. Static changes were read back, but **no compile, test, performance, crash/fuzz or live-memory results have been established for these commits**.

```sh
cargo fmt --all -- --check
cargo check -p acro-ecma --all-targets
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test regexp_cache_reuse
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --test closure_environment_retention
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --profile-phases \
  --output target/acro-parity-with-native-phases.html
```

Review the new per-item phase breakdowns to rank broad costs. Test `regexp_churn` for the overhead introduced by native charging; repeated construction of the same source/flags, hash collisions, heterogeneous `v` classes, dead/live Compiled Rc references and repeated compaction. Use low `heap_bytes` and OOM-fault injection to check charge rollback and no stale indices. Verify browser `FinalizationRegistry` cleanup task deduplication separately. Compare **isolated-process peak RSS** (same host/build/samples) for each engine; the matrix's managed post-GC memory cannot support that claim.

### Remaining mandatory architecture work, not completed

1. **P0 native scratch allocator and exact total budget:** Replace remaining infallible/parser/compiler/RegExp scratch `Vec` and `Box` growth with a bounded, fallible allocator or allocator-backed arenas; include codegen scratch, Unicode decoding, temporary regex matcher buffers, hash table buckets and allocator alignment/slack. Ensure OOM is an engine failure, never a SyntaxError or Rust allocation panic. A realistic phase-in can use per-evaluation scratch arenas with max bytes and fallible allocation, but must preserve nested script/host re-entry and error atomicity. Add before/after RSS under adversarial source sizes.
2. **P0 browser host task integration:** Wire the existing engine cleanup/pending APIs through the actual HTML event loop, schedule a single JavaScript-engine task per pending agent/registry work batch, reschedule while eligible, never synchronously from GC or ordinary Promise microtasks, and validate shutdown, re-entry, exceptions and weakly retained registry lifetimes. Preserve task-source fairness and user-observable ordering.
3. **P0 full conformance and replacement gate:** Pinned full Test262 and QuickJS-NG differential suites, host DOM/timer/microtask contract, GC/weak collection/OOM/compaction stress, native peak RSS, latency distributions, real JS bundle acceptance, and browser backpressure. The 179 selected PASS rows cannot establish drop-in QuickJS-NG replacement.
4. **P1 call/closure allocation and runtime performance:** The last fast closure dispatch produced little broad gain. Use the new *separate* Acro phase numbers to distinguish startup, compilation and interpreter cost; then profile instruction counts, frame/argument/closure allocations and inline-cache misses. Require measured wins on representative recursive, nested-closure, dynamic-object and array workloads without regressions before redesigning frames or introducing interpreter/JIT tiers. Avoid growing long-lived optimization caches without retention caps.

**Stop reason:** Three focused code commits deliver phase observability and bounded retained native RegExp charges; this workspace cannot execute Rust or browser/peak-RSS validation. The remaining items require a compiler-equipped host, full conformance corpus, allocator redesign, and/or coordinated browser-host source integration. Do not assert completion of those gates. Preserve the branch, keep the PR open, and continue green one-at-a-time commits after the specified checks.

---

## PR #19 paired startup accounting, RegExp index, direct calls and OOM — 2026-11-07 (latest)

**Existing branch:** `acro-ecma/engine-2026-11`, [PR #19](https://github.com/acolium/acolium-dev/pull/19). All changes were made on that branch, in order, with a freshly verified branch head and guarded updates; no intervening commits were removed. This pass began at `04883f4e5040d18d0ff8ae31dfc5f2401223281f`.

### User-supplied before-state: after RegExp shortcuts

The attached `acro-parity-after-regexp-shortcuts.html` contains **179 PASS**, no reported differences in the *selected* 170 differential + nine workload cases, and no full pinned Test262/replacement-gate evidence. The short differential cases remain dominated by fresh-runtime startup: 165/170 Acro ratios below 1.0x; median QuickJS/Acro fresh-time ratio **0.798x** (geometric mean **0.800x**). Workload ratios: `fib_recursive` 0.628x; `loop_arithmetic` 1.014x; `property_access` 1.161x; `constructor_objects` 1.230x; `array_push_sum` 0.882x; `closures` 0.778x; `string_build` 1.822x; `closure_one_shot` 1.040x; `regexp_churn` 0.731x. This is evidence of continuing general call/startup cost, not proof of a regression or a speed gain from the changes below. The report's post-GC **managed** memory was about 0.12 MiB Acro vs 0.09 MiB QuickJS with live realms. That is neither allocator RSS nor peak native memory, and memory numbers are not yet fully comparable.

### Ordered commits delivered

1. `002ff0eba2693478cd57806c03ce32f04eaf10eb` — paired runtime/context setup medians in `examples/parity_bench.rs`. Each fresh sample records `total - evaluate` before sorting, so a skewed distribution no longer yields the misleading difference of two independently sorted medians. Added a deterministic skewed-sample regression. The HTML still reports evaluate+conversion separately; it does **not** isolate parse, compile and bytecode dispatch within `Runtime::eval`.
2. `d176af449e0f1ce8845de0c9f4f1f8e7fe62db4c` — replace `HashMap<(Vec<u16>,Vec<u16>),u32>` with a `HashMap<u64,u32>` fingerprint index and collision chains in `RegExpEntry`. Match every candidate by **both complete UTF-16 arrays**, so even a forced hash collision cannot give a wrong compiled matcher. This removes duplicate retained key payloads and their copies on cache hits. After moving-GC, rebuild the chains using survivor indices and publish the remap only after all scratch reservations succeed. A synthetic collision/compaction regression covers the last point. Hashing is internal only; RegExp's JavaScript identity, `lastIndex` state, and observable semantics are unchanged.
3. `673806c29a4e845a079d5c27e5219af8ffe808f2` — ordinary `Kind::Closure` calls take the interpreter's frame path directly; constructor, native, proxy, bound and other calls continue through `invoke`. Keep the original class-constructor TypeError guard, `push_frame` argument/rest/`this` setup, capture environment and iterative return handling. Added recursive and captured-environment tests.
4. `9681a2f768d1f6a5d20965ff2a18e2d3ac1e20e3` — the script `register` path now reserves its slot list, constant list, and child-code list fallibly, rolling back claimed slots and returning VM OOM if a native scratch reservation fails. This removes three infallible allocations from script-controlled code registration; it is **not** a claim of complete native allocation coverage.
5. `3e0a799893050921037bc0ae33448caeed8c442a` — after a successful compacting collection, opportunistically trim unusually large, mostly unused native register-stack and call-frame buffers. This frees high-water capacity from one-off deep recursion without touching live frames or heap references; a regression checks that reachable JS objects survive and both buffers never grow. Since `Vec::shrink_to` allows allocator-specific excess capacity, **RSS reclamation is best effort**, not guaranteed.
6. This documentation-only handover. Record its SHA after the guarded update.

### Read-back semantics and failure audit

- **RegExp:** Same `(source, flags)` pair shares a compiled matcher; fingerprint equality alone never establishes equality. A miss compiles before publishing, and the JS object plus `lastIndex` property must initialize before native cache publication; existing OOM tests enforce this. Compaction may remove a chain head, so the lookup is reconstructed from the surviving native entries rather than forwarding only the old hash head. No irreversible cache changes occur when collector scratch allocation fails. Refer to [ECMA-262 RegExp creation](https://tc39.es/ecma262/2025/multipage/text-processing.html).
- **Call semantics:** The direct case invokes the same `push_frame` with the same window, arguments, closure environment, and class guard as `invoke`. `new`, proxies, bound functions and native callables retain their prior path. The entry-frame and exception checks remain in `dispatch`. Refer to [ECMA-262 function [[Call]]](https://tc39.es/ecma262/2024/multipage/ordinary-and-exotic-objects-behaviours.html).
- **OOM:** New fallible registration reservations are checked before pushing/iterating their corresponding storage; already claimed slots are released after subsequent reservation failures. The RegExp index still has uncharged native matcher trees and is therefore not hard-memory-budget complete.
- **Native call-stack retention:** After a successful GC only, trim a stack above 64K slots or frame buffer above 2K entries when fewer than one eighth of its slots are live; retain capacity floors of 2K values and 128 frames. No root or active frame is removed. GC-triggered trimming may reallocate on future deep call bursts, so measure repeated spike workloads and the host allocator's actual RSS return before modifying thresholds.
- **Benchmark:** Fresh-total, evaluation+conversion and paired setup medians have separate, explicit boundaries. Sample count and result parity remain unchanged. No performance improvement is claimed without a new same-host run.

### Required verification (not run in this cloud environment)

**No `rustc`, `cargo` or `rustfmt` is installed here.** Remote file readback confirmed exact source content but **did not** establish compilation, test success, runtime stability, RSS reduction or performance improvement. In a complete Rust checkout, execute and repair any failures before relying on the optimization:

```sh
cargo fmt --all -- --check
cargo check -p acro-ecma --all-targets
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test regexp_cache_reuse
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --test closure_environment_retention
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --output target/acro-parity-after-fingerprint-direct-calls.html
```

Compare all 179 selected results and **fresh-total vs evaluate vs paired setup** on the same hardware, before and after. `fib_recursive`, `closures`, `regexp_churn` and startup-heavy differential rows are the primary hypotheses; remeasure `array_push_sum`, since noisy runs cannot prove its regression. Sample process **peak RSS** and live-state retained native bytes, not just managed post-GC heaps. Keep the Test262 and browser-host finalization task gate separate.

### Remaining work, priority and acceptance criteria

1. **P0: exact native-memory bounds (RegExp and compiler):** Account compiled RegExp `Node`/`Set`/`ClassV` trees, embedded vectors/strings, lookup/table capacity and temporary compilation scratch; charge before ownership is published, release on GC compaction, and cover OOM during `RegExpInitialize`. Avoid recursive size accounting on adversarial deep set expressions; preserve a bounded traversal and release semantics. Add deterministic forced-OOM tests for miss, hit, hash collision, compacted survivor and live many-pattern pressure. Extend `HeapStats`/reporting only when metrics are comparable, and verify total process RSS.
2. **P0: compiler native allocation audit:** Many parser/RegExp compiler `Vec::push`, `collect`, `String::format!` and boxed AST paths still allocate outside explicit `Heap::charge_external`; bound them with fallible reserves and carefully checked frame/AST limits. No change to parse errors, lexical scopes or source-conformance semantics.
3. **P1: isolate timing within `Runtime::eval`:** Measure parser, compiler/register, dispatcher, Promise drain and conversion with optional profiling (no overhead to production default path), then rank costs by aggregate samples rather than startup-only ratios.
4. **P1: closure/call-path and array profiles:** Verify the direct closure case improves `fib_recursive` and `closures`; inspect inherited `this`, arrow/generator/async, classes, native/proxy/bound calls and nested captures under GC and OOM. Use allocations/call, instruction count, and wall-clock profiles before more invasive frame layouts or allocation tiers. Preserve escaped closures and the HTML task/microtask checkpoint semantics.
5. **P0: complete replacement gate:** Run pinned complete Test262, release/parity evidence, differential edge cases, browser integration and long-duration OOM/GC/host-task scheduling. A PASS for 179 samples is *necessary evidence only*, never a full QuickJS-NG replacement proof.

**Stop reason / handoff:** Five bounded changes pushed and independently read back from GitHub. This environment cannot run Rust, sanitizer, browser host, or RSS benchmarks, so do not stack a major allocator rewrite without confirming the above invariants and baselines first. Keep PR #19 open; do not create a new PR, merge, or rewrite intervening commits. Continue one verified change per commit and update this handover after each batch.

---

## PR #19 179-case performance response and RegExp hot-path work — 2026-11-07 (latest)

**Existing PR:** #19 `acro-ecma/engine-2026-11`. Do not create another
PR or overwrite any intervening commits. This batch follows
`ec380b7b524ce0f3b4ad56af97756680ae12a225`.

### User benchmark evidence (before this batch)

The user ran the repaired parity executable and supplied its console output:
**all 170 differential and nine workload cases reported PASS** (179 selected
rows, no displayed parity differences). Speeds are QuickJS-NG elapsed
time divided by Acro elapsed time, so a value below **1.0x** is an Acro
slowdown. **167/170** differential rows are below 1.0x, only rows
#027 (1.24x), #105 (1.10x) and #166 (1.10x) are above. Long workloads:
`fib_recursive` 0.63x; `loop_arithmetic` 0.98x;
`property_access` 1.17x; `constructor_objects` 1.21x;
`array_push_sum` 0.94x; `closures` 0.74x;
`string_build` 1.67x; `closure_one_shot` 1.02x;
`regexp_churn` **0.43x**. These short differential tests combine
runtime/bootstrap and execution; do not treat their ratio as bytecode
throughput. No process peak RSS data accompanied the console output.
Selected parity is **not** the full QuickJS replacement gate.

### Additional commits pushed in this batch

1. `a795b5b5fb305e918efadfc7890a09f0432e983d`:
   a narrow RegExp compiler shortcut for simple anchored ASCII words
   (`^[A-Za-z0-9_]+$`, up to 128 UTF-16 units). Bypass decoded
   scratch and general parser for these unambiguous patterns; positive
   exact matches use a checked early path and all other cases defer to
   the established matcher. Includes comparisons to a noncapturing
   equivalent pattern and interruption polling.
2. `4f165601c880df4792176d8190361b5673433fa6`:
   cache the stable `lastIndex` atom lazily once per VM. Six
   RegExp creation/execution sites no longer allocate UTF-16 names and
   repeat atom lookups. A failed first interning still returns OOM
   without poisoning the cache. Add a GC/churn/state regression.
3. `bad228e374b8b4e163b684b4c27eacec8fa730d2`:
   extend the anchored ASCII RegExp shortcut to **both** matching and
   nonmatching inputs whenever ignore-case and multiline are off.
   For `i`/`m` flags, exact positives are still safe but other cases
   use the general matcher. The result continues to charge native
   work; expand equivalence tests over flag combinations, line endings,
   global/sticky offsets and nonmatches. This avoids per-exec capture
   buffer allocations for the common negative path.
4. `7b748c3d1740630c0bf2acb0837fb7ce42c5ca9f`:
   guard the heap arena's geometric reserve calculation with checked
   size multiplication/addition, returning OOM instead of a panic or
   release-build wraparound for pathological requested sizes. Add a
   deterministic overflow regression.

**Validation limitation:** The cloud coding workspace has **no cargo,
rustc or rustfmt**. Commits were read back byte-for-byte from GitHub
and statically reviewed, but were not compiled, fuzzed, unit-tested or
benchmarked. Do not report a measured gain, peak-RSS reduction or
full-interchangeability result until the commands below succeed.

```sh
cargo fmt --all -- --check
cargo check --release -p acro-ecma --example parity_bench
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --test regexp_cache_reuse
cargo test -p acro-ecma --test closure_environment_retention
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --output target/acro-parity-after-regexp-shortcuts.html
```

**Compare before/after on the same host:** per-case parity and median
times, especially `regexp_churn` (0.43x baseline), `fib_recursive`
(0.63x baseline), `closures` (0.74x baseline), all 170 startup-heavy
differentials, managed post-GC bytes **and peak RSS**. Report any new
compiler/test failure immediately; repair before accepting a speed
result.

### Remaining architecture work (not claimed complete)

- **P0 — broad startup deficit:** 167/170 short differential runs are
  slower, clustered around 0.6–0.9x. Profile `Runtime::new`,
  `builtins::create_realm`, atom/string allocation, parser setup,
  compile, eval and result marshaling **separately**. A shared realm
  snapshot is high risk without independent mutable state, exact roots,
  fallible clone and RSS evidence. Do not introduce a permanent global
  cache merely to win single-run microbenchmarks.
- **P0 — native RegExp memory:** caching short regexes is now faster
  in principle but the compiled native `Node`/`CharSet` tree and
  map capacity remain incompletely budgeted. Add fallible native
  allocation accounting, an OOM-safe constructor commit point, and
  release charges together with GC remapping. Probe adversarial
  Unicode set expressions and left-deep class-set trees without
  recursive size/accounting overflow.
- **P1 — retained closures and recursive calls:** `fib_recursive`
  and `closures` are still below QuickJS; profile call setup,
  capture-environment clones, `Frame` metadata and heap allocator
  pressure. Preserve escaping function identities, per-iteration
  lexical snapshots, async callbacks, getters and weak GC roots.
- **P0 — full parity and memory evidence:** run pinned full Test262,
  host contract/DOM tasks, OOM/fault injection, long-lived closure/
  RegExp churn and peak process RSS; the selected 179 PASS results do
  not establish a production replacement. Document any new failures
  and ensure per-commit bisectability.

**Stop reason:** four narrow, source-reviewed improvements pushed
for a confirmed hot workload and one allocation robustness issue.
No local Rust toolchain or profiler is available; measured improvements
and all compile/tests await the user's next run.

---

## PR #19 benchmark parser repair, closure path and weak inline-cache pass — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11`, existing PR #19. Preserve all
intervening branch commits, push with head compare-and-swap, and do not create
another PR.

**Commits pushed in order:**

1. `76ee3c9136f42811c3366c3fe1f5f29d2ebd8385` — fix a concrete
   build-blocking `regexp_churn` workload string in
   `crates/acro-ecma/benches/support/workloads.rs`. Part of
   `workload_source()` had been accidentally inserted into the JavaScript
   literal, producing Rust errors at line 51 and a five-element tuple. The
   repaired remote Git blob was independently read back and compared byte for
   byte before commit. `workload_source` now appears exactly once.
2. `6c8793e056a142c593e875a2920e08c43ac97d13` — a script closure
   can install its two own `length` and `name` properties using an immutable,
   validated, two-slot shape learned from the first closure. The function
   values and attributes remain per-instance, and later property extension
   still uses normal shape transitions. Add unit regression for independent
   properties, extension and compaction.
3. `5e513ebe70996b6c727f073304ac284959e88aa9` — lazily cache the
   immutable function-name string once per compiled-code slot, instead of
   allocating the same primitive string for each named closure. The added
   `name_values` code table uses an eight-byte Value per reserved slot and
   participates in the existing charged code-table capacity. It is traced
   only for code that can still run and cleared on release or GC reclaim.
   Test cached name lifetime across moving GC and dead-code release.
4. `8ee761138694264238378fa11df2db53e3ac863d` — inline-cache
   prototype holders stop being strong roots. The collector now forwards
   weak optimization metadata only after successful compaction: live holders
   receive new object indices, dead holders invalidate the entire IC record.
   This prevents a live code site's cache from pinning otherwise-dead
   prototype graphs, including those observed through WeakRef. Add explicit
   dead-holder and live-holder forwarding/fallback tests.
5. `91a11f5c6c5269ce5030d82277353bb4a011dcb3` — repair the user's
   compile error `E0616` in the preceding regression: make
   `Vm.name_values` `pub(crate)`, not public to downstream crates, so
   sibling-module `lib.rs` tests can inspect its collector lifecycle.

**Required verification before interpreting performance:** This execution
environment has no `rustc`, `cargo`, or `rustfmt`. These commits have been
statically reviewed, but have **not** been compiled, tested or benchmarked.
The user reported `E0616` on the intermediate name-cache test; its narrow
visibility fix is pushed but not yet confirmed by a followup compiler run.

```sh
cargo fmt --all -- --check
cargo check --release -p acro-ecma --example parity_bench
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test closure_environment_retention
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --test regexp_cache_reuse
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --output target/acro-parity-after-weak-ic-and-name-cache.html
```

Compare all nine long-running workloads, fresh-runtime short tests,
evaluate-only timings, and *process peak RSS* against the same QuickJS-NG
revision/hardware. Specifically test closure name creation under OOM,
IC holder invalidation after shape/prototype changes, code-slot reuse,
GC skipped for scratch-OOM, WeakRef/FinalizationRegistry reachability, and
the `regexp_churn` checksum. Correctness/parity gates must precede any
performance claims.

**Remaining higher-priority architecture work:**

- **P0 native allocation accounting:** `regexp_entries` now release
  unused compiled patterns on successful GC but neither `Compiled`'s nested
  `Node`/`CharSet` dynamic buffers nor lookup-table capacities are charged
  against the managed heap budget. Implement fallible, bounded accounting
  for native retained allocations, with a separate transient compile budget
  and OOM-atomic insertion/eviction. Beware left-deep RegExp-v class-set trees;
  naive recursive size traversal can itself overflow the host stack. The
  current `external_bytes == code_charges()` debug assertion must be
  adjusted to include any new cache charges and independently tested after
  collection failures and cache remapping.
- **P0 parser/compiler peak native scratch:** upper bounds based solely on
  source length are not exact native-RSS caps. Track temporary arena/scratch
  reservations, enforce operation limits and fault injection before claiming
  replacement robustness. Capture equivalent peak-process RSS on both
  engines, not just live post-GC heap accounting.
- **P1 closure and call execution:** verify faster two-property shape and
  per-code name caching on `closures` and `closure_one_shot`. The current
  `push_frame` still incurs per-call metadata/argument processing. Profile
  recursive `fib_recursive` and nested Promise callbacks before adding
  register quickening or inline capture cells; preserve per-iteration lexical
  snapshots and delayed-callback rooting.
- **P1 tagged template retention:** `template_objects` is still a strong
  map, but current `compiler.rs` does **not** emit
  `Instr::TemplateObject` (only VM decoding exists), so changing that cache
  is not currently a measurable runtime improvement. Once tagged-template
  compilation is enabled, bind cache entries to live code and test
  site-identity/GC/lifetime semantics.
- **P1 cache correctness:** new weak IC holder policy must be validated with
  property access through proxies, accessors, prototype changes and
  FinalizationRegistry/WeakRef, plus long-lived code and repeated compactions.
  The cached-name root is a primitive string, not a JS object, and must be
  cleared when the owning code becomes unreachable.
- **P0 full replacement gate:** the selected parity matrix is not a proof of
  QuickJS-NG interchangeability. Keep the pinned full Test262 superset,
  host/DOM contract, OOM/fuzz, memory and geometric-mean throughput gates.
  Do not switch shipped `acro-script` until all gates hold.

**Stop reason:** the benchmark parse failure and exposed test-field access
were repaired, and three focused runtime allocation/retention changes were
committed. Local compilation and performance measurement are blocked by the
unavailable Rust toolchain. Next step is the exact verification above; if any
new test fails, commit a narrow repair before further optimization.

---

## PR #19 RegExp-cache lifecycle and closure-memory pass — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11` in the *existing* PR #19.
**Starting head:** `532e5380cdfe551d2f49cf891564e4279e52245b`.
**Commits in this batch:**

1. `1927428279b07eeda95ddd019eb22b9032d28012`:
   - Reclaim native compiled RegExp entries and lookup keys after a **successful**
     compacting GC, scanning only surviving `Kind::RegExp` objects. The VM
     preallocates its live flags, remap table, destination entry vector and
     hash table with fallible APIs *before* moving anything. If scratch fails,
     leave the entire old cache and live indices intact. Remap all live heap
     kinds together, so no freed index can be reused accidentally.
   - Add a geometric native-regex-churn GC trigger (minimum baseline 128,
     trigger at at least twice baseline) independently of managed-heap
     allocation. Update its baseline even after failed collections to avoid
     tight retry loops. Test live-index remapping, native Rc reclamation,
     cache-hit reuse and 600 unique patterns triggering a collection.
   - Reserve only **two** initial property slots for script closures (like
     native functions): ordinary closures start with `length` and `name`.
     This can avoid two unused 8-byte cells per short-lived callback (about
     1.6 MB of *theoretical* slot reservations across 100k closures, not a
     measured RSS improvement). Added compaction, later property-growth and
     heap-accounting tests. Make Frame vector growth and tagged-template
     array/cache reservations fallible instead of allowing native allocator
     aborts on memory pressure.
2. `1b8a24234d1b3d83d8aef8fa6673d333f4645656`:
   fallible copies of script-controlled RegExp source/flag UTF-16 buffers.
3. `6b91294447eab4df2261c2ee84e06228d945c238`:
   shared benchmark workload additions `closure_one_shot` (100k callbacks)
   and `regexp_churn` (1k unique patterns + `test` per pattern). The full
   default HTML matrix will now contain **179** selected rows (170 differential
   and nine workloads) if no filtering is requested; the strict replacement
   gate also includes these new workloads.

### Evidence and limits

The uploaded `acro-parity-after-proto-guard_v2.html` contains 177/177 selected
parity agreement and no Test262 checkout. Its 170 fresh-runtime differential
rows have Acro slower on 164; median Acro/QuickJS ratio **1.289x**, geometric
mean **1.274x**, p90 **1.394x**. Evaluate-only speedups (QuickJS/Acro) were
`fib_recursive` 0.630x, `loop_arithmetic` 1.049x,
`property_access` 1.212x, `constructor_objects` 1.260x,
`array_push_sum` 0.964x, `closures` 0.672x, `string_build` 2.015x.
This v2 report predates the current code and is **not** evidence of its speed
or memory benefit. Post-GC managed heap numbers are not peak native RSS.

No `cargo`, `rustc`, or `rustfmt` is present in the coding environment,
and the local source snapshot lacks some crate files. The above commits are
**source-reviewed only**, with no compile, Test262, perf or OOM test run.
The user should run without pausing between phases:

```sh
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test weak_gc
cargo run --release -p acro-ecma --example parity_bench -- \\
  --samples 7 --output target/acro-parity-after-regexp-gc.html
```

Review the two new workload rows; compare medians and peak process RSS with
previous samples using the same host, pinned oracle and release profile.
If a test fails, diagnose and commit a narrow repair before interpreting
performance. Test GC with a surviving RegExp originally at a nonzero entry
index, GC during loop/microtask execution, cache reuse, and allocator failures.

### Still required after this batch

- **P0:** native compiled RegExp payloads are *reclaimed* at successful GC but
  their retained byte size is still **not charged** against `Limits.heap_bytes`.
  Add a fallible, exact or conservatively bounded native allocation budget;
  `regexp::compile` has additional internal native temporaries. The new
  cache sweep uses O(entries + live heap objects) work per successful GC and
  allocates temporary liveness/mapping tables; benchmark overhead and consider
  a no-allocation incremental alternative only if it proves beneficial.
- **P0:** reconcile parser/compiler scratch budgets with total native heap,
  record process peak RSS, and make Test262/fuzz/OOM evidence reproducible.
  Full QuickJS-NG replacement is still unproven; no host/DOM gate is met.
- **P1:** analyze named-function string allocation per closure; a per-Code
  shared primitive value requires correctly rooted/forwarded references and
  safe eviction with dead code. Profile recursive calls and closure capture
  precision before adding quickening or superinstructions.
- **P1:** tagged-template cache strong roots and inline-cache prototype-holder
  roots can retain objects; change their lifetime only with regression tests
  for site identity, GC compaction, accessors, proxies and weak references.
- **P2:** adaptive GC and native compilation remain profile-gated, with safe
  fallback and complete barriers for WeakMap, WeakRef, FinalizationRegistry,
  Promise jobs, host references and suspended frames.

**Stop reason:** focused source changes and new benchmark coverage are ready;
no Rust toolchain or complete local checkout is available for executing the
required before/after verification. The next agent should validate and repair
as needed, then leave a fresh handover; do not create a new PR.

---

## PR #19 deep attached-design and parity review — 2026-11-07 (latest)

**Inputs:** user-provided `js-engine-g01.md` and `js-engine-g02.md`
(architectural recommendations), and `acro-parity-after-proto-guard.html`
(177 selected benchmark/parity cases). **Branch:**
`acro-ecma/engine-2026-11` in the existing PR #19. Do not create a new PR.

**Commits made on top of `e38bddc38eab4e55bf64bbc18cd83320b4517398`:**

1. `acec2485d14ad13ce52dbda90f8f53f1f13e3152`: fix a confirmed
   FinalizationRegistry production defect. `Heap::element` deliberately maps
   `Value::HOLE` to `None`; both `Heap::has_pending_finalization` and
   `take_ready_cleanup` had tested `is_hole` on the already filtered value.
   Worse, in-place `registry_unregister` and cleanup batching converted a
   cleared target from HOLE to UNDEFINED when moving triples, permanently
   losing eligibility. The new fallible, allocation-free
   `Heap::internal_element` reads raw private slots. All three operations
   now preserve the marker. A deterministic integration test covers GC,
   unregister compaction, a one-callback batch, a swapped ready tail and the
   next host task. Browser integration must poll and deduplicate cleanup tasks.
2. `56f81058c8eed0a192d879b2268a01c0591d9855`: correct RegExp cache
   failure atomicity. Newly compiled native regex data and its lookup key are
   only inserted after the RegExp object and `lastIndex` are successfully
   initialized. Tables still reserve capacity before object allocation. A
   fault-injection unit test verifies failure leaves no published cache entry
   and a later retry inserts exactly one.

**Important verification limit:** This execution workspace has no `cargo`,
`rustc`, or `rustfmt`. The commits are static-reviewed but **not compiled or
executed** here. They must not be described as tested or as measured speedups.
Run at least `cargo test -p acro-ecma --lib` and
`cargo test -p acro-ecma --test weak_gc`, then rerun the differential suites
and the pinned Test262 gate. Include GC compaction and allocation-fault tests.

### What the attached benchmark actually establishes

The new HTML matrix records **177/177 agreement** with QuickJS-NG on its
selected rows, with **no Test262 checkout supplied**. In the 170 short
fresh-runtime differential rows, Acro is slower on **164**. The median
Acro/QuickJS time ratio is about **1.286x**; its geometric mean is about
**1.275x** (computed from each row's median nanoseconds). These timings
include runtime setup and are not isolated opcode throughput. Evaluate-only
workload speedups (QuickJS time divided by Acro time) are:
`fib_recursive` 0.646x, `loop_arithmetic` 1.003x,
`property_access` 1.243x, `constructor_objects` 1.247x,
`array_push_sum` 0.938x, `closures` 0.691x, `string_build` 2.028x.
Managed post-GC heap values are not comparable process peak RSS. The full
QuickJS-NG replacement gate is **not met** by these selected samples.

### Prioritized follow-on investigation (not implemented in this batch)

1. **P0 — native RegExp lifetime and accounting:** despite the atomic
   insertion repair, `vm.regexp_entries` and `regexp_lookup` retain every
   distinct successfully constructed pattern until runtime destruction, even
   if all associated JS objects become unreachable. Memory is not charged
   to `Limits.heap_bytes`. Design live-index tracing at successful GC,
   removal of dead lookup keys, stable/reusable indices, bounded native cache
   capacity, and OOM-atomic publication. Verify with tens of thousands of
   unique patterns, live handles across compaction, and cache-hit parity.
   Reclaiming indices without tracking every live RegExp would be unsafe.
2. **P0 — total resource boundaries:** separately account permanent native
   caches, transient parser/compiler scratch, and the managed heap; define a
   failure-atomic total budget. The 16 MiB managed default is not an RSS cap.
   Add peak RSS and latency measurements with consistent process isolation.
3. **P1 — cached template ownership:** `VmRoots::visit` treats every
   `template_objects` entry as a strong root. Tie tag-site cache entries to
   code that can still execute, preserving identity for retained functions.
   Check whether the current compiler actually emits `TemplateObject`
   before choosing a migration; do not break function-site identity.
4. **P1 — inline-cache holder retention:** `VmRoots::visit` retains holders
   strongly. Design weak cache metadata with forwarding/invalidations and
   probe prototype mutations, accessors, proxies and WeakRef semantics.
5. **P1 — selective optimizations:** shadow-safe declaration-identity closure
   capture analysis, profile-guided fast paths, numeric quickening and
   superinstructions only after consistent warm execution profiles.
   `g02` describes these as directions; it does not prove a speedup for this
   engine. Keep slow paths as authoritative semantics.
6. **P2 — adaptive GC:** collect allocation/survival/pause measurements before
   choosing trigger policies; incremental or generational GC needs complete
   write-barrier/remembered-set design for closures, host references, Promise
   jobs, WeakMap ephemerons and finalizers. No native JIT or concurrency
   until profiling justifies violating the current safe-Rust small-binary
   boundary.
7. **P0 — parity methodology:** benchmark separate startup, parse/compile,
   evaluate+conversion, warm execution, managed heap and peak RSS; inspect
   `engine_vs_quickjs` timing symmetry in the version actually under test.
   Add realistic nested closures, reactive component patterns, regex churn,
   template-site churn, long-lived workloads and adversarial OOM tests.

**Stop reason:** two narrow correctness/robustness fixes completed; broader
cache lifetime and compiler/collector architecture needs an executable Rust
regression environment plus representative before/after timings. Preserve
all intervening commits, make one small provable change per commit, and write
another handover after the next batch.

---

## PR #19 branch-head rebase and weak-collection regression repair — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11` (PR #19). The prior optimization
commit `46ab9d849c3dc1fe14d2aae756d313a0c1e9d174` was *not* pushed
because the branch advanced to `2193aa566a543d5fc3a49028205ba7871980f409`
with a separate documentation commit. The branch-head rebase preserved it:

1. `dd3c7520d4c10301911e0d6306e6275581a6e62c` reapplies the VM/heap
   prototype-index check optimization on top of `2193aa5`. The current files
   matched the original optimization baseline, so the rebased code is byte-for-byte
   the same as the reviewed pending patch. Shape/dictionary reads replace
   temporary `own_named` vectors in baseline prototype checks and the packed
   array shift guard. Scanning is O(number of prototype keys), without temporary
   heap allocation; on the short-script path this removes two property-list
   constructions per runtime.
2. `84e09360a40e73087a3de4462979d049891cd537` corrects three GC tests
   reported by the user: registry cells, a weak-map backreference, and a weak-set
   member. The old tests expected `Some(Value::HOLE)` from `Heap::element`,
   but this accessor deliberately returns `None` for HOLE. New assertions
   verify both `None` and the raw backing element being `Value::HOLE`, plus
   the element run's length, so a dangling pre-compaction index is detectable.
   The collector itself is unchanged.

**Validation:** static review of the affected collectors, `Heap::element`,
shape/dictionary metadata, and commit ancestry. Local `rustc`/`cargo` are
unavailable, so these commits have *not yet been compiled or benchmarked*.
The supplied pre-fix run reported **56 passing, 3 failing** library tests;
post-fix status is pending. The user should run:

```sh
cargo test -p acro-ecma --lib
cargo run --release -p acro-ecma --example parity_bench -- --samples 7 --output target/acro-parity-after-proto-guard.html
```

Compare the new HTML differential timings against the earlier packed-array
report before claiming any gain. Do not infer total process memory from the
post-GC managed-heap figure. Keep all subsequent work in small commits,
recheck correctness/robustness and allocation/latency, preserve concurrent
branch commits, and leave a new handover. Do not create a new PR.

---

## PR #19 systemic startup and baseline heap pass — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11` (existing PR #19; never create a new PR).
**New commits:** `bb99d4c33fa833cda0f6684831732ab146536dbd`,
`344f8151a04bf4c3a4a46df181bd2c11cd88ea5b`,
`62be518f1d1a4c5d5241895a9fa4b5e39df531a7`,
`267baaafb0b138a50caa2aee0ccc67500596d2c0`,
`23a83d90783213092ae6a8de0fb25887793bbdd3`.
**Status:** code pushed. No `rustc`, `cargo`, or `rustfmt` is installed
in this environment; all compile/test/benchmark claims remain **unverified**
until the user reruns them. No CI status was available on the preceding head.

### Why this architecture pass changed direction

The newly supplied `acro-parity-packed-array-v2.html` has 177 passing selected
cases. Of the **170 short differential tests, Acro is slower in every one**;
the median Acro/QuickJS fresh-runtime ratio is approximately **1.86x**.
These rows measure startup/realm creation **plus** compile/evaluation/return
conversion; they are not isolated interpreter throughput measurements.
The seven longer workload medians (Acro/QuickJS, milliseconds) were:
`fib_recursive` 15.614/9.881, `loop_arithmetic` 99.190/102.006,
`property_access` 56.159/67.941, `constructor_objects` 71.124/90.000,
`array_push_sum` 29.308/27.670, `closures` 48.258/35.300,
`string_build` 1.313/2.161. Thus `array_push_sum` dropped from 83.414 ms
after the earlier array pass to 29.308 ms after guarded native push, while
the short-script creation overhead and closure/fib performance remain urgent.
Post-GC **managed heap with live contexts** was about 0.13 MiB Acro versus
0.09 MiB QuickJS. This is still not peak RSS or uniform allocator accounting.

### Verified-by-inspection design and changes to test

`Runtime::new` eagerly calls `builtins::create_realm`, constructing hundreds
of native function objects; each gets own `length` and `name` properties.
Previously `Builder::function_properties` reinterned these two fixed atom
names for every native, and `Heap::ensure_slot_capacity` allocated at least
four slots even when a native needed only these two. This creates both
per-runtime work and a larger managed-heap footprint. The following source
changes are intentionally conservative and do **not** defer the observable
availability of any built-in property:

1. `bb99d4c`: native functions reserve two initial property slots; the
   built-in builder uses the existing reserved `names::LENGTH` and
   `names::NAME` atoms. Native functions can still grow to four slots when
   script adds properties; `%ThrowTypeError%` keeps its special nonwritable,
   nonconfigurable properties. Added heap and JS descriptor tests.
2. `344f815`: `Heap::intern_str` resolves all seven predefined atoms without
   creating a temporary `JsStr` and hashing it. Their canonical indices
   come from `AtomTable::new` and are tested against `names::PREDEFINED`.
3. `62be518`: a fixed 16-value temporary builder cache shares commonly
   duplicated **immutable primitive string** handles used for native `name`
   values. No JS-visible mutable object is shared; each function retains
   an independent own descriptor/slot. The cache holds no extra retained
   per-runtime map and dies after realm construction. The engine does not
   collect during bootstrap. Added independent-descriptor mutation tests.
4. `267baaa`: after the first standard native's pair of descriptors creates
   the shared hidden-class shape, each later fresh native installs its own
   two values directly into a checked two-slot run and adopts that identical
   shape. This avoids hundreds of repeated transition and descriptor-add
   operations. The fast helper rejects nonnative, nonempty or invalid-shape
   objects; later user modifications still use the generic property path.
   Unit tests verify shape sharing, independent values, growth and heap
   accounting. The exceptional `%ThrowTypeError%` remains on the old path.
5. `23a83d9`: the HTML descriptions for **every differential row** now show
   evaluate+conversion medians and an *approximate* runtime/context startup
   contribution, computed as fresh-runtime median minus evaluate median.
   The two independently sorted medians do not form paired startup samples;
   the report labels this as diagnostic, not a precise timing statistic.

### Immediate verification on user's Rust environment

```bash
cargo fmt --all -- --check
cargo check --release -p acro-ecma --example parity_bench
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test native_bootstrap_layout
cargo test -p acro-ecma --test array_dense_fast_paths
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --output target/acro-parity-bootstrap-v3.html
```

If a test or compilation fails, fix before interpreting results. When
comparing runs, use the exact same macOS hardware/profile/heap cap and
separate short-test fresh-runtime medians from the new evaluate-only
diagnostics. Compare retained managed heap as well, while explicitly
labeling it **not** process RSS. Do not claim complete QuickJS replacement
from a selected 177-case pass; the pinned Test262 full-replacement gate and
independent host/GC/fuzz/peak-memory evidence remain required.

### Remaining architecture opportunities, ordered by evidence

1. **Startup:** if the next report still shows a wide short-case gap,
   profile `create_realm` allocations and parser/compiler setup separately.
   A shared immutable realm snapshot might make cloning cheaper than repeated
   built-in registration, but it requires a fallible, quota-accounted clone
   and exact independence of mutable objects, maps, names, GC handles and
   weak edges. A persistent template may *increase* total RSS; prove a net
   time/memory improvement before making it the default.
2. **Closures/fib recursion:** profile `Vm::push_frame`, bytecode `Call`,
   lexical `CloneEnv` and per-iteration captured bindings. Reusing mutable
   loop environments is **wrong** when closures capture distinct iterations.
   Test nested closures, callbacks retained through tasks/microtasks and
   cycle collection before implementing inline capture cells or baseline
   bytecode dispatch specialization. Validate OOM and compaction forwarding.
3. **Memory instrumentation:** add independent process RSS/high-water and
   transient peak heap tracking to complement post-GC managed heap, with
   equivalent live contexts. Do not silently redefine comparisons to favor
   either engine or weaken the release gate.
4. **Other collections and scripting patterns:** interleaved element-run
   compaction, sparse arrays, `unshift`, Map/Set churn, object churn,
   allocation pressure, GC adaptation and caches must be profiled before
   another representation-wide refactor. Preserve Proxy/accessor/
   non-extensibility behavior and the hard budget under OOM.

**Next action:** obtain the user's `acro-parity-bootstrap-v3.html` and any
compiler failures; fix correctness first, then evaluate startup and
retained-heap deltas. Push one reviewed change per commit, and renew this
handover. The source changes above are hypotheses until benchmarked.

---

## PR #19 second packed-array architecture pass — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11` (existing PR #19; do not open a PR).
**New code commits:** `ad95bdb7fc7b7d4b8c3b8cb0924120e3a3d6e917` and
`6b5fcda782434a399817d63a9379549acf34856b`, plus
`0f456bb72b4cae3947d84ea9ad358bca50b18cd1`.
**Verification:** Static inspection only; this environment has no `cargo`,
`rustc`, or `rustfmt`. The user will run the revised Rust tests/benchmarks.

### Observed benchmark, and why these specific paths were changed

The user's newly attached `acro-parity-after-array-fast-path.html` contains
177 passing selected cases. The median fresh-runtime workload timings,
Acro versus QuickJS-NG in milliseconds, were: `fib_recursive` 15.316/9.878,
`loop_arithmetic` 98.838/105.590, `property_access` 56.066/71.321,
`constructor_objects` 70.533/89.961, `array_push_sum` 83.414/28.271,
`closures` 68.976/36.005, and `string_build` 1.336/2.251.
Thus the previous dense-element optimization improved `array_push_sum`
only modestly (prior Acro median 90.185 ms); appending 300,000 elements
still issued a general `Set` for every new index, including decimal-index
conversion, inherited-property checks, and a generic length assignment.
Closure creation/invocation was the next largest deficit. The corrected
live-context post-GC managed heap was approximately 0.13 MiB for Acro versus
0.09 MiB for QuickJS; *neither* figure is process RSS or peak transient memory.

### Pushed changes and invariants

1. Commit `ad95bdb` records the post-bootstrap Array/Object prototype
   shapes only after verifying those prototypes have **no own indexed
   properties**, dense elements, or unexpected prototype links. A packed
   built-in Array with its standard prototype, no explicit own length slot,
   and no extensibility restriction may then append contiguous indices using
   `Heap::set_element`, bypassing per-index decimal key construction and the
   general `[[Set]]` prototype traversal. The virtual Array length follows
   `elem_len`. The guarded path rejects zero-argument push, overflow beyond
   the last array index, altered prototype shapes/links, proxy receivers,
   non-extensible arrays and arrays with an own length descriptor. All these
   cases retain the full observable generic algorithm.
2. Commit `6b5fcda` centralizes the conservative packed-array guard and
   permits `Array.prototype.pop` to read and truncate a **present own dense
   element** without generic `Get`, `Delete`, and `Set(length)`. Holes,
   indexed accessors, non-configurable descriptors, read-only length,
   zero-length arrays and proxies retain the original algorithm. Truncating
   an element only removes it from the live root range; a later GC can
   reclaim any now-unreachable referenced object.
3. Regression scripts now check repeated append/pop, prototype-indexed
   setters added **after** an initially fast append, Object.prototype
   setters, non-extensibility, zero-argument push, trailing-hole inherited
   getters, non-configurable element deletion, read-only length's partial
   effects on pop, and proxy traps.
4. Commit `0f456bb` introduces a similarly guarded Array.prototype.shift
   specialization. When the receiver has **no own named properties**, and
   the prototype/length/extensibility checks above pass, shifting the dense
   element run via an overlapping suffix copy replaces O(n) per-index
   abstract property operations with one O(n) data movement. Internal HOLE
   cells are copied as holes, preserving absent properties. The general
   algorithm remains responsible for named index descriptors, inherited
   indexed getters/setters, non-extensible objects, sparse exotic receivers,
   empty arrays and proxies. Tests cover normal shifts, internal holes,
   indexed accessors and non-extensible receivers. `Heap::discard_element_prefix`
   now documents its external precondition explicitly.

**Review invariants:** A new array index is an observable `[[Set]]` if an
inherited accessor/read-only descriptor/proxy is present. The bootstrap
shape comparison is insufficient by itself: dense indexed elements and
prototype pointers are independently rechecked. Array length is derivable
from dense storage only when there is no explicit own length slot.
Do **not** generalize the shortcut to sparse arrays, subclasses, generic
array-likes or numeric named properties without additional proof.

### Immediate Mac/Linux verification

```bash
cargo fmt --all -- --check
cargo check --release -p acro-ecma --example parity_bench
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test array_dense_fast_paths
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --output target/acro-parity-packed-array-v2.html
```

Compile or test failures take precedence over performance claims. A clean
matrix is not a whole-engine replacement proof; the pinned Test262 corpus,
full replacement gate and browser/host integration evidence remain required.
Compare per-workload medians and spread against the attached `...after-array-fast-path`
HTML on the same host, not solely one reported aggregate speedup.

### Still open: highest-value next work

1. **Captured closure environments:** profile the `CloneEnv`, closure object
   allocation, calls, frame pushes, lexical environment walks and GC tracing
   in the 100,000-closure workload. A `for (let i...)` loop must provide
   distinct capture values across iterations; a lazily reused environment
   must never alias later iterations. Deferred Promise, event and timer
   closures must retain captures until the last actual reference disappears.
   Consider inline single-slot environments or capture-cell slabs only after
   proving collector forwarding, write barriers, memory limits and OOM
   atomicity across GC stress and Test262.
2. **Memory peak/latency:** the HTML reports post-GC managed heap, not peak
   process RSS, allocator overhead or transient memory. Add equivalent
   live-context peak and steady-state process measurements plus memory budget
   fault injection, before claiming a memory lead.
3. **Array allocation under interleaved growth:** contiguous tail growth is
   amortized, but interleaved arrays still abandon previous runs until GC.
   Evaluate a compactable span allocator or segmented element runs using
   realistic frameworks; do not add fragmentation or indirection overhead
   without before/after evidence. The new packed `shift` retains O(n) copies,
   while `unshift` and generic sparse/exotic `shift` remain costly; they need
   separate semantic and performance validation before introducing deque-like
   representations.
4. **Remaining engine features and host lifecycle:** keep the full Test262
   replacement gate, reg-exp and typed-array conformance, WeakRef kept-alive
   roots, FinalizationRegistry deferred host tasks, browser microtask/task
   ordering, and OOM/compaction robustness on the roadmap. See the older
   sections below and `ACRO_ECMA_REMAINING_WORK.md`.

**Handoff target:** Wait for the user's next HTML or first compiler/test
failure, diagnose that concrete evidence, push narrowly proven corrections,
and refresh this plan. No outcome/throughput/RSS improvement is claimed for
the new two commits until the user runs them.

---

## PR #19 measured workload architectural pass — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11` (existing PR #19; do not open another PR).
**Code commits:** `e9a0a6cbf1a32a4ba2b792679528309aa6f90fdf`,
`23f7b6de7626c3b657a75eb216cc933af44d71df`.
**Status:** pushed; Rust compilation, parity, runtime benchmarks and peak-RSS measurements
remain **unverified** in this tool environment because `cargo`, `rustc` and `rustfmt`
are unavailable. The user will run the revised implementation and return the HTML.

### Input evidence and intervention

The attached `acro-parity-benchmark.html` sampled 177 cases (170 differential cases,
7 runtime workloads). All selected parity cases passed, **not** a replacement gate.
Median execution times in milliseconds, Acro versus QuickJS-NG respectively:
`fib_recursive` 15.258/9.765; `loop_arithmetic` 98.801/99.733;
`property_access` 56.755/70.925; `constructor_objects` 73.074/90.752;
`array_push_sum` 90.185/27.878; `closures` 66.582/37.697;
`string_build` 1.320/2.145. The most credible first-order bottleneck was
dense-array append and keyed-index overhead, with closure execution next.

Commit `e9a0a6c`:

1. Reads Array `length` from the array's internal length without performing a
   generic named-property lookup. Generic array-likes and proxies still use
   `Get`/`ToLength`.
2. Specializes bytecode numeric GetKeyed/SetKeyed for **present own dense data**
   elements of ordinary objects or arrays. Holes, inherited indexed setters,
   own named-index accessors, proxies, non-extensibility and new indexed writes
   continue through the full object-operation algorithms.
3. Extends the heap's final dense element run **in place**, if it is exactly at
   the arena tail. The previous behavior copied a growing array's entire run
   into a new range and left the old range allocated until GC, even when no
   other object had intervened. Interleaved arrays still use the former safe
   allocate-and-copy path. Added heap and JS regression tests for both paths.
4. Pre-reserves result capacity for a known-size dense array value collection.

Commit `23f7b6d` corrects a **critical benchmark interpretation bug**: Acro's
post-GC managed heap was measured while the realm was alive, while QuickJS's
post-GC managed heap was previously measured *after dropping its context*.
QuickJS's context now remains live through `run_gc` and `memory_usage`.
The earlier repeated 0.13 MiB Acro versus 0.03 MiB QuickJS figures therefore
cannot establish a true comparative memory deficit. Heap accounting across
different engines still is not equivalent to RSS or retained external memory.

### Immediate verification gate (next agent with Rust toolchain)

```bash
cargo fmt --all -- --check
cargo check --release -p acro-ecma --example parity_bench
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test array_dense_fast_paths
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 7 --output target/acro-parity-after-array-fast-path.html
```

If the command now fails to compile or a new regression fails, fix that
before interpreting performance. Run each benchmark on the same hardware,
profile and compiler options as the attached baseline, retain before/after
HTML files, examine per-workload correctness, and compare medians and
dispersion; a single run is insufficient to claim an improvement. The full
`--replacement-gate` still requires the pinned Test262 checkout and release
evidence file. Do not weaken its fail-closed behavior.

### Architecture work remaining; implement only after profiling

1. **Array append specialization:** `Array.prototype.push` currently calls
   general `Set` for each appended index and then general `Set(length)`.
   A specialized packed-array path could be valuable, but it MUST preserve
   setters/nonwritable properties on the prototype chain, own indexed
   descriptors, revoked/proxy receivers, array-length writability,
   non-extensibility, `2^32 - 1` index boundaries, side-effect order and
   partial writes when an exception occurs. Do not blindly call
   `heap.set_element` for a new index. Investigate index-atom creation and
   per-append prototype walks in `ops.rs` first.
2. **Closure dispatch and environment allocation:** profile `Vm::push_frame`,
   `call_value`, bytecode `Call` handling and creation of environments for
   nested closures. Retain captured bindings as long as *any* live closure,
   event listener, queued Promise reaction or timer callback can execute;
   do not assume a callback dies just because it ran once. Explore captured
   slot classification, frame reuse, and lazy context allocation only with
   strong differential and GC-stress tests.
3. **Element arena retention:** the tail-growth fix eliminates many superseded
   runs, but interleaved arrays still abandon old ranges until compaction.
   Evaluate a compactable span allocator or size-class runs and the cost of
   free-list metadata, fragmentation and forwarding. Any release must be
   precise about live object handles and collector roots under OOM.
4. **Indexed property names:** `Vm::index_atom` currently constructs decimal
   strings for lookup. Profile the high-frequency `push`/indexed `Set`
   paths before adding a reusable index-key cache or allocation-free
   decimal lookup. Maintain observable property descriptors and the heap
   accounting invariant.
5. **GC and caches:** code-slot reclamation exists, but a running tagged
   template cache is rooted by the VM (`template_objects`), and IC holder
   objects can be retained by the feedback roots. Any weak-cache design
   needs explicit mark/forward/clear semantics through compaction; otherwise
   use conservative strong roots. Bound and account RegExp compiled-pattern
   caches against the engine memory limit. Do not change these without
   fault-injection and live-closure tests.
6. **Memory comparison:** add process-RSS and peak-RSS measurements through
   an isolated process harness, allocator byte counters, live/post-GC
   retained heap, and a realistic multi-run steady-state test. Do not compare
   one engine with a live context against another with that context dropped.
   Include large objects, Promises, recursive/nested closures, weak keys,
   ArrayBuffers and proxy-heavy operations.
7. **Broader parity and integration:** Test262 pinned corpus and the
   replacement gate, async job ordering, WeakRef kept-alive semantics,
   FinalizationRegistry deferred cleanup task scheduling, browser HTML event
   loop deduplication and exceptional/OOM paths remain required. A selection
   of 177 passing cases does not prove full QuickJS-NG replacement.

The next task is **receive user benchmark, verify compilation, identify
whether array throughput changed and whether the corrected memory snapshot
is comparable, then perform another bounded optimization**. Prioritize
correctness and OOM safety above unchecked speedups; push independent
commits and refresh this handover after each pass.

---

## PR #19 Test262 corpus and parity warnings follow-up — 2026-11-07 (latest)

**Source commit:** `26d3b2405d5ab7b5f7ac0dd0e4c7da38b0f80dc5` on
`acro-ecma/engine-2026-11`, existing PR #19. No new PR.

The user compiled the parity benchmark and reported 16 warnings caused by
reusing the standalone `examples/test262.rs` program as a module and the two
integration-test evaluator functions from `tests/differential.rs`. The source
fix scopes `#[allow(dead_code)]` to the imported standalone Test262 example;
the two differential helpers are now `#[cfg(test)]` so normal example builds
do not compile test-only functions. No Test262 runner behavior was disabled.

The user's runtime error, `target/test262 is not a Test262 checkout`, means
the external corpus is missing or points to the wrong directory. The parity
benchmark does **not** download it implicitly. `parity_bench.rs` now explains
the missing `harness/assert.js` and `test/` prerequisite, gives pinned setup
commands, and (in `--replacement-gate`) checks the exact corpus Git revision
before creating a report or running thousands of tests. The revision
`d53ebc8b1931d9f1541e43d59650776e4b766248` was verified to exist in
`tc39/test262` on GitHub. `docs/evidence/acro-ecma-parity-matrix.md` now
documents how to install and verify it without overwriting existing files.
New regression checks exercise footer JavaScript rendering and invalid
checkout diagnostics.

**Immediate user steps (only when `target/test262` is absent):**

```bash
git clone https://github.com/tc39/test262.git target/test262
git -C target/test262 checkout d53ebc8b1931d9f1541e43d59650776e4b766248
git -C target/test262 rev-parse HEAD
```

Then rerun the original replacement-gate command. If the path exists but is
not a checkout, inspect it and use a different empty destination; never
delete it automatically. The external evidence file remains independently
required and all release gates continue to fail closed.

**Verification deferred:** No `rustc`, `cargo`, or `rustfmt` in this
environment. After pulling, run `cargo fmt --all -- --check`,
`cargo check --release -p acro-ecma --example parity_bench` and
`cargo test -p acro-ecma --example parity_bench`, followed by the user's full
command. Verify the warning count, error messages, pinned revision, HTML
contents and exit codes, then continue the full Test262, memory and browser
integration roadmap in `ACRO_ECMA_REMAINING_WORK.md`. Do not infer full
QuickJS-NG replacement readiness from a successful checkout or compilation.

---

## PR #19 parity benchmark compile fix — 2026-11-07 (latest)

**Branch:** `acro-ecma/engine-2026-11` (existing PR #19).
**Commit:** `0f81c5e4c8a952f4181b90feebe306ae73e0b9c8`.

The user reported a Rust compiler error in
`crates/acro-ecma/examples/parity_bench.rs` at the embedded JavaScript
selector `document.querySelectorAll("#matrix-rows tr")`. The footer HTML was
in an `r#"..."#` literal, so the selector's `"#` closed the literal early,
and Rust then interpreted JavaScript tokens as Rust. The fix uses `r##"..."##`
for the entire footer, leaving the HTML/JS unchanged. A static brace check
found exactly 20 expected `writeln!` format arguments, zero unescaped braces,
and no embedded `"##` closing sequence. The warning for the unused private
atom `WEAK_REF_TARGET` was also removed by deleting its unused declaration;
all later numeric atom IDs and the private atom allocation count remain
unchanged. No runtime semantics or production JavaScript host were changed.

**Verification required:** This environment did not have `rustc` or `cargo`.
Run `cargo fmt --all -- --check`, then
`cargo check --release -p acro-ecma --example parity_bench`, followed by the
user's full replacement-gate command. Record the first new compiler/test
error, if any; do not assert the replacement gate passes solely because the
example compiles. The previous full Test262/browser/GC/performance gates are
still pending. This was a narrow syntax and dead-code cleanup, not a GC or
benchmark-performance result.

---

## PR #19 follow-up source patches — 2026-11-07 (latest)

### State, commits and scope

Continuing `acro-ecma/engine-2026-11` on existing PR #19; do not create a
new PR or switch the production `acro-script` QuickJS-NG host. The user
explicitly deferred Rust compiler/test execution and benchmarking to a later
pass. These are **committed but statically reviewed, not Rust-validated**:

1. `703aee094810ac23a9b77fb914157b7954202dda` — write HOLE to the
   key and UNDEFINED to the value of every Map/Set entry on `clear()`.
   Added `tests/collection_clear_retention.rs` checking a nested value
   graph, Set's duplicated member reference, and iterator visibility after
   `clear()` followed by `set/add`.
2. `1609d3c2478fd7f948b56415511dd81155dc5ded` — keep the RegExp
   lookup tuple and insert it on a cache miss (no second source/flag
   vector clone); reserve `regexp_entries` and `regexp_lookup`
   fallibly before publishing an index. Added
   `tests/regexp_cache_reuse.rs` for cache hits/misses and independent
   RegExp `lastIndex` state.
3. `0b1c94ba06541b6a6e627a8660cd89f8a1d21b8f` — reserve exact
   UTF-16 input units fallibly in `regexp_builtins::units_of`, prior to
   `push_units_to` on script-controlled patterns and flags.

The accompanying evidence/remaining-work inventory has been updated.
Do not claim any performance speedup or hard memory cap before a controlled
before/after benchmark. The commits fix definite or likely redundant
retention/allocation paths but do not establish full QuickJS-NG parity.

### Required immediate validation (deferred by user)

* Obtain the *entire* checkout at the new HEAD, Rust >=1.87 and vendored
  dependencies. Run `cargo fmt --all -- --check` and
  `cargo check -p acro-ecma --all-targets`.
* Run `cargo test -p acro-ecma --test collection_clear_retention` and
  `cargo test -p acro-ecma --test regexp_cache_reuse`, followed by
  all `acro-ecma` unit/GC/parity and workspace integration tests.
  The regression tests have **not been executed** in this turn.
* Inspect any test issues before wider rollout. For Map/Set, confirm
  weakly referenced objects are collected after a checkpoint and that
  iterators retain historic entry positions, including error injection.
  For RegExp, confirm that `try_reserve` errors leave no dangling index,
  compile failures do not grow cache entries, and separate instances
  retain independent state.
* Benchmark matched QuickJS-NG and Acro work with the frozen harness:
  warmup, p50/p95 and peak RSS under high Map churn and high unique/hot
  RegExp churn; do not compare unmeasured figures.

### Specification and lifetime re-check

Map.prototype.clear must empty **both** Key and Value without renumbering
entries, because a live Map iterator may see entries added after clearing.
The implementation leaves `COUNT` unchanged and does not rewrite the
index-linked entries; `Map.delete` already cleared both slots. The new
writes target existing slots and are not expected to allocate, but failure
atomicity is not experimentally demonstrated. Set duplicates its member
in both private slots; clearing the value is necessary there too.

RegExp cache lookup keys must distinguish source and flags and preserve
stable `Kind::RegExp { index }` handles for live objects. Reserving both
tables before publishing the index makes their *table growth* fallible;
it does **not** make `regexp::compile`, its AST's nested Box/Vec, `Rc::new`
or all conversion/error formatting allocations fallible. The lookup still
clones two UTF-16 buffers even on cache hits, and dead compiled entries
are never evicted or charged to `Heap::used_bytes`. Thus M02 is still
a P0 resource-budget and retention issue; do not mark it resolved.

### Next one-by-one batches

1. **M02:** Add a hard byte/entry budget including nested compiled RegExp
   payloads, owned key/index capacities and metadata, with transactional
   charges, checked reservations and no unreachable-index publication.
   Then implement GC-aware dead-entry removal or a proven bounded cache
   without invalidating live RegExp indices. Prioritize memory/latency
   profiles of hot cached patterns and unique dynamic patterns.
2. **M03/M04:** Instrument atom/shape lifetime and historical Map/Set
   `COUNT`/tombstones. Only compact strong collection entries when live
   iterator semantics have been tracked/proven. Preserve WeakMap ephemeron
   and WeakSet weak reachability.
3. **M05/M08/C01:** Account native/GC scratch peaks and test Promise
   completion OOM. Never replay callbacks whose user-code effects may
   have partially executed, and never drop the only promise settlement
   path without a documented terminal failure policy.
4. Resume the complete documented `ACRO_ECMA_REMAINING_WORK.md` roadmap:
   Test262 modules, host task/microtask/finalization integration,
   differential/fuzz/OOM evidence and the fail-closed QuickJS replacement
   gate. The production engine switch remains unauthorized/unproven.

### Why this pass stopped

User requested the maximum safe source fixes **with Rust compilation and
benchmark testing deferred**. Three narrow code commits and unexecuted
regressions were pushed; further GC/cache/layout redesigns are high-risk
without a full toolchain and objective measurements. Continue the roadmap
in coherent single-purpose commits, re-read spec/source invariants before
and after, and append a new dated handover here.

---

## PR #19 complete remaining-work and memory-allocation review — 2026-11-07 (latest)

### Scope and durable deliverables

- Existing PR #19 / `acro-ecma/engine-2026-11` only. This pass is a comprehensive static review and documentation commit, **not** a runtime code change or browser engine switch.
- Primary, detailed remaining-work ledger: [ACRO_ECMA_REMAINING_WORK.md](ACRO_ECMA_REMAINING_WORK.md). Treat the older handovers below as historical progress, not proof that their old gap counts still apply to current HEAD.
- Deep memory allocation/retention strategy: [acro-ecma-memory-allocation-strategy.md](../evidence/acro-ecma-memory-allocation-strategy.md), including M01–M11, code evidence, complexity/space tradeoffs, benchmarking scenarios, invariants and conditional architectural options.
- Source input: the two user-supplied JS bundles (~12 MB combined), reviewed by static token patterns only; no redistributed source files or runtime measurements.

### Urgent confirmed findings

1. `collections.rs::clear` marks Map/Set keys as HOLE but leaves each value slot strongly referenced. This violates the ECMA-262 Map.clear clearing of key **and** value, and may pin deep object graphs after the Map/Set is cleared. First next code batch: clear both slots and verify WeakRef after-GC release, iterator clear/add semantics, and OOM atomicity. **No fix has been applied in this documentation pass.**
2. `regexp_builtins.rs::create` adds unique compiled patterns to `Vm::regexp_entries`/`regexp_lookup` through ordinary Rust Vec/HashMap growth, with no visible external heap charge, fallible reservation or reclamation. First bound native memory and prove OOM behavior; then design safe live-index cache reclamation without invalidating RegExp objects.
3. `AtomTable` and shared shapes/transition graph retain dynamic names/layouts across object GC. This is a confirmed lifetime design but the magnitude is unmeasured; instrument dynamic-name/shape-churn baselines before risky co-collection.
4. Map/Set tombstone history, eager empty collection stores, array `shift/splice` per-index generic operations, per-job Promise array allocation, GC scratch peak RSS, non-collected native caches and conservative closure capture all warrant targeted profiles. No major GC rewrite is recommended before those measurements.

### Next safe implementation/validation order

- V00: Full checkout Rust 1.87+ `cargo fmt --all -- --check`, `cargo check -p acro-ecma --all-targets`, `cargo test -p acro-ecma`, Promise/WeakRef/closure/async-generator test files, pinned Test262 subsets, parity CLI smoke. **None ran in this authoring environment.**
- M01: Fix Map/Set.clear retained values in one isolated commit with exact ECMA-262 and iterator tests, before undertaking any data-structure rewrite.
- M02: Bound and account RegExp native cache; inject allocation failure, test live-index GC and unique-pattern churn. Re-run oracle parity.
- M03/M04: Add allocation/GC/profile counters; quantify atom/shape and tombstone retention, then evaluate safe reclamation with compaction and OOM invariants.
- Continue phases 2–5 from the detailed ledger for arrays/objects/closures/async and remaining language/built-in gaps; host integration and strict QuickJS replacement gate come only after code+runtime evidence.
- Record per-commit baseline, before/after tests, measured allocs/bytes/latency/RSS, precise stop reason and next plan. No PR creation or engine switch without user instructions.

### Stop reason

- User requested thorough documentation and architectural advice; no runtime source changes were authorized in this turn.
- The workspace lacks Rust/cargo/rustfmt and a real Acro-backed browser host test runner. Source findings are detailed; performance changes are recommendations until verified. Do **not** claim production replacement readiness.

---

## PR #19 real-world Promise/closure resilience — 2026-11-07 (latest)

### Bounded objective and commits

- Continue existing `acro-ecma/engine-2026-11` / PR #19. No PR creation, no browser engine switch.
- [Promise memory change 4b3de8329457d8f17838a637e39cb130eb60c584](https://github.com/acolium/acolium-dev/commit/4b3de8329457d8f17838a637e39cb130eb60c584): lazy reaction arrays for unobserved Promise instances, including dedicated retained-object and ordering regressions.
- [Compiler scope change c1f3d652cb7f4829112ffb7cb292c85fe0f079cf](https://github.com/acolium/acolium-dev/commit/c1f3d652cb7f4829112ffb7cb292c85fe0f079cf): adaptive wide lexical name index with nested shadowing regression.
- See `docs/evidence/acro-ecma-real-world-pattern-review.md` for precise workload evidence, complexity, tradeoffs and validation checklist. The attached 2.6 MB and 9.7 MB JavaScript bundles are user-provided inputs and were not committed.

### Invariants and intended Pareto improvements

1. A Promise's unobservable initial reaction lists are now represented by an internal undefined sentinel. An unobserved pending Promise no longer retains two empty arrays; an immediately settled Promise already released them, but now avoids their temporary allocations. A pending first `.then` initializes each list before registering its reaction; the existing atomic rollback keeps a failed registration from leaving a fulfilment handler. Promise jobs still run in FIFO order, and settlement still clears all losing and winning reaction roots.
2. Compiler free-name analysis retains exact lexical semantics, name shadowing and transitive capture requirements. For scopes with at most eight names, maintain the old linear allocation-free lookup. For wide scopes, build a temporary hash index to reduce repeated declaration scans from roughly O(references × names per scope) to expected O(references + names), with O(names) temporary memory; search innermost scopes first.
3. Both changes are focused on patterns visible in supplied bundles: `await`/Promise-heavy asynchronous application code and nested wide minified scopes. Occurrence counts are approximate lexical counts, not dynamic performance evidence.
4. No new runtime dependency or browser host wiring was added; no silent feature downgrade or algorithmic semantics change intended.

### Mandatory validation / next steps

1. The authoring environment has no cargo/rustc/rustfmt. **No compiler, runtime, Test262, memory or latency test ran.** In a full checkout run `cargo fmt --all -- --check`, `cargo test -p acro-ecma --test promise_lazy_reactions`, `cargo test -p acro-ecma --test promise_retention`, `cargo test -p acro-ecma --test closure_environment_retention`, `cargo test -p acro-ecma --test weak_gc`, and `cargo test -p acro-ecma`. Review each failure; fix in isolated verified commits.
2. Check reaction-array OOM partial initialization, pending-to-settled races, subclassed Promise species, Promise.resolve/reject and late `.then`, then re-run Test262 Promise, AsyncFunction and AsyncGenerator subsets. Confirm weak targets and stale closure environments release under explicit GC and compaction.
3. Benchmark both engines on executable reductions of real-world bundles, not the full scripts without browser globals. Measure startup and compilation latency, allocation count, retained heap, peak RSS, persistent microtask workloads and browser host event scheduling. Compare before/after: no introduced regressions on existing numerical/closure workload suites.
4. Investigate the known pending-job OOM boundary in `promise.rs::drain_jobs` separately: a job is dequeued before `run_job`, so an OOM may leave a derived promise unsettled. Do not replay side-effecting handler after failure; establish safe completion semantics first.
5. Review additional high-value, proven improvements only when bounded by correctness invariants. Retain the strict replacement gate's fail-closed semantics. `acro-script` still runs QuickJS-NG and Test262 modules still skip.
6. Update this handover with the next batch, including why work stopped.

### Stop reason and risks

- No Rust execution environment or measurable browser host profile was available, so implementation was statically checked and pushed but **performance and memory wins are reasoned, not measured**.
- Conditional release-gate evidence remains separate; no QuickJS-NG replacement claim can be made yet.
- The temporary hash index trades some compilation memory for lower wide-scope analysis time; profile both small and wide scopes before asserting a universal win.

---

## PR #19 strict full-replacement parity gate — 2026-11-07 (latest)

### Scope, outcome and commit

- Existing branch `acro-ecma/engine-2026-11`, PR #19; no new PR, engine switch or CI-workflow edits.
- Code/docs commit: [4895955f8f92d2e1074cda22f63ee8400439bee2](https://github.com/acolium/acolium-dev/commit/4895955f8f92d2e1074cda22f63ee8400439bee2).
- Goal: extend the existing Rust HTML parity CLI with a fail-closed `--replacement-gate` whose exit 0 is an explicit release-policy verdict, not merely agreement between selected example scripts. The default benchmarking mode is unchanged. Usage and evidence format: `docs/evidence/acro-ecma-parity-matrix.md`.

### Implemented invariants

1. `--replacement-gate` requires complete Test262 checkout, at least five samples, full-size workload and independent `--gate-evidence`; rejects filtering, source caps and subset selection. The tool verifies the exact pinned Test262 Git revision `d53ebc8b1931d9f1541e43d59650776e4b766248` and clean current Acro source revision.
2. Gate checks every QuickJS-passing Test262 variant against Acro, zero skipped/unstable cases, and all non-Test262 differential/workload parity. Oracle-failing Test262 cases remain visible but are not incorrectly demanded by the repository's switching policy.
3. The seven shared workloads get separately measured evaluate+outcome-conversion medians excluding runtime/context construction; gate requires >=1.3× geometric mean speedup and >=1.0× per workload. The original fresh-runtime timing columns are retained. Missing/invalid measurements block the gate.
4. Separate external evidence is required for module parity, Acro-powered browser host, HTML event loop and cleanup scheduling, weak refs/GC-compaction/OOM tests, fuzzing, browser latency and peak managed heap <= QuickJS on an equivalent workload. These figures are not invented from post-GC heap snapshots. Evidence fields must identify matching source and frozen QuickJS-NG versions.
5. Every check is rendered in the HTML report with a PASS or BLOCKED status and precise explanation. HTML escape is retained; search/filter counts only the benchmark table (not gate-check rows). Default browser opening and `--no-open` behavior remain unchanged.
6. The evidence text file is **not authenticated** by this CLI. A full PASS is conditional on a human/CI verification of the independent runner, source, raw logs, measurement methodology and scope. It is not a mathematical proof of ECMAScript/Web API equivalence.

### Immediate mandatory verification

1. Run `cargo fmt --all -- --check`, `cargo test -p acro-ecma --example parity_bench`, `cargo test -p acro-ecma`, and a smoke `cargo run --release -p acro-ecma --example parity_bench -- --samples 1 --workload-percent 1 --no-open` in a full checkout. No Rust compiler/cargo/rustfmt exists in the environment where this commit was authored; nothing was compiled or benchmarked here. Correct any format/compile errors in one-by-one commits.
2. Exercise negative gate tests: no evidence, wrong corpus SHA, partial inputs, module skips, invalid evidence version/source, unstable results, regression below 1× and geomean below 1.3×. Verify exit 1 (or invalid-args 2), accurate HTML blockers, and no false green. Test a synthetic fully-populated positive gate evaluator without pretending it is real production evidence.
3. The existing `examples/test262.rs` explicitly skips module tests. This currently blocks genuine full coverage; implement and audit module Test262 harness and metadata variants before trying to claim replacement readiness.
4. `acro-script` currently still uses rquickjs. Add and independently execute Acro-powered host integration, Promise jobs/microtasks, timers, browser callbacks and deferred FinalizationRegistry host tasks; do not treat QuickJS host tests as Acro evidence.
5. Generate CI/artifact-traceable and reviewer-audited external evidence for modules, browser host, task/microtask ordering, weak/ephemeron GC, compaction/OOM/fault injection, fuzzing, peak managed heap (same metric and workloads) and runtime/browser latency. A manually fabricated `pass` file is **not credible**. Consider replacing the text attestation with direct execution and cryptographically verifiable CI evidence once available.
6. Review timing fairness and memory overhead on a full benchmark machine; the evaluate+conversion metric is a practical per-script comparison, not steady-state optimized compiler throughput. Measure both startup and long-lived browser scenarios, and independently compare process RSS where relevant.
7. Only after all gates have real evidence, consider a separately reviewed engine-switch commit with rollback tests. Maintain a new handover after further work; do not create a PR without user instruction.

### Stop reason and remaining risks

- Static inspection and GitHub commit verification only: this environment lacks the Rust toolchain and vetted Test262/QuickJS execution environment. Therefore **no runtime parity, performance, memory, HTML-render, module or browser integration test was executed**.
- A complete corpus currently includes module tests skipped by the existing Test262 harness; the gate should be blocked. Browser integration is not yet Acro-powered. The evidence file's provenance needs independent verification.
- A PASS certifies defined and reviewed operational release criteria, not equivalence over all possible programs and integrations.

---

## PR #19 user-facing parity/benchmark HTML CLI — 2026-11-07 (latest)

### Bounded target and commit

- Existing branch acro-ecma/engine-2026-11, PR #19, no engine switch and no new PR.
- Code commit: [f8572388a76f612ca9e38c40f2a903dd794a43a5](https://github.com/acolium/acolium-dev/commit/f8572388a76f612ca9e38c40f2a903dd794a43a5).
- Goal: a Rust user-facing executable which executes the same ECMAScript cases on Acro-ECMA and frozen QuickJS-NG, emits a self-contained per-item HTML parity/timing matrix, and attempts to open the completed HTML report by default (disable using --no-open).
- Run: cargo run --release -p acro-ecma --example parity_bench -- --test262 target/test262 --output target/acro-ecma-parity.html
- Smaller smoke: cargo run --release -p acro-ecma --example parity_bench -- --samples 1 --workload-percent 1 --no-open --output target/parity-smoke.html
- Guide: [docs/evidence/acro-ecma-parity-matrix.md](https://github.com/acolium/acolium-dev/blob/acro-ecma/engine-2026-11/docs/evidence/acro-ecma-parity-matrix.md).

### Implementation / correctness properties

1. The Rust example is built only with the acro-ecma dev dependency on the frozen vendor/rquickjs; no production dependencies were added. It reuses all original differential PROGRAMS, the seven shared benchmark WORKLOADS, and the existing Test262 parser, flags, strict/sloppy/raw variants, includes, async completion protocol and expected-negative verdict rules rather than maintaining a second corpus.
2. --test262 points at a pinned Test262 checkout; default --subset test traverses all source files except the runner's existing fixture exclusion. Module and unpreparable tests appear as SKIPPED rows. Every executed variant has per-engine outcome, timing (single or median of N fresh runs), min/max, source or metadata, and status. Both engines run Promise job checkpoints. User scripts may be added with repeatable --script FILE.
3. The example writes HTML incrementally to a buffered stream to bound memory during large corpora; HTML content is escaped, searchable/filterable, and contains complete mismatch details. It attempts OS-native browser opening after the report is flushed unless --no-open is passed. A failed opener warns without discarding the report.
4. Differential/workload/custom timing includes fresh runtime creation, parse/compile/evaluation, job checkpoint and result string conversion for both engines. Configurable matching heap limits and per-case deadlines are used. Test262 uses the shared harness and a 10-second deadline; post-GC heap stats for ordinary rows are labeled as non-comparable to process RSS.
5. A selected-row PASS is not a browser replacement certificate. Oracle failures, acro failures, skipped cases and unstable sample outcomes are not counted as successes. The report explicitly says FULL REPLACEMENT READINESS NOT ESTABLISHED regardless of selected-case pass count. This is necessary because module coverage, browser-host bindings, task/microtask scheduling, GC/OOM and deployment-gate tests are outside the engine-only command. TC39 also explicitly says even Test262 coverage is incomplete.
6. Added focused unit tests for HTML escaping, exact mismatch detection, failed engine pairs and negative Test262 error-name parity. The original Test262 example has one matching Promise-job deadline refinement and parameterized heap limits for this report.

### Mandatory next actions / validation gates

1. From a full checkout with Rust 1.87+, run cargo fmt --all -- --check, cargo test -p acro-ecma --test differential, cargo test -p acro-ecma --test workloads, cargo test -p acro-ecma --example parity_bench, and cargo test -p acro-ecma. This environment had no cargo/rustc/rustfmt, so code was statically inspected only and these commands have NOT been run.
2. Execute the small smoke command with --no-open and visually review target/parity-smoke.html for proper HTML escaping, filters, totals, status colors, timing values, job checkpoint results, and correct exit code. Then run it without --no-open on supported OS desktops to verify default launch and headless failures.
3. Run a selected pinned Test262 subset with --test262, then the complete --subset test mode (without --max-test262), and validate every skip/failure from the ledger; do not label skipped modules as passes. Check that the included metadata/negative modes match the old Test262 runner and compare counts to its legacy ledger.
4. Run modern-framework script files with --script, collect CPU/latency/RSS measurements and compare against the older engine_vs_quickjs benchmark. The new fresh-runtime timing includes startup and conversion deliberately; add separate warm throughput benchmarks before production conclusions. Measure memory with an OS process monitor, not by interpreting managed heaps as RSS.
5. Run the browser host integration and release switch gates separately (DOM, modules, Web APIs, microtasks, FinalizationRegistry host tasks, weak GC, memory caps, abort handling, nested closures, prolonged event loops). Only after independently proving them and complete conformance can an engine-switch commit be considered.
6. Review any test failures and implementation gaps; commit fixes one at a time, verify before/after, do not introduce new PR or switch acro-script without explicit instruction, and leave a new next-agent handover.

### Stop reason and residual limitations

- No Rust toolchain or vetted Test262 checkout could be executed here. No actual measurements or rendered HTML files were generated; benchmark results will be produced only by the executable on the user's machine.
- A self-contained engine-only HTML matrix is evidence, not proof of all ECMAScript/Web-browser behavior. The existing Test262 harness skips modules and uses bounded runner semantics. This prevents a credible full-replacement claim even if every selected row passes.
- Very large complete Test262 runs can create large HTML reports and the browser may require significant memory to inspect all rows. Use --max-test262 for diagnosis while keeping it marked incomplete; verify disk and memory use for full runs.

---


## PR #19 async-generator completion / OOM follow-up — 2026-11-07 (latest)

### Scope, branch, and stop condition

- Branch: `acro-ecma/engine-2026-11`, existing PR #19; no new PR or workflow changes.
- Code commit: [9dad705f53499f4048a154fc1137900dfba9f79b](https://github.com/acolium/acolium-dev/commit/9dad705f53499f4048a154fc1137900dfba9f79b).
- Goal: preserve both the completion outcome and its Promise if iterator-result allocation or Promise-reaction scheduling reports OOM; do not advance the generator twice, reorder FIFO requests, or retain completed request records beyond successful settlement.
- This pass stops after static/specification review, code commit, and a focused test suite. Rust tooling is absent from the execution environment, so the tests have been added but **not executed**.

### Implemented invariants

1. `async_generator::complete` now publishes a recoverable completion phase into the existing three-element queue record before any fallible allocation. Four internal status numbers distinguish a pending yield, terminal return, rejection, and constructed iterator result. Writing the existing slots allocates no extra queue capacity.
2. `finish_completion` allocates the iterator-result object while the request remains queued, then stores that result in the same record to root it. It temporarily marks the generator as executing during the fallible Promise resolution (whose `then` lookup may run JS), restores its original state on both success and OOM, and removes the front queue record only after the Promise operation succeeds.
3. A subsequent `next`, `throw`, or `return` first retries any older staged completion. If the body was suspended it resumes the earliest queued request, and if done it drains remaining requests. Recovery happens before allocating the new call's Promise, avoiding an otherwise unrooted object during a possible GC.
4. The prior amortized-O(1) dequeue cursor is unchanged; no new production heap fields, per-request arrays, or unbounded caches were introduced. `set_state_raw` avoids redundant completed-frame clearing during Promise resolution. The heap's allocation-failure switch exists only under `cfg(test)`.
5. The external JS tests exercise a `then` getter which re-enters the generator via `next()` and `return()`. Internal unit tests exercise OOM during iterator-result construction, rejection reaction-job scheduling, completion from a prepared result, and FIFO draining after an OOM/retry.

### Specification readback

ECMA-262's `AsyncGeneratorCompleteStep` conceptually removes the head request before constructing the result and invoking the Promise capability. A real engine adds a fallible allocation boundary that abstract specification steps do not model. Holding the original request in a private staged record is **not directly observable by script**: while a user-defined `then` getter runs, the generator temporarily appears executing, and reentrant requests join the FIFO tail. Read together with `AsyncGeneratorYield`, `AsyncGeneratorDrainQueue`, and Promise resolution's thenable-job scheduling.

- [AsyncGeneratorCompleteStep, ECMA-262 § 27.9.3.5](https://tc39.es/ecma262/multipage/control-abstraction-objects.html#sec-asyncgeneratorcompletestep)
- [AsyncGeneratorYield, ECMA-262 § 27.9.3.8](https://tc39.es/ecma262/multipage/control-abstraction-objects.html#sec-asyncgeneratoryield)
- [AsyncGeneratorDrainQueue, ECMA-262 § 27.9.3.10](https://tc39.es/ecma262/multipage/control-abstraction-objects.html#sec-asyncgeneratordrainqueue)
- [Promise resolution, ECMA-262](https://tc39.es/ecma262/multipage/control-abstraction-objects.html#sec-promise-objects)

### Mandatory validation gates for next agent

1. From a full checked-out repository, run `cargo fmt --all -- --check`, `cargo test -p acro-ecma --lib async_generator::tests`, `cargo test -p acro-ecma --test async_generator_completion_atomicity`, `cargo test -p acro-ecma --test async_generator_backlog`, and `cargo test -p acro-ecma`. Investigate, fix, and commit failures one at a time.
2. Run repeated tests with small and large `heap_bytes` limits, explicitly invoke `collect_garbage()` after completion, and compare pre/post `heap_stats()` for retained arrays. Include a proxy/accessor `then` getter reentry case and an OOM during the second or later reaction job.
3. Inspect the Promise settlement implementation's post-enqueue property writes for all-or-nothing behavior; verify no scheduled job is duplicated on recoverable errors.
4. Benchmark at least 1,400 and 50,000 queued `next()` requests before/after this commit. Separate wall-time, peak managed heap, retained heap, and process RSS. Do not claim speedups without measurements.
5. Re-read the linked ECMA-262 steps against the final tested implementation and verify FIFO results, Promise state transitions, and reentrant `return()` behavior. Confirm current main integration and PR mergeability before merging.

### Remaining limitations and why work stopped

- This patch prevents loss of the request and its produced result. It cannot promise immediate settlement when the engine has no available memory; a later generator request is the retry trigger. The browser host does not yet proactively schedule retries after a fatal evaluation OOM.
- If a user-defined `then` getter performs external side effects and a later allocation fails, retrying Promise resolution can execute the getter again. Fully transactional recovery across arbitrary user JavaScript is not achievable with this limited patch; consider a separately reviewed Promise resolution-state design if recoverable OOM must guarantee exactly-once getter side effects.
- Rust toolchain, compaction/OOM runtime tests, and latency/memory measurements were unavailable or not run here. A subsequent agent should keep these gates explicit instead of treating static review as successful execution.

---


## PR #19 async-generator backlog complexity fix — 2026-11-07

### Branch and bounded target

- Existing PR [#19](https://github.com/acolium/acolium-dev/pull/19),
  branch `acro-ecma/engine-2026-11`; started at
  `e12beaa624c8fed5482e5210a957ce7ded2c015f`.
- Commit `a41728f70ce1f190f781f72d6c18826ee813a6e6`:
  `ecma: make async generator request draining linear and nonrecursive`.
- Goal: preserve FIFO `next/throw/return` semantics while removing
  quadratic queue shifts and native recursion from large backlogs
  accumulated during an awaited Promise. Invariants: O(1) front and
  usual dequeue, O(n) aggregate suffix moves, O(1) native drain stack,
  no new per-request allocation, unchanged 12-byte `Kind`, and no
  engine switch or production browser task changes.

### Before/after and actual proof

- Before: `async_generator::dequeue` moved O(n) unread requests
  per completion. A yielded value resumed the next request through
  `resume -> run` recursive calls (O(n) native depth).
- After: `Kind::AsyncGenerator` uses its spare payload word for a
  cursor; dequeuing clears consumed roots or reclaims the prefix in
  place after at least 1,024 and half the array. The yield drain is
  a native loop; the awaited-return path remains asynchronous.
  State changes preserve the cursor; DONE frame snapshot clearing
  from the prior pass remains unchanged.
- Independent 120,000-step JavaScript FIFO-model comparison passed:
  47,964 dequeues, 30,254 moved elements, no ordering mismatch,
  `moves <= dequeues`. **This is a model, not a Rust test.**
- Added `tests/async_generator_backlog.rs` with 1,400 pending
  `next()` completions and 1,300 requests drained through terminal
  completion. These fixtures are **unexecuted**.

### Requirements read-back and exact next actions

- ECMA-262 `AsyncGeneratorCompleteStep` consumes the oldest
  request, `AsyncGeneratorDrainQueue` preserves order and awaits
  queued returns. Our logical queue and the special return-resume
  path preserve these. WHATWG HTML still owns the Promise microtask
  checkpoint and the separate FinalizationRegistry cleanup tasks.
- Build and run `cargo fmt --check`,
  `cargo test -p acro-ecma --test async_generator_backlog`,
  all `acro-ecma` package tests, Test262 async-generator/Promise
  subsets and the pinned QuickJS oracle. Correct any compile or
  semantic failures in isolated commits before benchmark claims.
- Add targeted tests for mixed next/throw/return queues, rejection
  of awaited returns, GC across compaction, heap exhaustion, runtime
  cancellation during pending requests, and many independent
  generators. Compare matched RSS, engine live bytes, p95/p99
  checkpoint latency and throughput; require no conformance or
  fairness regression.
- OOM follow-up: `complete` currently dequeues before iterator
  result allocation and Promise resolution. Failure afterward may
  strand a pending Promise. Reordering dequeue naively can admit
  reentrant duplicate completion, so design/test failure-atomic
  settlement before modifying it.
- No `cargo`, `rustc` or `rustfmt` available in this executor.
  This source-only pass stopped at the planned verification boundary.
  No new PR, hosted CI, force push or production `acro-script`/E0
  integration was introduced.

## PR #19 production-bundle closure retention and terminal frames — 2026-11-07

### Repository, bounded goal and commits

- PR [#19](https://github.com/acolium/acolium-dev/pull/19);
  branch `acro-ecma/engine-2026-11`. Started from
  `fcb4f3ba7771ef2c5e075da9aad598dfb81aefa5`.
- Commit `55ed76eead844385769f95bb3898906380cc8e61`:
  `ecma: avoid retaining outer lexical environments in capture-free closures`.
  Adds a per-compiled-function flag, marks transitive outer-environment
  references during static resolution, omits the creator's environment
  pointer only for functions proven not to need it, and adds
  `tests/closure_environment_retention.rs`.
- Commit `b10aedfef8406430442a14528b6dfb718e036ab7`:
  `ecma: release completed generator frame snapshots`.
  Truncates private saved register/callee/environment arrays on the
  permanent DONE state for generator, async coroutine and async generator;
  adds `tests/generator_frame_retention.rs`.
- This documentation commit records the user-script evidence and read-back.
  Neither attached JavaScript bundle is copied into the repository.

### Bundle analysis and before/after

The attached Kevlar bundle (~9.7 MB) and `base.js` (~2.7 MB) include
approximately 20,205 textual arrow tokens, 16,536 `function(` occurrences,
721 `.then(` continuations, 209 `setTimeout(` occurrences and 736
`addEventListener(` occurrences **in aggregate**. This is substring
frequency, **not** parsed AST or measured runtime execution. Specific
patterns observed include debounced closures carrying `arguments`,
nested subscription/Promise handlers, event-removal/disposal, abort
callbacks, generators and registry-triggered native-resource cleanup.

- Before: each `Instr::Closure` stored the current frame environment,
  regardless of whether the child (or descendants) accessed an outer
  binding. A retained, noncapturing callback could therefore pin objects
  held only by defunct sibling closures. After: the compiler marks
  transitive outer references; only needing closures retain that pointer.
- Before: the generator's saved-frame array remained rooted on a
  reachable iterator even after its permanent DONE state. After:
  `truncate_elements(record, 0)` leaves no traced registers, env or
  callee. Suspended records and async request queues are unchanged.
- Complexity: no new per-closure allocation, `Instr` still 8 bytes,
  `Kind` still 12 bytes, only a per-`Code` flag and a closure-creation
  condition. Frame truncation O(1); compiler propagation adds O(scope
  depth) work on outer binding resolutions, not a new asymptotic class.

### Static verification and unresolved gates

- Reviewed source branch, compiler's per-name capture analysis and
  `resolve`/scope levels, inner-to-outer parent-env propagation,
  closure construction, GC environment tracing, all three kinds of
  terminal generator transition and private record ownership.
- Reconciled the implementation against the attached code patterns
  and the previous ECMA-262 / WHATWG ownership requirements.
- Rust build/tests, `cargo fmt`, Test262, differential oracle, GC/OOM
  injection, end-to-end timer/event loop, throughput and RSS/p99 latency
  **not executed**: this executor does not have `cargo`, `rustc`
  or `rustfmt`. Tests added are regression specifications, not results.
- Potential remaining retention: a *live capturing* closure still
  retains the scope environment's other captured slots. Per-binding
  projection needs a proven shared-cell/TDZ/`with`/mutation design.
- E0 still must schedule/de-duplicate FinalizationRegistry tasks in
  the HTML JavaScript-engine task source, apply realm/generation
  cancellation, report exceptions, and clear WeakRef kept roots only
  after the full checkpoint. Production `acro-script` uses QuickJS-NG.

### Exact next continuous task and reason for stopping

1. Run `cargo fmt --check`, then
   `cargo test -p acro-ecma --test closure_environment_retention`,
   `cargo test -p acro-ecma --test generator_frame_retention`,
   `cargo test -p acro-ecma --test promise_retention`, and the
   complete crate suite. Fix any build/test failures in small commits.
2. Extend fixtures to direct/indirect eval, nested `with`, arrow
   `this`/arguments/super/private names, default/rest params,
   for-let clones, self-referential closures, exception unwinding,
   return/throw before first generator yield, async-await races,
   OOM during generator completion and GC inside callbacks.
3. Compare baseline/head on matched allocations and closure creation
   throughput, live-heap/RSS after finished iterators and pending
   callbacks, GC p50/p95/p99 and event-loop timer fairness. Reject
   a change if correctness or aggregate performance regresses.
4. Integrate E0 only with a dedicated, reviewed contract; do not
   couple the staged engine to production `acro-script` yet.

Stopped at the source-only proof boundary because the Rust toolchain is
unavailable and the user plans to test/review later. No new PR, hosted CI,
force-push, or production engine switch was performed.

## PR #19 additional OOM rollback and nested-env memory audit — 2026-11-07

- Additional source commit
  `5bc7724669a2b644a7318d1d2b872ce5d4272502`:
  `ecma: roll back partial Promise reactions after allocation failure`.
  In `perform_then`, a failed second reaction insertion now truncates the
  first private reaction array to its previous length. In `settle_promise`,
  failure to enqueue any selected job truncates the newly queued job suffix
  and leaves the original pending reaction lists intact.
- Static proof: all rollback operations reduce the private array's
  `elem_len` in place; the collector only traces elements below that bound.
  Successful reaction registration costs the same number of job allocations;
  a settled Promise only performs one extra O(1) queue-length lookup.
- Unverified: compile, Rust fault-injection, OOM in subsequent Promise private
  property updates, interruption/reentrancy, GC under actively running nested
  closures, and real memory/latency benchmark results.
- Additional retention risk identified: a live `Kind::Closure` roots an
  entire `Kind::Env` parent chain and the slots therein. Some unrelated
  objects in the same lexical environment can remain retained by an
  *intentionally live* closure. Capture-projection is possible only with
  compiler/dataflow proof that preserves direct eval, mutable shared
  bindings, block scoping, TDZ, generators and subsequent executions.
  **Do not** delete or null captured slots on callback completion.
- Next exact actions: run `cargo fmt --check`, `cargo test -p acro-ecma`,
  injected OOM tests for both rollback branches, long-chain heap profiling,
  and future E0 browser task/realm integration tests before changing any
  production runtime ownership semantics.
- The user plans to test/review later; this handover stops because the
  current environment lacks the Rust toolchain. Keep PR #19 open; no new PR,
  hosted CI or engine switch was introduced.

## PR #19 deferred closures, Promise roots and E0 task contract — 2026-11-07

### Branch, bounded target and invariants

- Existing PR [#19](https://github.com/acolium/acolium-dev/pull/19);
  branch `acro-ecma/engine-2026-11`, based on previous head
  `e76b57cbb41c4a6794bc0333294576efed413c42`.
- Commit `d8b959ef85e1ead0cad01422521eb97320b75990`:
  `ecma: release settled Promise handlers and consumed microtask roots`.
- Goal: retain only *currently reachable* nested-closure captures across
  settled Promises and long-lived microtask queues; preserve pending and active
  callback roots, error behavior, linear-amortized queue maintenance, and the
  HTML checkpoint boundary. Do **not** wire the staged engine into production.
- Invariants: both Promise reaction lists cleared at settlement; selected
  callbacks owned by queued jobs until execution completes; no recursive
  checkpoint drains; active job and `WeakRef` kept objects live through the
  entire checkpoint; no JavaScript executes from garbage collection.

### Changes and source-level review

1. `promise.rs`: settlement clears *both* reaction lists, avoiding permanent
   retention of the losing handlers, derived capabilities, and nested lexical
   environments while the settled Promise stays globally reachable.
2. `promise.rs`: consumed jobs are set to `undefined` after callback return,
   including error paths. Pending slots are untouched; current job stays
   strongly rooted during callback/GC. Suppress reentrant `run_jobs` to avoid
   the executing job's root being removed by a nested drain.
3. `heap.rs` and `vm.rs`: add a private, nonallocating element-prefix shift
   and a checkpoint-active flag. Shift only after >=1,024 consumed jobs and at
   least half the queue, providing amortized O(total jobs) suffix-copy work.
   No new per-closure allocation or permanent per-target reference table.
4. `lib.rs`: nested calls during an active job drain cannot prematurely
   clear agent kept-alive roots.
5. `tests/promise_retention.rs`: add both fulfil/reject losing-closure
   weak-GC tests and a 3,000-job nested closure chain checking queue-order
   and rebasing behavior. **Added but not executed**.
6. `docs/architecture/08-acro-ecma-weak-gc.md`: read back the closure
   ownership boundaries and future browser E0 task scheduling contract.

### Before/after, proof actually performed

- Before: `settle_promise` cleared only the selected reaction array.
  A globally reachable settled Promise therefore held the losing callback
  indefinitely. After: both are cleared after selected jobs are enqueued.
- Before: `run_jobs` retained every executed job array element until *all*
  jobs drained. Replenishing chains could grow the queue with all historical
  jobs. After: each completed slot is cleared; private suffix rebasing has an
  O(jobs) amortized move bound.
- Before: a recursively invoked job drain could invalidate a still-running
  callback's ownership. After: nested drains defer to the outer checkpoint.
- Static review only: code paths for current queued jobs, Promise error
  propagation, heap-element bounds, and host timer callback ownership were
  inspected. Verified the production QuickJS-NG timer registry removes
  completed/canceled one-shot entries. This **does not** prove behavior under
  compacting GC or embedding re-entry.

### Tests not performed / exact next bounded task

- This executor lacks `cargo`, `rustc`, `rustfmt` and an authenticated
  local git checkout. Do not claim a successful Rust build, Test262 run,
  conformance, OOM/fault injection, browser integration or performance result.
- First, execute:
  `cargo fmt --check`,
  `cargo test -p acro-ecma --test promise_retention`, the prior
  `weak_gc` suite and full package tests. Fix compile/test issues in
  small commits without regressing other engine semantics.
- Then add adversarial stress for GC during active closures, job errors,
  interrupted drains, OOM while enqueueing settlement reactions, long
  self-replenishing microtasks, reentrant host callbacks, timer cancellation
  and once-listener removal. Measure memory/RSS and latency before/after.
- For E0: define host callbacks for finalization pending-work notification,
  realm/generation identity, task coalescing and cancellation, exception
  reporting and fair bounded batches. Keep **cleanup tasks separate from
  Promise microtasks**, clear agent kept-alive roots after the real HTML
  checkpoint, and prevent a stale navigation generation dispatch.
- The staged engine still has no production `acro-script` dependency.
  No new PR was created, no CI workflow was added, and no switch to
  `acro-ecma` is authorized. The task stops at the source/verification
  boundary because the local Rust toolchain is unavailable.

## PR #19 provisional weak-GC engine implementation — 2026-11-07

### Repository state

- Existing PR: [#19](https://github.com/acolium/acolium-dev/pull/19), branch
  `acro-ecma/engine-2026-11`; base `main` was
  `9dd69a874fc3eba6467f7e9a152b5f43f9ce5d52` when inspected.
- The branch previously merged main with a two-parent commit to resolve
  manifest/vendor conflicts. That operation was not a linear rebase; do not
  force-push it away or drop main's `acro-script` and QuickJS-NG fixes.
- Source was modified through authenticated GitHub Git-data commits because
  the current executor has **no Rust compiler, Cargo, rustfmt or authenticated
  Git checkout**. The user explicitly requested source implementation now and
  deferred compilation/tests and review until a later local pass.

### Bounded target and changes

Target: implement GC-native object weak edges, ephemeron fixed-point marking,
kept-alive roots, selectively traced registry cells, deferred cleanup entrypoints
and bounded weak-collection entry reuse without switching the production engine.

Commits created in this implementation pass:

1. `89710ee2a0b30b8ac907c6c8252ed699d6131507` —
   `ecma: implement weak-edge tracing and deferred finalization hooks`.
   - `heap.rs`: compact `Kind::WeakRef`/`FinalizationRegistry`, private weak
     backing-array kinds, GC-temporary pending-by-key ephemerons, weak clearing
     and forwarding during the no-allocation compacting commit, pending-registry
     inspection and heap-level reachability/fault-injection tests.
   - `vm.rs`: agent-level kept-object roots and deduplication; forward/rekey
     the lookup after compaction; cap the root count and trim very large
     checkpoint buffers; root an in-progress cleanup registry and held value.
   - `weak_refs.rs`: real weak targets, strong callback, weak registry target/
     unregister token, and eligible-held-value extraction for host cleanup.
   - `collections.rs`: tag weak backing arrays, implement ephemeron/weakset
     policies and rehash-time compacting of GC-cleared tombstones.
   - `lib.rs`: clear kept roots after the Promise drain, drain microtasks also
     after catchable script throws, and expose explicit host-only finalization
     task polling/batched execution (maximum 64 callbacks per call).
   - `tests/weak_gc.rs`: integration tests for the above contracts.
2. `0a053477454abb7e49fab3d74816a8d0e6486b92` —
   `docs: reconcile weak-GC design against provisional implementation`.
   Updated `docs/architecture/08-acro-ecma-weak-gc.md` with a requirement-by-
   requirement read-back after editing source, including incomplete areas.
3. This documentation-only handover commit records the work and blockers.

### Verification actually performed

- Re-read the supplied 366-line architecture requirements and the ECMA-262 /
  WHATWG HTML weak-processing and scheduling contracts after implementing.
- Inspected complete source diffs, including all weak edge mark/forward cases,
  VM roots, cleanup callback ownership, collection indexing and error paths.
- Independently executed `python3 scripts/weak_gc_reference_model.py`:
  **11/11 passed** (object-graph oracle only; not a Rust engine test).
- Executed `git diff --no-index --check` for all five modified Rust source
  files: no whitespace diagnostics (exit status 1 because files differ).
- Verified the submitted GitHub Git tree against the expected six paths only;
  read back all five modified source blobs and matched their contents exactly.
  No new hosted CI, production engine switch, runtime dependency, unsafe code
  or separate PR was introduced.

### Verification not performed / current risks

- **No Rust compilation, rustfmt, Clippy, engine tests, Test262, stress/fault
  injection execution, allocator/RSS or pause/throughput profiling** in this
  environment. The user explicitly authorized deferring these checks; do **not**
  interpret this source commit as a passing build or conformance result.
- The explicit cleanup task entrypoint is not automatically connected to the
  browser's HTML event loop (E0). A future host must schedule/deduplicate tasks
  separately from Promise microtasks, set the relevant realm and report errors.
  `Runtime::has_pending_finalization_cleanup` scans heap objects; calling it
  every event-loop tick or processing many tiny cleanup tasks can be costly.
- Dynamic symbol liveness/atom collection is **not implemented**; symbol-keyed
  values can remain conservatively retained. The engine currently has one
  realm, so cross-realm `FinalizationRegistry` behavior is unverified.
- VM kept-object dedup uses an extra `HashSet<Value>` outside heap byte
  accounting. Root count is bounded by `max_stack_values`, and unusually large
  capacities are trimmed at checkpoints, but peak memory must be measured.
- WeakMap/WeakSet tombstones are compacted at a later rehash, not immediately
  on every GC. The `LIVE` count can be stale until that compaction. Test
  high-churn storage growth and lookup correctness across multiple collections.
- Run fail-scratch tests through every reserve point, especially the new
  pending-by-key scratch and callback/held rooting. Ensure no stale handle
  after a skipped collection, and no uncatchable failure swallowed by cleanup.
- `Runtime::eval` now drains Promise jobs after a catchable script throw to
  preserve the full checkpoint; verify thrown-error precedence and the existing
  Promise suite against the pinned oracle.

### Before/after observation and design read-back

Before: WeakRef and registry targets were ordinary strong properties/array
elements; the callback was discarded; WeakMap/WeakSet entries traced strongly.
After (source-level only): object weak edges are deliberately skipped during
mark, resolved against the completed bitmap and forwarded or cleared in the
transactional commit. WeakMap uses a transient pending-key worklist, and
FinalizationRegistry has strongly retained callbacks/held values with explicit
later-task execution. Remaining contract gaps are listed above and in
`docs/architecture/08-acro-ecma-weak-gc.md`.

### Next bounded target and exact first actions

1. Obtain a checked-out PR #19 branch on a Rust 1.87+ executor; re-fetch main
   and branch heads. Run `cargo fmt -p acro-ecma -- --check`, `cargo check -p
   acro-ecma`, `cargo clippy -p acro-ecma --all-targets -- -D warnings`.
   Resolve any compilation/format issues introduced by `89710ee` *before*
   making another behavior change.
2. Run `cargo test -p acro-ecma --test weak_gc` and focused `heap.rs` GC tests;
   test fault-injection and object-size/heap-accounting assertions. Correct all
   unexpected behavior; add a transitive-symbol and registry mutation test.
3. Run `cargo test -p acro-ecma` and the pinned six-subset Test262 gate; compare
   WeakRef, FinalizationRegistry, WeakMap, WeakSet, Promise and Map/Set subset
   results against the previous branch/oracle. Verify error precedence on
   thrown scripts and interrupted Promise jobs.
4. Integrate E0 browser cleanup-task scheduling, deduplicate pending tasks,
   preserve realm identity, report exceptions and bound queue capacity with
   fallible reservations; write deterministic task/microtask ordering tests.
5. Implement liveness of eligible symbols without retaining all dynamic atoms,
   then profile ephemeron O(W) processing, peak scratch, WeakMap churn,
   kept-root allocation, long-session RSS and GC pause p50/p95/p99 against
   a matched pre-change baseline. Optimize only with evidence.

### Why this session stopped / invariants

- Stopped at the requested source-implementation milestone because local Rust
  execution/profiling is unavailable and the user will test/review subsequently.
- Preserve the compact object/Kind size asserts, panic/unsafe prohibition,
  failure atomicity, no JS in GC, exact handle forwarding, bounded work,
  production QuickJS-NG integration and existing `acro-script` behavior.
- PR #19 is the only authorized PR; do not create another, force-push shared
  history or enable hosted CI without explicit human instruction.

---

## PR #19 weak-GC implementation proof blocker — 2026-11-07

### Repository state and bounded target

- Existing PR: [#19](https://github.com/acolium/acolium-dev/pull/19), branch
  `acro-ecma/engine-2026-11`, merged forward with main on the preceding session
  (not a history-rewriting rebase). PR base remained
  `9dd69a874fc3eba6467f7e9a152b5f43f9ce5d52` on inspection.
- This session's target was production-equivalent weak semantics for `WeakRef`,
  `FinalizationRegistry`, `WeakMap` and `WeakSet` in the staging engine, while
  preserving GC compaction/forwarding, abort-safe OOM and host-task ordering.
- Explicit stop condition from `AGENTS.md`/master plan: if behavior-changing GC
  code cannot be compiled and tested, only make Level-C-proven scaffolding and
  record the exact blocker. Do not turn this into an unverified GC rewrite.

### Completed and commits

1. `b0957ca02d82c920b29b9584c165881ff1705098` —
   `ecma: add deterministic weak-gc reachability reference model`.
   Added `scripts/weak_gc_reference_model.py`, an independently executable,
   object-only graph oracle for strong edges, weak handles/tokens, registry held
   values, weak maps/sets, ephemeron activation and compacting forwarding.
2. `16cb1b7e5ac569e44301e29fc9a04dca355162b1` —
   `docs: specify weak-reference GC integration and acceptance gates`.
   Added `docs/architecture/08-acro-ecma-weak-gc.md` with representation,
   marking/worklist/transactional commit, VM checkpoints, host tasks, symbol
   limitations and deterministic/benchmark gates.
3. `cef2b70f6eeeaebc260f82115388d88e4c265178` —
   `ecma: avoid needless object-universe allocation in GC oracle`.
   Removed an unnecessary per-collection set of all referenced object IDs from
   the model; expected semantics are unchanged, scratch use is lower.
4. The handover commit that adds this section is documentation-only and must
   not be mistaken for GC implementation.

### Verification actually performed

- Read the user-supplied 366-line WeakRef/FinalizationRegistry architecture
  requirements, `AGENTS.md`, master agent plan, current handover and engine,
  testing and performance documents.
- Re-read ECMA-262 2026 memory/weak processing and WHATWG HTML host scheduling.
- Inspected current `weak_refs.rs`, `collections.rs`, GC mark/forwarding in
  `heap.rs`, `VmRoots` in `vm.rs` and `Runtime::eval` checkpoint behavior.
- Ran `python3 scripts/weak_gc_reference_model.py` **11/11 passing**, both
  before and after the oracle scratch reduction (0.031s/0.013s on this host).
  The model covers dead/live weak targets, common-target clearing, moving-handle
  forwarding, kept roots before/after checkpoint, registry callback/held/token,
  held-to-target indirect retention, weakset, weakmap back-reference cycles,
  late/transitive ephemerons and 10,000-entry linear scan count.
- Fetched the pushed source and contract back from GitHub and checked their
  contents and byte lengths. The PR head was initially `4256a657`; it was
  advanced by the three commits above. No compiled engine behavior changed.

### Verification not performed / blocker

- This workspace has **no `rustc`, `cargo`, `rustup` or `rustfmt`**, and no
  checked-out Git repository; `gh` exists but an authenticated Git CLI checkout
  was not available. The GitHub connector can read files and push file commits,
  but cannot locally compile, run unit tests, or profile `acro-ecma`.
- Accordingly **not run**: Rust typechecking, formatting, Clippy, engine unit
  and GC tests, Test262, failure-injection, heap accounting, allocator/RSS,
  throughput, GC latency or cross-VM event-loop tests. Hosted CI is prohibited.
- The reference model is **not** the runtime collector. WeakRef targets,
  registry targets/tokens and WeakMap/WeakSet entries still trace **strongly**
  in production engine code, and finalization jobs still do not run.

### Second requirements pass after implementation of the scaffold

| Requirement in supplied design | Model / specification | Actual engine |
|---|---|---|
| Weak target and shared atomic clearing | Covered in oracle | **Unimplemented** |
| Kept-alive roots through microtask checkpoint | Root-set behavior modeled; host boundary specified | **Unimplemented** |
| Registry target/token weak, held/callback strong | Graph model covered; realm/task contract specified | **Unimplemented** |
| WeakMap ephemeron fixpoint, weakset membership | Indexed worklist model covered, including cycles | **Unimplemented** |
| Moving-handle forwarding and no ABA | Object-forwarding model covered | **Unimplemented** |
| Fallible scratch, atomic commit, cleanup task queue | Algorithm and tests specified | **Unimplemented** |
| Eligible symbols and memory reclaim | Limitation explicitly recorded | **Unimplemented** |
| O(W) work and bounded RSS/p99 | Model's 10,000-entry scan count checked | **Unmeasured/unimplemented** |

**Read-back conclusion:** the scaffold conforms to its stated object-graph
model and the supplied design at that level, but the requested JavaScript
engine implementation is **not complete** and must not be represented as such.

### Next bounded target and exact first actions

1. Provide a writable, authenticated checkout **with Rust 1.87+ and cargo**;
   re-check PR/head/main and run `cargo test -p acro-ecma` as the unchanged
   baseline. Do not use hosted CI or create a new PR.
2. Use `docs/architecture/08-acro-ecma-weak-gc.md` and the oracle as acceptance
   references. First implement GC-recognizable weak/ephemeron storage and
   deterministic heap-level mark/forward tests, preserving the 48-byte `Object`
   and 12-byte `Kind` limits. Keep the first implementation change small and
   green before continuing to built-ins.
3. Add VM agent kept objects and explicit microtask checkpoint; test constructor,
   deref and repeated-GC identity before/after checkpoint. Ensure native GC
   inhibition and OOM do not bypass roots.
4. Add registry callback/realm, selectively traced cells and post-GC cleanup
   request queue. Then integrate actual browser host task scheduling; do not
   invoke JS in GC or Promise microtasks.
5. Add WeakMap ephemeron activation with transient pending-by-key scratch, dead
   entry reclamation/bucket rebuilding, WeakSet clearing, and eligible-symbol
   liveness. Check key/value cycles and memory churn.
6. Run Test262, interrupt/OOM injection, before/after allocator/RSS, GC pause
   and throughput workloads; reconcile each result with the acceptance contract.
   Keep `acro-script` on QuickJS-NG until E0/E9 gates are met.

### Invariants / constraints

- No engine `unsafe`, no runtime dependencies, no silent behavior deviation,
  unbounded GC scratch/queue, partial forwarding, or GC-time JavaScript.
- Preserve main's `acro-script` and newer vendor fixes, and both workspace
  crates. The PR #19 conflict resolution remains a two-parent merge, not a
  linear rebase; no force push was attempted.
- No new PR or hosted CI without new human authorization. No claim of measured
  memory/performance improvement without engine benchmarks.

---

## PR #19 conflict resolution onto main — 2026-11-07

- **Resolution method:** integrated `main` at `9dd69a874fc3eba6467f7e9a152b5f43f9ce5d52` into the existing PR #19 branch as a **two-parent merge commit**, retaining the original 349 PR commits and author identities. This is deliberately **not** a history-rewriting rebase; an authenticated Git CLI was unavailable.
- Compared all file blobs and modes in the exact three-way trees (`774aab3` common ancestor, `9dd69a8` main, `0faad75` PR tip). The automatic source merge preserved the current main tree except for 58 PR-only source/documentation files and three resolved manifest/handover files. Four simultaneously added vendor files were resolved in favor of main, keeping the newer QuickJS-NG `Array.fromAsync` iterator-close behavior, its generated bytecode, the relevant `quickjs.c` patch and the patch record.
- Conflict resolution: `Cargo.toml` retains both `crates/acro-script` and `crates/acro-ecma`; `Cargo.lock` retains all main package stanzas and adds only `acro-ecma` with its existing `rquickjs` dev dependency; the agent handover retains main's latest PR #20 guidance and this PR #19 audit.
- **Verification actually performed:** path-by-path SHA/mode three-way comparison, package-stanza equivalence checks for all main lock packages, and post-commit tree/status verification when available. The previously pushed typed-array sort changes are preserved unchanged; the production `acro-script` source remains byte-for-byte from main.
- **Not verified:** Rust compilation, tests, format, Clippy, Test262, vendor-generated-bytecode reproduction, native platform checks or performance/RSS measurement. They require a Rust-equipped executor. No production engine switch, new PR or hosted CI was performed.
- **Next bounded target:** run `cargo fmt -p acro-ecma -- --check`, `cargo test -p acro-ecma`, `cargo clippy -p acro-ecma --all-targets -- -D warnings`, and focused `acro-script` vendor regressions. Confirm `cargo metadata --locked` and the six-subset Test262 oracle gate. Re-measure benchmarks and refresh the oracle evidence if QuickJS-NG vendor patches affect the baseline. If a strictly linear rebased commit history is still desired, perform a true rebase in an authenticated Git checkout with explicit conflict tests and a force-with-lease push.
- **Invariants:** preserve current main browser/script behavior, all original PR commits, no E9 switch, no extra PR, no hosted CI, and no source-reference violations.

---


## PR #19 staged ECMAScript engine audit and pending rebase — 2026-11-07

### Target and state

- Task: rebase open [PR #19](https://github.com/acolium/acolium-dev/pull/19), branch `acro-ecma/engine-2026-11`, onto latest `main`, resolve conflicts, then review correctness, robustness, runtime cost and memory retention.
- Observed `main` at `9dd69a874fc3eba6467f7e9a152b5f43f9ce5d52`; PR #19 branch advanced from `d43645e0fe2559d1e697d49024c6570bf003f34a` to `7aba3afe9a71f122be22d47737be4556099199b4` during the audit. Re-fetch both tips immediately before rebasing.
- Scope of completed code changes: `crates/acro-ecma/src/typed_array_methods.rs` only. The engine remains disconnected from the production `acro-script` runtime. Do not change the engine switching gate, vendor ownership, PR target, or hosted-CI prohibition.

### Commits created and before/after evidence

1. `44f5ea61b4bd7138fede440b3d083fa32e6e8c23` — `ecma: sort typed-array values without duplicate vectors`. The default branch previously allocated a `Vec<(Value, Value)>`, sorted it using the first identical member, and collected another `Vec<Value>`. Now sorts the original owned `Vec<Value>` with the identical comparator and stable sort. The two redundant full-length vectors are removed from this path without changing comparison ordering.
2. `7aba3afe9a71f122be22d47737be4556099199b4` — `ecma: reuse fallible scratch buffer for comparator sort`. The callback branch previously allocated a new `Vec<Value>` of full length at every merge width. It now reserves one scratch buffer with `try_reserve_exact`, uses `clear` and `swap` across passes, and maps reservation failure to the existing `Exn::OutOfMemory`. Comparator order, stable tie behavior, and O(N log N) comparison count are unchanged; full-buffer allocations decline from O(log N) to one.

- Verified source SHA and exact GitHub commit patches after each push. A stand-alone JavaScript order model checked 1,025 input lengths for default numeric ordering including NaN and signed zeros. A second stand-alone model checked 2,056 randomized comparator-sort cases and exact comparison-call sequences; all matched. These are **algorithmic models only**, not Rust execution, allocation profiling, or Test262.
- No local `cargo`, `rustc`, `rustfmt` or authenticated Git CLI checkout was available. **Unrun**: compilation, focused Rust unit tests, six-subset Test262 oracle regression, full built-in comparisons, Clippy, format, fuzzing, RSS and latency measurements. Do not claim measured speedup or runtime green.

### Source review and blockers

- `regexp.rs` now charges matcher/backtracking work and reports `TooComplex` as an error rather than a false negative; `tests/interrupts.rs` contains matching budget regressions. Earlier catastrophic-backtracking availability concern is substantially addressed, pending execution. Character-class scans do not charge their per-item work separately; adversarial pattern/class size and deadline latency need focused profiling before production readiness claims.
- `weak_refs.rs` still holds WeakRef and FinalizationRegistry targets strongly, and does not schedule cleanup callbacks. This is an intentionally incomplete retention/semantics contract, not an acceptable production substitute.
- PR evidence still documents major Test262 language and module gaps, missing switching benchmarks, and unmeasured peak heap/RSS. No E9 production engine switch is authorized.
- Rebase is **not completed**. `main` contains a 1,669-commit merged development branch since the PR fork point. Its `Cargo.toml` includes `crates/acro-script`, absent from PR #19's older workspace manifest; its `Cargo.lock` contains 28 packages absent from the PR snapshot, while the PR adds `acro-ecma` and has a differing `yoke` version. Resolving by copying the old PR tree would delete newer browser work.
- This environment can read/write GitHub through the connector, but the Git CLI is unauthenticated and cannot fetch the private history. The connector does not provide a history-preserving author-aware rebase operation. **Do not squash 348+ PR commits or synthesize a merge commit and call it a rebase.** A genuine history-preserving rebase requires an authenticated Git checkout, then reviewed conflict resolutions and a lease-checked push.

### Next bounded target, invariants, and stop reason

1. In an authenticated, Rust-equipped checkout, fetch current `main` and PR #19 tip; make a recoverable ref/backup of the old PR tip. Run a genuine `git rebase main`, preserving all non-conflicting commit author metadata. Resolve `Cargo.toml` with both `acro-script` and `acro-ecma`, and regenerate/validate `Cargo.lock` against current workspace packages. Carry forward newer `AGENTS.md`, master/handover, and unrelated browser changes.
2. Run `cargo fmt -p acro-ecma -- --check`, `cargo test -p acro-ecma`, `cargo clippy -p acro-ecma --all-targets -- -D warnings`; run the pinned six-subset oracle gate and targeted sort/RegExp/WeakRef tests. Correct any failures in focused commits, then compare `main...branch` diff and perform a force-with-lease push only after checking remote tip and completing validation.
3. Benchmark default and custom comparator typed-array sorts on varied sizes, including exceptions, inconsistent comparators, NaN, signed zeros and BigInt elements. Measure allocations, peak RSS, and throughput against the pre-change commit. Continue the full conformance and production-switch blockers separately.
4. Keep the PR staged and unused by shipped code, do not create a new PR or hosted CI, and update this handover again at the next stop.

**Why stopped:** source-level optimizations were committed and verified by exact diff; a safe true rebase and Rust execution are blocked by missing Git CLI authentication and Rust toolchain, rather than by a design choice. No lossy ref rewrite was performed.

---


## Page worker test race fixes — 2026-12-31

### State, target, and scope

- Branch `claude/dazzling-ritchie-35vur2`, based on `main` at `9dd69a8`. Open [PR #21](https://github.com/acolium/acolium-dev/pull/21) into `main`, created at the user's request; do not merge it or create another without explicit human instruction. PR #20, described as open in the older sections below, has merged. Do not add hosted CI.
- Target: remove the flaky `Contended` failure of `snapshot_only_wakeup_does_not_signal_capacity_retry` and the same assumption in neighbouring tests; then, at the user's request, the shutdown race in the form-submission test. Test code only, in `crates/acro-browser/src/page_worker.rs`; `PageWorker::submit` is unchanged.

### Commits created

- `ed4133f8f204e522cd9bf55ceeb2c5cc0c9b0918` — `browser: tolerate transient contention in page worker tests`. Uses the existing 5-second bounded retry helpers in the target test, `worker_publishes_form_submission_with_task_and_generation_bound_nodes`, and two later submissions in `snapshot_wakeups_coalesce_until_the_latest_snapshot_is_taken`. The remaining bare submissions run while the worker is parked in its callback, return before taking the lock, follow worker exit, have their own retry loop, or test contention itself.
- `d859437dd6fdbeab81a6d38357b719df42f92cc7` — `browser: wait for task completion in form submission worker test`. The worker publishes a form submission before the task's checkpoint completes, so an immediate shutdown could report `discarded_active_task: true`. The test now requests the task's dispatch result and waits for it too; the worker publishes that after its last point where shutdown can discard the task.
- `9cc8b7cdb49f056e5365c6be8769a64962adb3e6` — `browser: test that form submissions alone wake the page owner`. Review follow-up: the dispatch-result wake added by the previous commit could hide a missing form-submission wake.
- `400bb338ae354c3bb453c2ad7a8e07bf0504f290` — `browser: synchronize snapshot-only wakeup test with capacity recovery`. Review follow-up: replaces a 50 ms negative wait with a signal from the second task's dispatch, which follows any capacity wake.

### Verification actually performed (Linux, 4 cores)

- With a temporary 20 ms lock hold per worker-loop iteration (not committed): exactly those three tests failed before the change; all 31 `page_worker` tests passed after it.
- With that hold and `capacity: true` temporarily set for `spawn_with_snapshot_wakeup`, the target test failed at its no-wakeup assertion, as it should.
- Target test: 500/500 passes with 8 busy loops plus parallel test processes. `cargo test -p acro-browser`: passed. `rustfmt --check` on the changed file: passed.
- Form-submission test: with a temporary 20 ms delay at checkpoint completion (not committed) it failed before the second commit and passed after. Under 8 busy loops, the `page_worker` module failed 16 of 100 runs before that commit, all in this test, and 0 of 210 after; the test alone passed 300/300. `cargo test -p acro-browser` passed again.
- Review follow-ups, using temporary mutations (not committed): with the form-submission notification removed, all 31 earlier `page_worker` tests passed and the new test failed. With capacity wakes enabled for snapshot-only workers and delayed by 100 ms, the earlier snapshot-only test passed and the revised one failed. That delay also makes `worker_retains_select_when_ingress_is_full` fail with or without the follow-ups. Under 8 busy loops, each of the two tests passed 300/300 and the module passed 200/200. `cargo test -p acro-browser` passed.

### Verification not performed / risks

- `scripts/check-local.sh` was not run as a whole. With cargo 1.100.1, `cargo fmt --all -- --check` reports existing differences in `acro-gpu-wgpu`, `acro-platform-macos` and `acro-text`, and Clippy with `-D warnings` stops at the deprecated `fetch_update` in `acro-image/src/lib.rs:67`, before reaching `acro-browser`. No macOS checks ran.

### Stop reason and next bounded target

The assigned targets are complete and no `page_worker` flake is known to remain. Next: clear the existing formatting and Clippy failures listed above in separate commits, so `scripts/check-local.sh` can run in full. Preserve the nonblocking `submit` contract and the snapshot-only wake policy.

---

## Additional PR #20 correctness/performance review — 2026-11-07

### State, target, and scope

- Open PR #20 on `codex/product-readiness-css-js-2026-10-23`, base `main`; source head for this review `db0c9368ef72df00844ef25b897be7f20096458a`. Do not merge, force-push, create another PR, or add hosted CI.
- Target: independent source-level passes on the previous font-fallback, terminal-line and radio corrections for correctness, robustness, allocation and worst-case CPU behavior. Scope: source checks in `acro-gpu-wgpu`, `acro-text`, `acro-dom`; one bounded font-copy reduction; this handover.
- Invariants: repeated font coverage failures must not permanently exclude a face that can support different text; 512 unique inspected face IDs, 8 selected fallback faces, and 32 MiB retained fallback-font bytes stay bounded; existing glyph/run ordering and UTF-8 source ranges unchanged; DOM radio order and checkedness unchanged.

### Commit created

- `db0c9368ef72df00844ef25b897be7f20096458a` — `gpu: probe rejected fallback faces without font data copies`. On **previously rejected** font candidates only, call `fontdb::Database::with_face_data` with the pinned `ab_glyph::FontRef::try_from_slice_and_index` to determine whether the new text still contains a glyph absent from that face. A negative result updates its one-character witness and continues before `load_face_by_id` (which calls `data.to_vec()`). A positive result still uses the unchanged owned face load and final coverage check. Newly discovered faces follow the original path, and no new retained cache/heap buffer or dependency is added. A generic `Font`-trait coverage helper is shared by borrowed and owned probes; added `borrowed_coverage_probe_matches_owned_face_glyph_coverage` using the same installed primary face. The exact GitHub diff contains only `crates/acro-gpu-wgpu/src/font.rs`.

### Proof actually performed and limitations

- Verified the PR head and fetched current source and exact commit diff; reviewed cache limit guards, `trim_memory`, fallback output ownership, main text line planning and detached radio paths. Checked the pinned `ab_glyph 0.2.32` API source on docs.rs: `FontRef` borrows a byte slice and implements `Font`; `try_from_slice_and_index` accepts the same collection face index as `FontVec`. The existing `fontdb::with_face_data` path already supplies data/index for owned loading. The negative retry now exits before the full-byte copy, a structural allocation reduction for that path; CPU/allocator measurements were not made.
- **Still unavailable:** local checkout, `cargo`, `rustc`, `rustfmt`, native macOS renderer. No Rust test, format check, workspace gate, native smoke, benchmark, RSS or allocator profile ran. Added Rust regression is source only until run; do not assert compile, runtime equivalence or measured throughput.
- Known tradeoff: borrowed face parsing and glyph coverage traversal still cost CPU per new character; successful previously rejected probes now do a borrowed check before owned loading. The one-character negative cache can be re-evaluated frequently on adversarial alternating missing scripts, although the retry no longer copies full font bytes on a negative result. Borrowed and owned parser coverage equivalence must be executed with the system-font test and ideally a deterministic two-face fixture before broad compatibility claims.

### Further audit observations / next bounded work

1. **General line planner:** in `acro-text/src/lib.rs::plan_text_lines_in_scratch`, the regular line-candidate loop still invokes `line_fit_width(line_start, offset)`, which can re-trim a growing trailing whitespace run on each allowed boundary (e.g. `line-break:anywhere`). This is a distinct possible O(N²) case from the fixed terminal-suffix loop. Add an adversarial source-range/output regression and a measured baseline before changing general line width logic; preserve grapheme/cluster boundaries and whitespace modes.
2. **Font retries:** run `cargo fmt --all -- --check`, `cargo test -p acro-gpu-wgpu`, `cargo test -p acro-text`, `cargo test -p acro-dom`, then the full `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` gate. Verify a two-font disjoint-coverage fixture with alternating requests, >512 distinct candidates, trim/reload, mixed RTL/LTR and retained face IDs. Profile attempts, font-data copied bytes, parser CPU, peak allocator use and actual retained/RSS separately.
3. **Radio index:** non-tail `Vec::remove` remains O(R) because order is preserved; detached all-checked peer searches can still perform O(R×H) ancestry checks. Benchmark prior to storage redesign or further mutations.
4. Continue single, provable commits. Update this plan on the next stop. Maintain PR #19 shared-path coordination and no-hosted-CI policy.

### Stop reason

A bounded copy-elimination change was committed and exact source patch reviewed. Further correctness and optimization claims require the missing Rust/macOS runtime evidence. The remaining potential hot paths have no safely proven behavior-preserving rewrite under the present environment.

---

## Confirmed complexity/correctness fixes — 2026-11-07

### Repository state and bounded target

- Existing open [PR #20](https://github.com/acolium/acolium-dev/pull/20); branch `codex/product-readiness-css-js-2026-10-23`, base `main`. Source head after three single-file commits: `17058aeed482592737ea8cabd15466b56c06f232`. Do not merge, force push, create another PR, or enable hosted CI without authorization.
- Target: correct the cross-text fallback-face exclusion, eliminate confirmed quadratic candidate suffix trimming in terminal-line planning, and reduce clearly avoidable radio-index scans while preserving font/cap, source-boundary/layout and DOM ordering/checkedness contracts.
- Scope confined to `crates/acro-gpu-wgpu/src/font.rs`, `crates/acro-text/src/lib.rs`, `crates/acro-dom/src/lib.rs`, plus this handover. No vendor, manifests, tests outside these crates, or user-owned scratch files were edited.

### Commits created (one concern each)

1. `5e326360f02424c96821fa80f8f2b1d12f02a164` — `gpu: retry fallback faces for distinct missing characters`. Replace the global `HashSet<ID>` of all attempted candidates with a bounded `HashMap<ID, FallbackProbe>`. A negative face now records one character that it cannot cover; it is skipped only when the next text contains that character. Previously failed faces can be retried for different scripts even after the 512-distinct-ID limit, while new IDs cannot exceed that limit. The eight-selected-face and 32 MiB retained-font limits remain. Extracted the exactly equivalent glyph coverage predicate and added a pure state-transition regression. This fixes a demonstrated cross-text exclusion path, not general Unicode font fallback completeness.
2. `573e0991e443313c62f17c35ec1478fefec8f928` — `text: reuse terminal whitespace trim across line candidates`. For optional final-line width searches, precompute the trailing trim boundary and reuse a two-`usize` cursor across ascending candidate starts, restarting on descending passes. Prefix and fallback width calculations and cluster-boundary checks are unchanged. Long leading whitespace runs on repeated final-suffix queries now scan in amortized linear time per ordered pass rather than quadratically, with O(1) scratch. Added direct-trim equivalence and a long-space, zero-final-width source-coverage regression.
3. `17058aeed482592737ea8cabd15466b56c06f232` — `dom: avoid needless scans in radio candidate paths`. Tail radio-index removal is now O(1) using `pop`; non-tail removal keeps ordered `Vec::remove`. Detached radio searches check checkedness before the more expensive group/ancestor walk. Added a middle/tail type-mutation order regression. Remaining non-tail removal is O(R); all-checked detached scans can still reach O(R×H). No new indexing allocation.

### Verification actually performed

- Retrieved and inspected current PR metadata, source, relevant tests and complete exact-SHA GitHub patches for all three commits. Patches affected only the intended crate files; prior font grouping and no-CI policy were untouched.
- Independent JavaScript control-flow models (not Rust execution): 20,000 randomized multi-text synthetic query cases, 269,400 coverage probes, zero witness-based false exclusions; 765,228 randomized suffix-trim boundary comparisons with pass restarts, zero mismatches; 80,000 radio-index add/remove operations, zero order mismatches. Synthetic 4,096-space terminal candidate model from prior review had ~8.39 million redundant leading-space checks under the old algorithm.
- Source-level invariants checked: `FallbackProbe` map has at most 512 distinct entries; face/retained-byte limits unchanged; source and grapheme boundaries are untouched; terminal cursor stores two indices and does not allocate; radio non-tail order remains stable and checkedness-first condition is a pure reordering.

### Verification not performed / risks

- No local repository checkout, `cargo`, `rustc`, `rustfmt` or macOS WGPU host was available. **Unrun:** `cargo fmt --all -- --check`, `cargo test -p acro-gpu-wgpu`, `cargo test -p acro-text`, `cargo test -p acro-dom`, full `scripts/check-local.sh`, deterministic render/native smoke checks, memory/RSS and latency benchmarks. Do not infer compile success or measured speedup.
- Crucial remaining runtime check: a controlled two-face database with disjoint Unicode coverage must show request for character B does not permanently exclude font A that supports later character A. Repeated probes of one candidate on many disjoint missing characters can still incur font-data copies; negative cache retains only one sound witness per face to cap space. Measure worst-case fonts, scripts, 512-cap exhaustion and `trim_memory` rehydration before further optimization. Global distinct-face cap still intentionally prevents trying entirely new faces after saturation.
- The line fix only targets the optional **terminal-line** suffix-width candidate loop. Other general line-planning paths may still perform repeated trimming in some distributions. Verify LTR/RTL, zero final width, Unicode grapheme, soft hyphen, preserve-break-spaces, text metrics and line/source equivalence with the full test suite.
- Radio index non-tail removal remains linear to preserve insertion order; detached lookups still scan candidate IDs. A swap/remove or map index would need an explicit observability/memory contract and matched benchmarks; do not rewrite based on asymptotic concerns alone.

### Why stopped / next bounded continuous work

The three bounded source-level corrections and deterministic regression source were committed and exact patches inspected. The environment cannot run Rust or the native renderer, and broader reworks would violate the proof threshold without executable evidence.

1. On the next Rust-equipped checkout at current PR #20 head, first run formatting and focused tests for all three crates; correct any failure in individual commits. Run `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` and relevant render/native smokes before accepting visual equivalence.
2. Build a tiny controlled two-font coverage fixture for the fallback-selection issue, then test alternating scripts/unsupported glyphs, budgets, trim/reload and font-face ID persistence. Profile rejected-face allocations and choose a bounded coverage-probe design if needed.
3. Compare `acro-text` source ranges, final-line widths, rendered glyph/paint outputs and CPU/allocator curves across increasing whitespace runs under `line-break:anywhere` and other modes. Extend optimization outside the terminal branch only if a separate regression and benchmark justify it.
4. Benchmark radio type mutations (tail versus middle) and large detached sets, especially mostly-unchecked versus all-checked scenarios; preserve stable order and checkedness semantics.
5. Append a new handover after each further proven commit. Keep PR #19 overlap coordination, no-new-PR and no-hosted-CI rules.

---

## Fallback grouping complexity pass — 2026-11-07

### Bounded target and change

- PR #20 branch `codex/product-readiness-css-js-2026-10-23`, base `main`. Reviewed and committed source head `1b5b38469b75fa7c3028845df1a46c7670b23766`; no merge, new PR, CI or vendor changes.
- `1b5b38469b75fa7c3028845df1a46c7670b23766` — `gpu: group fallback clusters without quadratic scans`. The old `SystemFont::shape_with_fallback` collected/sorted/deduplicated all G cluster starts, then scanned all G primary glyphs for each of U starts to find missing glyphs: O(G log G + G×U) time and O(G) heap scratch. The new `fallback_cluster_groups` sorts the expendable primary glyph buffer in place, processes each equal-start group once and emits the same (start, next-start/end, any-glyph-missing) tuple. Its grouping stage is O(G log G) worst-case with O(log G) sorting stack and no extra O(G) heap start array; run segmentation, RTL reversal and downstream shaping are otherwise unchanged.
- Added `fallback_clusters_group_missing_glyphs_without_duplicate_or_order_assumptions` under `acro-gpu-wgpu` unit tests, comparing the new group iterator to the previous reference algorithm for empty, short and larger unsorted/deduplicated/missing-glyph inputs. It does **not** replace real shaping/RTL integration tests.

### Proof and limitations

- Inspected the exact GitHub commit diff after the write; confirmed PR head equals `1b5b38469b75fa7c3028845df1a46c7670b23766` immediately afterward. A separately run JavaScript equivalence model matched the previous sorted-start and glyph-missing grouping results across **7,967 synthetic cases** with unsorted and repeated starts. This checks the algorithm only, **not** Rust compilation or end-to-end shaping.
- No Rust toolchain, local Git checkout, linked macOS UI, compiled test run or matched benchmark was available in this workspace. Unrun: `cargo fmt --all -- --check`, `cargo test -p acro-gpu-wgpu`, `scripts/check-local.sh`, renderer smokes, CPU/allocator profiles. Avoid claiming measured speedup or unchanged bidi output. Sorting full `ShapedGlyph` structs in place could trade differently from sorting temporary u32 keys for small G / few unique clusters; benchmark both distributions.
- Static follow-up observations, **not** additional proven regressions: `acro-text/src/lib.rs::plan_text_lines_in_scratch` calls `line_fit_width(candidate, text.len())` for terminal candidate boundaries, and each call can retrim a long suffix, potentially superlinear on adversarial whitespace patterns. `acro-gpu-wgpu/src/font.rs::fallback_font_for` can repeatedly try cached faces and scan database faces, with a lifetime `tested_face_ids` limit of 512. Any optimization must preserve font coverage, fixed caps, and supported-language behavior. In `acro-dom`, `update_radio_node_index` has O(R) search plus ordered removal; a swap removal is not justified because radio ordering may be observable.

### Next single continuous task / why paused

1. On a Rust-equipped host, run formatting, targeted fallback tests, existing LTR/RTL real-font rendering tests and the complete local gate. First correct failures in separate focused commits. Profile before/after shaping with many distinct clusters, few unique clusters and mixed missing glyphs; record allocations, timings and font selection/output metrics.
2. If an additional complexity optimization is warranted, start from a deterministic regression and a measured baseline for terminal-line whitespace scanning or fallback face selection, rather than changing semantics based solely on static suspicion.
3. Preserve browser rendering invariants, bounded resource ownership and the existing PR #20 / PR #19 coordination. Commit one proven change per step; append the next agent handover. Stop only if unblocked local execution cannot be safely obtained.

---

## Follow-up PR #20 review — 2026-11-07

### Branch, target and scope

- Open PR [#20](https://github.com/acolium/acolium-dev/pull/20), branch `codex/product-readiness-css-js-2026-10-23`; code head reviewed before this handover: `2f4063c2d4d6043d58f169fa8c4d5cd452dae886`. The base remains `main`; do not merge, create a new PR, force-push or enable hosted CI without explicit instruction.
- Target: additional independent passes for correctness, robustness, runtime and memory effectiveness. Inspect queue/cancellation progress, DOM mutation and script listener boundaries, renderer image identity, fallback shaping, and resource accounting. Preserve output, generation/collection identity, bounded memory and event ordering.
- This is another **targeted static** review, not an exhaustive audit of PR #20. The GitHub connection permitted source inspection and commits; no local Git checkout, Rust/Cargo compiler or macOS renderer was available.

### Commit created

- `2f4063c2d4d6043d58f169fa8c4d5cd452dae886` — `gpu: move fallback shaped runs without cloning glyphs`. In `SystemFont::shape_with_fallback`, finished `ShapedRun` values and their `Vec<ShapedGlyph>` payloads were cloned before the original `ShapedText` was discarded. The loop now owns each run directly, rebases the same source/cluster offsets and moves it into the result. This structurally removes one glyph-vector clone and associated copy/allocation per non-empty fallback run without adding retained storage. The relevant existing installed-fallback and source-range tests have not been run.

### Further review observations

1. **Concurrency/cancellation:** reviewed bounded `BrowserTaskQueue` admission/coalescing, `PageWorker` dispatch backpressure, snapshot update notifications and shutdown, macOS response deadline checks, and prior loader corrections. No additional change had sufficiently strong regression evidence in this environment.
2. **Image identity and GPU retention:** verified `ImageResourceId` encodes an immutable collection ID plus slot, and the texture planner reuses textures by that full ID. This protects against slot reuse across collections. Image, shaping and GPU counters are logical resource accounting, not complete RSS/allocator/GPU-driver footprints.
3. **DOM/JS:** inspected DOM reparenting/radio normalization, bound script pending-event rings, and timer and wrapper lifetime structures. Their presence of explicit limits is not a standards-conformance or leak-free-runtime proof.
4. **Unfixed high-priority performance risk:** `crates/acro-gpu-wgpu/src/font.rs`, `shape_with_fallback`, builds sorted unique glyph cluster starts and then calls `glyphs.iter().any(...)` for **every** start. With G shaped glyphs and U distinct clusters this performs up to O(G×U) comparisons, potentially quadratic for a long string containing a missing primary-face glyph. An in-place grouping or missing-cluster lookup may eliminate this work, but could alter temporary memory/CPU costs or bidi behavior. Do not change it without deterministic LTR/RTL fallback cluster/output equivalence and a matched benchmark.

### Verification and before/after

- Actually performed: retrieved the current PR head and relevant source; checked the exact predecessor loop and `ShapedText`/`ShapedRun` ownership declarations; inspected the committed one-file GitHub diff and existing fallback tests; reasoned about the `Vec` move versus clone semantics. No unrelated source, vendor tree or user-owned file was touched.
- Not performed: `cargo fmt --all -- --check`, `cargo test -p acro-gpu-wgpu`, `scripts/check-local.sh`, render/native smoke checks, CPU benchmark, allocator profiling, long-session memory/RSS, Windows/Linux runtime, or native UI acceptance. **Do not claim compile, visual or measured performance verification** for this commit.
- Before: every resulting fallback run copied its glyph vector into a fresh run; after: the same constructed buffer is moved into output. Observable output should be identical, but must be confirmed on a Rust-equipped macOS host.

### Why stopped and next bounded work

The copy-elimination is source-level provable and the subsequent worst-case complexity finding needs executable comparisons. The available environment cannot run the required Rust/macOS checks; further algorithmic change would violate the proof rule.

1. At the latest PR #20 head, run formatting, targeted `acro-gpu-wgpu` fallback-font tests, full local gate and relevant native render smokes. Correct any failure in separately verified commits.
2. Add a deterministic fallback-cluster regression that pins glyph IDs, run/source ranges, RTL/LTR ordering and shape metrics before optimizing the per-cluster missing-glyph scan. Benchmark sparse and dense fallback at increasing input lengths, track scratch capacity, and compare before/after.
3. Profile heap allocations and long-session retention in shaping and text/scene resources, keeping logical bytes separate from RSS. Review the `PageWorker` callback/drain progress behavior under sustained feedback without changing FIFO/backpressure semantics speculatively.
4. Continue one bounded, proven concern per commit. Preserve the current browser-readiness limitations and PR #19 overlap coordination.

---

## Earlier PR #20 handover (preserved)

## PR #20 review handover — 2026-11-07

### Repository state and bounded target

- Existing open PR: [#20](https://github.com/acolium/acolium-dev/pull/20), branch `codex/product-readiness-css-js-2026-10-23`, base `main`. Reviewed code head before this handover: `185a6e1b2610a69b3cbe4aa4440494338cd00a61`.
- Target: identify and correct narrowly provable correctness/robustness/performance/memory problems at page-load boundaries without changing successful fetch semantics, navigation ownership, response caps, or cancellation behavior.
- Scope inspected: PR metadata and changed paths; browser URL, HTML/CSS/image response, discovery and snapshot paths; page-worker ingress; script timer and DOM-binding entry points; macOS transport/loaders; shaping-cache and GPU memory-cap definitions. This was a targeted static review, **not** an exhaustive audit of the 975-path cumulative PR.
- Working environment: the GitHub connection permitted source reads and branch commits, but the local workspace had no Git checkout or Rust/Cargo toolchain. No native macOS host or renderer was available.

### Corrections committed

1. `090ce48e4165b92412cfe22a4e317efe8e367c50` — `platform-macos: isolate main-document fetch panics`. Previously a Rust panic inside the main-document fetch callback unwound out of the single loader worker, so later submissions could be accepted without service. The callback now uses the existing sibling-loader panic-isolation convention and reports a generic network failure; normal response identity and cancellation checks remain unchanged. Added a regression for failed-fetch notification and a succeeding later request.
2. `185a6e1b2610a69b3cbe4aa4440494338cd00a61` — `platform-macos: avoid post-deadline stylesheet polling spin`. With active scoped stylesheet fetches after the batch deadline, the receiver's calculated timeout was zero and its loop polled continuously. A helper now returns a nonzero 25 ms bounded wait only after expiration, while preserving the pre-deadline minimum; added exact-boundary unit assertions. This changes no response ordering, timeout eligibility, retained buffer or request admission limit.

### Verification actually performed

- Fetched PR #20 metadata at source head `a729a78ea77148777c254030715c0b162d843904` and confirmed its open branch/base and 1,655-commit/975-path cumulative scope.
- Fetched the relevant production functions and existing loader tests before editing. Compared the new main-document panic boundary with the existing image/stylesheet fetch panic handling.
- Fetched the first pushed commit's exact GitHub patch and the resulting source blob; confirmed it changed only `main_document_loader.rs` and contains the recovery regression. Inspected the second edit's exact replacement context and test before committing.
- Reviewed logical limits and ownership statically: 8 MiB main-document body, 1 MiB aggregate stylesheet source, bounded image resource bytes, fixed-capacity page worker input/results, and bounded shaping/GPU caches. These are **code-level observations**, not RSS or runtime measurements.
- No local files, user-owned changes, hosted CI configuration, new PR, or vendor sources were modified.

### Verification not performed and remaining risks

- **Unrun:** Rust formatting, `cargo check`, the two new tests, `scripts/check-local.sh`, rendering smokes, macOS native UI, memory profiling, and performance benchmarks. This environment has neither the repository checkout nor the compiler/toolchain; do not treat the new code as compile- or runtime-verified.
- The runtime cost improvement of avoiding zero-time receiver polls follows from the control flow; no CPU-time improvement was measured. The main-loader panic recovery is source-level evidence only until the regression runs.
- The shaping cache's 4 MiB figure counts text and glyph payload but is not a total allocator/RSS cap (e.g. run/collection/map overhead); do not extrapolate its figure into total process memory.
- PR #19 still overlaps vendored JS sources and Cargo manifests. No compatibility judgment about merge order was established in this review.
- The original broader CSS/ES2026/browser-readiness and cross-resource shaping limitations remain open. Native pointer/keyboard/accessibility acceptance is still unavailable.

### Stop reason and exact continuation

The bounded static fixes and review notes are complete. Stop because the current environment cannot run the Rust or macOS verification required for further behavior/performance changes. Next, from a checkout at the latest PR #20 head on a Rust-equipped macOS host:

1. Run `cargo fmt --all -- --check`, then focused `cargo test -p acro-platform-macos` (including `panicking_fetch_reports_failure_and_preserves_worker_for_next_request` and `response_wait_interval_stays_positive_after_the_batch_deadline`).
2. Run `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` and applicable render/native-render smokes. Resolve any formatting, compiler or regression issues in separate green commits before further changes.
3. Benchmark or profile a stylesheet batch with active fetch workers crossing its deadline to quantify CPU/latency effects; test long-session resource retention and keep measured RSS separate from logical cache accounting.
4. Resume risk-ranked review of page-worker dispatch/backpressure, JS DOM wrapper lifetimes and deep-chain behavior, image/text resource retention and GPU capacity; apply one proven change per commit. Preserve PR/CI rules and avoid broad vendored-code churn.

**Invariants:** keep response/generation identity, same-origin and no-redirect policy, byte/resource limits, FIFO input semantics, document ownership, cancellation and deterministic outputs. Do not create another PR, merge #20, force-push, or enable hosted CI without explicit instruction.

---

## Prior shaping handover (preserved from the previous agent)

## Repository state

- Branch: `codex/product-readiness-css-js-2026-10-23`. The source code and tests were validated at `0dcdab3a21ccd7c19841089372798b5dc5ec9d6b`; this handover is a docs-only update for open [PR #20](https://github.com/acolium/acolium-dev/pull/20), based on `main` at `774aab31940836cc9bd12b57bf39881d5a57a4c4`.
- PR #20 opened as a cumulative review of 1,654 commits and 975 paths; this handover adds one docs-only commit. It does not claim CSS 3.0, ES2026, or overall browser readiness. Open [PR #19](https://github.com/acolium/acolium-dev/pull/19) overlaps 469 paths (467 under `vendor/rquickjs`, plus `Cargo.toml` and `Cargo.lock`); coordinate merge order and reconcile those files.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and untracked `reference/`. `.github/workflows/` remains absent. Do not merge the PR or add hosted CI without authorization.
- The broader CSS 3.0, ES2026 JavaScript and full user-interactivity goal remains active. Overall readiness is not established.

## Target pursued and result

Verified bounded long-ASCII normal wrapping against a synthetic cross-resource `fi` ligature. At 32-pixel content width, joined `a fix` shapes `fi` as one cluster and fits on the first line. Split `f` and `ix` resources are shaped independently, measure 8 and 16 pixels, and start on the next line. This deterministic limitation probe changes no production behavior and does not claim system shaping or CSS Text conformance.

Third-party static-review findings 1–9 are addressed in committed code and regressions: bounded focus/input queues; safe source-text fallback for unmappable shaped ranges; composable transform components behind the compatible enum; deterministic counted identity fallback at the resource cap; bounded Final_Sigma context with a tested replaced-atomic boundary; numeric collapsed-gap comparison; pointer-focus replay synchronization; archived handovers; and queue extraction from the demo. Finding 10 remains unverified because CUA could not bind the current preview to a source-bound window. See [the archive ledger](NEXT_AGENT_PLAN.archive.md), [text-transform evidence](../evidence/css-text-transform.md), and [native accessibility evidence](../evidence/native-accessibility.md).

## Commits and review

- `f3e9fb8194f0c540b92488b310e783ad5a02dad3` — `layout: preserve long ASCII normal-wrap words`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `066364b185e32f4a33562582ff57ec2eddc0b009` — `docs: record bounded ASCII wrap follow-up`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `7fe202cde5980553a5e034b8e986f2b7d7a5853e` — `layout: pin cross-resource ligature limit`; exact-SHA GPT-6 Luna High review found no actionable issues.
- `b1062fc697d09c1788b643fe21f7e3cbe1ccab99` — `docs: hand over cross-resource shaping limit`; exact-SHA review found one missing explicit stop reason, corrected in the next documentation commit. The reviewer found no source/evidence overclaim.
- `0dcdab3a21ccd7c19841089372798b5dc5ec9d6b` — `docs: explain shaping handover stop reason`; exact-SHA GPT-6 Luna High review found no actionable findings.
- This handover is a docs-only PR update. Record its commit SHA and exact-SHA review in the next handover.

## Verification and observations

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0 at `0dcdab3a`: the no-hosted-CI assertion, formatting, workspace/all-target check, workspace tests, example tests, and strict Clippy passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` exited 0; render traces matched fixtures.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` first failed inside the command sandbox before launch with LaunchServices `-10822`. Retried with host GUI access, it exited 0: ten visual baselines, zoomed-overlay checks, and the block-scroll probe passed; tracked evidence stayed unchanged.
- `pointer_focus_waits_for_transition_result_before_replaying_input` passed once earlier on `f3e9`. It was rerun once on 2026-11-07 inside `interactive_demo`; all 304 example tests passed. No additional selective rerun was performed.
- `git diff --check origin/main...HEAD` reported 125 trailing-whitespace or final-blank-line findings across 29 newly vendored files under `vendor/rquickjs`; none were outside the vendored tree. Vendored source was left intact.
- No benchmark was run for the latest bounded work, so no new performance claim is made. The CUA attach attempts by bundle ID and package path each timed out after 70 seconds. No current-window pointer action, keyboard action, or accessibility tree was captured. Physical input, VoiceOver, outbound clipboard behavior, IME/composition, and Windows/Linux runtime behavior remain unverified.

## Why this bounded work stopped

The requested PR is open for review, and the current cross-resource ligature probe and its evidence are complete. Implementing cross-resource shaping needs a separate source-range, paint-ownership, caret, selection, and cluster-atomicity contract. This scope boundary does not complete or pause the broader readiness goal.

## Next bounded target and invariants

Design and prototype shaping across adjacent style-compatible inline text resources while preserving per-node UTF-8 source ranges, caret/selection mapping, paint ownership, and cluster atomicity. First inspect `TextMeasurer::shape_styled` and the layout shaping call in `crates/acro-layout/src/lib.rs`, `ShapedText`/`TextResources` in `crates/acro-text/src/lib.rs`, and source-range selection/caret tests. Use the existing limitation probe as the before-state and define an acceptance test before changing production APIs. Bound candidate-node/source bytes and stop at incompatible styles, preserved whitespace, replaced elements, or other source discontinuities unless the mapping contract proves them safe. If a cluster crossing DOM resources cannot be represented without losing source ownership, document that as an architecture boundary. Run relevant performance benchmarks before making performance claims.

Keep shaped clusters atomic and source ranges reversible. Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`; keep `.github/workflows/` absent. Continue one verified local commit at a time and exact-SHA GPT-6 Luna High review before the next commit. PR #20 is open and must not be merged without authorization.

## Handover provenance

- The prior current plan is preserved byte-for-byte in [the pre-stop-reason snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-stop-reason-correction.md), SHA-256 `b4aa03e1b95bfb6d2bf46e3641ef756a7941cf5a380b0ed158066e123ebd9ae5`.
- Earlier shaping scope remains in [the pre-shaping-scope snapshot](NEXT_AGENT_PLAN.archive-2026-11-07-before-cross-resource-ligature-scope.md) and [the archive ledger](NEXT_AGENT_PLAN.archive.md).
