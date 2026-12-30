# acro-ecma and QuickJS-NG, cell by cell

106 scripts and four metrics, before (`c38e634`) and after (`0cfe920`) the work of 2026-12-29 and 2026-12-30. A ratio is acro-ecma / QuickJS-NG 0.17.0, so that below 1.00 is better. **Bold** ratios are not below 1.00.

| Metric | Mean ratio before | Mean ratio now | Cells below 1.00 before | Now |
|---|---:|---:|---:|---:|
| Evaluation time | 0.81 | **0.66** | 77 of 106 | **93 of 106** |
| The same with the creation of the runtime | 0.83 | **0.64** | 76 of 106 | **97 of 106** |
| Heap peak | 1.50 | **0.51** | 49 of 106 | **106 of 106** |
| Peak memory of the process | 1.38 | **1.31** | 16 of 106 | **16 of 106** |

## How it is measured

`scripts/acro-ecma-cells.py` builds a program for each engine that links only that engine. Every sample is a process of its own, and the engines alternate. A ratio is the median of the ratios of five pairs, and the mean is geometric. The heap is the peak of live `malloc` bytes, which repeats exactly or nearly so. Before and after were measured one after the other on the same idle machine (4 shared cores of an Intel Xeon at 2.60 GHz, Linux x86-64), with the release profile of the workspace. QuickJS-NG is the bundled copy in `vendor/rquickjs`, built at its usual optimization level.

```bash
cargo build --release -p acro-ecma --example cell_acro --example cell_quickjs
scripts/acro-ecma-cells.py --rounds 5 --seconds 0.05 --jobs 2 --csv target/cells.csv
```

Times vary by a few percent between runs. No ratio from 0.97 to 1.03 is a certain win or loss. The rows of `idle`, `fresh` and `tiny_*` take microseconds.

## What is still not below QuickJS-NG

**Time.** These cells are at or above 1.00: `iterator_helpers` 1.69, `tiny_functions` 1.39, `dynamic_function` 1.22, `eval_calls` 1.07, `large_class` 1.06, `buffers_full` 1.06, `large_strict_module_style` 1.06, `array_backward` 1.05, `map_order` 1.04, `generator_for_of` 1.02, `bigint_math` 1.02, `map_churn` 1.01, `large_functions` 1.01.

- `iterator_helpers`: each step of a chain of helpers goes from the loop through native code into script and back, at about 250 cycles for each callback. It needs a design in which the loop itself runs the steps of a chain.
- `tiny_functions`, `map_order`: 20 to 25 microseconds in total. They execute fewer instructions than QuickJS-NG, but most of them for the first time, from a larger program. With the creation of the runtime included, `tiny_functions` is at 0.63 and `map_order` at 0.60.
- `dynamic_function`, `eval_calls`, `large_class`: compiling through a syntax tree.
- `buffers_full`: collections find dead 64 KB buffers, so that three of them take turns, where QuickJS-NG reuses one at once.
- The others are level.

**Memory of the process.** Small programs take about 5.5 MB where QuickJS-NG takes 3.9 MB. The private memory is about the same. The difference is pages of the program file, which are clean, shared between processes and can be dropped by the system. The program is 9.8 MB, as it holds `Intl`, `Temporal`, Unicode and time zone data, which QuickJS-NG lacks. An idle run touches 468 KB of code against 384 KB, but the kernel maps 64 KB around each place. The safe code of the crate has no way to place it differently, so this needs a decision of the application, such as to order the functions when it is linked, or to leave out `Intl`.

## What became slower

`retained_nested_closures` takes 27% longer than before, at 0.52 of the time of QuickJS-NG, with a heap 20% smaller. More of its collections find enough dead to move the rest. Longer waits between them repaired it, but made other scripts slower or larger than they were. In two runs `closures`, `array_queue`, `finally_normal` and `json_rows` were also some 5% closer to QuickJS-NG, each still far below it.

## All cells

The heap is in KB of 1,024 bytes.

