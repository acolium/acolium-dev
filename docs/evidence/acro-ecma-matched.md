# acro-ecma and QuickJS-NG, built alike

The comparison of 2026-12-30 at `417a67d` between two programs with the same features and the same kind of build. It replaces the headline of the older [cells](acro-ecma-cells.md), where acro-ecma had `Intl` and `Temporal`, which QuickJS-NG lacks, and QuickJS-NG was built in a way that made it slower than it can be. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better.

**The goal, to be below QuickJS-NG in every cell and every metric, is met for the heap only.**

| Metric | Mean ratio | Cells below 1.00 | Mean, both ordered | Cells below 1.00, both ordered |
|---|---:|---:|---:|---:|
| Run time | 0.73 | 87 of 106 | 0.72 | 87 of 106 |
| Run time with start-up | 0.71 | 90 of 106 | 0.70 | 90 of 106 |
| Heap peak | 0.53 | 106 of 106 | 0.53 | 106 of 106 |
| Peak memory of the process | 1.09 | 18 of 106 | 1.02 | 19 of 106 |

"Ordered" means that the functions of the program lie in an order made for each engine from the same training scripts.

## How it is measured

```bash
scripts/acro-ecma-matched.sh                         # or with ACRO_MATCHED_ORDER=1; prints DIR
scripts/acro-ecma-cells.py --acro DIR/cell_acro --base DIR/cell_quickjs --rounds 15 --seconds 0.05 --jobs 2
```

- 106 scripts, each in processes of its own, with the engines in turns. A ratio is the median of the ratios of fifteen pairs, and the tables have the median of three such runs. The means of the three runs differ by at most 0.004. Means are geometric.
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

**Correctness of this build:** 45,962 of 45,962 Test262 files that need neither `Intl` nor `Temporal` pass, with no parity gap. The other 8,060 are listed as excluded, not as passed. QuickJS-NG passes 44,747 of the 45,962. The default build passes all 54,022.

## What is not below QuickJS-NG

### Time

Causes that are not marked as inferred come from counts of instructions with callgrind, for one build. "Instructions" is the ratio for a whole process.

| Cell | Run time | Repeats | With start-up | Both ordered | Instructions | Cause |
|---|---:|---:|---:|---:|---:|---|
| `tiny_functions` | **1.41** | 1.39–1.42 | 0.72 | **1.36** | 0.69 | Part of start-up is put off until first use. Below 1.00 with start-up. The rest is the first run of cold code. |
| `map_only` | **1.23** | 1.22–1.29 | **1.23** | **1.26** | 1.22 | Making and hashing 120,000 new strings as keys, and collections (over a tenth). |
| `iterator_helpers` | **1.23** | 1.22–1.24 | **1.15** | **1.26** | 1.12 | A generator and a callback are entered for each element. |
| `class_fields` | **1.20** | 1.20–1.21 | **1.20** | **1.17** | 1.19 | The field initializer is a call of its own through the general path, for each object. |
| `dataview` | **1.19** | 1.18–1.20 | **1.18** | **1.23** | 1.21 | The interpreter takes half: some 36 instructions for each bytecode. Was 1.41. |
| `finally_return` | **1.18** | 1.17–1.19 | **1.09** | **1.20** | 1.08 | All in the interpreter, without a single hot spot. |
| `proxy_reads` | **1.16** | 1.15–1.16 | **1.14** | **1.05** | – | Not profiled in this build. |
| `small_arrays` | **1.09** | 1.01–1.11 | **1.08** | **1.05** | 1.17 | Not analysed further. |
| `array_backward` | **1.08** | 1.08–1.09 | **1.07** | **1.09** | 1.18 | Not analysed further. |
| `map_order` | **1.08** | 1.07–1.08 | 0.69 | **1.03** | 0.69 | As `tiny_functions`: 25 µs, with part of the start-up. Below 1.00 with it. |
| `regexp_tokens` | **1.08** | 1.07–1.11 | **1.06** | **1.08** | 0.94 | Fewer instructions, but slower. Inferred: cold code. |
| `buffers_full` | **1.07** | 1.07–1.08 | **1.06** | **1.07** | 0.20 | QuickJS-NG frees a buffer at once by its count of references and reuses it. Here a collection finds it. Inferred. |
| `buffers_untouched` | **1.06** | 1.06–1.07 | **1.04** | **1.04** | – | As `buffers_full`. |
| `weakmap` | **1.05** | 1.04–1.05 | **1.04** | **1.03** | 1.49 | Nine collections take over a third of the instructions. |
| `bigint_math` | **1.04** | 1.04–1.04 | **1.01** | **1.01** | 1.05 | Not analysed further. |
| `bit_ops` | **1.02** | 1.02–1.04 | **1.02** | 0.99 | 1.12 | Not analysed further. |
| `spread_custom` | **1.02** | 1.01–1.02 | 0.65 | 0.98 | – | Level. |
| `eval_calls` | **1.01** | 1.01–1.03 | **1.00** | 0.99 | – | Level. |
| `date_number` | **1.01** | 0.99–1.01 | **1.00** | 0.97 | – | Level. |

