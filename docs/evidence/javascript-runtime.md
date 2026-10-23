# Trusted-fixture JavaScript runtime evidence

## Revision and dependency boundary

`acro-script` uses upstream `rquickjs` commit `c0bef90967bd91fbe12ce882b81d280db94843d0`. Cargo.lock pins that wrapper Git revision. Its tree records `sys/quickjs` as a submodule gitlink to QuickJS-NG commit `6d46d07d04041b40f4f49eaa7fdebe44c314c699` (0.17.0); the engine revision is not a separate Cargo.lock dependency. The wrapper source declares Rust 1.87.

The crate selects only the `std` feature with default features disabled. The observed feature tree has no `parallel`, `loader`, `dyn-load` or `rust-alloc` feature. The implementation forbids unsafe Rust and calls the wrapper's safe `Runtime`, `Context` and `Ctx::eval` APIs. The API returns copied primitive values; JavaScript object and function handles do not escape the runtime.

## Runtime contract

`ScriptLimits::default()` caps the QuickJS allocator at 16 MiB, JavaScript stack at 256 KiB, source at 256 KiB, copied string results at 64 KiB, and interrupt callback checks at 256 per evaluation. Validated custom limits cap these at 128 MiB of engine allocator usage, 256 KiB of stack, 1 MiB of source, 1 MiB of copied output, and one million callback checks. Zero memory, stack or interrupt limits are rejected because QuickJS interprets those values as unlimited or disabled. Callers must construct a runtime near the top of a dedicated thread with at least a 2 MiB native stack; this crate does not create or verify that thread.

The memory limit uses QuickJS-NG's default C allocator; the Rust allocator feature is not enabled. Tests confirm that an oversized typed-array allocation fails and that QuickJS's tracked `malloc_size` remains within the configured limit. This does not bound allocations made by the Rust wrapper, native stack memory, process RSS, driver memory or any future host binding. The interrupt count is not a wall-clock deadline. A worker thread is not process isolation.

The crate binds no DOM, Web APIs, network, filesystem, OS or native modules. A test checks that `process`, `require`, `fetch`, `std` and `os` globals are undefined. It evaluates synchronous fixtures and exposes a resumable pending-job pump capped at 256 attempts per call. A thrown or interrupted job counts as attempted, stops the current call and is consumed; the result reports whether later jobs remain. For thrown jobs the API exposes only the failure category and discards the JavaScript value, message and stack. A later call can resume the queue. This runtime primitive is not a browser event loop or page task scheduler. Async disposal is exercised in one finite engine regression test. External-page scripts remain disabled.

## Selected ECMAScript 2026 additions through the Rust wrapper

One deterministic `acro-script` test calls selected additions through `ScriptRuntime::evaluate` and observes only copied primitive results. It verifies accurate `Math.sumPrecise` summation (`1e20 + 0.1 - 1e20` yields `0.1`), `Iterator.concat` order, `Array.fromAsync` over a finite array followed by a bounded `pump_jobs` drain, `Error.isError` for an error and a plain object, `Map` and `WeakMap` `getOrInsert` / `getOrInsertComputed` behavior, `Uint8Array` hexadecimal and Base64 round-trips, `JSON.parse` reviver `context.source`, and lexical preservation through `JSON.rawJSON` (`1.20`). These are representative wrapper-path smoke cases, not per-feature Test262 suites, full edition conformance, DOM/page execution, browser task semantics, or evidence that external scripts are safe.

## Verification

Fourteen deterministic unit tests cover primitive results, unsupported values, source/result caps, rejected out-of-range limits, loop interruption and post-interruption reuse, allocator and stack caps, host-global absence, fresh-runtime teardown, bounded batches through 256 jobs, Promise/microtask ordering and resumption, thrown-job category reporting and consumption, interrupted jobs, selected fixed 0.17.0 regressions, and the Rust-wrapper smoke cases above. They do not establish preservation or reporting of thrown JavaScript values, messages or stacks. The asynchronous disposal fixture asserts that the disposal rejection handler runs. The `JS_NewTypedArray` out-of-bounds fix is not exercised through its raw embedder API; `acro-script` exposes no such API. A scoped Test262 slice passed through the upstream QuickJS-NG C runner; it does not test the selected `ScriptRuntime` wrapper paths beyond the one smoke test or establish full ES2026 conformance. See [scoped Test262 evidence](javascript-test262.md).

`CARGO_NET_OFFLINE=true cargo +1.87.0 check --workspace --all-targets --locked`, `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script --locked` and `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed. The local suite includes workspace tests, strict Clippy, formatting and the no-hosted-CI guard. `cargo fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check` also passed before commit.

## Evaluation microbenchmark

The `evaluation` benchmark warms a single runtime and measures 4,096 evaluations of a fixed IIFE that sums 64 integers. Two `cargo bench -p acro-script --bench evaluation --locked` runs on Apple M1 Pro, arm64, macOS 14.7.1 and Rust 1.95.0 measured 9,138 ns and 9,121 ns per evaluation. These are local synthetic workload observations; they do not measure page startup, async task scheduling, DOM calls, allocation count, RSS or native input latency, and they support no comparative speed claim.
