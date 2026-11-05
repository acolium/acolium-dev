# `acro-ecma` engine evidence

The throughput, memory and binary-size numbers below were measured on 2026-11-03 on an Apple M1 Pro (16 GiB) running macOS 14.7.1, with `rustc 1.95.0`. They were not re-measured on this branch, and the engine has changed since, so they describe the commits named in the tables and not the current code. The baseline is the frozen QuickJS-NG 0.17.0 in `vendor/rquickjs`, evaluated in sloppy mode like classic browser scripts. The bench profile is the workspace release profile: thin LTO, one codegen unit, `panic = "abort"`.

The commit hashes in the tables are from the source branch `claude/acro-ecma-engine-2026-11-03`. This branch replays those commits with the same messages under new hashes, so the hashes do not resolve here. Test262 results for the current code are in [the 2026-11-05 status](../architecture/07-acro-ecma-engine.md#status-2026-11-05).

## Correctness evidence

On 2026-11-05, on this branch, `cargo test -p acro-ecma` passes all 264 tests across its seven test targets: 34 unit tests, 213 in `tests/language.rs`, and 17 in the other test targets. `CARGO_NET_OFFLINE=true cargo test -p acro-ecma` runs:

- **34 unit tests:** values, numbers and strings, lexer, parser, shapes, dictionaries, ropes, collection, accounting and limits.
- **213 language tests:**
  - Closures, per-iteration `let`, the temporal dead zone, prototypes and exceptions.
  - Labels, coercion, built-ins and cross-evaluation globals.
  - Budget, deadline and termination limits; stack depth; heap limits and reachable-graph preservation.
  - Logarithmic collection counts while arrays and dictionaries grow.
- **A differential test** that runs 63 programs on both engines. It compares `String()` completions, or thrown error names, against QuickJS-NG. The programs include evaluation-order hazards (`x + (x = 5)`, `a[i] = i++`, a member receiver reassigned inside its own assignment), remainder edge cases and long-string operations.
- **A workload smoke test** that runs every benchmark workload at a small size under a tick budget and checks its checksum against QuickJS-NG.

`cargo clippy -p acro-ecma --all-targets -- -D warnings` and `cargo fmt -p acro-ecma -- --check` pass.

### Regression proven by reproduction

Compaction used to shrink element runs to their exact length. Each later append then copied the whole run, and that garbage pushed the heap straight past the collection threshold. With headroom disabled, 100,000 `push` calls triggered 67,231 collections and took 132 s in a debug test. With the 50% headroom, `growing_arrays_and_dictionaries_collect_logarithmically` passes, asserting fewer than 64 collections.

## Throughput against QuickJS-NG

The command is `cargo bench -p acro-ecma --bench engine_vs_quickjs`. Each cell is the speedup, QuickJS time divided by acro-ecma time, taken from the median of 5 runs. Values above 1.0 mean acro-ecma is faster.

| Workload | 4dde2169 | 6c81b174 | 4549ac4c | 22e7257c | 1b4f0e4b | df3f1bf8 |
|---|---|---|---|---|---|---|
| fib_recursive (fib 25) | 0.45 | 0.56 | 0.56 | 0.62 | 0.63 | 0.68 |
| loop_arithmetic (3M iterations) | 0.48 | 0.78 | 0.83 | 1.00 | 1.06 | 1.01 |
| property_access (1M iterations) | 0.65 | 1.07 | 1.10 | 1.29 | 1.29 | 1.30 |
| constructor_objects (300k `new`) | 0.95 | 1.50 | 1.33 | 1.36 | 1.65 | 1.61 |
| array_push_sum (300k) | 0.66 | 0.82 | 0.84 | 0.89 | 0.92 | 0.90 |
| closures (100k) | 0.74 | 0.79 | 0.79 | 0.79 | 0.90 | 0.82 |
| string_build (20k appends) | 0.08 | 0.09 | 1.55 | 1.33 | 1.08 | 1.93 |
| **Geometric mean** | **0.47** | **0.63** | **0.95** | **1.00** | **1.03** | **1.11** |

Absolute times at `df3f1bf8`:

| Workload | acro-ecma | QuickJS-NG |
|---|---|---|
| fib_recursive | 11.41 ms | 7.76 ms |
| loop_arithmetic | 78.71 ms | 79.41 ms |
| property_access | 41.29 ms | 53.52 ms |
| constructor_objects | 43.57 ms | 70.18 ms |
| array_push_sum | 23.76 ms | 21.39 ms |
| closures | 35.78 ms | 29.28 ms |
| string_build | 0.88 ms | 1.71 ms |

Each column is the commit that produced that measurement. The commit messages describe the change behind each step.

Caveats:
- `string_build` runs for about 1 ms, including compilation, so its ratio is noise-dominated; it ranged from 1.08× to 1.93× after ropes. Run-to-run variance on the other workloads is roughly ±10%.
- These seven synthetic workloads are not a general throughput claim, and the switching gate (at least 1.3× geometric mean, no workload below 1.0×) is not met. Calls (`fib`), native built-in calls (`push`) and closure-environment creation are still slower than QuickJS-NG.

## Memory

Retained heap after evaluating each workload and running a full collection, from the bench's `heap B` columns: acro-ecma about 7.9–8.3 KB, QuickJS-NG about 98–100 KB.

This is **not** a like-for-like comparison. QuickJS-NG's figure includes its complete standard library, while acro-ecma's realm holds the staged built-ins only. Peak heap during execution has not been compared yet; that is a switching gate.

## Binary size

The binaries are minimal, each evaluating one script from the command line, built with the same release settings (thin LTO, `panic = "abort"`, symbols stripped). They were built in a scratch crate outside the repository.

| Binary | Size | Net over the empty binary |
|---|---|---|
| Empty Rust binary (baseline) | 339,136 B | — |
| acro-ecma | 573,984 B | about 235 KB |
| QuickJS-NG through rquickjs | 1,373,296 B | about 1,034 KB |

This is also not like-for-like: acro-ecma implements far less of the language and library, and its size will grow as features land.

## Not measured

- Test262 results are not in this file. They are in the 2026-11-05 status of the architecture note.
- The benchmarks have not been re-run on this branch, and `cargo test --release` has not been run on it.
- No fuzzing, sanitizer or allocation-failure-injection runs.
- No peak-RSS comparison.
- No DOM or host-binding workloads: `acro-script` does not use `acro-ecma` yet.
