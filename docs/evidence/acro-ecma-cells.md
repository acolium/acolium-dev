# acro-ecma and QuickJS-NG, cell by cell

106 scripts and four metrics, before (`c38e634`) and after (`23ce147`) the work of 2026-12-29 and 2026-12-30. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better. **Bold** ratios are not below 1.00.

| Metric | Mean ratio before | Mean ratio now | Cells below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Evaluation time | 0.81 | **0.66** | 75 of 106 | **93 of 106** |
| The same with the creation of the runtime | 0.83 | **0.64** | 74 of 106 | **97 of 106** |
| Heap peak | 1.50 | **0.51** | 49 of 106 | **106 of 106** |
| Peak memory of the process | 1.39 | **1.32** | 16 of 106 | **17 of 106** |

## How it is measured

`scripts/acro-ecma-cells.py` builds a program for each engine that links only that engine. Every sample is a process of its own, and the engines alternate. A ratio is the median of the ratios of fifteen pairs, and the mean is geometric. The heap is the peak of live `malloc` bytes, which repeats exactly or nearly so. Before and after were measured one after the other on the same idle machine (4 shared cores of an Intel Xeon at 2.60 GHz, Linux x86-64), with the release profile of the workspace. QuickJS-NG is the bundled copy in `vendor/rquickjs`, built at its usual optimization level.

```bash
cargo build --release -p acro-ecma --example cell_acro --example cell_quickjs
scripts/acro-ecma-cells.py --rounds 15 --seconds 0.05 --jobs 2 --csv target/cells.csv
```

Times vary by a few percent between runs. No ratio from 0.97 to 1.03 is a certain win or loss. The rows of `idle`, `fresh` and `tiny_*` take microseconds.

## What is still not below QuickJS-NG

**Time.** These cells are at or above 1.00: `iterator_helpers` 1.32, `tiny_functions` 1.32, `dynamic_function` 1.14, `large_class` 1.09, `bigint_math` 1.08, `eval_calls` 1.07, `buffers_full` 1.07, `array_backward` 1.07, `map_order` 1.05, `map_only` 1.03, `large_strict_module_style` 1.03, `large_functions` 1.00, `large_accessors` 1.00.

- `iterator_helpers`: chains of `map`, `filter`, `take` and `drop` now run in one loop, which took it from about 4 to 1.3. Each callback still starts and leaves the instruction loop. The next step is a loop that never leaves it.
- `tiny_functions`, `map_order`: 20 to 25 microseconds in total. They execute fewer instructions than QuickJS-NG, but most of them for the first time, from a larger program. With the creation of the runtime included, `tiny_functions` is at 0.60 and `map_order` at 0.60.
- `dynamic_function`, `eval_calls`, `large_class`: compiling through a syntax tree. They execute about as many instructions as QuickJS-NG, over more memory.
- `buffers_full`: collections find dead 64 KB buffers, so that three of them take turns, where QuickJS-NG reuses one at once.
- The others are within 8% and vary between runs.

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
- `labelled_loops`, `finally_normal` and `closures` are some 5% closer to QuickJS-NG with no more instructions, and still below it.

## All cells

The heap is in KB of 1,024 bytes.

