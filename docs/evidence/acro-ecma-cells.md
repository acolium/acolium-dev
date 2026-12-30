# acro-ecma and QuickJS-NG, cell by cell

106 scripts and four metrics, before (`c38e634`) and after (`aa0ef47`) the work of 2026-12-29 and 2026-12-30. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better. **Bold** ratios are not below 1.00.

| Metric | Mean ratio before | Mean ratio now | Cells below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Evaluation time | 0.81 | **0.66** | 75 of 106 | **93 of 106** |
| The same with the creation of the runtime | 0.83 | **0.64** | 74 of 106 | **97 of 106** |
| Heap peak | 1.50 | **0.52** | 49 of 106 | **106 of 106** |
| Peak memory of the process | 1.39 | **1.35** | 16 of 106 | **16 of 106** |

## How it is measured

`scripts/acro-ecma-cells.py` builds a program for each engine that links only that engine. Every sample is a process of its own, and the engines alternate. A ratio is the median of the ratios of fifteen pairs, and the mean is geometric. The heap is the peak of live `malloc` bytes, which repeats exactly or nearly so. Before and after were measured one after the other on the same idle machine (4 shared cores of an Intel Xeon at 2.60 GHz, Linux x86-64), with the release profile of the workspace. QuickJS-NG is the bundled copy in `vendor/rquickjs`, built at its usual optimization level.

```bash
cargo build --release -p acro-ecma --example cell_acro --example cell_quickjs
scripts/acro-ecma-cells.py --rounds 15 --seconds 0.05 --jobs 2 --csv target/cells.csv
```

Times vary by a few percent between runs. No ratio from 0.97 to 1.03 is a certain win or loss. The rows of `idle`, `fresh` and `tiny_*` take microseconds.

## What is still not below QuickJS-NG

**Time.** These cells are at or above 1.00: `tiny_functions` 1.43, `iterator_helpers` 1.29, `dynamic_function` 1.17, `buffers_full` 1.17, `large_class` 1.14, `map_only` 1.13, `eval_calls` 1.09, `map_order` 1.04, `large_strict_module_style` 1.03, `array_backward` 1.03, `buffers_untouched` 1.02, `large_accessors` 1.02, `bigint_math` 1.02.

- `iterator_helpers`: chains of `map`, `filter`, `take` and `drop` now run in one loop, which took it from about 4 to 1.3. Each callback still starts and leaves the instruction loop. The next step is a loop that never leaves it.
- `tiny_functions`, `map_order`: 20 to 25 microseconds in total. They execute fewer instructions than QuickJS-NG, but most of them for the first time, from a larger program. With the creation of the runtime included, `tiny_functions` is at 0.64 and `map_order` at 0.60.
- `dynamic_function`, `eval_calls`, `large_class`: compiling through a syntax tree. They execute about as many instructions as QuickJS-NG, over more memory.
- `buffers_full`: collections find dead 64 KB buffers, so that three of them take turns, where QuickJS-NG reuses one at once.
- The others vary between runs by about a tenth, `map_only` between 1.03 and 1.13 with the same instructions.

**Memory of the process.** Small programs take about 5.0 MB where QuickJS-NG takes 3.7 MB. The private memory is about the same. The difference is pages of the program file, which are clean, shared between processes and can be dropped by the system. The program is 9.8 MB, as it holds `Intl`, `Temporal`, Unicode and time zone data, which QuickJS-NG lacks. An idle run touches 468 KB of code against 384 KB, but the kernel maps 64 KB around each place.

**Order of the program file**, tried and not adopted. The linker can place the functions and tables that small programs use next to each other. Peak memory of the process in KB, the median of three:

| | acro-ecma | in order | QuickJS-NG | in order |
|---|---:|---:|---:|---:|
| Idle | 5,032 | 3,624 | 3,712 | 3,064 |
| `string_methods` | 5,876 | 5,080 | 3,884 | 3,424 |
| `json_small` | 5,720 | 5,212 | 3,832 | 3,576 |
| `closures` | 13,532 | 12,456 | 24,248 | 23,952 |

It takes 1.4 MB from an idle process, but as QuickJS-NG gains from it as well, it does not put acro-ecma ahead of it. An application can do it when it links.

## What became slower

