# acro-ecma and QuickJS-NG, cell by cell

> **Superseded for the comparison with QuickJS-NG** by [the two engines built alike](acro-ecma-matched.md). Here acro-ecma includes `Intl` and `Temporal`, and QuickJS-NG was compiled by GCC with its assertions on, which makes it slower than its best build. The ratios of time here are therefore too favourable. This page remains for the history of the engine and the analysis of process memory.

106 scripts and four metrics, before (`c38e634`) and after (`1977a29`) the work of 2026-12-29 and 2026-12-30. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better. **Bold** ratios are not below 1.00.

| Metric | Mean ratio before | Mean ratio now | Cells below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Evaluation time | 0.81 | **0.64** | 75 of 106 | **101 of 106** |
| The same with the creation of the runtime | 0.83 | **0.62** | 74 of 106 | **102 of 106** |
| Heap peak | 1.50 | **0.51** | 49 of 106 | **106 of 106** |
| Peak memory of the process | 1.39 | **1.33** | 16 of 106 | **16 of 106** |

## How it is measured

`scripts/acro-ecma-cells.py` builds a program for each engine that links only that engine. Every sample is a process of its own, and the engines alternate. A ratio is the median of the ratios of fifteen pairs. That was repeated three times for the current engine, and the tables show the median of the three and their range. The mean is geometric. The heap is the peak of live `malloc` bytes, which repeats exactly or nearly so. Before and after were measured one after the other on the same idle machine (4 shared cores of an Intel Xeon at 2.60 GHz, Linux x86-64), with the release profile of the workspace. QuickJS-NG is the bundled copy in `vendor/rquickjs`, built at its usual optimization level.

```bash
cargo build --release -p acro-ecma --example cell_acro --example cell_quickjs
scripts/acro-ecma-cells.py --rounds 15 --seconds 0.05 --jobs 2 --csv target/cells.csv
```

The three repeats of a time ratio differ by 0.014 in the median cell, and by up to 0.09. Another build of the same code can differ more, see "Where the code lies". No ratio from 0.97 to 1.03 is a certain win or loss. The rows of `idle`, `fresh` and `tiny_*` take microseconds.

## What is still not below QuickJS-NG

**Time.** 101 of 106 cells are below 1.00. These are not:

| Cell | Start | `511da92` | Now | Repeats | With the runtime | Cause | Attempts | Status |
|---|---:|---:|---:|---:|---:|---|---|---|
| `tiny_functions` | 1.85 | 1.43 | **1.35** | 1.34–1.35 | 0.58 | First execution of cold code: 2,800 misses of the instruction cache and 1,700 mispredicted jumps in 20 µs. Parsing takes 24%, compiling 43%, running 27%. | Done: reused compiler state, lists without allocation, tokens outside the queue. Dropped: fewer allocations in `finish_fn`, as the rest are the tables of the function. Open: less distinct code for the first run. Compiling a function at its first call would not help, as all of its functions run. | Measured. Below 1.00 once the runtime is created too. |
| `buffers_full` | 4.73 | 1.06 | **1.07** | 1.06–1.07 | 1.06 | QuickJS-NG frees a 64 KB buffer by its count of references and reuses it at once. Here two take turns and a collection finds them. | Dropped: a cheaper test of old objects (no fewer instructions), fewer collections (a larger heap). Open: freeing a buffer that provably never left its frame. | The cause is inferred: with buffers of 1 KB, acro-ecma is 4% faster. |
| `iterator_helpers` | 3.97 | 1.02 | **1.04** | 1.04–1.05 | 1.01 | 3% fewer instructions than QuickJS-NG, but more misses of the instruction cache. | Done: chains of helpers run in one loop (3.97 at the start). Open: a smaller loop. | Measured. No proven cause for the last 4%. |
| `buffers_untouched` | 7.23 | 1.07 | **1.03** | 1.03–1.04 | 1.00 | As `buffers_full`. | As `buffers_full`. | As `buffers_full`. |
| `map_only` | 1.42 | 1.05 | **1.02** | 0.99–1.07 | 1.02 | 3% more instructions, over keys that are new strings. | Dropped: one entry for each bucket (4% faster, but `map_churn` 22% slower with four times the heap). | Level: the repeats lie on both sides of 1.00. |

Level with QuickJS-NG, as a ratio from 0.97 to 1.03 is no certain win: `map_churn` 1.00, `generator_for_of` 0.99, `map_order` 0.99, `utf16_text` 0.98.

**Where the code lies.** The time of loops depends on where the linker places `Vm::dispatch`. With the same instruction counts, `matrix` was at 0.50, 0.57 and now 0.51 in three builds, and `try_finally` at 0.68, 0.80 and 0.69. Stable Rust cannot set the place of a function, so a time ratio of such a cell is known to within some 15% between builds, although it repeats within 2% in one build. The gains of `matrix`, `try_finally`, `finally_normal` and `labelled_loops` since `511da92` are of this kind, not of the engine's work.

