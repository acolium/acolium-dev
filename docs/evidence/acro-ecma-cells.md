# acro-ecma and QuickJS-NG, cell by cell

106 scripts and four metrics, before (`c38e634`) and after (`511da92`) the work of 2026-12-29 and 2026-12-30. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better. **Bold** ratios are not below 1.00.

| Metric | Mean ratio before | Mean ratio now | Cells below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Evaluation time | 0.81 | **0.66** | 75 of 106 | **96 of 106** |
| The same with the creation of the runtime | 0.83 | **0.64** | 74 of 106 | **101 of 106** |
| Heap peak | 1.50 | **0.52** | 49 of 106 | **106 of 106** |
| Peak memory of the process | 1.39 | **1.34** | 16 of 106 | **16 of 106** |

## How it is measured

`scripts/acro-ecma-cells.py` builds a program for each engine that links only that engine. Every sample is a process of its own, and the engines alternate. A ratio is the median of the ratios of fifteen pairs, and the mean is geometric. The heap is the peak of live `malloc` bytes, which repeats exactly or nearly so. Before and after were measured one after the other on the same idle machine (4 shared cores of an Intel Xeon at 2.60 GHz, Linux x86-64), with the release profile of the workspace. QuickJS-NG is the bundled copy in `vendor/rquickjs`, built at its usual optimization level.

```bash
cargo build --release -p acro-ecma --example cell_acro --example cell_quickjs
scripts/acro-ecma-cells.py --rounds 15 --seconds 0.05 --jobs 2 --csv target/cells.csv
```

Times vary by a few percent between runs. No ratio from 0.97 to 1.03 is a certain win or loss. The rows of `idle`, `fresh` and `tiny_*` take microseconds.

## What is still not below QuickJS-NG

**Time.** These cells are at or above 1.00: `tiny_functions` 1.43, `map_order` 1.11, `buffers_untouched` 1.07, `buffers_full` 1.06, `map_only` 1.05, `spread_custom` 1.03, `large_class` 1.02, `iterator_helpers` 1.02, `map_churn` 1.02, `large_strict_module_style` 1.00.

- `tiny_functions`, `map_order`, `spread_custom`: 20 to 27 microseconds in total. They execute fewer instructions than QuickJS-NG, but most of them for the first time, and make the built-ins that they use. With the creation of the runtime included they are at 0.63, 0.61 and 0.57.
- `buffers_full`, `buffers_untouched`: a collection finds the dead 64 KB buffers, so that a few take turns, where QuickJS-NG reuses one at once. Fewer collections would cost the lead in heap.
- `map_only`: 3% more instructions than QuickJS-NG, over keys that are strings. It varies between 1.03 and 1.13. A table with one entry for each bucket instead of two made it 4% faster, but `map_churn` 22% slower with four times the heap, so it was dropped.
- `iterator_helpers`, `map_churn`, `large_strict_module_style`, `large_class`: within 3%, which is level.

**Where the code lies.** The time of loops depends on where the compiler places the code of `Vm::dispatch`. One more instruction in the bytecode (`fc53ded`) left the instruction counts of other cells as they were and made `matrix`, `try_finally`, `finally_normal`, `labelled_loops` and `sieve` 11 to 19% slower. Moving four rare instructions out of the loop (`966fcbf`) took most of that back. At `511da92`, which adds only functions for hosts, they are at the slower times again: `matrix` 0.57 instead of 0.50, `try_finally` 0.80 instead of 0.68. The loop is the same 50,902 bytes in both programs, but starts at another distance from a multiple of 64. Stable Rust cannot set that for a function, so a time ratio of these cells is known to within some 15%. The tables show the later, slower build. Aligning all blocks to 32 bytes (`-C llvm-args=-align-all-nofallthru-blocks=5`) did so too, but makes the program 0.5 MB and the peak memory of a process 4% larger, so it is not adopted. An application can set it.

