# Acro-ECMA / QuickJS-NG parity and benchmark matrix

The Rust example executable produces a standalone, searchable HTML matrix of
every executed differential case, all seven shared performance workloads, and
optionally **all** modes of the pinned Test262 checkout. The frozen
vendor/rquickjs is kept in dev-dependencies only; shipped browser/runtime
crates gain no dependency on QuickJS-NG from this utility.

## Run

From the repository root, using Rust 1.87+ and the vendored oracle:

~~~bash
cargo run --release -p acro-ecma --example parity_bench -- \
  --test262 target/test262 \
  --samples 5 \
  --test262-samples 1 \
  --output target/acro-ecma-parity.html
~~~

The HTML page is opened when the run completes, including if a parity mismatch
causes exit status 1. Use --no-open in CI, remote terminals, or headless
environments. --help lists all switches. Without --test262, the CLI runs the
built-in differential and workload cases, but clearly marks the report as
**incomplete**. A directory must contain harness/assert.js to be accepted as
a Test262 checkout.

For a focused faster run, use e.g.

~~~bash
cargo run --release -p acro-ecma --example parity_bench -- \
  --test262 target/test262 --subset test/built-ins/Promise \
  --max-test262 500 --samples 3 --test262-samples 1 --no-open
~~~

The subset/file-limit is shown as incomplete coverage. The --filter TEXT
option filters only the built-in differential and workload rows; Test262
selection is controlled by --subset and --max-test262. Add --script file.js
as often as needed to include real application scripts as individual parity
and benchmark rows. These run as classic JavaScript in fresh isolated runtimes;
Web/DOM APIs must be provided separately by a host integration harness.
Non-Test262 samples have a configurable --timeout-seconds deadline (default
60 seconds); the shared Test262 harness retains its 10-second deadline.

## Report interpretation

- Every executed row shows the source or Test262 test text, metadata, exact
  Acro-ECMA and QuickJS-NG outcomes, median time in milliseconds, min/max time
  in the hover title, and a QuickJS/Acro time ratio. Both engines are measured
  around **fresh runtime setup + compile/evaluate + result conversion**. The
  existing benchmark's asymmetric conversion boundary is not reused. Both
  engines run Promise-job checkpoints before completion comparison.
- For non-Test262 rows, exact normalized completion strings or thrown error
  names must agree. Unsupported/engine failures are never counted as parity
  passes even if both runtimes fail.
- Test262 rows reuse the existing Test262 runner's metadata, strict/sloppy/raw
  variants, includes, async completion handling, expected negative errors and
  QuickJS oracle. An oracle-failing test is **not** a pass; skipped module or
  unprepared tests are reported individually.
- Post-GC managed heap statistics appear for ordinary differential/workload
  rows. Heap counters from the two engines are **not directly comparable
  process-RSS metrics**. Test262 memory is n/a because its shared harness
  reports only conformance outcomes; the CLI does not invent measurements.
- The HTML is written incrementally using a buffered file writer. A full
  Test262 run can create a very large report, so reserve disk space and review
  --max-test262 before running on constrained machines.
- Exit 0 means only **all selected rows passed**, not replacement readiness.
  Exit 1 means a mismatch, engine failure, skipped row, oracle failure or
  unstable result. Exit 2 means invalid arguments or I/O failure. The report
  header and footer explicitly state the testing scope.

## Production replacement gate

Even if every **selected** row passes, the report **must not** label
Acro-ECMA a drop-in QuickJS-NG replacement. The required gate includes:

1. A pinned, complete Test262 execution with no unexplained skips, including
   ECMAScript module tests once a module harness exists; passing the oracle
   alone is not conformance.
2. Zero confirmed differential behavioral regressions across the shared
   corpus, Test262, real modern-framework scripts, and nested closures,
   classes, proxies, weak references, async generators, and Promise queues.
3. Browser-host parity: DOM bindings, event-loop task/microtask checkpoints,
   timers, modules, native callbacks, FinalizationRegistry scheduling,
   navigation and supported Web APIs. This executable cannot certify browser
   integration because acro-script still uses QuickJS-NG.
4. Bounded stack, heap, OOM, GC-compaction, cancellation, memory-retention and
   reentrancy tests under representative workloads.
5. Documented startup/steady-state latency, throughput, peak memory and RSS
   comparisons, with predeclared acceptance criteria and no unacceptable
   regressions, plus a separate engine-switch change and rollout tests.

The matrix is a repeatable evidence generator for these gates, **not a
substitute for them**. A browser-engine switch must remain a separately
reviewed and verified change.

## Verification

~~~bash
cargo fmt --all -- --check
cargo test -p acro-ecma --test differential
cargo test -p acro-ecma --test workloads
cargo test -p acro-ecma --example parity_bench
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 1 --workload-percent 1 --no-open --output target/parity-smoke.html
~~~

This command-line executable was added from a restricted environment without
cargo, rustc, or rustfmt; compilation, runtime execution and time/RSS
measurements must be completed before accepting benchmark results.