Level, and not below 1.00 only when both are ordered: `dynamic_keys` 1.02, `map_churn` 1.02, `object_builtins` 1.00, `string_methods` 1.02.

### Peak memory of the process

- **Not below in 88 of 106 cells, or in 87 with both ordered.** The mean is 1.09, or 1.02 when ordered. The cells that are below are mostly those with a large heap.
- An idle process takes 4.0 MB against 3.6. With both ordered it is 3.00 against 3.06, which is level.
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
| `53f244b`, `53be253` | `SharedArrayBuffer[Symbol.species]`, and `'a'[5]` from the prototype | Two errors that Test262 does not cover |

**Tried and dropped:** testing a condition for a boolean in the interpreter loop first, which made most cells 1 to 3% slower.

## All cells

Medians of three runs. The last two columns are for both ordered. Bold is not below 1.00.

| Cell | Run time | With start-up | Heap | Process | Run time, ordered | Process, ordered |
|---|---:|---:|---:|---:|---:|---:|
| `array_backward` | **1.08** | **1.07** | 0.80 | **1.19** | **1.09** | **1.16** |
| `array_callbacks` | 0.86 | 0.85 | 0.99 | **1.20** | 0.86 | **1.13** |
| `array_literal_loop` | 0.46 | 0.46 | 0.76 | **1.21** | 0.46 | **1.07** |
| `array_methods` | 0.84 | 0.83 | 0.73 | **1.22** | 0.81 | **1.15** |
| `array_push_sum` | 0.76 | 0.76 | 0.58 | 0.86 | 0.75 | 0.79 |
| `array_queue` | 0.21 | 0.21 | 0.41 | **1.20** | 0.20 | **1.06** |
| `bigint_literal` | 0.90 | 0.87 | 0.71 | **1.22** | 0.86 | **1.21** |
| `bigint_math` | **1.04** | **1.01** | 0.78 | **1.23** | **1.01** | **1.24** |
| `bigint_small` | 0.83 | 0.82 | 0.25 | **1.20** | 0.82 | **1.17** |
| `binary_trees` | 0.84 | 0.83 | 0.90 | **1.23** | 0.82 | **1.15** |
| `bit_ops` | **1.02** | **1.02** | 0.25 | **1.19** | 0.99 | **1.09** |
| `buffer_retained` | 0.31 | 0.33 | 0.97 | 0.73 | 0.32 | 0.65 |
| `buffers_full` | **1.07** | **1.06** | 0.96 | **1.23** | **1.07** | **1.13** |
| `buffers_sparse` | 0.97 | 0.96 | 0.96 | **1.21** | 0.97 | **1.10** |
| `buffers_untouched` | **1.06** | **1.04** | 0.96 | **1.18** | **1.04** | **1.09** |
| `class_fields` | **1.20** | **1.20** | 0.69 | **1.22** | **1.17** | **1.15** |
| `closure_one_shot` | 0.37 | 0.37 | 0.71 | **1.20** | 0.35 | **1.11** |
| `closures` | 0.52 | 0.52 | 0.39 | 0.51 | 0.50 | 0.48 |
| `constructor_objects` | 0.58 | 0.58 | 0.79 | **1.24** | 0.54 | **1.10** |
| `csv` | 0.81 | 0.81 | 0.76 | **1.06** | 0.80 | **1.04** |
| `csv_quoted` | 0.60 | 0.59 | 0.58 | **1.13** | 0.61 | **1.08** |
| `csv_simple` | 0.79 | 0.79 | 0.80 | **1.13** | 0.71 | **1.05** |
| `dataview` | **1.19** | **1.18** | 0.25 | **1.20** | **1.23** | **1.10** |
| `date_format` | 0.96 | 0.96 | 0.74 | **1.23** | 0.94 | **1.20** |
| `date_number` | **1.01** | **1.00** | 0.74 | **1.23** | 0.97 | **1.13** |
| `destructure_spread` | 0.75 | 0.75 | 0.73 | **1.22** | 0.75 | **1.13** |
| `dynamic_function` | 0.80 | 0.80 | 0.73 | **1.22** | 0.78 | **1.14** |
| `dynamic_keys` | 0.91 | 0.91 | 0.67 | **1.21** | **1.02** | **1.18** |
| `eval_calls` | **1.01** | **1.00** | 0.69 | **1.23** | 0.99 | **1.17** |
| `fib_recursive` | 0.97 | 0.96 | 0.24 | **1.16** | 1.00 | **1.07** |
| `finally_normal` | 0.77 | 0.75 | 0.24 | **1.16** | 0.75 | **1.12** |
| `finally_return` | **1.18** | **1.09** | 0.25 | **1.17** | **1.20** | **1.13** |
| `for_in_keys` | 0.67 | 0.67 | 0.72 | **1.22** | 0.69 | **1.10** |
| `fresh` | 0.79 | 0.55 | 0.23 | **1.14** | 0.79 | **1.05** |
| `generator_for_of` | 0.90 | 0.89 | 0.34 | **1.20** | 0.89 | **1.10** |
| `generator_steps` | 0.80 | 0.79 | 0.68 | **1.21** | 0.80 | **1.13** |
| `getters_setters` | 0.78 | 0.78 | 0.25 | **1.18** | 0.76 | **1.10** |
| `idle` | 0.69 | 0.54 | 0.22 | **1.13** | 0.67 | 0.98 |
| `instances` | 0.77 | 0.77 | 0.59 | 0.78 | 0.73 | 0.74 |
| `iterator_helpers` | **1.23** | **1.15** | 0.39 | **1.23** | **1.26** | **1.17** |
| `js_iterator` | 0.73 | 0.73 | 0.74 | **1.21** | 0.73 | **1.18** |
| `json_roundtrip` | 0.70 | 0.70 | 0.61 | 0.86 | 0.70 | 0.80 |
| `json_rows` | 0.57 | 0.57 | 0.61 | 0.85 | 0.56 | 0.80 |
| `json_small` | 0.72 | 0.72 | 0.72 | **1.23** | 0.68 | **1.15** |
| `labelled_loops` | 0.95 | 0.91 | 0.24 | **1.18** | 0.94 | **1.09** |
| `large_accessors` | 0.88 | 0.87 | 0.94 | **1.26** | 0.90 | **1.23** |
| `large_array_literal` | 0.66 | 0.66 | 0.92 | **1.05** | 0.68 | **1.00** |
| `large_body` | 0.72 | 0.72 | 0.87 | **1.21** | 0.75 | **1.20** |
| `large_class` | 0.93 | 0.92 | 0.88 | **1.30** | 0.94 | **1.30** |
| `large_functions` | 0.85 | 0.85 | 0.86 | **1.17** | 0.87 | **1.15** |
| `large_longer_functions` | 0.80 | 0.80 | 0.72 | **1.08** | 0.78 | **1.08** |
| `large_nested_closures` | 0.85 | 0.84 | 0.91 | **1.14** | 0.85 | **1.12** |
| `large_object_literal` | 0.77 | 0.77 | 0.99 | **1.18** | 0.80 | **1.14** |
| `large_strict_module_style` | 0.89 | 0.88 | 0.80 | **1.18** | 0.89 | **1.14** |
| `linked_list` | 0.38 | 0.38 | 0.48 | 0.62 | 0.37 | 0.58 |
| `loop_arithmetic` | 0.60 | 0.60 | 0.25 | **1.19** | 0.61 | **1.11** |
| `map_churn` | 0.98 | 0.98 | 0.32 | **1.20** | **1.02** | **1.12** |
| `map_only` | **1.23** | **1.23** | 0.77 | 0.89 | **1.26** | 0.84 |
| `map_order` | **1.08** | 0.69 | 0.25 | **1.23** | **1.03** | **1.14** |
| `math_calls` | 0.90 | 0.90 | 0.25 | **1.17** | 0.89 | **1.03** |
| `matrix` | 0.53 | 0.53 | 0.45 | **1.21** | 0.54 | **1.07** |
| `method_calls` | 0.94 | 0.93 | 0.26 | **1.19** | 0.91 | **1.14** |
| `number_text` | 0.93 | 0.93 | 0.80 | **1.19** | 0.90 | **1.18** |
| `object_builtins` | 1.00 | 1.00 | 0.76 | **1.22** | **1.00** | **1.12** |
| `object_iterator` | 0.95 | 0.95 | 0.76 | **1.23** | 0.93 | **1.20** |
| `objects` | 0.47 | 0.47 | 0.51 | 0.64 | 0.48 | 0.59 |
| `parse_numbers` | 0.70 | 0.70 | 0.83 | **1.21** | 0.70 | **1.11** |
| `polymorphic_named_reads` | 0.58 | 0.57 | 0.24 | **1.19** | 0.58 | **1.08** |
| `promise_chain` | 0.66 | 0.66 | 0.58 | 0.63 | 0.65 | 0.61 |
| `promise_jobs` | 0.59 | 0.59 | 0.40 | 0.48 | 0.59 | 0.45 |
| `property_access` | 0.54 | 0.55 | 0.25 | **1.18** | 0.53 | **1.09** |
| `proxy_reads` | **1.16** | **1.14** | 0.25 | **1.18** | **1.05** | **1.06** |
| `records` | 0.51 | 0.51 | 0.52 | 0.61 | 0.52 | 0.58 |
| `reflect_bind` | 0.81 | 0.81 | 0.73 | **1.22** | 0.79 | **1.15** |
| `regexp_churn` | 0.69 | 0.68 | 0.71 | **1.28** | 0.67 | **1.14** |
| `regexp_copy_churn` | 0.77 | 0.77 | 0.68 | **1.26** | 0.76 | **1.16** |
| `regexp_flag_override_churn` | 0.66 | 0.66 | 0.84 | **1.30** | 0.64 | **1.24** |
| `regexp_replace` | 0.37 | 0.37 | 0.66 | **1.22** | 0.36 | **1.12** |
| `regexp_tokens` | **1.08** | **1.06** | 0.75 | **1.25** | **1.08** | **1.22** |
| `rest_arguments` | 0.82 | 0.82 | 0.76 | **1.22** | 0.81 | **1.13** |
| `retained_nested_closures` | 0.59 | 0.59 | 0.34 | 0.47 | 0.55 | 0.44 |
| `set_only` | 0.81 | 0.81 | 0.39 | 0.63 | 0.80 | 0.58 |
| `short_strings` | 0.82 | 0.82 | 0.51 | 0.79 | 0.81 | 0.74 |
| `sieve` | 0.49 | 0.49 | 0.36 | 0.99 | 0.48 | 0.89 |
| `small_arrays` | **1.09** | **1.08** | 0.62 | 0.77 | **1.05** | 0.73 |
| `sort_numbers` | 0.86 | 0.86 | 0.72 | **1.09** | 0.84 | **1.04** |
| `sort_strings` | 0.39 | 0.39 | 0.83 | **1.12** | 0.39 | **1.05** |
| `splice_middle` | 0.01 | 0.01 | 0.42 | **1.18** | 0.01 | **1.07** |
| `spread_custom` | **1.02** | 0.65 | 0.25 | **1.18** | 0.98 | **1.15** |
| `spread_dense` | 0.55 | 0.56 | 0.67 | **1.23** | 0.54 | **1.13** |
| `spread_objects` | 0.73 | 0.73 | 0.79 | **1.22** | 0.73 | **1.11** |
| `string_build` | 0.60 | 0.60 | 0.88 | **1.24** | 0.65 | **1.18** |
| `string_characters` | 0.88 | 0.88 | 0.24 | **1.17** | 0.83 | **1.09** |
| `string_methods` | 0.99 | 0.99 | 0.73 | **1.24** | **1.02** | **1.12** |
| `string_replace_all` | 0.52 | 0.52 | 0.74 | **1.23** | 0.50 | **1.10** |
| `switch_cases` | 0.80 | 0.80 | 0.25 | **1.19** | 0.79 | **1.14** |
| `symbols` | 0.72 | 0.71 | 0.25 | **1.19** | 0.67 | **1.11** |
| `template_text` | 0.60 | 0.59 | 0.79 | **1.21** | 0.62 | **1.12** |
| `tiny_expression` | 0.67 | 0.54 | 0.22 | **1.15** | 0.61 | **1.03** |
| `tiny_functions` | **1.41** | 0.72 | 0.25 | **1.17** | **1.36** | **1.10** |
| `try_catch_throw` | 0.39 | 0.39 | 0.70 | **1.23** | 0.38 | **1.12** |
| `try_finally` | 0.94 | 0.93 | 0.25 | **1.20** | 0.93 | **1.11** |
| `typed_array_bytes` | 0.78 | 0.78 | 0.25 | **1.19** | 0.78 | **1.09** |
| `typed_floats` | 0.70 | 0.71 | 0.30 | **1.19** | 0.69 | **1.15** |
| `utf16_text` | 0.99 | 0.97 | 0.86 | **1.23** | 0.96 | **1.14** |
| `weakmap` | **1.05** | **1.04** | 0.58 | 0.77 | **1.03** | 0.73 |