**Memory of the process.** Small programs take about 5.0 MB where QuickJS-NG takes 3.7 MB. The private memory is about the same. The difference is pages of the program file, which are clean, shared between processes and can be dropped by the system. The program is 9.9 MB, as it holds `Intl`, `Temporal`, Unicode and time zone data, which QuickJS-NG lacks. An idle run touches 468 KB of code against 384 KB, but the kernel maps 64 KB around each place.

**Without `Intl` and `Temporal`**, measured with a build that was not kept, in which nothing reaches their code. The program is 3.1 MB instead of 9.9, and the mean ratio of the peak memory of the process goes from 1.34 to 1.16, with 17 cells below 1.00 instead of 16. An idle process takes 4.4 MB instead of 5.0 (QuickJS-NG: 3.5). The mean time stays at 0.65. So most of the program file is their data, but leaving it out does not put small programs below QuickJS-NG: the engine itself has 2.2 MB of code against 1.1.

**Order of the program file**, tried and not adopted. The linker can place the functions and tables that small programs use next to each other. Peak memory of the process in KB, the median of three:

| | acro-ecma | in order | QuickJS-NG | in order |
|---|---:|---:|---:|---:|
| Idle | 5,032 | 3,624 | 3,712 | 3,064 |
| `string_methods` | 5,876 | 5,080 | 3,884 | 3,424 |
| `json_small` | 5,720 | 5,212 | 3,832 | 3,576 |
| `closures` | 13,532 | 12,456 | 24,248 | 23,952 |

It takes 1.4 MB from an idle process, but as QuickJS-NG gains from it as well, it does not put acro-ecma ahead of it. An application can do it when it links.

## What became slower

- `retained_nested_closures` takes some 20% longer than before, at half the time of QuickJS-NG, with a heap 20% smaller. More of its collections find enough dead to move the rest. Longer waits between them repaired it, but made other scripts slower or larger than they were.
- `loop_arithmetic` went from 0.52 to 0.59, and `set_only`, `array_methods`, `json_rows` and `weakmap` are 4 to 5% closer to QuickJS-NG. All remain below it. Such differences are as large as those between two builds of the same code (see "Where the code lies").
- `try_catch_throw` went from 0.22 to 0.29 when errors began to note their calls, and a unit of many functions takes 1 to 4% more instructions to compile and 2 to 7% more heap, for the positions of its calls. That is the price of `error.stack`.
- `buffer_retained` is at 0.53, from 1.03 at the start, but was at 0.36 at `aa0ef47`. The engine executes the same instructions. The C allocator gives memory back to the system between runs, or not, by what lies at its top, and each run then takes 113 page faults instead of 43 (QuickJS-NG: 133).

## All cells

The heap is in KB of 1,024 bytes.