**Memory of the process.** 90 of 106 cells are not below 1.00, see the next section.

## Memory of the process for small programs

acro-ecma takes more resident memory than QuickJS-NG in small programs. That is an unmet part of the goal, and the [decision](../architecture/07-acro-ecma-engine.md#process-memory-of-small-programs) is to accept it for now. MB and KB are units of 1,024 here, except for sizes of files.

### Measured

**Peak of an idle process**, which creates a runtime and evaluates an empty script once. The first row is from the tables of this document (each value the median of fifteen, and nearly the same in every table). The second is a later measurement of the same programs on the same machine, twice fifteen.

| MB | acro-ecma | ordered | without `Intl` and `Temporal` | QuickJS-NG | ordered |
|---|---:|---:|---:|---:|---:|
| Tables | 5.1 | 4.0 | 4.4 | 3.5 | 3.1 |
| Later | 4.4 | 3.5 | 4.0 | 3.5 | 3.0 |

"Ordered" is linked with `scripts/acro-ecma-layout.sh`, and QuickJS-NG in the same way with an order of its own. The build without `Intl` and `Temporal` is from `b36f22d`, when the full one took 5.0. All programs with acro-ecma read some 0.5 MB lower in the later measurement, and QuickJS-NG did not. The cause is not known, so only values of one row can be compared.

**Where the resident memory is**, in KB, in the state of the second row. The process was held after its one run (medians of fifteen):

| | acro-ecma | QuickJS-NG | Difference |
|---|---:|---:|---:|
| Code of the program | 1,656 | 908 | +748 |
| Constants and other data of the program file | 748 | 244 | +504 |
| Heap and other anonymous memory | 80 | 228 | −148 |
| Libraries of the system | 2,076 | 2,108 | −32 |
| Stack | 40 | 32 | +8 |
| All | 4,596 | 3,564 | +1,032 |
| Of these, private and written to | 264 | 364 | −100 |

- **It is not the JavaScript heap,** which peaks at 39 KB in the idle cell, against 179 KB.
- **It is not private memory,** of which acro-ecma has less.
- **It is pages of the program file.** An idle run executes 204 KB of functions, but they lie in 31 different blocks of 64 KB. Constants are read in some 40 pages, in 13 blocks.
- **The program is larger:** 9.9 million bytes against 1.6. The constants are 6.3 MB against 0.1, and the code is 2.8 MB against 1.1. Without `Intl` and `Temporal` the file has 3.1 million bytes, 0.5 MB of constants and 2.2 MB of code, so the rest of the engine has about twice the code of QuickJS-NG.
- **QuickJS-NG has Unicode data too,** in compact tables (`libunicode-table.h` in `vendor/rquickjs`), for `\p{…}`, case and normalization. What it lacks is `Intl`, `Temporal` and their locale, calendar and time zone data.

### Inferred

- The kernel maps the pages around each place that is touched, in blocks of up to 64 KB. Scattered functions and constants therefore keep much more of the file resident than they use. That the same functions take 1.0 MB less code when they lie together supports this.
- A larger program gives them more room to scatter. How much of the gap comes from the size alone was not measured.
- File pages are clean. Processes that run the same program can share them, and the system can drop and read them again. For several processes, or when memory is short, the gap should count for less than its size says. That was not measured.

### What was tried

| | Mean ratio of 106 cells | Cells below 1.00 | Idle, from the tables |
|---|---:|---:|---|
| Default | 1.33 | 16 | 5.1 MB against 3.5 |
| Ordered, against QuickJS-NG as it is | 1.19 | 17 | 4.1 MB against 3.5 |
| Both ordered | 1.18 | 17 | 4.0 MB against 3.1 |
| Without `Intl` and `Temporal`, at `b36f22d` (1.34 with them) | 1.16 | 17 | 4.4 MB against 3.5 |

- **Ordering** puts the functions that ordinary scripts run next to each other. It learns them from workloads that are not among these cells, and does not change the code. It needs valgrind and LLD, so it is optional. The second row had an earlier order, without the functions that start the program. In the later measurement an ordered idle process is level with QuickJS-NG as it is (3.5 MB each), but not with an ordered one.
- **Leaving out `Intl` and `Temporal`** was a build for this measurement and was not kept. The mean time did not change.
- **Both together were not measured.** Their gains may overlap, so they must not be added up.
- Grouping the large constant tables changed nothing, and neither did more code generation units (16, 64 and 256).

### Corrections

- An idle process was given as 5.9 MB against 3.9, or 4.8 against 3.5 when ordered, and its private memory as 1.0 MB against 0.7. **Those values are not of an idle process.** They were read while the measuring program created runtimes in a loop and stored a time for each, which takes more memory for the faster engine. Read after one run, acro-ecma has less private memory than QuickJS-NG. The 106 cells run each script once and are not affected.
- An earlier version said that only a much smaller engine would help. Ordering shows that this is wrong.
- An earlier version said that QuickJS-NG lacks Unicode data. It does not.

## Compiling: what was found, and what was changed

The script that sets up the browser's DOM (2,100 lines, with a small stand-in for the bridge) takes 4.84 ms, where it took 5.43 ms at `511da92` and QuickJS-NG takes 5.22 (medians of seven runs). Its heap peak is 0.67 MB, and that of QuickJS-NG 1.02.

- **An assumption that was wrong:** repeated walks over the syntax tree were thought to dominate. They take 4 to 10% of compiling, and building and freeing the tree 2 to 4%. The lexer takes 18 to 25%, the allocator 17 to 27%, the emitter about 20% and the parser about 15%. A compiler of one pass without a tree could therefore save little, and was not built.
- **A faster allocator** was tried first: one that never frees and only moves a pointer makes the DOM script 5% faster. Allocating less often gave more, as the lists were also cleared, grown and freed: 13,100 allocations instead of 19,300.
- **Kept:** plain text is scanned a byte at a time (`4d5d0c2`); arguments and walks need no lists of their own (`cad1699`); the current token and the next one are outside the queue (`01bc448`); the state of the compiler goes from one function to the next (`882d659`); the first realm reserves its tables at once (`ba3a711`, 9% off the creation of a runtime).
- **Not built, only considered:** compiling a function at its first call. It helps no cell that is behind. In page scripts, where many functions never run, it could save part of the emitter, the allocator and the name walks, but not the lexer and the parser, which are a third of the DOM script. That is an estimate. Early errors are found while code is made, so they would need a walk of their own.

## What became slower

- `retained_nested_closures` takes some 15% longer than before, at half the time of QuickJS-NG, with a heap 20% smaller. More of its collections find enough dead to move the rest. Longer waits between them repaired it, but made other scripts slower or larger than they were.
- `loop_arithmetic` went from 0.52 to 0.59, `set_only` from 0.70 to 0.74 and `weakmap` from 0.87 to 0.94. All remain below QuickJS-NG. Such differences are as large as those between two builds of the same code (see "Where the code lies").
- `try_catch_throw` went from 0.22 to 0.29 when errors began to note their calls, and a unit of many functions takes 1 to 4% more instructions to compile and 2 to 7% more heap, for the positions of its calls. That is the price of `error.stack`.
- `buffer_retained` is at 0.52, from 1.03 at the start, but was at 0.36 at `aa0ef47`. The engine executes the same instructions. The C allocator gives memory back to the system between runs, or not, by what lies at its top, and each run then takes 113 page faults instead of 43 (QuickJS-NG: 133).

## All cells

The heap is in KB of 1,024 bytes.

| Cell | Time, ms: before | now | QuickJS-NG | Ratio before | now | Repeats | Heap, KB: before | now | QuickJS-NG | Ratio before | now | Process ratio before | now | Both ordered |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `idle` | 0.002 | 0.001 | 0.002 | **1.12** | 0.58 | 0.55–0.59 | 153 | 39 | 179 | 0.85 | 0.22 | **1.45** | **1.46** | **1.28** |
| `fib_recursive` | 9.67 | 8.46 | 10.37 | 0.84 | 0.81 | 0.81–0.82 | 154 | 43 | 183 | 0.84 | 0.24 | **1.48** | **1.50** | **1.29** |
| `loop_arithmetic` | 58.43 | 55.38 | 93.98 | 0.52 | 0.59 | 0.59–0.59 | 154 | 43 | 180 | 0.85 | 0.24 | **1.51** | **1.52** | **1.29** |
| `property_access` | 39.58 | 34.21 | 86.50 | 0.45 | 0.40 | 0.40–0.40 | 155 | 44 | 184 | 0.84 | 0.24 | **1.50** | **1.51** | **1.32** |
| `constructor_objects` | 68.47 | 58.66 | 114.88 | 0.57 | 0.51 | 0.51–0.51 | 664 | 143 | 185 | **3.59** | 0.77 | **1.63** | **1.53** | **1.36** |
| `array_push_sum` | 22.16 | 20.80 | 32.37 | 0.66 | 0.64 | 0.64–0.65 | 3,494 | 2,903 | 5,039 | 0.69 | 0.58 | 0.95 | **1.01** | 0.88 |
| `closures` | 26.72 | 25.79 | 61.35 | 0.43 | 0.41 | 0.41–0.42 | 10,403 | 8,234 | 21,286 | 0.49 | 0.39 | 0.55 | 0.56 | 0.51 |
| `string_build` | 1.14 | 1.03 | 2.03 | 0.56 | 0.51 | 0.51–0.51 | 566 | 197 | 225 | **2.52** | 0.87 | **1.56** | **1.54** | **1.39** |
| `closure_one_shot` | 10.05 | 8.05 | 28.05 | 0.36 | 0.29 | 0.29–0.29 | 760 | 127 | 184 | **4.12** | 0.69 | **1.63** | **1.53** | **1.32** |
| `regexp_churn` | 0.854 | 0.775 | 1.33 | 0.64 | 0.58 | 0.57–0.58 | 251 | 133 | 192 | **1.31** | 0.70 | **1.57** | **1.56** | **1.36** |
| `regexp_copy_churn` | 6.57 | 6.13 | 10.26 | 0.64 | 0.59 | 0.59–0.60 | 664 | 124 | 188 | **3.53** | 0.66 | **1.66** | **1.57** | **1.35** |
| `regexp_flag_override_churn` | 4.70 | 4.67 | 9.02 | 0.52 | 0.51 | 0.50–0.52 | 640 | 156 | 192 | **3.34** | 0.81 | **1.69** | **1.59** | **1.43** |
| `polymorphic_named_reads` | 22.86 | 22.15 | 41.26 | 0.55 | 0.54 | 0.52–0.54 | 155 | 44 | 187 | 0.83 | 0.23 | **1.50** | **1.51** | **1.30** |
| `retained_nested_closures` | 28.78 | 33.26 | 70.31 | 0.42 | 0.49 | 0.47–0.51 | 7,496 | 6,111 | 18,044 | 0.42 | 0.34 | 0.55 | 0.53 | 0.47 |
| `for_in_keys` | 25.67 | 20.17 | 35.62 | 0.71 | 0.57 | 0.57–0.57 | 708 | 134 | 192 | **3.69** | 0.70 | **1.65** | **1.52** | **1.33** |
| `generator_steps` | 19.09 | 15.59 | 31.01 | 0.62 | 0.50 | 0.50–0.51 | 754 | 125 | 188 | **4.01** | 0.66 | **1.64** | **1.55** | **1.28** |
| `destructure_spread` | 28.40 | 22.44 | 41.57 | 0.65 | 0.53 | 0.52–0.54 | 637 | 134 | 189 | **3.37** | 0.71 | **1.65** | **1.54** | **1.29** |
| `typed_array_bytes` | 47.01 | 22.96 | 30.30 | 0.76 | 0.76 | 0.74–0.79 | 155 | 44 | 180 | 0.86 | 0.25 | **1.52** | **1.52** | **1.33** |
| `string_characters` | 15.92 | 13.77 | 16.37 | 0.92 | 0.83 | 0.83–0.84 | 155 | 44 | 188 | 0.82 | 0.23 | **1.50** | **1.50** | **1.29** |
| `array_backward` | 7.21 | 6.19 | 6.90 | **1.01** | 0.90 | 0.88–0.91 | 587 | 215 | 271 | **2.16** | 0.79 | **1.57** | **1.50** | **1.32** |
| `array_callbacks` | 5.61 | 5.54 | 8.04 | 0.69 | 0.68 | 0.68–0.70 | 668 | 221 | 231 | **2.89** | 0.96 | **1.62** | **1.54** | **1.23** |
| `array_literal_loop` | 9.60 | 7.72 | 17.42 | 0.52 | 0.44 | 0.44–0.44 | 633 | 135 | 184 | **3.45** | 0.74 | **1.62** | **1.53** | **1.31** |
| `array_methods` | 30.98 | 28.09 | 39.06 | 0.70 | 0.72 | 0.72–0.73 | 681 | 130 | 185 | **3.68** | 0.71 | **1.66** | **1.52** | **1.27** |
| `array_queue` | 10.05 | 5.72 | 27.63 | 0.27 | 0.21 | 0.20–0.21 | 197 | 87 | 212 | 0.93 | 0.41 | **1.51** | **1.51** | **1.31** |
| `bigint_literal` | 17.44 | 2.59 | 3.60 | **4.73** | 0.71 | 0.71–0.72 | 708 | 127 | 184 | **3.85** | 0.69 | **1.61** | **1.54** | **1.38** |
| `bigint_math` | 1.79 | 1.28 | 1.34 | **1.33** | 0.95 | 0.95–0.96 | 634 | 143 | 188 | **3.38** | 0.76 | **1.64** | **1.56** | **1.46** |
| `bigint_small` | 4.67 | 3.46 | 4.47 | 0.99 | 0.77 | 0.77–0.77 | 154 | 44 | 184 | 0.84 | 0.24 | **1.53** | **1.53** | **1.31** |
| `binary_trees` | 25.72 | 23.40 | 33.31 | 0.74 | 0.69 | 0.68–0.70 | 1,103 | 591 | 666 | **1.66** | 0.89 | **1.56** | **1.52** | **1.31** |
| `bit_ops` | 32.22 | 22.78 | 32.56 | 0.97 | 0.70 | 0.69–0.71 | 155 | 45 | 181 | 0.86 | 0.25 | **1.50** | **1.50** | **1.34** |
| `buffer_retained` | 0.469 | 0.242 | 0.458 | **1.03** | 0.52 | 0.52–0.54 | 5,171 | 4,156 | 4,313 | **1.20** | 0.96 | **1.42** | 0.89 | 0.73 |
| `buffers_full` | 19.48 | 4.36 | 4.11 | **4.73** | **1.07** | 1.06–1.07 | 819 | 232 | 247 | **3.32** | 0.94 | **1.61** | **1.53** | **1.29** |
| `buffers_sparse` | 16.96 | 2.28 | 2.36 | **7.25** | 0.96 | 0.95–0.97 | 819 | 232 | 247 | **3.32** | 0.94 | **1.62** | **1.51** | **1.29** |
| `buffers_untouched` | 17.39 | 2.41 | 2.34 | **7.23** | **1.03** | 1.03–1.04 | 819 | 232 | 243 | **3.37** | 0.95 | **1.60** | **1.48** | **1.30** |
| `class_fields` | 16.23 | 15.06 | 18.31 | 0.81 | 0.82 | 0.82–0.82 | 669 | 125 | 187 | **3.58** | 0.67 | **1.63** | **1.51** | **1.34** |
| `csv` | 14.67 | 12.52 | 19.04 | 0.73 | 0.66 | 0.65–0.66 | 2,438 | 1,873 | 2,731 | 0.89 | 0.69 | **1.20** | **1.22** | **1.07** |
| `csv_quoted` | 12.97 | 11.51 | 17.96 | 0.67 | 0.64 | 0.63–0.65 | 883 | 664 | 1,309 | 0.67 | 0.51 | **1.33** | **1.32** | **1.23** |
| `csv_simple` | 9.78 | 8.42 | 13.74 | 0.69 | 0.61 | 0.61–0.62 | 1,721 | 1,213 | 1,838 | 0.94 | 0.66 | **1.34** | **1.31** | **1.16** |
| `dataview` | 12.69 | 8.41 | 8.80 | **1.42** | 0.96 | 0.95–0.96 | 155 | 44 | 181 | 0.86 | 0.25 | **1.52** | **1.51** | **1.35** |
| `date_format` | 12.48 | 8.17 | 9.74 | **1.26** | 0.84 | 0.82–0.85 | 633 | 130 | 181 | **3.50** | 0.72 | **1.67** | **1.56** | **1.37** |
| `date_number` | 6.88 | 6.37 | 7.85 | 0.87 | 0.81 | 0.81–0.82 | 702 | 132 | 184 | **3.82** | 0.72 | **1.69** | **1.54** | **1.31** |
| `dynamic_function` | 10.49 | 5.90 | 7.95 | **1.32** | 0.74 | 0.74–0.74 | 614 | 131 | 184 | **3.34** | 0.71 | **1.68** | **1.54** | **1.30** |
| `dynamic_keys` | 7.76 | 7.98 | 9.11 | 0.84 | 0.87 | 0.87–0.88 | 742 | 157 | 253 | **2.93** | 0.62 | **1.61** | **1.51** | **1.37** |
| `eval_calls` | 5.62 | 4.73 | 5.01 | **1.12** | 0.94 | 0.94–0.96 | 622 | 125 | 187 | **3.32** | 0.67 | **1.66** | **1.55** | **1.44** |
| `finally_normal` | 2.83 | 2.67 | 4.56 | 0.62 | 0.58 | 0.58–0.59 | 154 | 43 | 184 | 0.84 | 0.23 | **1.46** | **1.48** | **1.33** |
| `finally_return` | 1.19 | 1.11 | 1.24 | 0.93 | 0.89 | 0.89–0.89 | 157 | 45 | 188 | 0.83 | 0.24 | **1.47** | **1.49** | **1.35** |
| `fresh` | 0.010 | 0.004 | 0.005 | **1.52** | 0.81 | 0.80–0.82 | 153 | 41 | 183 | 0.83 | 0.23 | **1.46** | **1.47** | **1.23** |
| `generator_for_of` | 6.36 | 5.99 | 6.06 | **1.04** | 0.99 | 0.99–1.00 | 169 | 61 | 184 | 0.92 | 0.33 | **1.52** | **1.50** | **1.22** |
| `getters_setters` | 22.19 | 16.42 | 22.70 | 0.95 | 0.73 | 0.71–0.73 | 156 | 45 | 184 | 0.85 | 0.25 | **1.51** | **1.49** | **1.31** |
| `instances` | 23.83 | 23.87 | 35.73 | 0.66 | 0.66 | 0.66–0.69 | 6,270 | 4,897 | 8,261 | 0.76 | 0.59 | 0.86 | 0.87 | 0.80 |
| `iterator_helpers` | 7.19 | 1.87 | 1.80 | **3.97** | **1.04** | 1.04–1.05 | 757 | 72 | 188 | **4.03** | 0.38 | **1.64** | **1.55** | **1.32** |
| `js_iterator` | 8.50 | 6.62 | 11.74 | 0.72 | 0.57 | 0.56–0.57 | 754 | 133 | 184 | **4.10** | 0.72 | **1.62** | **1.52** | **1.44** |
| `json_roundtrip` | 13.16 | 13.07 | 21.64 | 0.61 | 0.61 | 0.54–0.61 | 2,968 | 2,884 | 4,909 | 0.60 | 0.59 | 0.98 | 0.97 | 0.85 |
| `json_rows` | 11.65 | 12.15 | 25.52 | 0.46 | 0.48 | 0.47–0.51 | 3,340 | 3,228 | 5,476 | 0.61 | 0.59 | 0.95 | 0.96 | 0.84 |
| `json_small` | 22.77 | 20.93 | 38.36 | 0.64 | 0.56 | 0.56–0.58 | 653 | 131 | 188 | **3.48** | 0.70 | **1.68** | **1.53** | **1.37** |
| `labelled_loops` | 1.45 | 1.42 | 1.81 | 0.80 | 0.78 | 0.78–0.80 | 154 | 44 | 185 | 0.84 | 0.24 | **1.52** | **1.51** | **1.38** |
| `linked_list` | 12.84 | 10.81 | 38.59 | 0.37 | 0.30 | 0.30–0.31 | 7,071 | 5,823 | 12,018 | 0.59 | 0.48 | 0.69 | 0.69 | 0.63 |
| `map_churn` | 41.81 | 30.04 | 30.01 | **1.28** | 1.00 | 0.99–1.01 | 686 | 60 | 189 | **3.63** | 0.32 | **1.64** | **1.51** | **1.33** |
| `map_only` | 48.94 | 36.01 | 37.11 | **1.42** | **1.02** | 0.99–1.07 | 6,170 | 6,384 | 9,213 | 0.67 | 0.69 | 0.90 | 0.92 | 0.84 |
| `map_order` | 0.035 | 0.025 | 0.025 | **1.40** | 0.99 | 0.98–1.00 | 156 | 44 | 191 | 0.82 | 0.23 | **1.50** | **1.49** | **1.30** |
| `math_calls` | 29.68 | 29.54 | 37.15 | 0.79 | 0.79 | 0.78–0.81 | 155 | 45 | 181 | 0.86 | 0.25 | **1.50** | **1.51** | **1.24** |
| `matrix` | 2.96 | 2.75 | 5.45 | 0.56 | 0.51 | 0.49–0.51 | 242 | 106 | 238 | **1.01** | 0.45 | **1.50** | **1.51** | **1.30** |
| `method_calls` | 13.32 | 12.58 | 15.75 | 0.83 | 0.79 | 0.78–0.79 | 160 | 49 | 191 | 0.84 | 0.25 | **1.48** | **1.50** | **1.34** |
| `number_text` | 20.00 | 18.19 | 21.71 | 0.92 | 0.83 | 0.83–0.83 | 683 | 146 | 188 | **3.64** | 0.78 | **1.63** | **1.53** | **1.37** |
| `object_builtins` | 54.64 | 51.05 | 51.95 | **1.03** | 0.83 | 0.82–0.92 | 696 | 136 | 187 | **3.72** | 0.73 | **1.69** | **1.52** | **1.34** |
| `object_iterator` | 7.75 | 6.43 | 8.09 | 0.95 | 0.79 | 0.78–0.80 | 756 | 135 | 184 | **4.10** | 0.74 | **1.63** | **1.51** | **1.46** |
| `objects` | 18.25 | 16.34 | 40.86 | 0.44 | 0.39 | 0.37–0.40 | 6,824 | 6,267 | 12,357 | 0.55 | 0.51 | 0.73 | 0.71 | 0.64 |
| `parse_numbers` | 13.21 | 12.52 | 20.11 | 0.64 | 0.62 | 0.62–0.63 | 683 | 146 | 180 | **3.80** | 0.81 | **1.65** | **1.54** | **1.29** |
| `promise_chain` | 20.77 | 18.09 | 33.85 | 0.60 | 0.53 | 0.53–0.55 | 10,091 | 8,911 | 15,492 | 0.65 | 0.58 | 0.69 | 0.69 | 0.64 |
| `promise_jobs` | 27.33 | 22.98 | 44.14 | 0.61 | 0.51 | 0.50–0.52 | 7,561 | 7,807 | 19,756 | 0.38 | 0.40 | 0.51 | 0.53 | 0.48 |
| `proxy_reads` | 9.88 | 4.96 | 6.18 | **1.61** | 0.80 | 0.80–0.80 | 680 | 46 | 188 | **3.61** | 0.24 | **1.65** | **1.49** | **1.31** |
| `records` | 21.21 | 20.27 | 45.42 | 0.47 | 0.44 | 0.42–0.45 | 9,704 | 8,764 | 17,721 | 0.55 | 0.49 | 0.64 | 0.64 | 0.59 |
| `reflect_bind` | 30.08 | 28.60 | 48.95 | 0.62 | 0.58 | 0.57–0.59 | 701 | 133 | 188 | **3.73** | 0.71 | **1.63** | **1.53** | **1.33** |
| `regexp_replace` | 4.45 | 4.23 | 12.68 | 0.35 | 0.33 | 0.33–0.34 | 721 | 157 | 252 | **2.86** | 0.62 | **1.62** | **1.53** | **1.31** |
| `regexp_tokens` | 2.73 | 2.64 | 3.19 | 0.86 | 0.83 | 0.82–0.83 | 665 | 139 | 192 | **3.47** | 0.73 | **1.68** | **1.59** | **1.42** |
| `rest_arguments` | 22.36 | 20.26 | 25.74 | 0.87 | 0.79 | 0.79–0.79 | 677 | 134 | 181 | **3.74** | 0.74 | **1.67** | **1.53** | **1.39** |
| `set_only` | 22.92 | 25.23 | 34.14 | 0.70 | 0.74 | 0.74–0.83 | 3,940 | 3,874 | 9,878 | 0.40 | 0.39 | 0.70 | 0.71 | 0.63 |
| `short_strings` | 14.64 | 13.69 | 21.45 | 0.69 | 0.65 | 0.64–0.68 | 4,514 | 3,620 | 8,658 | 0.52 | 0.42 | 0.77 | 0.78 | 0.70 |
| `sieve` | 9.50 | 8.76 | 17.06 | 0.57 | 0.52 | 0.50–0.52 | 959 | 843 | 2,339 | 0.41 | 0.36 | **1.19** | **1.20** | **1.02** |
| `small_arrays` | 39.85 | 29.01 | 36.15 | **1.06** | 0.80 | 0.79–0.81 | 8,541 | 6,539 | 10,624 | 0.80 | 0.62 | 0.86 | 0.85 | 0.77 |
| `sort_numbers` | 26.14 | 23.66 | 27.75 | 0.86 | 0.85 | 0.84–0.86 | 2,055 | 1,885 | 2,623 | 0.78 | 0.72 | **1.26** | **1.30** | **1.17** |
| `sort_strings` | 3.05 | 2.73 | 5.73 | 0.51 | 0.48 | 0.47–0.49 | 1,374 | 1,216 | 1,654 | 0.83 | 0.73 | **1.32** | **1.33** | **1.15** |
| `splice_middle` | 4.03 | 3.93 | 388.80 | 0.01 | 0.01 | 0.01–0.01 | 596 | 172 | 405 | **1.47** | 0.42 | **1.57** | **1.47** | **1.22** |
| `spread_custom` | 0.027 | 0.018 | 0.019 | **1.43** | 0.95 | 0.94–0.95 | 156 | 45 | 184 | 0.85 | 0.25 | **1.47** | **1.48** | **1.27** |
| `spread_dense` | 15.48 | 10.85 | 27.38 | 0.55 | 0.40 | 0.40–0.40 | 619 | 123 | 188 | **3.30** | 0.66 | **1.62** | **1.53** | **1.29** |
| `spread_objects` | 10.66 | 9.67 | 15.05 | 0.70 | 0.64 | 0.64–0.64 | 663 | 140 | 183 | **3.61** | 0.76 | **1.63** | **1.52** | **1.31** |
| `string_methods` | 25.84 | 22.60 | 26.25 | 0.97 | 0.85 | 0.77–0.85 | 708 | 131 | 187 | **3.79** | 0.70 | **1.64** | **1.56** | **1.33** |
| `string_replace_all` | 3.56 | 3.59 | 8.65 | 0.41 | 0.41 | 0.41–0.42 | 405 | 130 | 182 | **2.23** | 0.72 | **1.57** | **1.55** | **1.32** |
| `switch_cases` | 10.38 | 10.50 | 16.89 | 0.63 | 0.63 | 0.62–0.63 | 157 | 45 | 184 | 0.85 | 0.24 | **1.51** | **1.50** | **1.39** |
| `symbols` | 9.03 | 7.07 | 12.39 | 0.72 | 0.57 | 0.57–0.57 | 155 | 44 | 184 | 0.84 | 0.24 | **1.50** | **1.51** | **1.38** |
| `template_text` | 7.43 | 7.24 | 13.26 | 0.56 | 0.55 | 0.54–0.55 | 739 | 139 | 180 | **4.11** | 0.77 | **1.63** | **1.54** | **1.34** |
| `tiny_expression` | 0.005 | 0.002 | 0.003 | **1.26** | 0.62 | 0.62–0.63 | 153 | 39 | 179 | 0.85 | 0.22 | **1.43** | **1.43** | **1.29** |
| `tiny_functions` | 0.031 | 0.021 | 0.016 | **1.85** | **1.35** | 1.34–1.35 | 156 | 45 | 187 | 0.83 | 0.24 | **1.49** | **1.49** | **1.22** |
| `try_catch_throw` | 2.98 | 3.83 | 13.46 | 0.22 | 0.29 | 0.29–0.29 | 703 | 125 | 185 | **3.81** | 0.68 | **1.67** | **1.53** | **1.28** |
| `try_finally` | 5.77 | 5.29 | 7.71 | 0.75 | 0.69 | 0.69–0.70 | 155 | 44 | 184 | 0.84 | 0.24 | **1.50** | **1.52** | **1.36** |
| `typed_floats` | 8.35 | 8.40 | 12.52 | 0.65 | 0.67 | 0.67–0.67 | 166 | 56 | 196 | 0.85 | 0.29 | **1.50** | **1.51** | **1.31** |
| `utf16_text` | 7.08 | 5.45 | 5.61 | **1.23** | 0.98 | 0.97–0.99 | 1,030 | 214 | 250 | **4.11** | 0.85 | **1.65** | **1.55** | **1.33** |
| `weakmap` | 23.69 | 23.60 | 25.16 | 0.87 | 0.94 | 0.94–0.95 | 5,172 | 4,782 | 8,197 | 0.63 | 0.58 | 0.84 | 0.87 | 0.82 |
| `large_functions` | 8.93 | 5.51 | 6.68 | **1.32** | 0.84 | 0.82–0.84 | 4,427 | 2,401 | 2,843 | **1.56** | 0.84 | **1.55** | **1.33** | **1.25** |
| `large_longer_functions` | 19.24 | 13.70 | 18.44 | **1.01** | 0.74 | 0.74–0.77 | 5,219 | 2,524 | 3,550 | **1.47** | 0.71 | **1.59** | **1.24** | **1.15** |
| `large_class` | 6.56 | 4.34 | 4.67 | **1.39** | 0.93 | 0.92–0.94 | 3,097 | 1,831 | 2,140 | **1.45** | 0.86 | **1.48** | **1.48** | **1.44** |
| `large_accessors` | 6.20 | 4.11 | 4.57 | **1.32** | 0.90 | 0.89–0.91 | 2,388 | 1,598 | 1,748 | **1.37** | 0.91 | **1.47** | **1.49** | **1.39** |
| `large_nested_closures` | 6.20 | 4.19 | 5.25 | **1.14** | 0.80 | 0.78–0.80 | 3,312 | 2,015 | 2,227 | **1.49** | 0.90 | **1.52** | **1.34** | **1.24** |
| `large_object_literal` | 6.61 | 5.85 | 7.68 | 0.84 | 0.77 | 0.76–0.79 | 2,773 | 1,788 | 1,970 | **1.41** | 0.91 | **1.46** | **1.35** | **1.27** |
| `large_array_literal` | 22.49 | 18.38 | 26.58 | 0.84 | 0.69 | 0.68–0.70 | 7,686 | 6,068 | 6,911 | **1.11** | 0.88 | **1.31** | **1.14** | **1.04** |
| `large_body` | 16.05 | 12.17 | 18.27 | 0.88 | 0.68 | 0.67–0.70 | 4,190 | 2,471 | 2,838 | **1.48** | 0.87 | **1.56** | **1.41** | **1.31** |
| `large_strict_module_style` | 14.09 | 9.48 | 10.87 | **1.27** | 0.87 | 0.86–0.88 | 4,314 | 1,926 | 2,446 | **1.76** | 0.79 | **1.70** | **1.38** | **1.29** |