| Cell | Time, ms: before | now | QuickJS-NG | Ratio before | now | Heap, KB: before | now | QuickJS-NG | Ratio before | now | Process ratio before | now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `idle` | 0.002 | 0.001 | 0.002 | **1.26** | 0.59 | 153 | 42 | 179 | 0.85 | 0.23 | **1.43** | **1.45** |
| `fib_recursive` | 8.95 | 8.81 | 10.57 | 0.87 | 0.84 | 154 | 44 | 183 | 0.84 | 0.24 | **1.49** | **1.45** |
| `loop_arithmetic` | 57.70 | 56.08 | 95.51 | 0.61 | 0.59 | 154 | 45 | 180 | 0.85 | 0.25 | **1.53** | **1.50** |
| `property_access` | 38.87 | 38.92 | 85.39 | 0.46 | 0.46 | 155 | 46 | 184 | 0.84 | 0.25 | **1.51** | **1.47** |
| `constructor_objects` | 66.58 | 59.15 | 146.43 | 0.58 | 0.49 | 664 | 139 | 185 | **3.59** | 0.75 | **1.60** | **1.53** |
| `array_push_sum` | 21.05 | 22.76 | 34.57 | 0.66 | 0.66 | 3,494 | 2,906 | 5,039 | 0.69 | 0.58 | 0.93 | **1.00** |
| `closures` | 25.38 | 27.96 | 59.31 | 0.44 | 0.47 | 10,403 | 8,432 | 21,286 | 0.49 | 0.40 | 0.55 | 0.56 |
| `string_build` | 1.15 | 1.06 | 2.02 | 0.55 | 0.53 | 566 | 202 | 225 | **2.52** | 0.90 | **1.58** | **1.53** |
| `closure_one_shot` | 10.23 | 9.73 | 28.65 | 0.36 | 0.33 | 760 | 127 | 184 | **4.12** | 0.69 | **1.63** | **1.50** |
| `regexp_churn` | 0.860 | 0.812 | 1.37 | 0.64 | 0.59 | 251 | 131 | 192 | **1.31** | 0.68 | **1.55** | **1.55** |
| `regexp_copy_churn` | 6.59 | 6.53 | 10.57 | 0.65 | 0.62 | 664 | 139 | 188 | **3.53** | 0.74 | **1.65** | **1.55** |
| `regexp_flag_override_churn` | 4.65 | 4.62 | 9.02 | 0.51 | 0.51 | 640 | 171 | 192 | **3.34** | 0.89 | **1.69** | **1.57** |
| `polymorphic_named_reads` | 22.72 | 22.97 | 53.36 | 0.56 | 0.43 | 155 | 45 | 187 | 0.83 | 0.24 | **1.51** | **1.48** |
| `retained_nested_closures` | 28.39 | 35.06 | 67.86 | 0.41 | 0.52 | 7,496 | 6,014 | 18,044 | 0.42 | 0.33 | 0.55 | 0.53 |
| `for_in_keys` | 25.69 | 20.64 | 35.48 | 0.70 | 0.58 | 708 | 120 | 192 | **3.69** | 0.63 | **1.67** | **1.46** |
| `generator_steps` | 19.05 | 17.68 | 30.47 | 0.60 | 0.59 | 754 | 121 | 188 | **4.01** | 0.65 | **1.64** | **1.52** |
| `destructure_spread` | 41.57 | 23.12 | 45.55 | 0.95 | 0.52 | 637 | 137 | 189 | **3.37** | 0.73 | **1.64** | **1.53** |
| `typed_array_bytes` | 25.01 | 27.07 | 31.17 | 0.78 | 0.79 | 155 | 46 | 180 | 0.86 | 0.26 | **1.52** | **1.51** |
| `string_characters` | 16.15 | 14.96 | 16.45 | 0.98 | 0.91 | 155 | 45 | 188 | 0.82 | 0.24 | **1.49** | **1.45** |
| `array_backward` | 6.95 | 7.26 | 6.90 | **1.01** | **1.05** | 587 | 208 | 271 | **2.16** | 0.77 | **1.59** | **1.51** |
| `array_callbacks` | 5.48 | 5.60 | 8.16 | 0.68 | 0.67 | 668 | 225 | 231 | **2.89** | 0.97 | **1.61** | **1.51** |
| `array_literal_loop` | 9.33 | 8.23 | 18.58 | 0.52 | 0.43 | 633 | 135 | 184 | **3.45** | 0.73 | **1.63** | **1.48** |
| `array_methods` | 28.83 | 30.06 | 40.23 | 0.74 | 0.73 | 681 | 131 | 185 | **3.68** | 0.71 | **1.65** | **1.47** |
| `array_queue` | 5.37 | 5.80 | 27.94 | 0.19 | 0.21 | 197 | 89 | 212 | 0.93 | 0.42 | **1.51** | **1.50** |
| `bigint_literal` | 17.33 | 2.85 | 3.73 | **4.79** | 0.78 | 708 | 127 | 184 | **3.85** | 0.69 | **1.61** | **1.48** |
| `bigint_math` | 1.78 | 1.37 | 1.35 | **1.33** | **1.02** | 634 | 143 | 188 | **3.38** | 0.76 | **1.64** | **1.55** |
| `bigint_small` | 4.40 | 3.86 | 4.57 | 0.99 | 0.85 | 154 | 45 | 184 | 0.84 | 0.24 | **1.53** | **1.53** |
| `binary_trees` | 24.04 | 23.33 | 33.84 | 0.71 | 0.70 | 1,103 | 613 | 666 | **1.66** | 0.92 | **1.54** | **1.54** |
| `bit_ops` | 31.25 | 30.54 | 32.92 | 0.95 | 0.94 | 155 | 46 | 181 | 0.86 | 0.25 | **1.52** | **1.53** |
| `buffer_retained` | 0.472 | 0.163 | 0.445 | **1.07** | 0.37 | 5,171 | 4,152 | 4,313 | **1.20** | 0.96 | **1.40** | 0.88 |
| `buffers_full` | 19.39 | 4.45 | 4.23 | **4.69** | **1.06** | 819 | 234 | 247 | **3.32** | 0.95 | **1.61** | **1.49** |
| `buffers_sparse` | 17.31 | 2.18 | 2.36 | **7.21** | 0.92 | 819 | 234 | 247 | **3.32** | 0.95 | **1.60** | **1.47** |
| `buffers_untouched` | 16.89 | 2.35 | 2.35 | **7.17** | 0.99 | 819 | 234 | 243 | **3.37** | 0.96 | **1.61** | **1.48** |
| `class_fields` | 15.90 | 16.35 | 18.52 | 0.86 | 0.84 | 669 | 140 | 187 | **3.58** | 0.75 | **1.63** | **1.48** |
| `csv` | 13.76 | 12.80 | 19.10 | 0.72 | 0.67 | 2,438 | 1,846 | 2,731 | 0.89 | 0.68 | **1.20** | **1.17** |
| `csv_quoted` | 11.90 | 12.15 | 17.93 | 0.66 | 0.68 | 883 | 670 | 1,309 | 0.67 | 0.51 | **1.31** | **1.34** |
| `csv_simple` | 9.22 | 8.30 | 14.20 | 0.69 | 0.58 | 1,721 | 1,228 | 1,838 | 0.94 | 0.67 | **1.34** | **1.29** |
| `dataview` | 12.47 | 7.89 | 8.83 | **1.43** | 0.90 | 155 | 46 | 181 | 0.86 | 0.25 | **1.52** | **1.50** |
| `date_format` | 11.96 | 8.75 | 9.84 | **1.22** | 0.89 | 633 | 130 | 181 | **3.50** | 0.72 | **1.68** | **1.53** |
| `date_number` | 6.71 | 6.52 | 7.96 | 0.86 | 0.82 | 702 | 120 | 184 | **3.82** | 0.65 | **1.65** | **1.53** |
| `dynamic_function` | 10.52 | 9.64 | 7.90 | **1.32** | **1.22** | 614 | 125 | 184 | **3.34** | 0.68 | **1.71** | **1.55** |
| `dynamic_keys` | 7.71 | 7.88 | 9.22 | 0.83 | 0.84 | 742 | 150 | 253 | **2.93** | 0.59 | **1.60** | **1.46** |
| `eval_calls` | 5.55 | 5.42 | 5.05 | **1.11** | **1.07** | 622 | 130 | 187 | **3.32** | 0.69 | **1.67** | **1.54** |
| `finally_normal` | 2.85 | 3.01 | 4.62 | 0.62 | 0.65 | 154 | 45 | 184 | 0.84 | 0.24 | **1.46** | **1.41** |
| `finally_return` | 1.17 | 1.16 | 1.32 | 0.93 | 0.91 | 157 | 46 | 188 | 0.83 | 0.25 | **1.47** | **1.48** |
| `fresh` | 0.010 | 0.005 | 0.006 | **1.44** | 0.74 | 153 | 43 | 183 | 0.83 | 0.23 | **1.47** | **1.43** |
| `generator_for_of` | 6.27 | 6.22 | 6.16 | 0.88 | **1.02** | 169 | 57 | 184 | 0.92 | 0.31 | **1.51** | **1.44** |
| `getters_setters` | 21.68 | 18.07 | 22.37 | 0.94 | 0.82 | 156 | 46 | 184 | 0.85 | 0.25 | **1.49** | **1.52** |
| `instances` | 22.11 | 22.92 | 35.39 | 0.65 | 0.66 | 6,270 | 5,376 | 8,261 | 0.76 | 0.65 | 0.86 | 0.85 |
| `iterator_helpers` | 7.16 | 3.10 | 1.83 | **4.00** | **1.69** | 757 | 61 | 188 | **4.03** | 0.33 | **1.65** | **1.53** |
| `js_iterator` | 8.84 | 7.21 | 11.79 | 0.77 | 0.62 | 754 | 121 | 184 | **4.10** | 0.66 | **1.62** | **1.50** |
| `json_roundtrip` | 12.65 | 12.71 | 30.38 | 0.58 | 0.44 | 2,968 | 2,696 | 4,909 | 0.60 | 0.55 | 0.98 | 0.97 |
| `json_rows` | 11.54 | 12.85 | 25.51 | 0.47 | 0.50 | 3,340 | 3,052 | 5,476 | 0.61 | 0.56 | 0.96 | 0.94 |
| `json_small` | 22.37 | 23.24 | 38.23 | 0.62 | 0.61 | 653 | 135 | 188 | **3.48** | 0.72 | **1.66** | **1.53** |
| `labelled_loops` | 1.44 | 1.57 | 1.86 | 0.79 | 0.85 | 154 | 45 | 185 | 0.84 | 0.25 | **1.50** | **1.46** |
| `linked_list` | 12.82 | 12.95 | 34.45 | 0.37 | 0.38 | 7,071 | 5,930 | 12,018 | 0.59 | 0.49 | 0.69 | 0.69 |
| `map_churn` | 35.56 | 31.09 | 30.04 | **1.22** | **1.01** | 686 | 62 | 189 | **3.63** | 0.33 | **1.65** | **1.50** |
| `map_only` | 41.35 | 35.85 | 35.75 | **1.31** | 0.97 | 6,170 | 6,415 | 9,213 | 0.67 | 0.70 | 0.90 | 0.91 |
| `map_order` | 0.033 | 0.027 | 0.026 | **1.36** | **1.04** | 156 | 46 | 191 | 0.82 | 0.24 | **1.49** | **1.44** |
| `math_calls` | 28.25 | 28.73 | 39.58 | 0.79 | 0.74 | 155 | 46 | 181 | 0.86 | 0.26 | **1.53** | **1.50** |
| `matrix` | 2.92 | 2.88 | 5.34 | 0.57 | 0.54 | 242 | 109 | 238 | **1.01** | 0.46 | **1.47** | **1.51** |
| `method_calls` | 13.05 | 12.40 | 16.00 | 0.83 | 0.78 | 160 | 49 | 191 | 0.84 | 0.25 | **1.51** | **1.46** |
| `number_text` | 19.70 | 18.07 | 21.94 | 0.93 | 0.82 | 683 | 133 | 188 | **3.64** | 0.71 | **1.64** | **1.47** |
| `object_builtins` | 45.07 | 53.66 | 59.71 | 0.89 | 0.84 | 696 | 138 | 187 | **3.72** | 0.74 | **1.68** | **1.53** |
| `object_iterator` | 7.48 | 6.97 | 8.11 | 0.93 | 0.86 | 756 | 123 | 184 | **4.10** | 0.67 | **1.60** | **1.45** |
| `objects` | 17.66 | 16.97 | 42.96 | 0.47 | 0.42 | 6,824 | 6,314 | 12,357 | 0.55 | 0.51 | 0.73 | 0.71 |
| `parse_numbers` | 12.84 | 12.67 | 20.30 | 0.65 | 0.62 | 683 | 133 | 180 | **3.80** | 0.74 | **1.63** | **1.49** |
| `promise_chain` | 20.75 | 18.25 | 34.31 | 0.60 | 0.53 | 10,091 | 7,898 | 15,492 | 0.65 | 0.51 | 0.69 | 0.68 |
| `promise_jobs` | 26.21 | 22.98 | 45.62 | 0.62 | 0.52 | 7,561 | 7,086 | 19,756 | 0.38 | 0.36 | 0.51 | 0.53 |
| `proxy_reads` | 9.73 | 6.06 | 6.26 | **1.60** | 0.99 | 680 | 47 | 188 | **3.61** | 0.25 | **1.62** | **1.50** |
| `records` | 21.29 | 20.75 | 45.77 | 0.50 | 0.45 | 9,704 | 8,884 | 17,721 | 0.55 | 0.50 | 0.64 | 0.63 |
| `reflect_bind` | 29.85 | 31.96 | 52.58 | 0.62 | 0.61 | 701 | 118 | 188 | **3.73** | 0.63 | **1.62** | **1.51** |
| `regexp_replace` | 4.45 | 4.35 | 13.95 | 0.35 | 0.30 | 721 | 156 | 252 | **2.86** | 0.62 | **1.62** | **1.48** |
| `regexp_tokens` | 2.77 | 2.75 | 3.22 | 0.87 | 0.84 | 665 | 144 | 192 | **3.47** | 0.75 | **1.66** | **1.56** |
| `rest_arguments` | 22.50 | 21.18 | 26.36 | 0.88 | 0.80 | 677 | 125 | 181 | **3.74** | 0.69 | **1.67** | **1.52** |
| `set_only` | 23.11 | 26.13 | 35.81 | 0.68 | 0.73 | 3,940 | 3,876 | 9,878 | 0.40 | 0.39 | 0.70 | 0.71 |
| `short_strings` | 14.79 | 13.79 | 21.54 | 0.70 | 0.64 | 4,514 | 3,643 | 8,658 | 0.52 | 0.42 | 0.78 | 0.78 |
| `sieve` | 9.49 | 9.37 | 16.89 | 0.53 | 0.55 | 959 | 846 | 2,339 | 0.41 | 0.36 | **1.19** | **1.20** |
| `small_arrays` | 38.63 | 30.78 | 36.96 | **1.10** | 0.83 | 8,541 | 6,686 | 10,624 | 0.80 | 0.63 | 0.85 | 0.84 |
| `sort_numbers` | 23.48 | 25.43 | 28.67 | 0.84 | 0.89 | 2,055 | 1,883 | 2,623 | 0.78 | 0.72 | **1.26** | **1.21** |
| `sort_strings` | 2.94 | 2.87 | 6.17 | 0.52 | 0.46 | 1,374 | 1,223 | 1,654 | 0.83 | 0.74 | **1.33** | **1.31** |
| `splice_middle` | 4.05 | 3.91 | 418.43 | 0.01 | 0.01 | 596 | 171 | 405 | **1.47** | 0.42 | **1.57** | **1.47** |
| `spread_custom` | 0.027 | 0.018 | 0.019 | **1.46** | 0.94 | 156 | 47 | 184 | 0.85 | 0.25 | **1.46** | **1.42** |
| `spread_dense` | 15.06 | 11.58 | 27.83 | 0.55 | 0.41 | 619 | 128 | 188 | **3.30** | 0.68 | **1.63** | **1.50** |
| `spread_objects` | 10.56 | 10.17 | 15.37 | 0.71 | 0.65 | 663 | 137 | 183 | **3.61** | 0.75 | **1.64** | **1.48** |
| `string_methods` | 25.56 | 24.73 | 29.93 | 0.96 | 0.87 | 708 | 134 | 187 | **3.79** | 0.72 | **1.66** | **1.45** |
| `string_replace_all` | 3.55 | 3.84 | 9.00 | 0.41 | 0.43 | 405 | 132 | 182 | **2.23** | 0.73 | **1.57** | **1.58** |
| `switch_cases` | 10.40 | 11.57 | 17.47 | 0.64 | 0.66 | 157 | 47 | 184 | 0.85 | 0.25 | **1.55** | **1.48** |
| `symbols` | 8.95 | 7.27 | 12.68 | 0.73 | 0.57 | 155 | 46 | 184 | 0.84 | 0.25 | **1.50** | **1.47** |
| `template_text` | 7.18 | 7.14 | 13.39 | 0.55 | 0.51 | 739 | 140 | 180 | **4.11** | 0.78 | **1.63** | **1.48** |
| `tiny_expression` | 0.004 | 0.002 | 0.004 | **1.35** | 0.48 | 153 | 42 | 179 | 0.85 | 0.23 | **1.41** | **1.39** |
| `tiny_functions` | 0.029 | 0.023 | 0.018 | **1.88** | **1.39** | 156 | 46 | 187 | 0.83 | 0.25 | **1.46** | **1.42** |
| `try_catch_throw` | 2.93 | 5.23 | 13.77 | 0.22 | 0.21 | 703 | 120 | 185 | **3.81** | 0.65 | **1.66** | **1.49** |
| `try_finally` | 5.80 | 6.19 | 8.16 | 0.76 | 0.76 | 155 | 46 | 184 | 0.84 | 0.25 | **1.51** | **1.48** |
| `typed_floats` | 8.24 | 8.71 | 12.88 | 0.65 | 0.67 | 166 | 58 | 196 | 0.85 | 0.30 | **1.50** | **1.47** |
| `utf16_text` | 6.98 | 5.69 | 5.71 | **1.24** | 0.99 | 1,030 | 216 | 250 | **4.11** | 0.86 | **1.65** | **1.54** |
| `weakmap` | 22.46 | 24.02 | 26.38 | 0.88 | 0.91 | 5,172 | 4,802 | 8,197 | 0.63 | 0.59 | 0.84 | 0.88 |
| `large_functions` | 9.02 | 7.23 | 6.96 | **1.31** | **1.01** | 4,427 | 2,245 | 2,843 | **1.56** | 0.79 | **1.56** | **1.22** |
| `large_longer_functions` | 18.45 | 17.38 | 18.98 | **1.03** | 0.92 | 5,219 | 2,521 | 3,550 | **1.47** | 0.71 | **1.60** | **1.25** |
| `large_class` | 6.44 | 5.46 | 4.97 | **1.40** | **1.06** | 3,097 | 2,050 | 2,140 | **1.45** | 0.96 | **1.45** | **1.37** |
| `large_accessors` | 6.14 | 4.69 | 4.79 | **1.34** | 0.99 | 2,388 | 1,569 | 1,748 | **1.37** | 0.90 | **1.47** | **1.44** |
| `large_nested_closures` | 5.75 | 4.65 | 5.45 | **1.10** | 0.85 | 3,312 | 1,993 | 2,227 | **1.49** | 0.89 | **1.51** | **1.30** |
| `large_object_literal` | 6.56 | 6.36 | 7.88 | 0.87 | 0.81 | 2,773 | 1,794 | 1,970 | **1.41** | 0.91 | **1.47** | **1.42** |
| `large_array_literal` | 21.47 | 22.26 | 26.20 | 0.83 | 0.83 | 7,686 | 6,070 | 6,911 | **1.11** | 0.88 | **1.30** | **1.13** |
| `large_body` | 15.60 | 13.56 | 18.22 | 0.86 | 0.74 | 4,190 | 2,466 | 2,838 | **1.48** | 0.87 | **1.58** | **1.29** |
| `large_strict_module_style` | 13.39 | 11.51 | 10.88 | **1.21** | **1.06** | 4,314 | 1,873 | 2,446 | **1.76** | 0.77 | **1.69** | **1.36** |