| Cell | Time, ms: before | now | QuickJS-NG | Ratio before | now | Heap, KB: before | now | QuickJS-NG | Ratio before | now | Process ratio before | now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `idle` | 0.002 | 0.001 | 0.002 | **1.12** | 0.69 | 153 | 42 | 179 | 0.85 | 0.24 | **1.45** | **1.47** |
| `fib_recursive` | 9.67 | 8.66 | 10.26 | 0.84 | 0.84 | 154 | 45 | 183 | 0.84 | 0.25 | **1.48** | **1.51** |
| `loop_arithmetic` | 58.43 | 55.83 | 93.30 | 0.52 | 0.60 | 154 | 45 | 180 | 0.85 | 0.25 | **1.51** | **1.53** |
| `property_access` | 39.58 | 36.59 | 84.17 | 0.45 | 0.44 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.51** |
| `constructor_objects` | 68.47 | 57.29 | 112.94 | 0.57 | 0.51 | 664 | 142 | 185 | **3.59** | 0.77 | **1.63** | **1.55** |
| `array_push_sum` | 22.16 | 21.55 | 31.85 | 0.66 | 0.67 | 3,494 | 2,906 | 5,039 | 0.69 | 0.58 | 0.95 | **1.00** |
| `closures` | 26.72 | 24.85 | 55.99 | 0.43 | 0.45 | 10,403 | 8,432 | 21,286 | 0.49 | 0.40 | 0.55 | 0.56 |
| `string_build` | 1.14 | 1.06 | 2.01 | 0.56 | 0.53 | 566 | 200 | 225 | **2.52** | 0.89 | **1.56** | **1.56** |
| `closure_one_shot` | 10.05 | 8.79 | 27.58 | 0.36 | 0.32 | 760 | 129 | 184 | **4.12** | 0.70 | **1.63** | **1.53** |
| `regexp_churn` | 0.854 | 0.771 | 1.31 | 0.64 | 0.59 | 251 | 133 | 192 | **1.31** | 0.69 | **1.57** | **1.58** |
| `regexp_copy_churn` | 6.57 | 6.04 | 10.15 | 0.64 | 0.59 | 664 | 136 | 188 | **3.53** | 0.73 | **1.66** | **1.60** |
| `regexp_flag_override_churn` | 4.70 | 4.50 | 8.91 | 0.52 | 0.50 | 640 | 169 | 192 | **3.34** | 0.88 | **1.69** | **1.59** |
| `polymorphic_named_reads` | 22.86 | 22.43 | 40.71 | 0.55 | 0.55 | 155 | 46 | 187 | 0.83 | 0.24 | **1.50** | **1.54** |
| `retained_nested_closures` | 28.78 | 33.18 | 62.04 | 0.42 | 0.54 | 7,496 | 6,015 | 18,044 | 0.42 | 0.33 | 0.55 | 0.53 |
| `for_in_keys` | 25.67 | 20.77 | 34.91 | 0.71 | 0.60 | 708 | 122 | 192 | **3.69** | 0.64 | **1.65** | **1.53** |
| `generator_steps` | 19.09 | 15.40 | 30.10 | 0.62 | 0.51 | 754 | 124 | 188 | **4.01** | 0.66 | **1.64** | **1.53** |
| `destructure_spread` | 28.40 | 21.56 | 41.34 | 0.65 | 0.52 | 637 | 140 | 189 | **3.37** | 0.74 | **1.65** | **1.56** |
| `typed_array_bytes` | 47.01 | 23.14 | 29.61 | 0.76 | 0.78 | 155 | 47 | 180 | 0.86 | 0.26 | **1.52** | **1.54** |
| `string_characters` | 15.92 | 14.02 | 16.09 | 0.92 | 0.87 | 155 | 46 | 188 | 0.82 | 0.24 | **1.50** | **1.51** |
| `array_backward` | 7.21 | 6.22 | 6.79 | **1.01** | 0.92 | 587 | 209 | 271 | **2.16** | 0.77 | **1.57** | **1.52** |
| `array_callbacks` | 5.61 | 5.32 | 7.88 | 0.69 | 0.68 | 668 | 226 | 231 | **2.89** | 0.97 | **1.62** | **1.54** |
| `array_literal_loop` | 9.60 | 7.87 | 17.36 | 0.52 | 0.46 | 633 | 137 | 184 | **3.45** | 0.75 | **1.62** | **1.55** |
| `array_methods` | 30.98 | 26.56 | 38.29 | 0.70 | 0.69 | 681 | 133 | 185 | **3.68** | 0.72 | **1.66** | **1.54** |
| `array_queue` | 10.05 | 5.60 | 27.26 | 0.27 | 0.21 | 197 | 90 | 212 | 0.93 | 0.42 | **1.51** | **1.52** |
| `bigint_literal` | 17.44 | 2.52 | 3.58 | **4.73** | 0.70 | 708 | 129 | 184 | **3.85** | 0.70 | **1.61** | **1.55** |
| `bigint_math` | 1.79 | 1.31 | 1.34 | **1.33** | 0.99 | 634 | 145 | 188 | **3.38** | 0.77 | **1.64** | **1.54** |
| `bigint_small` | 4.67 | 3.50 | 4.46 | 0.99 | 0.78 | 154 | 45 | 184 | 0.84 | 0.25 | **1.53** | **1.54** |
| `binary_trees` | 25.72 | 23.56 | 32.03 | 0.74 | 0.74 | 1,103 | 613 | 666 | **1.66** | 0.92 | **1.56** | **1.54** |
| `bit_ops` | 32.22 | 23.04 | 31.90 | 0.97 | 0.72 | 155 | 46 | 181 | 0.86 | 0.26 | **1.50** | **1.52** |
| `buffer_retained` | 0.469 | 0.235 | 0.432 | **1.03** | 0.54 | 5,171 | 4,152 | 4,313 | **1.20** | 0.96 | **1.42** | 0.89 |
| `buffers_full` | 19.48 | 4.28 | 4.05 | **4.73** | **1.06** | 819 | 234 | 247 | **3.32** | 0.95 | **1.61** | **1.55** |
| `buffers_sparse` | 16.96 | 2.22 | 2.31 | **7.25** | 0.96 | 819 | 234 | 247 | **3.32** | 0.95 | **1.62** | **1.55** |
| `buffers_untouched` | 17.39 | 2.47 | 2.31 | **7.23** | **1.07** | 819 | 234 | 243 | **3.37** | 0.96 | **1.60** | **1.51** |
| `class_fields` | 16.23 | 15.34 | 18.08 | 0.81 | 0.85 | 669 | 138 | 187 | **3.58** | 0.74 | **1.63** | **1.51** |
| `csv` | 14.67 | 12.64 | 18.77 | 0.73 | 0.68 | 2,438 | 1,862 | 2,731 | 0.89 | 0.68 | **1.20** | **1.17** |
| `csv_quoted` | 12.97 | 11.52 | 17.58 | 0.67 | 0.65 | 883 | 675 | 1,309 | 0.67 | 0.52 | **1.33** | **1.37** |
| `csv_simple` | 9.78 | 8.06 | 13.31 | 0.69 | 0.60 | 1,721 | 1,228 | 1,838 | 0.94 | 0.67 | **1.34** | **1.32** |
| `dataview` | 12.69 | 7.94 | 8.65 | **1.42** | 0.92 | 155 | 46 | 181 | 0.86 | 0.26 | **1.52** | **1.54** |
| `date_format` | 12.48 | 7.78 | 9.41 | **1.26** | 0.83 | 633 | 130 | 181 | **3.50** | 0.72 | **1.67** | **1.57** |
| `date_number` | 6.88 | 6.12 | 7.63 | 0.87 | 0.80 | 702 | 121 | 184 | **3.82** | 0.66 | **1.69** | **1.56** |
| `dynamic_function` | 10.49 | 6.11 | 7.77 | **1.32** | 0.79 | 614 | 128 | 184 | **3.34** | 0.69 | **1.68** | **1.56** |
| `dynamic_keys` | 7.76 | 7.51 | 9.01 | 0.84 | 0.83 | 742 | 154 | 253 | **2.93** | 0.61 | **1.61** | **1.52** |
| `eval_calls` | 5.62 | 4.81 | 4.93 | **1.12** | 0.98 | 622 | 133 | 187 | **3.32** | 0.71 | **1.66** | **1.59** |
| `finally_normal` | 2.83 | 3.01 | 4.51 | 0.62 | 0.67 | 154 | 45 | 184 | 0.84 | 0.25 | **1.46** | **1.49** |
| `finally_return` | 1.19 | 1.13 | 1.24 | 0.93 | 0.92 | 157 | 48 | 188 | 0.83 | 0.25 | **1.47** | **1.48** |
| `fresh` | 0.010 | 0.005 | 0.005 | **1.52** | 0.85 | 153 | 44 | 183 | 0.83 | 0.24 | **1.46** | **1.48** |
| `generator_for_of` | 6.36 | 5.94 | 6.00 | **1.04** | 0.99 | 169 | 57 | 184 | 0.92 | 0.31 | **1.52** | **1.51** |
| `getters_setters` | 22.19 | 17.21 | 21.88 | 0.95 | 0.79 | 156 | 47 | 184 | 0.85 | 0.25 | **1.51** | **1.49** |
| `instances` | 23.83 | 21.68 | 32.91 | 0.66 | 0.66 | 6,270 | 5,378 | 8,261 | 0.76 | 0.65 | 0.86 | 0.87 |
| `iterator_helpers` | 7.19 | 1.80 | 1.77 | **3.97** | **1.02** | 757 | 62 | 188 | **4.03** | 0.33 | **1.64** | **1.54** |
| `js_iterator` | 8.50 | 6.61 | 11.38 | 0.72 | 0.58 | 754 | 124 | 184 | **4.10** | 0.67 | **1.62** | **1.54** |
| `json_roundtrip` | 13.16 | 12.10 | 19.95 | 0.61 | 0.60 | 2,968 | 2,696 | 4,909 | 0.60 | 0.55 | 0.98 | 0.99 |
| `json_rows` | 11.65 | 11.81 | 24.16 | 0.46 | 0.50 | 3,340 | 3,052 | 5,476 | 0.61 | 0.56 | 0.95 | 0.96 |
| `json_small` | 22.77 | 20.75 | 34.77 | 0.64 | 0.59 | 653 | 138 | 188 | **3.48** | 0.74 | **1.68** | **1.54** |
| `labelled_loops` | 1.45 | 1.55 | 1.77 | 0.80 | 0.88 | 154 | 46 | 185 | 0.84 | 0.25 | **1.52** | **1.53** |
| `linked_list` | 12.84 | 11.60 | 30.59 | 0.37 | 0.39 | 7,071 | 5,930 | 12,018 | 0.59 | 0.49 | 0.69 | 0.70 |
| `map_churn` | 41.81 | 29.28 | 28.78 | **1.28** | **1.02** | 686 | 62 | 189 | **3.63** | 0.33 | **1.64** | **1.53** |
| `map_only` | 48.94 | 31.09 | 29.26 | **1.42** | **1.05** | 6,170 | 6,415 | 9,213 | 0.67 | 0.70 | 0.90 | 0.92 |
| `map_order` | 0.035 | 0.027 | 0.025 | **1.40** | **1.11** | 156 | 46 | 191 | 0.82 | 0.24 | **1.50** | **1.50** |
| `math_calls` | 29.68 | 28.51 | 35.32 | 0.79 | 0.79 | 155 | 47 | 181 | 0.86 | 0.26 | **1.50** | **1.54** |
| `matrix` | 2.96 | 2.94 | 5.13 | 0.56 | 0.57 | 242 | 109 | 238 | **1.01** | 0.46 | **1.50** | **1.55** |
| `method_calls` | 13.32 | 12.51 | 15.37 | 0.83 | 0.81 | 160 | 50 | 191 | 0.84 | 0.26 | **1.48** | **1.51** |
| `number_text` | 20.00 | 17.36 | 21.05 | 0.92 | 0.82 | 683 | 134 | 188 | **3.64** | 0.71 | **1.63** | **1.55** |
| `object_builtins` | 54.64 | 42.28 | 50.25 | **1.03** | 0.84 | 696 | 141 | 187 | **3.72** | 0.75 | **1.69** | **1.56** |
| `object_iterator` | 7.75 | 6.37 | 7.89 | 0.95 | 0.80 | 756 | 128 | 184 | **4.10** | 0.69 | **1.63** | **1.54** |
| `objects` | 18.25 | 15.68 | 36.90 | 0.44 | 0.43 | 6,824 | 6,315 | 12,357 | 0.55 | 0.51 | 0.73 | 0.72 |
| `parse_numbers` | 13.21 | 12.51 | 19.85 | 0.64 | 0.63 | 683 | 134 | 180 | **3.80** | 0.74 | **1.65** | **1.57** |
| `promise_chain` | 20.77 | 17.63 | 31.25 | 0.60 | 0.57 | 10,091 | 7,898 | 15,492 | 0.65 | 0.51 | 0.69 | 0.68 |
| `promise_jobs` | 27.33 | 21.94 | 41.05 | 0.61 | 0.54 | 7,561 | 7,086 | 19,756 | 0.38 | 0.36 | 0.51 | 0.53 |
| `proxy_reads` | 9.88 | 5.15 | 6.11 | **1.61** | 0.84 | 680 | 48 | 188 | **3.61** | 0.26 | **1.65** | **1.51** |
| `records` | 21.21 | 20.31 | 42.51 | 0.47 | 0.48 | 9,704 | 8,884 | 17,721 | 0.55 | 0.50 | 0.64 | 0.64 |
| `reflect_bind` | 30.08 | 29.02 | 48.66 | 0.62 | 0.60 | 701 | 122 | 188 | **3.73** | 0.65 | **1.63** | **1.54** |
| `regexp_replace` | 4.45 | 4.30 | 12.62 | 0.35 | 0.34 | 721 | 157 | 252 | **2.86** | 0.62 | **1.62** | **1.53** |
| `regexp_tokens` | 2.73 | 2.59 | 3.17 | 0.86 | 0.82 | 665 | 146 | 192 | **3.47** | 0.76 | **1.68** | **1.59** |
| `rest_arguments` | 22.36 | 20.12 | 25.53 | 0.87 | 0.79 | 677 | 127 | 181 | **3.74** | 0.70 | **1.67** | **1.54** |
| `set_only` | 22.92 | 24.25 | 32.32 | 0.70 | 0.76 | 3,940 | 3,876 | 9,878 | 0.40 | 0.39 | 0.70 | 0.71 |
| `short_strings` | 14.64 | 13.84 | 20.86 | 0.69 | 0.66 | 4,514 | 3,643 | 8,658 | 0.52 | 0.42 | 0.77 | 0.78 |
| `sieve` | 9.50 | 9.51 | 16.72 | 0.57 | 0.57 | 959 | 846 | 2,339 | 0.41 | 0.36 | **1.19** | **1.20** |
| `small_arrays` | 39.85 | 28.13 | 34.26 | **1.06** | 0.82 | 8,541 | 6,694 | 10,624 | 0.80 | 0.63 | 0.86 | 0.86 |
| `sort_numbers` | 26.14 | 23.57 | 27.47 | 0.86 | 0.86 | 2,055 | 1,884 | 2,623 | 0.78 | 0.72 | **1.26** | **1.29** |
| `sort_strings` | 3.05 | 2.73 | 5.61 | 0.51 | 0.48 | 1,374 | 1,223 | 1,654 | 0.83 | 0.74 | **1.32** | **1.34** |
| `splice_middle` | 4.03 | 3.75 | 388.53 | 0.01 | 0.01 | 596 | 174 | 405 | **1.47** | 0.43 | **1.57** | **1.47** |
| `spread_custom` | 0.027 | 0.019 | 0.018 | **1.43** | **1.03** | 156 | 48 | 184 | 0.85 | 0.26 | **1.47** | **1.47** |
| `spread_dense` | 15.48 | 10.90 | 27.10 | 0.55 | 0.40 | 619 | 128 | 188 | **3.30** | 0.68 | **1.62** | **1.52** |
| `spread_objects` | 10.66 | 9.66 | 14.95 | 0.70 | 0.65 | 663 | 140 | 183 | **3.61** | 0.76 | **1.63** | **1.56** |
| `string_methods` | 25.84 | 22.56 | 26.17 | 0.97 | 0.87 | 708 | 134 | 187 | **3.79** | 0.72 | **1.64** | **1.56** |
| `string_replace_all` | 3.56 | 3.63 | 8.59 | 0.41 | 0.42 | 405 | 132 | 182 | **2.23** | 0.73 | **1.57** | **1.57** |
| `switch_cases` | 10.38 | 10.50 | 16.63 | 0.63 | 0.63 | 157 | 47 | 184 | 0.85 | 0.25 | **1.51** | **1.52** |
| `symbols` | 9.03 | 7.08 | 12.21 | 0.72 | 0.58 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.52** |
| `template_text` | 7.43 | 6.82 | 13.09 | 0.56 | 0.52 | 739 | 142 | 180 | **4.11** | 0.79 | **1.63** | **1.56** |
| `tiny_expression` | 0.005 | 0.002 | 0.003 | **1.26** | 0.78 | 153 | 43 | 179 | 0.85 | 0.24 | **1.43** | **1.43** |
| `tiny_functions` | 0.031 | 0.023 | 0.016 | **1.85** | **1.43** | 156 | 47 | 187 | 0.83 | 0.25 | **1.49** | **1.49** |
| `try_catch_throw` | 2.98 | 3.87 | 13.51 | 0.22 | 0.29 | 703 | 126 | 185 | **3.81** | 0.68 | **1.67** | **1.55** |
| `try_finally` | 5.77 | 6.15 | 7.64 | 0.75 | 0.80 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.53** |
| `typed_floats` | 8.35 | 8.50 | 12.57 | 0.65 | 0.68 | 166 | 59 | 196 | 0.85 | 0.30 | **1.50** | **1.50** |
| `utf16_text` | 7.08 | 5.47 | 5.61 | **1.23** | 0.98 | 1,030 | 217 | 250 | **4.11** | 0.87 | **1.65** | **1.55** |
| `weakmap` | 23.69 | 22.64 | 24.65 | 0.87 | 0.91 | 5,172 | 4,802 | 8,197 | 0.63 | 0.59 | 0.84 | 0.88 |
| `large_functions` | 8.93 | 6.37 | 6.43 | **1.32** | 0.98 | 4,427 | 2,361 | 2,843 | **1.56** | 0.83 | **1.55** | **1.33** |
| `large_longer_functions` | 19.24 | 15.38 | 18.03 | **1.01** | 0.85 | 5,219 | 2,529 | 3,550 | **1.47** | 0.71 | **1.59** | **1.27** |
| `large_class` | 6.56 | 4.66 | 4.57 | **1.39** | **1.02** | 3,097 | 1,834 | 2,140 | **1.45** | 0.86 | **1.48** | **1.44** |
| `large_accessors` | 6.20 | 4.49 | 4.49 | **1.32** | 0.99 | 2,388 | 1,601 | 1,748 | **1.37** | 0.92 | **1.47** | **1.52** |
| `large_nested_closures` | 6.20 | 4.54 | 5.19 | **1.14** | 0.88 | 3,312 | 2,111 | 2,227 | **1.49** | 0.95 | **1.52** | **1.35** |
| `large_object_literal` | 6.61 | 6.01 | 7.45 | 0.84 | 0.81 | 2,773 | 1,795 | 1,970 | **1.41** | 0.91 | **1.46** | **1.37** |
| `large_array_literal` | 22.49 | 20.32 | 25.09 | 0.84 | 0.80 | 7,686 | 6,071 | 6,911 | **1.11** | 0.88 | **1.31** | **1.15** |
| `large_body` | 16.05 | 13.57 | 17.68 | 0.88 | 0.77 | 4,190 | 2,466 | 2,838 | **1.48** | 0.87 | **1.56** | **1.37** |
| `large_strict_module_style` | 14.09 | 10.41 | 10.48 | **1.27** | **1.00** | 4,314 | 2,000 | 2,446 | **1.76** | 0.82 | **1.70** | **1.43** |
