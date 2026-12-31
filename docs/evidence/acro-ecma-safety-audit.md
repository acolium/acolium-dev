# Safety audit of acro-ecma

An audit of all the code of the engine before the browser uses it, on branch `acro-ecma/engine-2026-11`. The question was whether a page can crash the engine, read memory that is not its own, or keep the engine busy without end.

**The engine has no memory-unsafe code. The audit found and fixed one crash, one way to abort the process when memory runs out, one hole in the protection of internal slots, and many built-ins that ran past their deadline.** What is left is listed at the end.

## What the compiler rules out

- `#![forbid(unsafe_code)]` holds for the whole crate, and the crate has no dependencies. So script cannot cause a use after free, a read or write outside a buffer, a data race or a use of uninitialised memory, unless the Rust compiler or its standard library has a fault. QuickJS-NG is C, where each of these is possible in every function.
- A handle of the heap is an index into a table. A stale one could name the wrong object of the same engine, which is a wrong result, but not memory of anything else.
- `unwrap` and `expect` occur in 16 places outside tests. Each has a value that the lines before it make present. One `Box::leak` is of a bounded table.

What remains possible is a panic (which ends the process in a release build), an overflow of the native stack, an abort when an allocation fails, a hang, and a wrong result.

## How it was checked

| Check | Extent | Result on the final code |
|---|---|---|
| Test262 with overflow checks and debug assertions | 54,022 tests | all pass |
| The same without `Intl` and `Temporal`, release build | 45,962 tests | all pass |
| Test262 with a collection at every safepoint after an allocation | 54,022 tests | 53,998 pass; the other 24 run out of time, 23 of them pass with fewer collections. **Not repeated after the later changes of this audit** |
| Random programs made from Test262, ordinary limits | 6,000 | no problem |
| The same, with a collection at every safepoint | 3,000 | no problem |
| The same, where each allocation of 512 KiB or more is refused above 10 MB, and above 3 MB | 12,000 | no problem |
| Long scripts of 34 kinds, where each allocation of 64 KiB or more is refused above one of many levels | 4,297 runs | each ends or reports that it is out of memory |
| Every function of the global object, called on 20 kinds of very large values with 20 lists of arguments (one call in 97) | `tests/native_work.rs` | each ends within 2.5 s of its deadline |
| 70 kinds of values nested 20,000 deep, on a thread with just the documented stack | `tests/deep_values.rs` | no overflow, in optimised and unoptimised builds |

```bash
scripts/acro-ecma-stress.sh plain 1 6000    # or gc, or memory
scripts/acro-ecma-alloc-levels.py --step 170000
```

## What was found and fixed

| Finding | Effect | Test |
|---|---|---|
| A class of a `v` pattern with some 80,000 parts became a tree of that depth | **The native stack overflowed, which ends the process.** This is the one crash that a page could cause with ordinary limits | `long_sources.rs` |
| Large texts, lists and programs were allocated where failure is not reported | The process was aborted when the system was out of memory. It happened in more than half of the runs with long scripts | `acro-ecma-stress.sh memory`, `acro-ecma-alloc-levels.py` |
| Internal slots were read like properties, so along the prototypes | A proxy among the prototypes could supply the record of a `DisposableStack`. The value it got to see was an empty string; no internal state of other objects could be read | `private_slots.rs` |
| BigInt arithmetic, long texts, searches in typed arrays, loops over keys, sorting and set operations did not count their work | Single calls ran for up to 42 s after the deadline | `native_work.rs` |
| Lists that built-ins make from an endless iterator were not bounded | They grew until the system was out of memory | `native_loop_limits.rs` |
| A heap kept nearly full was collected again and again | The deadline was missed by far | `native_loop_limits.rs` |
| Group names, private names, names of a block, and imports and exports of a module were looked up one by one | Compiling took time in the square of their number, 37 s for 80,000 group names | `long_sources.rs` |

### Found after the audit

A comparison of 102 everyday scripts with QuickJS-NG, for speed, found two errors in correct script that neither Test262 nor the random programs had met. Both were in the engine that the audit covered. They are fixed since `f0e963f`, with tests in `spread_calls.rs`.

| Finding | Effect |
|---|---|
| A getter or setter called by a function with few registers cut off registers of the callers | The script stopped with an internal error, `register out of range`. Each access to a register is checked, so nothing was read or written elsewhere |
| `f(...list)` left its arguments on the stack of the engine until the calling script ended | After some 65,000 such calls with one argument in a loop, or fewer with more arguments, a script got a `RangeError` for too deep recursion |

The random programs could only find crashes. A third of them are now functions that call each other in 26 ways with a known result. On the engine from before the fix, 23 of 600 such programs fail, and on the present one none.

## What is not covered

- **Small allocations.** One of less than 64 KiB that fails still aborts the process, except where the work as a whole is checked before it starts. The heap limit of the engine makes this unlikely, but it cannot rule it out on a system that is out of memory. Rust's collections abort in the same case.
- **Compiling cannot be interrupted.** It takes linear time: up to some 2 s for a pattern of 4 million characters. `Limits::source_bytes` bounds it for scripts.
- **The survey of built-ins is a sample.** It covers all functions, but not all combinations of arguments.
- **Wrong results.** Test262 and the comparison with QuickJS-NG look for those, and cannot prove that there are none.
- **Platforms.** All of this ran on Linux x86-64. For macOS (ARM) and Windows the engine and its connection were compiled, but not run.
- **Isolation.** The engine limits memory, stack and time of a script. It is no sandbox: a page that is not trusted still needs a process of its own, as in every browser.

## The connection to the browser

`acro-script` uses the engine when it is built with `acro-engine`, which is off by default. The connection (`src/engine/acro.rs`) has no `unsafe` code either, and with `--no-default-features` no C code for script is left in the program. Its own rules for safety:

- A host function cannot use the engine that is calling it. It gets an error that script can catch.
- A value of another runtime, or of one that is gone, is refused.
- Values that Rust drops are released, so a page does not collect handles.
- After a script ran out of memory, stack or time, the runtime works on, and a click that was interrupted is undone.

All 264 tests of the crate pass with both engines, and 5 more test these rules.
