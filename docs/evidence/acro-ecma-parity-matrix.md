# Acro-ECMA / QuickJS-NG parity and benchmark matrix

The Rust example executable produces a standalone, searchable HTML matrix of
every executed differential case, all seven shared performance workloads, and
optionally **all** modes of the pinned Test262 checkout. The frozen
vendor/rquickjs is kept in dev-dependencies only; shipped browser/runtime
crates gain no dependency on QuickJS-NG from this utility.

## Run

First, prepare the exact Test262 revision used by the strict replacement gate.
This corpus is an **external checkout**; Cargo does not install it, and the
benchmark intentionally does not silently fetch it. From the repository root:

~~~bash
git clone https://github.com/tc39/test262.git target/test262
git -C target/test262 checkout 1ad4043dde692c50c4fe9da7501784ff1526f403
git -C target/test262 rev-parse HEAD
~~~

These commands require `target/test262` to **not exist yet**. If it already
exists, inspect it instead of deleting or overwriting it. Point `--test262`
at the actual checkout root containing both `harness/assert.js` and `test/`.
The replacement gate checks the exact pinned Git revision **before** starting
the expensive Test262 run and reports corrective instructions when missing or
incorrect. A successful corpus checkout alone cannot satisfy the independent
`--gate-evidence` checks.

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
  rows, with both engines' global JavaScript contexts still alive when sampled.
  Previously QuickJS-NG's context was destroyed *before* its post-GC sample,
  while Acro-ECMA's realm remained alive; that understated the QuickJS figure
  and invalidated the direct lifetime comparison. Heap counters still use
  distinct engine accounting models and are **not directly comparable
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

The separate `--replacement-gate` mode is a strict, fail-closed release
readiness check. It returns **exit 0 only when every declared switching gate
passes** and prints a check-by-check HTML matrix. Ordinary benchmark mode
retains its previous meaning: exit 0 covers only the selected rows.

To run a release gate against the exact pinned Test262 revision:

~~~bash
cargo run --release -p acro-ecma --example parity_bench -- \
  --replacement-gate --test262 target/test262 \
  --gate-evidence target/acro-release-evidence.txt \
  --samples 7 --test262-samples 1 \
  --output target/acro-replacement-gate.html
~~~

The evidence file is a *machine-produced input from separately audited test
runners*, not a substitute for running those tests. Example schema (the values
below are illustrative and **not** evidence of passing):

~~~text
schema=acro-replacement-v2
acro_revision=<40-character checked-out repository commit>
quickjs_revision=6d46d07d04041b40f4f49eaa7fdebe44c314c699
test262_revision=1ad4043dde692c50c4fe9da7501784ff1526f403
runner=<immutable CI artifact or build/run identifier>
module_parity=pass
browser_host=pass
event_loop=pass
gc_oom=pass
fuzz=pass
browser_latency=pass
cells=<CSV file of the peaks, relative to this file>
~~~

`cells` is what `scripts/acro-ecma-cells.py --csv FILE` writes. The gate needs
a `heap` and an `rss` row of every workload, with acro-ecma's peak at most
QuickJS-NG's, and refuses malformed and duplicate rows. A field that is
missing, or a schema, QuickJS-NG or Test262 revision that is not the pinned
one, ends the run before the corpus starts. The checkouts of the engine and of
the corpus may have no changed and no extra files, every Test262 variant must
pass in acro-ecma whatever QuickJS-NG does with it, a workload must complete
with a value rather than throw alike in both engines, and no workload may be
slower with the creation of the runtime included.

The release gate checks the input's revision identities and named results,
but **cannot authenticate an evidence file or prove its producer actually
exercised the required scenarios**. Reviewers must examine the named runner,
source revisions, execution logs, feature coverage, resource limits and peak
measurement methodology. Unverifiable attestations cannot support a credible
replacement claim. For this reason the HTML labels a full PASS *subject to
evidence audit*, and engine switching is a separate reviewed change.

The gate requirements are:

1. A pinned, complete Test262 execution with no unexplained skips, including
   ECMAScript module tests once a module harness exists; **every test passed
   by frozen QuickJS-NG must pass Acro**, while oracle-failing cases are not
   silently counted as an Acro failure. Missing/unprepared cases block the
   gate. The CLI requires all `test` directories and rejects filtered,
   subset and source-file-limited runs.
2. Zero differential behavioral regressions across the shared fixed corpus,
   all seven performance workloads, plus any additional `--script` inputs;
   separate module and modern-app evidence must cover nested closures,
   classes, proxies, weak references, async generators, and Promise queues.
3. Throughput **>=1.3x QuickJS-NG geometric mean** over all shared workloads,
   and **>=1.0x on every workload**, at 100% reference iteration count and at
   least five independent runs. This uses median *evaluate and conversion*
   time, without runtime/context setup, so there is no claim of precise
   steady-state JIT throughput. Exact sample timings remain in the HTML.
4. Browser-host parity: DOM bindings, event-loop task/microtask checkpoints,
   timers, modules, native callbacks, FinalizationRegistry scheduling,
   navigation and supported Web APIs. An **Acro-powered** host is required:
   acro-script's existing QuickJS-NG implementation is not sufficient.
5. Bounded stack, heap, OOM, GC-compaction, weak/ephemeron retention,
   cancellation, reentrancy and differential fuzzing evidence.
6. Directly measured peak managed heap no greater than QuickJS-NG on the
   *same workload and accounting basis*, plus independent browser latency
   evidence. Post-GC snapshot numbers in the matrix are **not** peak heap.
7. Clean source checkout and matching Acro-ECMA, Test262 and QuickJS-NG
   revision identities. The gate is designed to **block today** until
   module/host/GC/peak-memory proof is actually available.

Passing all these gates supports an auditable decision to replace QuickJS-NG
within the **declared compatibility and workload scope**. It does **not**
constitute a mathematical proof that every possible ECMAScript program or
Web API behaves identically: conformance suites are necessarily incomplete.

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
