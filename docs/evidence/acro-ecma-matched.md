# acro-ecma and QuickJS-NG, built alike

The comparison of 2026-12-31 at `b5a8953` between two programs with the same features and the same kind of build. It replaces the headline of the older [cells](acro-ecma-cells.md), where acro-ecma had `Intl` and `Temporal`, which QuickJS-NG lacks, and QuickJS-NG was built in a way that made it slower than it can be. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better.

**The goal, to be below QuickJS-NG in every cell and every metric, is met for the heap only.** In the second set of scripts below, the heap is also higher in three.

| Metric | Mean ratio | Cells below 1.00 | Mean, both ordered | Cells below 1.00, both ordered |
|---|---:|---:|---:|---:|
| Run time | 0.73 | 86 of 106 | 0.73 | 86 of 106 |
| Run time with start-up | 0.71 | 90 of 106 | 0.71 | 90 of 106 |
| Heap peak | 0.53 | 106 of 106 | 0.53 | 106 of 106 |
| Peak memory of the process | 1.12 | 17 of 106 | 1.04 | 19 of 106 |

**These cells are kinder to acro-ecma than everyday script.** A second set of 116 short scripts, written to look for gaps, has a mean run time of 0.86, with 72 below 1.00. See [Everyday patterns](#everyday-patterns).

"Ordered" means that the functions of the program lie in an order made for each engine from the same training scripts.

## How it is measured

```bash
scripts/acro-ecma-matched.sh                         # or with ACRO_MATCHED_ORDER=1; prints DIR
scripts/acro-ecma-cells.py --acro DIR/cell_acro --base DIR/cell_quickjs --rounds 15 --seconds 0.05 --jobs 2
```

- 106 scripts, each in processes of its own, with the engines in turns. A ratio is the median of the ratios of fifteen pairs, and the tables have the median of three such runs. The means of the three runs differ by at most 0.005. Means are geometric.
- One shared Linux x86-64 machine with 4 cores of an Intel Xeon at 2.60 GHz.
- The time of a loop also depends on where the linker places the interpreter. Between two builds of the same code a single cell can move by some 15%, although it repeats within 2% in one build. A ratio from 0.97 to 1.03 is no certain win or loss.
- **Page cache:** both programs are copied, dropped from the cache and read again in one way before the first sample. The kernel maps more or less of a program by how its file came into the cache, which moved the peak of the same file by up to 15%. Older values of process memory did not control this, so they cannot be compared with these.

## Is it a fair comparison?

**The same in both:** optimization level 3, the release profile of the workspace, the allocator of the C library, the same shared libraries, a new runtime for each run, one program for each engine.

**Changed so that they are alike:**

| What | Before | Now | Effect |
|---|---|---|---|
| `Intl` and `Temporal` | Part of acro-ecma, not of QuickJS-NG | Left out (`--no-default-features`) | Process memory of acro-ecma −6%, time the same |
| Compiler of QuickJS-NG | GCC | Clang 18, which has the kind of code generator that rustc has | With the next row, QuickJS-NG takes 0.86 times as long |
| Assertions of QuickJS-NG | On | Off, as in its own release build | See above |
| `atob`, `btoa`, `performance`, `DOMException` | Part of the QuickJS-NG program | Left out, as acro-ecma has none of them | Small |

QuickJS-NG got its best build of those tried. Level 2 was slower, link-time optimization of the whole program changed no time, and profile-guided optimization made it 12% slower.

**What still differs:**

- **Only QuickJS-NG has** `InternalError`, `queueMicrotask`, a `Symbol.toStringTag` on the global object, and `fileName`, `lineNumber` and `columnNumber` on functions.
- **Only acro-ecma has** `Atomics.waitAsync`, `Promise.allKeyed` and `allSettledKeyed`, `BigInt.prototype.toLocaleString`, the legacy static properties of `RegExp`, `ShadowRealm`, decorators, `accessor`, `import defer` and `import source`, and proper tail calls. Test262 has tests for most of these, so they stay in.
- Clang 18 and rustc have different versions of LLVM.
- acro-ecma is safe Rust, so it checks the bounds of its accesses to memory. QuickJS-NG does not.
- acro-ecma makes most built-ins when they are first used, so part of its start-up counts as run time. "Run time with start-up" has all of it for both.

**Correctness of this build:** 45,962 of 45,962 Test262 files that need neither `Intl` nor `Temporal` pass, with no parity gap. The other 8,060 are listed as excluded, not as passed. QuickJS-NG passes 44,748 of the 45,962. The default build passes all 54,022.

## What is not below QuickJS-NG

### Time

Causes that are not marked as inferred come from counts of instructions with callgrind, for one build. "Instructions" is the ratio for a whole process.

| Cell | Run time | Repeats | With start-up | Both ordered | Instructions | Cause |
|---|---:|---:|---:|---:|---:|---|
| `tiny_functions` | **1.47** | 1.44–1.50 | 0.75 | **1.46** | 0.69 | Part of start-up is put off until first use. The rest is the first run of cold code. |
| `iterator_helpers` | **1.28** | 1.28–1.28 | **1.20** | **1.25** | 1.12 | A generator and a callback are entered for each element. |
| `map_only` | **1.27** | 1.27–1.31 | **1.27** | **1.31** | 1.19 | Making and hashing 120,000 new strings as keys, and collections (over a tenth). Spread over some twenty functions. |
| `dataview` | **1.19** | 1.19–1.22 | **1.18** | **1.18** | 1.21 | The interpreter takes half: some 36 instructions for each bytecode. Was 1.41. |
| `proxy_reads` | **1.19** | 1.18–1.19 | **1.17** | **1.32** | – | Each read enters the interpreter again for the trap, which is over half of the instructions. |
| `map_order` | **1.15** | 1.15–1.15 | 0.72 | **1.11** | 0.69 | As `tiny_functions`: 25 µs, with part of the start-up. |
| `finally_return` | **1.15** | 1.14–1.15 | **1.07** | **1.15** | – | All in the interpreter, some 17 instructions for each bytecode. Was 1.18 before `bb22cfa`. |
| `small_arrays` | **1.12** | 1.11–1.12 | **1.11** | **1.14** | 1.17 | Collections take some two fifths of the instructions. |
| `regexp_tokens` | **1.11** | 1.10–1.11 | **1.09** | **1.13** | 0.94 | Fewer instructions, but slower. Inferred: cold code. |
| `spread_custom` | **1.10** | 1.08–1.10 | 0.68 | **1.05** | – | Not analysed further. Between 0.77 and 1.10 in different builds. |
| `buffers_full` | **1.09** | 1.08–1.11 | **1.07** | **1.19** | 0.20 | QuickJS-NG frees a buffer at once by its count of references and reuses it. Here a collection finds it. Inferred. |
| `array_backward` | **1.08** | 1.08–1.09 | **1.07** | **1.08** | 1.18 | Part of the writes look for the index as a name in the prototypes. |
| `buffers_untouched` | **1.08** | 1.08–1.11 | **1.06** | **1.08** | – | As `buffers_full`. |
| `bigint_math` | **1.07** | 1.07–1.07 | **1.04** | **1.08** | 1.05 | Not analysed further. |
| `weakmap` | **1.06** | 1.03–1.07 | **1.05** | **1.08** | 1.47 | Nine collections take over a third of the instructions. |
| `eval_calls` | **1.02** | 1.02–1.03 | **1.02** | **1.02** | – | Level. |
| `buffers_sparse` | **1.02** | 1.02–1.05 | **1.00** | **1.01** | – | Level. |
| `map_churn` | **1.02** | 0.99–1.02 | **1.02** | **1.06** | – | Level. |
| `fib_recursive` | **1.01** | 1.00–1.02 | **1.01** | **1.01** | – | Level. |
| `labelled_loops` | **1.00** | 0.99–1.00 | 0.96 | 0.96 | – | Level. |

Level, and not below 1.00 only when both are ordered: `string_methods` 1.04.

### Peak memory of the process

- **Not below in 89 of 106 cells, or in 87 with both ordered.** The mean is 1.12, or 1.04 when ordered. The cells that are below are mostly those with a large heap.
- An idle process takes 4.1 MB against 3.5. With both ordered it is 2.96 against 3.03, which is level.
- Only the ordered acro-ecma against the usual QuickJS-NG gives a mean of 0.92 to 0.93. That is not a fair pair, so it does not count.
- **The gap is code.** In a script that runs, acro-ecma executes 121 to 175 pages of 4 KB of its program, and QuickJS-NG 82 to 100 (six cells). Constants add some 70 KB. The heap is not the cause. Order can only bring the used pages together, it cannot make them fewer.
- **A smaller program was tried:** optimization for size takes 6% off process memory, but adds 25% to the run time. Level 2 and less inlining gave 1 to 2%, and 2 to 3% more time. None was kept.

## What changed in the engine for this comparison

| Commit | Change | Effect |
|---|---|---|
| `7ee5ada` | Large Unicode tables lie apart from the small constants | Process memory −2% |
| `aa923db` | Built-ins are called without the general call | `math_calls` −6% instructions |
| `749d209` | Cheaper conversions in DataView | `dataview` −9% instructions |
| `8d297f8` | Strings are compared and indexed without the general paths | `string_characters` −28% instructions, now below 1.00 |
| `640183f` | Numbers become integers without library calls | `utf16_text` −13% instructions, now level |
| `45b4603` | The fields of a class are set by an ordinary call and with cached shapes | `class_fields` −16% instructions |
| `8cab500` | A collection reads its table once for each call | `map_only` −3%, `map_churn` −2% instructions |
| `bb22cfa` | What follows a `finally` block is chosen with one instruction | `finally_return` 1.20 to 1.10 |
| `37f4895`, `78637b2` | After the [safety audit](acro-ecma-safety-audit.md), built-ins count their work, and lists report that there is no memory | The mean time is the same (+1.3%, or −1.4% ordered), process memory +2% (+1%). A cost that is kept for safety |
| `c5a8723`, `90778a1`, `5241e56` | Remembers lookups that end far up or nowhere, and the names of string keys | Missing properties, `in` and deep methods, see [Everyday patterns](#everyday-patterns) |
| `dd3116e`, `ffbc7dc`, `ce13716`, `1c4bd8d`, `10da4ef` | Copies, removal, arguments, methods of strings and descriptors take fewer steps | `object_builtins`, `spread_objects` and `rest_arguments` take a fifth to a third less time |
| `53f244b`, `53be253` | `SharedArrayBuffer[Symbol.species]`, and `'a'[5]` from the prototype | Two errors that Test262 does not cover |

**Tried and dropped:** testing a condition for a boolean in the interpreter loop first, which made most cells 1 to 3% slower. Returning the truth of a condition in a register ran fewer instructions (`bit_ops` −3%), but the mean time stayed the same and `matrix` was 11% slower in three runs. An instruction for defaults (`07149b3`) made loops without defaults run 3 to 8% more machine instructions, so defaults now use the jump that was there.

## Everyday patterns

The scripts are in `crates/acro-ecma/benches/patterns`. All that were tried are there, also those that lose. Medians of three runs with nine pairs each, both programs not ordered.

```bash
scripts/acro-ecma-cells.py --acro DIR/cell_acro --base DIR/cell_quickjs --rounds 9 --seconds 0.04 --jobs 2 crates/acro-ecma/benches/patterns/*.js
```

| Metric | Before, `78637b2` | Now | Below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Run time | 0.94 | 0.86 | 60 of 116 | 72 of 116 |
| Run time with start-up | 0.94 | 0.86 | 61 of 116 | 72 of 116 |
| Heap peak | 0.52 | 0.50 | 111 of 116 | 113 of 116 |
| Peak memory of the process | 1.21 | 1.22 | 3 of 116 | 3 of 116 |

**Behind in run time by more than 3%:** `lookup_grow` 1.89, `str_pad_repeat` 1.63, `bigint_small` 1.49, `arr_from_set` 1.46, `lru` 1.44, `map_string_keys` 1.39, `parse_like` 1.38, `typed_loop` 1.37, `try_finally` 1.36, `str_slice` 1.35, `str_for_of` 1.33, `lookup_in` 1.30, `arr_sort_num` 1.24, `lookup_deep3` 1.21, `arr_forEach` 1.21, `uri` 1.19, `proxy_get` 1.18, `instanceof` 1.18, `switch_num` 1.18, `destruct_defaults` 1.18, `weakmap` 1.14, `hasown` 1.13, `obj_deep_clone` 1.12, `num_tostring` 1.11, `lookup_own` 1.11, `iife_counter` 1.10, `obj_computed` 1.08, `date_parts` 1.08, `lookup_deep2` 1.08, `options_object` 1.07, `obj_freeze_keys` 1.07, `regex_exec_global` 1.07, `lookup_big` 1.06, `arr_group` 1.06, `lookup_acc` 1.06, `event_emitter` 1.06, `pending` 1.05, `private_fields` 1.04, `defaults` 1.04, `vdom_to_html` 1.04, `lookup_inhit` 1.04.

**Improved most:** `obj_defineprop` 2.17 to 0.82, `obj_delete` 1.58 to 0.64, `lookup_inhit` 2.11 to 1.04, `lookup_in` 2.26 to 1.30, `lookup_chain` 1.69 to 0.98, `pending` 1.80 to 1.05, `omit` 1.20 to 0.71, `dict_count` 1.18 to 0.71, `lookup_big` 1.75 to 1.06, `obj_assign` 1.27 to 0.85, `spread_obj` 1.09 to 0.73, `obj_spread_reduce` 1.30 to 0.92, `destruct_defaults` 1.63 to 1.18, `options_object` 1.48 to 1.07, `lookup_own` 1.50 to 1.11, `super_method` 1.19 to 0.89.

**Slower than before by more than 5%:** `spread_call` 0.48 to 0.75, `arr_from_set` 1.27 to 1.46, `lookup_grow` 1.68 to 1.89, `str_index_loop` 0.82 to 0.91, `proxy_get` 1.09 to 1.18, `regex_split` 0.33 to 0.35, `regex_test` 0.74 to 0.79, `regex_named` 0.77 to 0.81, `arr_includes` 0.97 to 1.03, `promise_then_long` 0.66 to 0.70, `str_compare` 0.89 to 0.93. `spread_call` ended early before, with an error that is fixed (see the [safety audit](acro-ecma-safety-audit.md)), and `lookup_grow` tries the lookup table in vain, as its prototype keeps changing.

**Heap not below 1.00:** `lru` 1.68, `map_set` 1.24, `json_parse_big` 1.00.

## All cells

Medians of three runs. The last two columns are for both ordered. Bold is not below 1.00.

| Cell | Run time | With start-up | Heap | Process | Run time, ordered | Process, ordered |
|---|---:|---:|---:|---:|---:|---:|
| `array_backward` | **1.08** | **1.07** | 0.80 | **1.23** | **1.08** | **1.19** |
| `array_callbacks` | 0.85 | 0.84 | 1.00 | **1.24** | 0.87 | **1.14** |
| `array_literal_loop` | 0.46 | 0.46 | 0.76 | **1.26** | 0.48 | **1.08** |
| `array_methods` | 0.83 | 0.83 | 0.73 | **1.25** | 0.83 | **1.16** |
| `array_push_sum` | 0.76 | 0.76 | 0.58 | 0.87 | 0.76 | 0.78 |
| `array_queue` | 0.22 | 0.22 | 0.41 | **1.24** | 0.21 | **1.06** |
| `bigint_literal` | 0.93 | 0.90 | 0.71 | **1.25** | 0.87 | **1.22** |
| `bigint_math` | **1.07** | **1.04** | 0.78 | **1.28** | **1.08** | **1.24** |
| `bigint_small` | 0.84 | 0.82 | 0.25 | **1.27** | 0.90 | **1.18** |
| `binary_trees` | 0.83 | 0.83 | 0.90 | **1.26** | 0.83 | **1.16** |
| `bit_ops` | 0.95 | 0.95 | 0.25 | **1.25** | 0.92 | **1.11** |
| `buffer_retained` | 0.34 | 0.36 | 0.97 | 0.75 | 0.34 | 0.65 |
| `buffers_full` | **1.09** | **1.07** | 0.96 | **1.25** | **1.19** | **1.14** |
| `buffers_sparse` | **1.02** | **1.00** | 0.96 | **1.24** | **1.01** | **1.10** |
| `buffers_untouched` | **1.08** | **1.06** | 0.96 | **1.23** | **1.08** | **1.10** |
| `class_fields` | 0.95 | 0.94 | 0.69 | **1.25** | 0.93 | **1.17** |
| `closure_one_shot` | 0.39 | 0.39 | 0.71 | **1.24** | 0.39 | **1.12** |
| `closures` | 0.56 | 0.56 | 0.39 | 0.52 | 0.56 | 0.48 |
| `constructor_objects` | 0.59 | 0.59 | 0.79 | **1.27** | 0.57 | **1.11** |
| `csv` | 0.83 | 0.83 | 0.76 | **1.21** | 0.80 | **1.19** |
| `csv_quoted` | 0.62 | 0.62 | 0.58 | **1.16** | 0.61 | **1.11** |
| `csv_simple` | 0.72 | 0.72 | 0.80 | **1.16** | 0.71 | **1.07** |
| `dataview` | **1.19** | **1.18** | 0.25 | **1.23** | **1.18** | **1.10** |
| `date_format` | 0.93 | 0.93 | 0.74 | **1.26** | 0.91 | **1.21** |
| `date_number` | 0.97 | 0.96 | 0.74 | **1.26** | 0.96 | **1.12** |
| `destructure_spread` | 0.68 | 0.68 | 0.73 | **1.26** | 0.67 | **1.17** |
| `dynamic_function` | 0.80 | 0.80 | 0.73 | **1.27** | 0.83 | **1.13** |
| `dynamic_keys` | 0.97 | 0.97 | 0.67 | **1.27** | 1.00 | **1.17** |
| `eval_calls` | **1.02** | **1.02** | 0.69 | **1.27** | **1.02** | **1.19** |
| `fib_recursive` | **1.01** | **1.01** | 0.24 | **1.20** | **1.01** | **1.08** |
| `finally_normal` | 0.81 | 0.79 | 0.24 | **1.19** | 0.74 | **1.10** |
| `finally_return` | **1.15** | **1.07** | 0.25 | **1.20** | **1.15** | **1.13** |
| `for_in_keys` | 0.66 | 0.65 | 0.72 | **1.24** | 0.67 | **1.12** |
| `fresh` | 0.84 | 0.57 | 0.23 | **1.19** | 0.82 | **1.08** |
| `generator_for_of` | 0.91 | 0.91 | 0.34 | **1.22** | 0.91 | **1.08** |
| `generator_steps` | 0.71 | 0.70 | 0.68 | **1.25** | 0.71 | **1.14** |
| `getters_setters` | 0.79 | 0.79 | 0.25 | **1.24** | 0.78 | **1.12** |
| `idle` | 0.70 | 0.55 | 0.22 | **1.15** | 0.64 | 0.98 |
| `instances` | 0.79 | 0.79 | 0.59 | 0.78 | 0.77 | 0.73 |
| `iterator_helpers` | **1.28** | **1.20** | 0.40 | **1.26** | **1.25** | **1.19** |
| `js_iterator` | 0.75 | 0.74 | 0.74 | **1.25** | 0.74 | **1.21** |
| `json_roundtrip` | 0.69 | 0.69 | 0.61 | 0.90 | 0.71 | 0.84 |
| `json_rows` | 0.56 | 0.56 | 0.61 | 0.91 | 0.57 | 0.85 |
| `json_small` | 0.72 | 0.72 | 0.72 | **1.26** | 0.70 | **1.17** |
| `labelled_loops` | **1.00** | 0.96 | 0.24 | **1.23** | 0.96 | **1.10** |
| `large_accessors` | 0.91 | 0.90 | 0.91 | **1.29** | 0.91 | **1.24** |
| `large_array_literal` | 0.62 | 0.62 | 0.80 | **1.14** | 0.63 | **1.12** |
| `large_body` | 0.73 | 0.73 | 0.87 | **1.21** | 0.74 | **1.22** |
| `large_class` | 0.93 | 0.93 | 0.88 | **1.32** | 0.95 | **1.33** |
| `large_functions` | 0.86 | 0.85 | 0.86 | **1.19** | 0.85 | **1.17** |
| `large_longer_functions` | 0.80 | 0.80 | 0.72 | **1.13** | 0.79 | **1.10** |
| `large_nested_closures` | 0.87 | 0.86 | 0.91 | **1.16** | 0.87 | **1.13** |
| `large_object_literal` | 0.77 | 0.76 | 0.94 | **1.29** | 0.80 | **1.25** |
| `large_strict_module_style` | 0.91 | 0.91 | 0.79 | **1.23** | 0.90 | **1.19** |
| `linked_list` | 0.40 | 0.40 | 0.48 | 0.63 | 0.41 | 0.58 |
| `loop_arithmetic` | 0.60 | 0.60 | 0.25 | **1.23** | 0.61 | **1.12** |
| `map_churn` | **1.02** | **1.02** | 0.32 | **1.24** | **1.06** | **1.13** |
| `map_only` | **1.27** | **1.27** | 0.77 | 0.91 | **1.31** | 0.85 |
| `map_order` | **1.15** | 0.72 | 0.25 | **1.24** | **1.11** | **1.16** |
| `math_calls` | 0.87 | 0.87 | 0.25 | **1.22** | 0.85 | **1.04** |
| `matrix` | 0.53 | 0.53 | 0.45 | **1.24** | 0.53 | **1.06** |
| `method_calls` | 0.93 | 0.93 | 0.26 | **1.23** | 0.96 | **1.14** |
| `number_text` | 0.92 | 0.92 | 0.80 | **1.23** | 0.93 | **1.20** |
| `object_builtins` | 0.77 | 0.77 | 0.74 | **1.26** | 0.77 | **1.12** |
| `object_iterator` | 0.97 | 0.97 | 0.76 | **1.27** | 0.97 | **1.23** |
| `objects` | 0.51 | 0.51 | 0.51 | 0.65 | 0.53 | 0.59 |
| `parse_numbers` | 0.73 | 0.72 | 0.83 | **1.24** | 0.76 | **1.13** |
| `polymorphic_named_reads` | 0.59 | 0.59 | 0.24 | **1.22** | 0.62 | **1.09** |
| `promise_chain` | 0.69 | 0.69 | 0.58 | 0.64 | 0.71 | 0.60 |
| `promise_jobs` | 0.62 | 0.62 | 0.40 | 0.48 | 0.64 | 0.45 |
| `property_access` | 0.54 | 0.54 | 0.25 | **1.22** | 0.52 | **1.09** |
| `proxy_reads` | **1.19** | **1.17** | 0.25 | **1.22** | **1.32** | **1.06** |
| `records` | 0.53 | 0.53 | 0.52 | 0.61 | 0.55 | 0.58 |
| `reflect_bind` | 0.81 | 0.81 | 0.73 | **1.25** | 0.83 | **1.16** |
| `regexp_churn` | 0.70 | 0.70 | 0.72 | **1.31** | 0.70 | **1.16** |
| `regexp_copy_churn` | 0.84 | 0.84 | 0.68 | **1.31** | 0.85 | **1.17** |
| `regexp_flag_override_churn` | 0.68 | 0.68 | 0.84 | **1.32** | 0.68 | **1.24** |
| `regexp_replace` | 0.37 | 0.37 | 0.66 | **1.25** | 0.37 | **1.12** |
| `regexp_tokens` | **1.11** | **1.09** | 0.75 | **1.29** | **1.13** | **1.20** |
| `rest_arguments` | 0.69 | 0.69 | 0.76 | **1.25** | 0.68 | **1.13** |
| `retained_nested_closures` | 0.61 | 0.61 | 0.34 | 0.48 | 0.63 | 0.44 |
| `set_only` | 0.81 | 0.81 | 0.39 | 0.63 | 0.81 | 0.58 |
| `short_strings` | 0.81 | 0.81 | 0.51 | 0.80 | 0.80 | 0.74 |
| `sieve` | 0.50 | 0.50 | 0.36 | **1.00** | 0.50 | 0.90 |
| `small_arrays` | **1.12** | **1.11** | 0.62 | 0.78 | **1.14** | 0.73 |
| `sort_numbers` | 0.82 | 0.82 | 0.72 | **1.10** | 0.83 | **1.04** |
| `sort_strings` | 0.39 | 0.39 | 0.83 | **1.15** | 0.39 | **1.05** |
| `splice_middle` | 0.01 | 0.01 | 0.43 | **1.20** | 0.01 | **1.08** |
| `spread_custom` | **1.10** | 0.68 | 0.25 | **1.22** | **1.05** | **1.18** |
| `spread_dense` | 0.58 | 0.58 | 0.68 | **1.26** | 0.60 | **1.14** |
| `spread_objects` | 0.50 | 0.50 | 0.79 | **1.24** | 0.49 | **1.12** |
| `string_build` | 0.62 | 0.62 | 0.96 | **1.28** | 0.65 | **1.21** |
| `string_characters` | 0.87 | 0.87 | 0.24 | **1.20** | 0.85 | **1.11** |
| `string_methods` | 0.97 | 0.97 | 0.73 | **1.26** | **1.04** | **1.13** |
| `string_replace_all` | 0.48 | 0.48 | 0.74 | **1.25** | 0.51 | **1.11** |
| `switch_cases` | 0.82 | 0.82 | 0.25 | **1.23** | 0.81 | **1.17** |
| `symbols` | 0.69 | 0.68 | 0.25 | **1.23** | 0.68 | **1.12** |
| `template_text` | 0.63 | 0.62 | 0.79 | **1.23** | 0.63 | **1.13** |
| `tiny_expression` | 0.66 | 0.55 | 0.22 | **1.17** | 0.65 | **1.04** |
| `tiny_functions` | **1.47** | 0.75 | 0.25 | **1.20** | **1.46** | **1.12** |
| `try_catch_throw` | 0.39 | 0.40 | 0.70 | **1.26** | 0.39 | **1.13** |
| `try_finally` | 0.93 | 0.92 | 0.25 | **1.24** | 0.88 | **1.11** |
| `typed_array_bytes` | 0.77 | 0.77 | 0.25 | **1.23** | 0.78 | **1.11** |
| `typed_floats` | 0.71 | 0.71 | 0.30 | **1.22** | 0.70 | **1.14** |
| `utf16_text` | 0.95 | 0.93 | 0.86 | **1.26** | 0.97 | **1.17** |
| `weakmap` | **1.06** | **1.05** | 0.58 | 0.78 | **1.08** | 0.74 |