- `retained_nested_closures` takes some 25% longer than before, at half the time of QuickJS-NG, with a heap 20% smaller. More of its collections find enough dead to move the rest. Longer waits between them repaired it, but made other scripts slower or larger than they were.
- `typed_array_bytes` and `typed_floats` execute 8 to 10% more instructions, as an access has to tell whether the bytes are in a block of their own. That is the price of new buffers taking a seventh of the time. They remain below QuickJS-NG.
- `try_catch_throw` went from 0.19 to 0.29 when errors began to note their calls, and a unit of many functions takes 1 to 4% more instructions to compile and 2 to 7% more heap, for the positions of its calls. That is the price of `error.stack`.
- `labelled_loops`, `finally_normal` and `closures` are some 5% closer to QuickJS-NG with no more instructions, and still below it.

## All cells

The heap is in KB of 1,024 bytes.

| Cell | Time, ms: before | now | QuickJS-NG | Ratio before | now | Heap, KB: before | now | QuickJS-NG | Ratio before | now | Process ratio before | now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `idle` | 0.002 | 0.001 | 0.002 | **1.12** | 0.69 | 153 | 42 | 179 | 0.85 | 0.23 | **1.45** | **1.49** |
| `fib_recursive` | 9.67 | 9.00 | 10.39 | 0.84 | 0.87 | 154 | 44 | 183 | 0.84 | 0.24 | **1.48** | **1.53** |
| `loop_arithmetic` | 58.43 | 55.88 | 94.12 | 0.52 | 0.59 | 154 | 45 | 180 | 0.85 | 0.25 | **1.51** | **1.55** |
| `property_access` | 39.58 | 35.86 | 84.84 | 0.45 | 0.42 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.54** |
| `constructor_objects` | 68.47 | 58.27 | 114.54 | 0.57 | 0.51 | 664 | 142 | 185 | **3.59** | 0.77 | **1.63** | **1.56** |
| `array_push_sum` | 22.16 | 20.68 | 32.55 | 0.66 | 0.64 | 3,494 | 2,906 | 5,039 | 0.69 | 0.58 | 0.95 | **1.01** |
| `closures` | 26.72 | 25.14 | 58.78 | 0.43 | 0.43 | 10,403 | 8,432 | 21,286 | 0.49 | 0.40 | 0.55 | 0.56 |
| `string_build` | 1.14 | 1.04 | 2.02 | 0.56 | 0.51 | 566 | 200 | 225 | **2.52** | 0.89 | **1.56** | **1.58** |
| `closure_one_shot` | 10.05 | 8.82 | 27.49 | 0.36 | 0.32 | 760 | 129 | 184 | **4.12** | 0.70 | **1.63** | **1.56** |
| `regexp_churn` | 0.854 | 0.776 | 1.32 | 0.64 | 0.59 | 251 | 133 | 192 | **1.31** | 0.69 | **1.57** | **1.59** |
| `regexp_copy_churn` | 6.57 | 6.20 | 10.26 | 0.64 | 0.60 | 664 | 136 | 188 | **3.53** | 0.73 | **1.66** | **1.59** |
| `regexp_flag_override_churn` | 4.70 | 4.57 | 9.08 | 0.52 | 0.51 | 640 | 169 | 192 | **3.34** | 0.88 | **1.69** | **1.59** |
| `polymorphic_named_reads` | 22.86 | 22.80 | 40.97 | 0.55 | 0.56 | 155 | 45 | 187 | 0.83 | 0.24 | **1.50** | **1.55** |
| `retained_nested_closures` | 28.78 | 35.37 | 68.45 | 0.42 | 0.52 | 7,496 | 6,015 | 18,044 | 0.42 | 0.33 | 0.55 | 0.54 |
| `for_in_keys` | 25.67 | 19.49 | 35.47 | 0.71 | 0.55 | 708 | 122 | 192 | **3.69** | 0.64 | **1.65** | **1.54** |
| `generator_steps` | 19.09 | 15.06 | 30.27 | 0.62 | 0.50 | 754 | 124 | 188 | **4.01** | 0.66 | **1.64** | **1.54** |
| `destructure_spread` | 28.40 | 22.20 | 41.54 | 0.65 | 0.53 | 637 | 140 | 189 | **3.37** | 0.74 | **1.65** | **1.55** |
| `typed_array_bytes` | 47.01 | 23.79 | 29.77 | 0.76 | 0.80 | 155 | 47 | 180 | 0.86 | 0.26 | **1.52** | **1.52** |
| `string_characters` | 15.92 | 14.37 | 16.28 | 0.92 | 0.89 | 155 | 46 | 188 | 0.82 | 0.24 | **1.50** | **1.54** |
| `array_backward` | 7.21 | 7.04 | 6.80 | **1.01** | **1.03** | 587 | 209 | 271 | **2.16** | 0.77 | **1.57** | **1.54** |
| `array_callbacks` | 5.61 | 5.49 | 7.93 | 0.69 | 0.69 | 668 | 226 | 231 | **2.89** | 0.97 | **1.62** | **1.55** |
| `array_literal_loop` | 9.60 | 7.65 | 17.48 | 0.52 | 0.44 | 633 | 137 | 184 | **3.45** | 0.75 | **1.62** | **1.56** |
| `array_methods` | 30.98 | 27.23 | 38.52 | 0.70 | 0.71 | 681 | 133 | 185 | **3.68** | 0.72 | **1.66** | **1.54** |
| `array_queue` | 10.05 | 5.49 | 27.62 | 0.27 | 0.20 | 197 | 90 | 212 | 0.93 | 0.42 | **1.51** | **1.54** |
| `bigint_literal` | 17.44 | 2.72 | 3.60 | **4.73** | 0.76 | 708 | 129 | 184 | **3.85** | 0.70 | **1.61** | **1.56** |
| `bigint_math` | 1.79 | 1.36 | 1.34 | **1.33** | **1.02** | 634 | 145 | 188 | **3.38** | 0.77 | **1.64** | **1.57** |
| `bigint_small` | 4.67 | 3.73 | 4.46 | 0.99 | 0.84 | 154 | 45 | 184 | 0.84 | 0.25 | **1.53** | **1.55** |
| `binary_trees` | 25.72 | 22.92 | 32.44 | 0.74 | 0.71 | 1,103 | 613 | 666 | **1.66** | 0.92 | **1.56** | **1.55** |
| `bit_ops` | 32.22 | 30.41 | 32.32 | 0.97 | 0.94 | 155 | 46 | 181 | 0.86 | 0.26 | **1.50** | **1.54** |
| `buffer_retained` | 0.469 | 0.160 | 0.443 | **1.03** | 0.36 | 5,171 | 4,152 | 4,313 | **1.20** | 0.96 | **1.42** | 0.90 |
| `buffers_full` | 19.48 | 4.79 | 4.13 | **4.73** | **1.17** | 819 | 234 | 247 | **3.32** | 0.95 | **1.61** | **1.54** |
| `buffers_sparse` | 16.96 | 2.23 | 2.35 | **7.25** | 0.95 | 819 | 234 | 247 | **3.32** | 0.95 | **1.62** | **1.55** |
| `buffers_untouched` | 17.39 | 2.36 | 2.32 | **7.23** | **1.02** | 819 | 234 | 243 | **3.37** | 0.96 | **1.60** | **1.52** |
| `class_fields` | 16.23 | 15.16 | 18.28 | 0.81 | 0.82 | 669 | 138 | 187 | **3.58** | 0.74 | **1.63** | **1.56** |
| `csv` | 14.67 | 12.36 | 18.74 | 0.73 | 0.66 | 2,438 | 1,862 | 2,731 | 0.89 | 0.68 | **1.20** | **1.18** |
| `csv_quoted` | 12.97 | 11.73 | 17.83 | 0.67 | 0.66 | 883 | 675 | 1,309 | 0.67 | 0.52 | **1.33** | **1.39** |
| `csv_simple` | 9.78 | 8.20 | 13.63 | 0.69 | 0.60 | 1,721 | 1,228 | 1,838 | 0.94 | 0.67 | **1.34** | **1.31** |
| `dataview` | 12.69 | 7.58 | 8.69 | **1.42** | 0.87 | 155 | 46 | 181 | 0.86 | 0.26 | **1.52** | **1.56** |
| `date_format` | 12.48 | 7.82 | 9.57 | **1.26** | 0.82 | 633 | 130 | 181 | **3.50** | 0.72 | **1.67** | **1.56** |
| `date_number` | 6.88 | 6.33 | 7.74 | 0.87 | 0.82 | 702 | 121 | 184 | **3.82** | 0.66 | **1.69** | **1.57** |
| `dynamic_function` | 10.49 | 9.26 | 7.87 | **1.32** | **1.17** | 614 | 127 | 184 | **3.34** | 0.69 | **1.68** | **1.56** |
| `dynamic_keys` | 7.76 | 7.65 | 9.09 | 0.84 | 0.84 | 742 | 154 | 253 | **2.93** | 0.61 | **1.61** | **1.52** |
| `eval_calls` | 5.62 | 5.38 | 4.95 | **1.12** | **1.09** | 622 | 133 | 187 | **3.32** | 0.71 | **1.66** | **1.55** |
| `finally_normal` | 2.83 | 2.67 | 4.54 | 0.62 | 0.59 | 154 | 45 | 184 | 0.84 | 0.24 | **1.46** | **1.48** |
| `finally_return` | 1.19 | 1.15 | 1.24 | 0.93 | 0.92 | 157 | 47 | 188 | 0.83 | 0.25 | **1.47** | **1.48** |
| `fresh` | 0.010 | 0.005 | 0.006 | **1.52** | 0.82 | 153 | 43 | 183 | 0.83 | 0.24 | **1.46** | **1.49** |
| `generator_for_of` | 6.36 | 5.87 | 5.95 | **1.04** | 0.99 | 169 | 57 | 184 | 0.92 | 0.31 | **1.52** | **1.52** |
| `getters_setters` | 22.19 | 16.76 | 22.00 | 0.95 | 0.75 | 156 | 46 | 184 | 0.85 | 0.25 | **1.51** | **1.52** |
| `instances` | 23.83 | 21.93 | 33.85 | 0.66 | 0.65 | 6,270 | 5,378 | 8,261 | 0.76 | 0.65 | 0.86 | 0.87 |
| `iterator_helpers` | 7.19 | 2.30 | 1.78 | **3.97** | **1.29** | 757 | 62 | 188 | **4.03** | 0.33 | **1.64** | **1.56** |
| `js_iterator` | 8.50 | 7.21 | 11.52 | 0.72 | 0.63 | 754 | 124 | 184 | **4.10** | 0.67 | **1.62** | **1.53** |
| `json_roundtrip` | 13.16 | 12.60 | 20.56 | 0.61 | 0.61 | 2,968 | 2,696 | 4,909 | 0.60 | 0.55 | 0.98 | 1.00 |
| `json_rows` | 11.65 | 11.70 | 24.70 | 0.46 | 0.48 | 3,340 | 3,052 | 5,476 | 0.61 | 0.56 | 0.95 | 0.96 |
| `json_small` | 22.77 | 20.72 | 35.41 | 0.64 | 0.58 | 653 | 138 | 188 | **3.48** | 0.74 | **1.68** | **1.55** |
| `labelled_loops` | 1.45 | 1.43 | 1.78 | 0.80 | 0.80 | 154 | 46 | 185 | 0.84 | 0.25 | **1.52** | **1.53** |
| `linked_list` | 12.84 | 12.56 | 33.95 | 0.37 | 0.37 | 7,071 | 5,930 | 12,018 | 0.59 | 0.49 | 0.69 | 0.70 |
| `map_churn` | 41.81 | 29.11 | 29.73 | **1.28** | 0.99 | 686 | 62 | 189 | **3.63** | 0.33 | **1.64** | **1.52** |
| `map_only` | 48.94 | 36.59 | 33.36 | **1.42** | **1.13** | 6,170 | 6,415 | 9,213 | 0.67 | 0.70 | 0.90 | 0.93 |
| `map_order` | 0.035 | 0.026 | 0.025 | **1.40** | **1.04** | 156 | 46 | 191 | 0.82 | 0.24 | **1.50** | **1.53** |
| `math_calls` | 29.68 | 28.66 | 36.98 | 0.79 | 0.76 | 155 | 46 | 181 | 0.86 | 0.26 | **1.50** | **1.54** |
| `matrix` | 2.96 | 2.71 | 5.20 | 0.56 | 0.52 | 242 | 109 | 238 | **1.01** | 0.46 | **1.50** | **1.54** |
| `method_calls` | 13.32 | 12.02 | 15.67 | 0.83 | 0.76 | 160 | 49 | 191 | 0.84 | 0.26 | **1.48** | **1.53** |
| `number_text` | 20.00 | 17.33 | 21.44 | 0.92 | 0.81 | 683 | 134 | 188 | **3.64** | 0.71 | **1.63** | **1.56** |
| `object_builtins` | 54.64 | 42.75 | 50.91 | **1.03** | 0.84 | 696 | 141 | 187 | **3.72** | 0.75 | **1.69** | **1.57** |
| `object_iterator` | 7.75 | 6.50 | 8.00 | 0.95 | 0.81 | 756 | 128 | 184 | **4.10** | 0.69 | **1.63** | **1.54** |
| `objects` | 18.25 | 16.70 | 41.48 | 0.44 | 0.42 | 6,824 | 6,315 | 12,357 | 0.55 | 0.51 | 0.73 | 0.71 |
| `parse_numbers` | 13.21 | 12.24 | 20.14 | 0.64 | 0.61 | 683 | 134 | 180 | **3.80** | 0.74 | **1.65** | **1.55** |
| `promise_chain` | 20.77 | 18.13 | 33.91 | 0.60 | 0.54 | 10,091 | 7,898 | 15,492 | 0.65 | 0.51 | 0.69 | 0.68 |
| `promise_jobs` | 27.33 | 23.84 | 46.15 | 0.61 | 0.53 | 7,561 | 7,086 | 19,756 | 0.38 | 0.36 | 0.51 | 0.53 |
| `proxy_reads` | 9.88 | 4.99 | 6.23 | **1.61** | 0.80 | 680 | 48 | 188 | **3.61** | 0.25 | **1.65** | **1.51** |
| `records` | 21.21 | 21.61 | 49.52 | 0.47 | 0.43 | 9,704 | 8,884 | 17,721 | 0.55 | 0.50 | 0.64 | 0.64 |
| `reflect_bind` | 30.08 | 30.53 | 50.47 | 0.62 | 0.59 | 701 | 122 | 188 | **3.73** | 0.65 | **1.63** | **1.54** |
| `regexp_replace` | 4.45 | 4.44 | 13.31 | 0.35 | 0.34 | 721 | 157 | 252 | **2.86** | 0.62 | **1.62** | **1.55** |
| `regexp_tokens` | 2.73 | 2.75 | 3.31 | 0.86 | 0.83 | 665 | 146 | 192 | **3.47** | 0.76 | **1.68** | **1.59** |
| `rest_arguments` | 22.36 | 22.27 | 26.17 | 0.87 | 0.85 | 677 | 127 | 181 | **3.74** | 0.70 | **1.67** | **1.56** |
| `set_only` | 22.92 | 27.22 | 40.45 | 0.70 | 0.72 | 3,940 | 3,876 | 9,878 | 0.40 | 0.39 | 0.70 | 0.71 |
| `short_strings` | 14.64 | 13.62 | 21.67 | 0.69 | 0.63 | 4,514 | 3,643 | 8,658 | 0.52 | 0.42 | 0.77 | 0.79 |
| `sieve` | 9.50 | 8.85 | 17.26 | 0.57 | 0.51 | 959 | 846 | 2,339 | 0.41 | 0.36 | **1.19** | **1.20** |
| `small_arrays` | 39.85 | 28.18 | 35.15 | **1.06** | 0.80 | 8,541 | 6,694 | 10,624 | 0.80 | 0.63 | 0.86 | 0.86 |
| `sort_numbers` | 26.14 | 23.68 | 27.59 | 0.86 | 0.86 | 2,055 | 1,884 | 2,623 | 0.78 | 0.72 | **1.26** | **1.28** |
| `sort_strings` | 3.05 | 2.73 | 5.70 | 0.51 | 0.48 | 1,374 | 1,223 | 1,654 | 0.83 | 0.74 | **1.32** | **1.31** |
| `splice_middle` | 4.03 | 4.05 | 387.17 | 0.01 | 0.01 | 596 | 174 | 405 | **1.47** | 0.43 | **1.57** | **1.50** |
| `spread_custom` | 0.027 | 0.018 | 0.018 | **1.43** | 0.99 | 156 | 47 | 184 | 0.85 | 0.26 | **1.47** | **1.49** |
| `spread_dense` | 15.48 | 10.97 | 27.07 | 0.55 | 0.41 | 619 | 128 | 188 | **3.30** | 0.68 | **1.62** | **1.53** |
| `spread_objects` | 10.66 | 9.61 | 14.97 | 0.70 | 0.64 | 663 | 140 | 183 | **3.61** | 0.76 | **1.63** | **1.55** |
| `string_methods` | 25.84 | 23.49 | 26.15 | 0.97 | 0.90 | 708 | 134 | 187 | **3.79** | 0.72 | **1.64** | **1.57** |
| `string_replace_all` | 3.56 | 3.67 | 8.61 | 0.41 | 0.43 | 405 | 132 | 182 | **2.23** | 0.73 | **1.57** | **1.58** |
| `switch_cases` | 10.38 | 10.46 | 16.27 | 0.63 | 0.64 | 157 | 47 | 184 | 0.85 | 0.25 | **1.51** | **1.53** |
| `symbols` | 9.03 | 6.95 | 12.19 | 0.72 | 0.57 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.53** |
| `template_text` | 7.43 | 7.37 | 13.11 | 0.56 | 0.56 | 739 | 142 | 180 | **4.11** | 0.79 | **1.63** | **1.57** |
| `tiny_expression` | 0.005 | 0.002 | 0.003 | **1.26** | 0.76 | 153 | 42 | 179 | 0.85 | 0.24 | **1.43** | **1.44** |
| `tiny_functions` | 0.031 | 0.022 | 0.016 | **1.85** | **1.43** | 156 | 46 | 187 | 0.83 | 0.25 | **1.49** | **1.51** |
| `try_catch_throw` | 2.98 | 3.81 | 13.27 | 0.22 | 0.29 | 703 | 126 | 185 | **3.81** | 0.68 | **1.67** | **1.56** |
| `try_finally` | 5.77 | 5.58 | 7.68 | 0.75 | 0.73 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.54** |
| `typed_floats` | 8.35 | 8.66 | 12.46 | 0.65 | 0.69 | 166 | 59 | 196 | 0.85 | 0.30 | **1.50** | **1.52** |
| `utf16_text` | 7.08 | 5.36 | 5.60 | **1.23** | 0.95 | 1,030 | 217 | 250 | **4.11** | 0.87 | **1.65** | **1.54** |
| `weakmap` | 23.69 | 23.32 | 25.94 | 0.87 | 0.90 | 5,172 | 4,802 | 8,197 | 0.63 | 0.59 | 0.84 | 0.87 |
| `large_functions` | 8.93 | 6.56 | 6.61 | **1.32** | 0.99 | 4,427 | 2,360 | 2,843 | **1.56** | 0.83 | **1.55** | **1.33** |
| `large_longer_functions` | 19.24 | 16.24 | 18.50 | **1.01** | 0.88 | 5,219 | 2,529 | 3,550 | **1.47** | 0.71 | **1.59** | **1.26** |
| `large_class` | 6.56 | 5.29 | 4.69 | **1.39** | **1.14** | 3,097 | 2,105 | 2,140 | **1.45** | 0.98 | **1.48** | **1.43** |
| `large_accessors` | 6.20 | 4.69 | 4.62 | **1.32** | **1.02** | 2,388 | 1,600 | 1,748 | **1.37** | 0.92 | **1.47** | **1.51** |
| `large_nested_closures` | 6.20 | 4.57 | 5.32 | **1.14** | 0.85 | 3,312 | 2,110 | 2,227 | **1.49** | 0.95 | **1.52** | **1.35** |
| `large_object_literal` | 6.61 | 6.11 | 7.58 | 0.84 | 0.80 | 2,773 | 1,795 | 1,970 | **1.41** | 0.91 | **1.46** | **1.39** |
| `large_array_literal` | 22.49 | 21.39 | 26.14 | 0.84 | 0.81 | 7,686 | 6,070 | 6,911 | **1.11** | 0.88 | **1.31** | **1.15** |
| `large_body` | 16.05 | 13.77 | 18.12 | 0.88 | 0.76 | 4,190 | 2,466 | 2,838 | **1.48** | 0.87 | **1.56** | **1.35** |
| `large_strict_module_style` | 14.09 | 11.26 | 10.89 | **1.27** | **1.03** | 4,314 | 2,009 | 2,446 | **1.76** | 0.82 | **1.70** | **1.43** |
