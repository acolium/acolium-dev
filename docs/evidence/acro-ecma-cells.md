# acro-ecma and QuickJS-NG, cell by cell

106 scripts and four metrics, before (`c38e634`) and after (`b36f22d`) the work of 2026-12-29 and 2026-12-30. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better. **Bold** ratios are not below 1.00.

| Metric | Mean ratio before | Mean ratio now | Cells below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Evaluation time | 0.81 | **0.65** | 75 of 106 | **97 of 106** |
| The same with the creation of the runtime | 0.83 | **0.63** | 74 of 106 | **101 of 106** |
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

**Time.** These cells are at or above 1.00: `tiny_functions` 1.37, `map_order` 1.11, `buffers_full` 1.07, `map_only` 1.06, `buffers_untouched` 1.05, `spread_custom` 1.03, `iterator_helpers` 1.02, `large_strict_module_style` 1.02, `large_class` 1.02.

- `tiny_functions`, `map_order`, `spread_custom`: 20 to 27 microseconds in total. They execute fewer instructions than QuickJS-NG, but most of them for the first time, and make the built-ins that they use. With the creation of the runtime included they are at 0.63, 0.61 and 0.57.
- `buffers_full`, `buffers_untouched`: a collection finds the dead 64 KB buffers, so that a few take turns, where QuickJS-NG reuses one at once. Fewer collections would cost the lead in heap.
- `map_only`: 3% more instructions than QuickJS-NG, over keys that are strings. It varies between 1.03 and 1.13. A table with one entry for each bucket instead of two made it 4% faster, but `map_churn` 22% slower with four times the heap, so it was dropped.
- `iterator_helpers`, `large_strict_module_style`, `large_class`: within 3%, which is level.