| Cell | Time, ms: before | now | QuickJS-NG | Ratio before | now | Heap, KB: before | now | QuickJS-NG | Ratio before | now | Process ratio before | now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `idle` | 0.002 | 0.001 | 0.002 | **1.12** | 0.67 | 153 | 42 | 179 | 0.85 | 0.23 | **1.45** | **1.46** |
| `fib_recursive` | 9.67 | 9.08 | 10.45 | 0.84 | 0.87 | 154 | 44 | 183 | 0.84 | 0.24 | **1.48** | **1.47** |
| `loop_arithmetic` | 58.43 | 59.91 | 97.05 | 0.52 | 0.60 | 154 | 45 | 180 | 0.85 | 0.25 | **1.51** | **1.51** |
| `property_access` | 39.58 | 40.33 | 108.29 | 0.45 | 0.39 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.49** |
| `constructor_objects` | 68.47 | 61.77 | 123.81 | 0.57 | 0.49 | 664 | 139 | 185 | **3.59** | 0.75 | **1.63** | **1.52** |
| `array_push_sum` | 22.16 | 22.68 | 33.76 | 0.66 | 0.67 | 3,494 | 2,906 | 5,039 | 0.69 | 0.58 | 0.95 | 1.00 |
| `closures` | 26.72 | 27.56 | 61.67 | 0.43 | 0.44 | 10,403 | 8,432 | 21,286 | 0.49 | 0.40 | 0.55 | 0.56 |
| `string_build` | 1.14 | 1.11 | 2.24 | 0.56 | 0.52 | 566 | 202 | 225 | **2.52** | 0.90 | **1.56** | **1.53** |
| `closure_one_shot` | 10.05 | 10.02 | 33.50 | 0.36 | 0.30 | 760 | 127 | 184 | **4.12** | 0.69 | **1.63** | **1.51** |
| `regexp_churn` | 0.854 | 0.869 | 1.45 | 0.64 | 0.58 | 251 | 131 | 192 | **1.31** | 0.68 | **1.57** | **1.55** |
| `regexp_copy_churn` | 6.57 | 6.72 | 11.24 | 0.64 | 0.61 | 664 | 139 | 188 | **3.53** | 0.74 | **1.66** | **1.55** |
| `regexp_flag_override_churn` | 4.70 | 4.91 | 11.86 | 0.52 | 0.49 | 640 | 171 | 192 | **3.34** | 0.89 | **1.69** | **1.56** |
| `polymorphic_named_reads` | 22.86 | 37.98 | 43.86 | 0.55 | 0.60 | 155 | 45 | 187 | 0.83 | 0.24 | **1.50** | **1.48** |
| `retained_nested_closures` | 28.78 | 41.15 | 77.34 | 0.42 | 0.58 | 7,496 | 6,014 | 18,044 | 0.42 | 0.33 | 0.55 | 0.52 |
| `for_in_keys` | 25.67 | 20.50 | 42.76 | 0.71 | 0.53 | 708 | 120 | 192 | **3.69** | 0.63 | **1.65** | **1.52** |
| `generator_steps` | 19.09 | 16.71 | 33.37 | 0.62 | 0.49 | 754 | 121 | 188 | **4.01** | 0.65 | **1.64** | **1.52** |
| `destructure_spread` | 28.40 | 30.89 | 73.76 | 0.65 | 0.46 | 637 | 138 | 189 | **3.37** | 0.73 | **1.65** | **1.53** |
| `typed_array_bytes` | 47.01 | 33.98 | 51.29 | 0.76 | 0.80 | 155 | 46 | 180 | 0.86 | 0.26 | **1.52** | **1.51** |
| `string_characters` | 15.92 | 16.49 | 17.97 | 0.92 | 0.91 | 155 | 45 | 188 | 0.82 | 0.24 | **1.50** | **1.51** |
| `array_backward` | 7.21 | 9.16 | 7.55 | **1.01** | **1.07** | 587 | 208 | 271 | **2.16** | 0.77 | **1.57** | **1.50** |
| `array_callbacks` | 5.61 | 5.86 | 8.58 | 0.69 | 0.70 | 668 | 225 | 231 | **2.89** | 0.97 | **1.62** | **1.54** |
| `array_literal_loop` | 9.60 | 9.23 | 19.67 | 0.52 | 0.46 | 633 | 135 | 184 | **3.45** | 0.73 | **1.62** | **1.53** |
| `array_methods` | 30.98 | 30.63 | 48.07 | 0.70 | 0.67 | 681 | 131 | 185 | **3.68** | 0.71 | **1.66** | **1.52** |
| `array_queue` | 10.05 | 5.66 | 29.50 | 0.27 | 0.19 | 197 | 89 | 212 | 0.93 | 0.42 | **1.51** | **1.50** |
| `bigint_literal` | 17.44 | 2.99 | 3.84 | **4.73** | 0.78 | 708 | 127 | 184 | **3.85** | 0.69 | **1.61** | **1.52** |
| `bigint_math` | 1.79 | 1.55 | 1.41 | **1.33** | **1.08** | 634 | 143 | 188 | **3.38** | 0.76 | **1.64** | **1.55** |
| `bigint_small` | 4.67 | 3.99 | 4.67 | 0.99 | 0.84 | 154 | 45 | 184 | 0.84 | 0.24 | **1.53** | **1.51** |
| `binary_trees` | 25.72 | 26.65 | 34.60 | 0.74 | 0.76 | 1,103 | 613 | 666 | **1.66** | 0.92 | **1.56** | **1.53** |
| `bit_ops` | 32.22 | 33.92 | 34.88 | 0.97 | 1.00 | 155 | 46 | 181 | 0.86 | 0.25 | **1.50** | **1.51** |
| `buffer_retained` | 0.469 | 0.170 | 0.465 | **1.03** | 0.37 | 5,171 | 4,152 | 4,313 | **1.20** | 0.96 | **1.42** | 0.87 |
| `buffers_full` | 19.48 | 4.46 | 4.23 | **4.73** | **1.07** | 819 | 234 | 247 | **3.32** | 0.95 | **1.61** | **1.52** |
| `buffers_sparse` | 16.96 | 2.24 | 2.44 | **7.25** | 0.93 | 819 | 234 | 247 | **3.32** | 0.95 | **1.62** | **1.50** |
| `buffers_untouched` | 17.39 | 2.38 | 2.37 | **7.23** | 0.99 | 819 | 234 | 243 | **3.37** | 0.96 | **1.60** | **1.47** |
| `class_fields` | 16.23 | 16.30 | 20.95 | 0.81 | 0.85 | 669 | 141 | 187 | **3.58** | 0.75 | **1.63** | **1.51** |
| `csv` | 14.67 | 13.06 | 33.08 | 0.73 | 0.60 | 2,438 | 1,846 | 2,731 | 0.89 | 0.68 | **1.20** | **1.17** |
| `csv_quoted` | 12.97 | 12.64 | 18.67 | 0.67 | 0.68 | 883 | 670 | 1,309 | 0.67 | 0.51 | **1.33** | **1.37** |
| `csv_simple` | 9.78 | 8.33 | 13.80 | 0.69 | 0.61 | 1,721 | 1,228 | 1,838 | 0.94 | 0.67 | **1.34** | **1.30** |
| `dataview` | 12.69 | 8.29 | 8.96 | **1.42** | 0.90 | 155 | 46 | 181 | 0.86 | 0.25 | **1.52** | **1.53** |
| `date_format` | 12.48 | 8.31 | 10.10 | **1.26** | 0.81 | 633 | 130 | 181 | **3.50** | 0.72 | **1.67** | **1.52** |
| `date_number` | 6.88 | 6.27 | 7.94 | 0.87 | 0.80 | 702 | 120 | 184 | **3.82** | 0.65 | **1.69** | **1.52** |
| `dynamic_function` | 10.49 | 9.07 | 7.97 | **1.32** | **1.14** | 614 | 127 | 184 | **3.34** | 0.69 | **1.68** | **1.51** |
| `dynamic_keys` | 7.76 | 7.99 | 9.24 | 0.84 | 0.86 | 742 | 150 | 253 | **2.93** | 0.59 | **1.61** | **1.50** |
| `eval_calls` | 5.62 | 5.32 | 5.00 | **1.12** | **1.07** | 622 | 131 | 187 | **3.32** | 0.70 | **1.66** | **1.56** |
| `finally_normal` | 2.83 | 2.97 | 4.59 | 0.62 | 0.65 | 154 | 45 | 184 | 0.84 | 0.24 | **1.46** | **1.46** |
| `finally_return` | 1.19 | 1.17 | 1.24 | 0.93 | 0.94 | 157 | 47 | 188 | 0.83 | 0.25 | **1.47** | **1.45** |
| `fresh` | 0.010 | 0.005 | 0.006 | **1.52** | 0.84 | 153 | 43 | 183 | 0.83 | 0.23 | **1.46** | **1.43** |
| `generator_for_of` | 6.36 | 6.07 | 6.04 | **1.04** | 0.99 | 169 | 57 | 184 | 0.92 | 0.31 | **1.52** | **1.49** |
| `getters_setters` | 22.19 | 16.86 | 22.29 | 0.95 | 0.75 | 156 | 46 | 184 | 0.85 | 0.25 | **1.51** | **1.49** |
| `instances` | 23.83 | 22.96 | 34.53 | 0.66 | 0.66 | 6,270 | 5,376 | 8,261 | 0.76 | 0.65 | 0.86 | 0.86 |
| `iterator_helpers` | 7.19 | 2.38 | 1.80 | **3.97** | **1.32** | 757 | 62 | 188 | **4.03** | 0.33 | **1.64** | **1.54** |
| `js_iterator` | 8.50 | 7.20 | 11.62 | 0.72 | 0.62 | 754 | 121 | 184 | **4.10** | 0.66 | **1.62** | **1.51** |
| `json_roundtrip` | 13.16 | 13.04 | 21.03 | 0.61 | 0.62 | 2,968 | 2,696 | 4,909 | 0.60 | 0.55 | 0.98 | 0.98 |
| `json_rows` | 11.65 | 11.83 | 25.49 | 0.46 | 0.47 | 3,340 | 3,052 | 5,476 | 0.61 | 0.56 | 0.95 | 0.95 |
| `json_small` | 22.77 | 21.72 | 35.52 | 0.64 | 0.61 | 653 | 135 | 188 | **3.48** | 0.72 | **1.68** | **1.52** |
| `labelled_loops` | 1.45 | 1.63 | 1.82 | 0.80 | 0.88 | 154 | 45 | 185 | 0.84 | 0.25 | **1.52** | **1.49** |
| `linked_list` | 12.84 | 13.15 | 34.10 | 0.37 | 0.39 | 7,071 | 5,930 | 12,018 | 0.59 | 0.49 | 0.69 | 0.69 |
| `map_churn` | 41.81 | 30.85 | 30.94 | **1.28** | 0.99 | 686 | 62 | 189 | **3.63** | 0.33 | **1.64** | **1.49** |
| `map_only` | 48.94 | 32.69 | 33.66 | **1.42** | **1.03** | 6,170 | 6,415 | 9,213 | 0.67 | 0.70 | 0.90 | 0.92 |
| `map_order` | 0.035 | 0.026 | 0.025 | **1.40** | **1.05** | 156 | 46 | 191 | 0.82 | 0.24 | **1.50** | **1.50** |
| `math_calls` | 29.68 | 28.03 | 36.67 | 0.79 | 0.77 | 155 | 46 | 181 | 0.86 | 0.26 | **1.50** | **1.50** |
| `matrix` | 2.96 | 3.16 | 5.20 | 0.56 | 0.61 | 242 | 109 | 238 | **1.01** | 0.46 | **1.50** | **1.50** |
| `method_calls` | 13.32 | 13.20 | 16.12 | 0.83 | 0.82 | 160 | 49 | 191 | 0.84 | 0.25 | **1.48** | **1.48** |
| `number_text` | 20.00 | 18.02 | 21.99 | 0.92 | 0.83 | 683 | 133 | 188 | **3.64** | 0.71 | **1.63** | **1.51** |
| `object_builtins` | 54.64 | 45.07 | 51.83 | **1.03** | 0.85 | 696 | 138 | 187 | **3.72** | 0.74 | **1.69** | **1.56** |
| `object_iterator` | 7.75 | 6.77 | 8.05 | 0.95 | 0.84 | 756 | 123 | 184 | **4.10** | 0.67 | **1.63** | **1.53** |
| `objects` | 18.25 | 16.97 | 40.03 | 0.44 | 0.42 | 6,824 | 6,314 | 12,357 | 0.55 | 0.51 | 0.73 | 0.71 |
| `parse_numbers` | 13.21 | 12.45 | 20.35 | 0.64 | 0.61 | 683 | 133 | 180 | **3.80** | 0.74 | **1.65** | **1.54** |
| `promise_chain` | 20.77 | 18.00 | 32.45 | 0.60 | 0.55 | 10,091 | 7,898 | 15,492 | 0.65 | 0.51 | 0.69 | 0.68 |
| `promise_jobs` | 27.33 | 23.52 | 43.60 | 0.61 | 0.54 | 7,561 | 7,086 | 19,756 | 0.38 | 0.36 | 0.51 | 0.53 |
| `proxy_reads` | 9.88 | 5.48 | 6.31 | **1.61** | 0.87 | 680 | 47 | 188 | **3.61** | 0.25 | **1.65** | **1.49** |
| `records` | 21.21 | 20.65 | 45.61 | 0.47 | 0.46 | 9,704 | 8,884 | 17,721 | 0.55 | 0.50 | 0.64 | 0.63 |
| `reflect_bind` | 30.08 | 29.37 | 52.82 | 0.62 | 0.56 | 701 | 118 | 188 | **3.73** | 0.63 | **1.63** | **1.51** |
| `regexp_replace` | 4.45 | 4.42 | 13.00 | 0.35 | 0.34 | 721 | 156 | 252 | **2.86** | 0.62 | **1.62** | **1.51** |
| `regexp_tokens` | 2.73 | 2.71 | 3.27 | 0.86 | 0.83 | 665 | 144 | 192 | **3.47** | 0.75 | **1.68** | **1.55** |
| `rest_arguments` | 22.36 | 21.40 | 29.29 | 0.87 | 0.80 | 677 | 125 | 181 | **3.74** | 0.69 | **1.67** | **1.53** |
| `set_only` | 22.92 | 29.45 | 42.44 | 0.70 | 0.73 | 3,940 | 3,876 | 9,878 | 0.40 | 0.39 | 0.70 | 0.70 |
| `short_strings` | 14.64 | 14.97 | 21.99 | 0.69 | 0.67 | 4,514 | 3,643 | 8,658 | 0.52 | 0.42 | 0.77 | 0.78 |
| `sieve` | 9.50 | 9.80 | 18.30 | 0.57 | 0.54 | 959 | 846 | 2,339 | 0.41 | 0.36 | **1.19** | **1.18** |
| `small_arrays` | 39.85 | 31.22 | 38.24 | **1.06** | 0.82 | 8,541 | 6,686 | 10,624 | 0.80 | 0.63 | 0.86 | 0.85 |
| `sort_numbers` | 26.14 | 24.47 | 28.71 | 0.86 | 0.86 | 2,055 | 1,883 | 2,623 | 0.78 | 0.72 | **1.26** | **1.26** |
| `sort_strings` | 3.05 | 2.96 | 5.75 | 0.51 | 0.51 | 1,374 | 1,223 | 1,654 | 0.83 | 0.74 | **1.32** | **1.32** |
| `splice_middle` | 4.03 | 3.86 | 417.34 | 0.01 | 0.01 | 596 | 171 | 405 | **1.47** | 0.42 | **1.57** | **1.42** |
| `spread_custom` | 0.027 | 0.018 | 0.019 | **1.43** | 0.96 | 156 | 47 | 184 | 0.85 | 0.25 | **1.47** | **1.47** |
| `spread_dense` | 15.48 | 11.23 | 27.53 | 0.55 | 0.40 | 619 | 128 | 188 | **3.30** | 0.68 | **1.62** | **1.48** |
| `spread_objects` | 10.66 | 9.59 | 15.20 | 0.70 | 0.63 | 663 | 137 | 183 | **3.61** | 0.75 | **1.63** | **1.51** |
| `string_methods` | 25.84 | 24.29 | 26.58 | 0.97 | 0.90 | 708 | 134 | 187 | **3.79** | 0.72 | **1.64** | **1.53** |
| `string_replace_all` | 3.56 | 3.85 | 8.91 | 0.41 | 0.43 | 405 | 132 | 182 | **2.23** | 0.73 | **1.57** | **1.55** |
| `switch_cases` | 10.38 | 11.11 | 16.76 | 0.63 | 0.68 | 157 | 47 | 184 | 0.85 | 0.25 | **1.51** | **1.51** |
| `symbols` | 9.03 | 7.49 | 12.53 | 0.72 | 0.60 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.47** |
| `template_text` | 7.43 | 7.02 | 13.37 | 0.56 | 0.52 | 739 | 140 | 180 | **4.11** | 0.78 | **1.63** | **1.51** |
| `tiny_expression` | 0.005 | 0.002 | 0.003 | **1.26** | 0.74 | 153 | 42 | 179 | 0.85 | 0.23 | **1.43** | **1.44** |
| `tiny_functions` | 0.031 | 0.022 | 0.016 | **1.85** | **1.32** | 156 | 46 | 187 | 0.83 | 0.25 | **1.49** | **1.47** |
| `try_catch_throw` | 2.98 | 2.66 | 13.82 | 0.22 | 0.20 | 703 | 120 | 185 | **3.81** | 0.65 | **1.67** | **1.51** |
| `try_finally` | 5.77 | 6.17 | 7.84 | 0.75 | 0.79 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.49** |
| `typed_floats` | 8.35 | 9.03 | 12.62 | 0.65 | 0.72 | 166 | 58 | 196 | 0.85 | 0.30 | **1.50** | **1.48** |
| `utf16_text` | 7.08 | 5.36 | 5.74 | **1.23** | 0.94 | 1,030 | 216 | 250 | **4.11** | 0.86 | **1.65** | **1.55** |
| `weakmap` | 23.69 | 23.44 | 26.69 | 0.87 | 0.89 | 5,172 | 4,802 | 8,197 | 0.63 | 0.59 | 0.84 | 0.88 |
| `large_functions` | 8.93 | 6.71 | 6.71 | **1.32** | **1.00** | 4,427 | 2,246 | 2,843 | **1.56** | 0.79 | **1.55** | **1.20** |
| `large_longer_functions` | 19.24 | 16.31 | 18.82 | **1.01** | 0.86 | 5,219 | 2,521 | 3,550 | **1.47** | 0.71 | **1.59** | **1.24** |
| `large_class` | 6.56 | 5.27 | 4.76 | **1.39** | **1.09** | 3,097 | 2,050 | 2,140 | **1.45** | 0.96 | **1.48** | **1.38** |
| `large_accessors` | 6.20 | 4.66 | 4.69 | **1.32** | **1.00** | 2,388 | 1,569 | 1,748 | **1.37** | 0.90 | **1.47** | **1.44** |
| `large_nested_closures` | 6.20 | 4.80 | 5.44 | **1.14** | 0.89 | 3,312 | 1,993 | 2,227 | **1.49** | 0.89 | **1.52** | **1.32** |
| `large_object_literal` | 6.61 | 6.38 | 7.87 | 0.84 | 0.81 | 2,773 | 1,794 | 1,970 | **1.41** | 0.91 | **1.46** | **1.42** |
| `large_array_literal` | 22.49 | 22.08 | 26.80 | 0.84 | 0.81 | 7,686 | 6,070 | 6,911 | **1.11** | 0.88 | **1.31** | **1.13** |
| `large_body` | 16.05 | 13.87 | 18.23 | 0.88 | 0.75 | 4,190 | 2,466 | 2,838 | **1.48** | 0.87 | **1.56** | **1.34** |
| `large_strict_module_style` | 14.09 | 11.13 | 10.82 | **1.27** | **1.03** | 4,314 | 1,874 | 2,446 | **1.76** | 0.77 | **1.70** | **1.37** |