**Where the code lies.** The time of loops depends on where the compiler places the code of `Vm::dispatch`. One more instruction in the bytecode (`fc53ded`) left the instruction counts of other cells as they were and made `matrix`, `try_finally`, `finally_normal`, `labelled_loops` and `sieve` 11 to 19% slower. Moving four rare instructions out of the loop (`966fcbf`) took most of that back. Aligning all blocks to 32 bytes (`-C llvm-args=-align-all-nofallthru-blocks=5`) did so too, but makes the program 0.5 MB and the peak memory of a process 4% larger, so it is not adopted. An application can set it.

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
| `idle` | 0.002 | 0.001 | 0.002 | **1.12** | 0.71 | 153 | 42 | 179 | 0.85 | 0.24 | **1.45** | **1.46** |
| `fib_recursive` | 9.67 | 8.73 | 10.37 | 0.84 | 0.84 | 154 | 45 | 183 | 0.84 | 0.25 | **1.48** | **1.50** |
| `loop_arithmetic` | 58.43 | 55.08 | 93.37 | 0.52 | 0.59 | 154 | 45 | 180 | 0.85 | 0.25 | **1.51** | **1.56** |
| `property_access` | 39.58 | 34.82 | 83.58 | 0.45 | 0.42 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.51** |
| `constructor_objects` | 68.47 | 56.89 | 113.25 | 0.57 | 0.50 | 664 | 142 | 185 | **3.59** | 0.77 | **1.63** | **1.56** |
| `array_push_sum` | 22.16 | 20.22 | 32.25 | 0.66 | 0.63 | 3,494 | 2,906 | 5,039 | 0.69 | 0.58 | 0.95 | **1.00** |
| `closures` | 26.72 | 25.30 | 56.98 | 0.43 | 0.44 | 10,403 | 8,432 | 21,286 | 0.49 | 0.40 | 0.55 | 0.56 |
| `string_build` | 1.14 | 1.01 | 2.02 | 0.56 | 0.50 | 566 | 200 | 225 | **2.52** | 0.89 | **1.56** | **1.57** |
| `closure_one_shot` | 10.05 | 8.29 | 27.53 | 0.36 | 0.30 | 760 | 129 | 184 | **4.12** | 0.70 | **1.63** | **1.54** |
| `regexp_churn` | 0.854 | 0.777 | 1.32 | 0.64 | 0.59 | 251 | 133 | 192 | **1.31** | 0.69 | **1.57** | **1.61** |
| `regexp_copy_churn` | 6.57 | 6.21 | 10.26 | 0.64 | 0.60 | 664 | 136 | 188 | **3.53** | 0.73 | **1.66** | **1.58** |
| `regexp_flag_override_churn` | 4.70 | 4.59 | 9.02 | 0.52 | 0.51 | 640 | 169 | 192 | **3.34** | 0.88 | **1.69** | **1.58** |
| `polymorphic_named_reads` | 22.86 | 21.96 | 40.63 | 0.55 | 0.54 | 155 | 46 | 187 | 0.83 | 0.24 | **1.50** | **1.52** |
| `retained_nested_closures` | 28.78 | 33.94 | 66.45 | 0.42 | 0.51 | 7,496 | 6,015 | 18,044 | 0.42 | 0.33 | 0.55 | 0.53 |
| `for_in_keys` | 25.67 | 20.55 | 35.14 | 0.71 | 0.58 | 708 | 122 | 192 | **3.69** | 0.64 | **1.65** | **1.53** |
| `generator_steps` | 19.09 | 15.66 | 30.45 | 0.62 | 0.52 | 754 | 124 | 188 | **4.01** | 0.66 | **1.64** | **1.54** |
| `destructure_spread` | 28.40 | 21.74 | 41.54 | 0.65 | 0.52 | 637 | 140 | 189 | **3.37** | 0.74 | **1.65** | **1.56** |
| `typed_array_bytes` | 47.01 | 22.92 | 29.92 | 0.76 | 0.77 | 155 | 47 | 180 | 0.86 | 0.26 | **1.52** | **1.52** |
| `string_characters` | 15.92 | 13.81 | 16.18 | 0.92 | 0.85 | 155 | 46 | 188 | 0.82 | 0.24 | **1.50** | **1.51** |
| `array_backward` | 7.21 | 6.10 | 6.82 | **1.01** | 0.89 | 587 | 209 | 271 | **2.16** | 0.77 | **1.57** | **1.52** |
| `array_callbacks` | 5.61 | 5.46 | 7.97 | 0.69 | 0.68 | 668 | 226 | 231 | **2.89** | 0.97 | **1.62** | **1.51** |
| `array_literal_loop` | 9.60 | 7.89 | 17.56 | 0.52 | 0.45 | 633 | 137 | 184 | **3.45** | 0.75 | **1.62** | **1.54** |
| `array_methods` | 30.98 | 28.65 | 38.80 | 0.70 | 0.73 | 681 | 133 | 185 | **3.68** | 0.72 | **1.66** | **1.54** |
| `array_queue` | 10.05 | 5.46 | 27.69 | 0.27 | 0.20 | 197 | 90 | 212 | 0.93 | 0.42 | **1.51** | **1.53** |
| `bigint_literal` | 17.44 | 2.59 | 3.66 | **4.73** | 0.71 | 708 | 129 | 184 | **3.85** | 0.70 | **1.61** | **1.54** |
| `bigint_math` | 1.79 | 1.33 | 1.35 | **1.33** | 0.98 | 634 | 145 | 188 | **3.38** | 0.77 | **1.64** | **1.55** |
| `bigint_small` | 4.67 | 3.44 | 4.54 | 0.99 | 0.75 | 154 | 45 | 184 | 0.84 | 0.25 | **1.53** | **1.55** |
| `binary_trees` | 25.72 | 24.38 | 33.51 | 0.74 | 0.72 | 1,103 | 613 | 666 | **1.66** | 0.92 | **1.56** | **1.54** |
| `bit_ops` | 32.22 | 22.28 | 33.35 | 0.97 | 0.68 | 155 | 46 | 181 | 0.86 | 0.26 | **1.50** | **1.53** |
| `buffer_retained` | 0.469 | 0.242 | 0.457 | **1.03** | 0.53 | 5,171 | 4,152 | 4,313 | **1.20** | 0.96 | **1.42** | 0.89 |
| `buffers_full` | 19.48 | 4.35 | 4.05 | **4.73** | **1.07** | 819 | 234 | 247 | **3.32** | 0.95 | **1.61** | **1.54** |
| `buffers_sparse` | 16.96 | 2.25 | 2.32 | **7.25** | 0.97 | 819 | 234 | 247 | **3.32** | 0.95 | **1.62** | **1.52** |
| `buffers_untouched` | 17.39 | 2.45 | 2.34 | **7.23** | **1.05** | 819 | 234 | 243 | **3.37** | 0.96 | **1.60** | **1.51** |
| `class_fields` | 16.23 | 15.27 | 18.35 | 0.81 | 0.83 | 669 | 138 | 187 | **3.58** | 0.74 | **1.63** | **1.53** |
| `csv` | 14.67 | 12.82 | 18.95 | 0.73 | 0.69 | 2,438 | 1,862 | 2,731 | 0.89 | 0.68 | **1.20** | **1.20** |
| `csv_quoted` | 12.97 | 11.45 | 17.74 | 0.67 | 0.65 | 883 | 675 | 1,309 | 0.67 | 0.52 | **1.33** | **1.38** |
| `csv_simple` | 9.78 | 8.32 | 13.45 | 0.69 | 0.62 | 1,721 | 1,228 | 1,838 | 0.94 | 0.67 | **1.34** | **1.33** |
| `dataview` | 12.69 | 8.16 | 8.73 | **1.42** | 0.93 | 155 | 46 | 181 | 0.86 | 0.26 | **1.52** | **1.55** |
| `date_format` | 12.48 | 8.03 | 9.62 | **1.26** | 0.83 | 633 | 130 | 181 | **3.50** | 0.72 | **1.67** | **1.58** |
| `date_number` | 6.88 | 6.57 | 7.77 | 0.87 | 0.85 | 702 | 121 | 184 | **3.82** | 0.66 | **1.69** | **1.56** |
| `dynamic_function` | 10.49 | 6.23 | 7.86 | **1.32** | 0.79 | 614 | 128 | 184 | **3.34** | 0.69 | **1.68** | **1.56** |
| `dynamic_keys` | 7.76 | 7.71 | 9.03 | 0.84 | 0.86 | 742 | 154 | 253 | **2.93** | 0.61 | **1.61** | **1.53** |
| `eval_calls` | 5.62 | 4.91 | 5.01 | **1.12** | 0.98 | 622 | 133 | 187 | **3.32** | 0.71 | **1.66** | **1.59** |
| `finally_normal` | 2.83 | 2.60 | 4.56 | 0.62 | 0.57 | 154 | 45 | 184 | 0.84 | 0.25 | **1.46** | **1.49** |
| `finally_return` | 1.19 | 1.11 | 1.25 | 0.93 | 0.90 | 157 | 48 | 188 | 0.83 | 0.25 | **1.47** | **1.47** |
| `fresh` | 0.010 | 0.005 | 0.007 | **1.52** | 0.86 | 153 | 44 | 183 | 0.83 | 0.24 | **1.46** | **1.47** |
| `generator_for_of` | 6.36 | 5.97 | 5.99 | **1.04** | 0.99 | 169 | 57 | 184 | 0.92 | 0.31 | **1.52** | **1.49** |
| `getters_setters` | 22.19 | 16.46 | 22.22 | 0.95 | 0.74 | 156 | 47 | 184 | 0.85 | 0.25 | **1.51** | **1.51** |
| `instances` | 23.83 | 22.07 | 34.01 | 0.66 | 0.65 | 6,270 | 5,378 | 8,261 | 0.76 | 0.65 | 0.86 | 0.87 |
| `iterator_helpers` | 7.19 | 1.81 | 1.78 | **3.97** | **1.02** | 757 | 62 | 188 | **4.03** | 0.33 | **1.64** | **1.51** |
| `js_iterator` | 8.50 | 6.58 | 11.43 | 0.72 | 0.57 | 754 | 124 | 184 | **4.10** | 0.67 | **1.62** | **1.54** |
| `json_roundtrip` | 13.16 | 12.32 | 20.29 | 0.61 | 0.60 | 2,968 | 2,696 | 4,909 | 0.60 | 0.55 | 0.98 | 0.98 |
| `json_rows` | 11.65 | 12.09 | 25.08 | 0.46 | 0.49 | 3,340 | 3,052 | 5,476 | 0.61 | 0.56 | 0.95 | 0.96 |
| `json_small` | 22.77 | 21.19 | 35.39 | 0.64 | 0.59 | 653 | 138 | 188 | **3.48** | 0.74 | **1.68** | **1.53** |
| `labelled_loops` | 1.45 | 1.37 | 1.78 | 0.80 | 0.76 | 154 | 46 | 185 | 0.84 | 0.25 | **1.52** | **1.50** |
| `linked_list` | 12.84 | 11.88 | 33.06 | 0.37 | 0.36 | 7,071 | 5,930 | 12,018 | 0.59 | 0.49 | 0.69 | 0.70 |
| `map_churn` | 41.81 | 29.17 | 29.31 | **1.28** | 0.98 | 686 | 62 | 189 | **3.63** | 0.33 | **1.64** | **1.52** |
| `map_only` | 48.94 | 32.94 | 31.76 | **1.42** | **1.06** | 6,170 | 6,415 | 9,213 | 0.67 | 0.70 | 0.90 | 0.92 |
| `map_order` | 0.035 | 0.028 | 0.025 | **1.40** | **1.11** | 156 | 46 | 191 | 0.82 | 0.24 | **1.50** | **1.50** |
| `math_calls` | 29.68 | 27.78 | 36.01 | 0.79 | 0.77 | 155 | 47 | 181 | 0.86 | 0.26 | **1.50** | **1.53** |
| `matrix` | 2.96 | 2.62 | 5.19 | 0.56 | 0.50 | 242 | 109 | 238 | **1.01** | 0.46 | **1.50** | **1.55** |
| `method_calls` | 13.32 | 11.63 | 15.73 | 0.83 | 0.74 | 160 | 50 | 191 | 0.84 | 0.26 | **1.48** | **1.49** |
| `number_text` | 20.00 | 17.74 | 21.43 | 0.92 | 0.83 | 683 | 134 | 188 | **3.64** | 0.71 | **1.63** | **1.55** |
| `object_builtins` | 54.64 | 42.05 | 51.02 | **1.03** | 0.83 | 696 | 141 | 187 | **3.72** | 0.75 | **1.69** | **1.57** |
| `object_iterator` | 7.75 | 6.28 | 8.00 | 0.95 | 0.78 | 756 | 128 | 184 | **4.10** | 0.69 | **1.63** | **1.55** |
| `objects` | 18.25 | 15.81 | 38.95 | 0.44 | 0.40 | 6,824 | 6,315 | 12,357 | 0.55 | 0.51 | 0.73 | 0.71 |
| `parse_numbers` | 13.21 | 12.89 | 19.92 | 0.64 | 0.64 | 683 | 134 | 180 | **3.80** | 0.74 | **1.65** | **1.56** |
| `promise_chain` | 20.77 | 18.02 | 32.72 | 0.60 | 0.55 | 10,091 | 7,898 | 15,492 | 0.65 | 0.51 | 0.69 | 0.68 |
| `promise_jobs` | 27.33 | 22.46 | 43.19 | 0.61 | 0.52 | 7,561 | 7,086 | 19,756 | 0.38 | 0.36 | 0.51 | 0.53 |
| `proxy_reads` | 9.88 | 5.00 | 6.12 | **1.61** | 0.82 | 680 | 48 | 188 | **3.61** | 0.26 | **1.65** | **1.51** |
| `records` | 21.21 | 21.00 | 44.08 | 0.47 | 0.48 | 9,704 | 8,884 | 17,721 | 0.55 | 0.50 | 0.64 | 0.64 |
| `reflect_bind` | 30.08 | 28.91 | 48.91 | 0.62 | 0.59 | 701 | 122 | 188 | **3.73** | 0.65 | **1.63** | **1.53** |
| `regexp_replace` | 4.45 | 4.29 | 12.80 | 0.35 | 0.34 | 721 | 157 | 252 | **2.86** | 0.62 | **1.62** | **1.55** |
| `regexp_tokens` | 2.73 | 2.65 | 3.20 | 0.86 | 0.83 | 665 | 146 | 192 | **3.47** | 0.76 | **1.68** | **1.58** |
| `rest_arguments` | 22.36 | 20.01 | 25.69 | 0.87 | 0.78 | 677 | 127 | 181 | **3.74** | 0.70 | **1.67** | **1.54** |
| `set_only` | 22.92 | 24.69 | 33.60 | 0.70 | 0.73 | 3,940 | 3,876 | 9,878 | 0.40 | 0.39 | 0.70 | 0.71 |
| `short_strings` | 14.64 | 14.11 | 21.21 | 0.69 | 0.67 | 4,514 | 3,643 | 8,658 | 0.52 | 0.42 | 0.77 | 0.79 |
| `sieve` | 9.50 | 8.52 | 17.10 | 0.57 | 0.50 | 959 | 846 | 2,339 | 0.41 | 0.36 | **1.19** | **1.19** |
| `small_arrays` | 39.85 | 29.04 | 40.52 | **1.06** | 0.78 | 8,541 | 6,694 | 10,624 | 0.80 | 0.63 | 0.86 | 0.87 |
| `sort_numbers` | 26.14 | 23.84 | 45.00 | 0.86 | 0.82 | 2,055 | 1,884 | 2,623 | 0.78 | 0.72 | **1.26** | **1.27** |
| `sort_strings` | 3.05 | 2.77 | 5.80 | 0.51 | 0.47 | 1,374 | 1,223 | 1,654 | 0.83 | 0.74 | **1.32** | **1.33** |
| `splice_middle` | 4.03 | 3.83 | 389.78 | 0.01 | 0.01 | 596 | 174 | 405 | **1.47** | 0.43 | **1.57** | **1.49** |
| `spread_custom` | 0.027 | 0.019 | 0.019 | **1.43** | **1.03** | 156 | 48 | 184 | 0.85 | 0.26 | **1.47** | **1.48** |
| `spread_dense` | 15.48 | 10.89 | 27.31 | 0.55 | 0.40 | 619 | 128 | 188 | **3.30** | 0.68 | **1.62** | **1.54** |
| `spread_objects` | 10.66 | 9.58 | 15.08 | 0.70 | 0.63 | 663 | 140 | 183 | **3.61** | 0.76 | **1.63** | **1.55** |
| `string_methods` | 25.84 | 22.44 | 26.45 | 0.97 | 0.86 | 708 | 134 | 187 | **3.79** | 0.72 | **1.64** | **1.57** |
| `string_replace_all` | 3.56 | 3.63 | 8.68 | 0.41 | 0.42 | 405 | 132 | 182 | **2.23** | 0.73 | **1.57** | **1.54** |
| `switch_cases` | 10.38 | 10.32 | 16.54 | 0.63 | 0.63 | 157 | 47 | 184 | 0.85 | 0.25 | **1.51** | **1.51** |
| `symbols` | 9.03 | 7.11 | 12.41 | 0.72 | 0.58 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.50** |
| `template_text` | 7.43 | 6.80 | 13.28 | 0.56 | 0.51 | 739 | 142 | 180 | **4.11** | 0.79 | **1.63** | **1.54** |
| `tiny_expression` | 0.005 | 0.002 | 0.003 | **1.26** | 0.71 | 153 | 43 | 179 | 0.85 | 0.24 | **1.43** | **1.43** |
| `tiny_functions` | 0.031 | 0.024 | 0.017 | **1.85** | **1.37** | 156 | 47 | 187 | 0.83 | 0.25 | **1.49** | **1.49** |
| `try_catch_throw` | 2.98 | 3.91 | 13.52 | 0.22 | 0.29 | 703 | 126 | 185 | **3.81** | 0.68 | **1.67** | **1.55** |
| `try_finally` | 5.77 | 5.28 | 7.77 | 0.75 | 0.68 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.53** |
| `typed_floats` | 8.35 | 8.54 | 12.83 | 0.65 | 0.67 | 166 | 59 | 196 | 0.85 | 0.30 | **1.50** | **1.52** |
| `utf16_text` | 7.08 | 5.56 | 5.73 | **1.23** | 0.97 | 1,030 | 217 | 250 | **4.11** | 0.87 | **1.65** | **1.55** |
| `weakmap` | 23.69 | 24.16 | 26.91 | 0.87 | 0.91 | 5,172 | 4,802 | 8,197 | 0.63 | 0.59 | 0.84 | 0.86 |
| `large_functions` | 8.93 | 6.65 | 6.77 | **1.32** | 0.98 | 4,427 | 2,361 | 2,843 | **1.56** | 0.83 | **1.55** | **1.33** |
| `large_longer_functions` | 19.24 | 16.62 | 18.64 | **1.01** | 0.90 | 5,219 | 2,529 | 3,550 | **1.47** | 0.71 | **1.59** | **1.25** |
| `large_class` | 6.56 | 4.91 | 4.87 | **1.39** | **1.02** | 3,097 | 1,834 | 2,140 | **1.45** | 0.86 | **1.48** | **1.46** |
| `large_accessors` | 6.20 | 4.58 | 4.69 | **1.32** | 0.97 | 2,388 | 1,601 | 1,748 | **1.37** | 0.92 | **1.47** | **1.51** |
| `large_nested_closures` | 6.20 | 4.76 | 5.32 | **1.14** | 0.89 | 3,312 | 2,111 | 2,227 | **1.49** | 0.95 | **1.52** | **1.34** |
| `large_object_literal` | 6.61 | 6.26 | 7.70 | 0.84 | 0.81 | 2,773 | 1,795 | 1,970 | **1.41** | 0.91 | **1.46** | **1.36** |
| `large_array_literal` | 22.49 | 21.65 | 26.39 | 0.84 | 0.82 | 7,686 | 6,071 | 6,911 | **1.11** | 0.88 | **1.31** | **1.15** |
| `large_body` | 16.05 | 14.17 | 18.20 | 0.88 | 0.77 | 4,190 | 2,466 | 2,838 | **1.48** | 0.87 | **1.56** | **1.36** |
| `large_strict_module_style` | 14.09 | 11.18 | 10.91 | **1.27** | **1.02** | 4,314 | 2,000 | 2,446 | **1.76** | 0.82 | **1.70** | **1.44** |
