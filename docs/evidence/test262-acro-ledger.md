# acro-ecma Test262 ledger

## Pins

- Test262: `d53ebc8b1931d9f1541e43d59650776e4b766248`, the same revision as [javascript-test262.md](javascript-test262.md).
- Oracle: QuickJS-NG `6d46d07d04041b40f4f49eaa7fdebe44c314c699` (0.17.0), bundled in `vendor/rquickjs/sys/quickjs`. The example runs it in-process as a test-only dependency.

## Reproduce

```sh
mkdir -p target/test262 && git -C target/test262 init -q
git -C target/test262 fetch --depth 1 https://github.com/tc39/test262.git d53ebc8b1931d9f1541e43d59650776e4b766248
git -C target/test262 checkout -q FETCH_HEAD
cargo run -p acro-ecma --release --example test262 -- \
  --test262 target/test262 --subset test/built-ins/Boolean \
  --ledger target/test262-ledger.tsv --check docs/evidence/test262-acro-pass.txt
```

Repeat `--subset` for more directories. `--write-baseline <file>` replaces the pass baseline with the current acro-ecma passes. `--check` exits non-zero if any path in the baseline no longer passes.

## Rules

- Each test runs in the modes its flags allow: sloppy and strict, `onlyStrict` (strict), `noStrict` (sloppy), or `raw` (no harness, no strict prefix).
- Harness files are `assert.js` and `sta.js`, then `doneprintHandle.js` for `async`, then the test's `includes`.
- `async` tests pass when the script prints `Test262:AsyncTestComplete` after pending jobs have run.
- `negative` tests pass only when the observed error name equals `negative.type`. acro-ecma reports `SyntaxError` for a rejected source and `Unsupported: …` for syntax it does not implement, and the latter never matches.
- `module` tests are skipped on both sides and recorded as skipped.
- Neither engine has the `$262` host object, so tests that need it fail on both sides and do not count as parity gaps. The gap count is therefore a lower bound.
- Each run has a 10 second deadline per engine per mode.

## Current status

| Subset | Files | Oracle pass | acro-ecma pass | Notes |
|---|---:|---:|---:|---|
| `test/built-ins/Boolean` | 51 | 50 | 21 | `new Boolean` wrappers (TypeError), `for-of`, `Symbol`. |
| `test/language/statements/switch` | 111 | 108 | 24 | Async functions, generators and classes (Unsupported). |
| `test/built-ins/Math` | 327 | 327 | 212 | `Math.random` and `Math.f16round` missing. |
| `test/built-ins/Array` | 3083 | 3067 | 623 | `Symbol` and `for-of`, generic receivers, missing methods, writable array `length`. |
| `test/built-ins/Object` | 3411 | 3410 | 2023 | `Symbol`, `Date`, `RegExp`, `Proxy`, `JSON`, `freeze`/`seal` (no extensibility flag), writable array `length`. |

Union of the five subsets: 6983 tests, oracle passes 6962, acro-ecma passes 2903, parity gap 4059.

`docs/evidence/test262-acro-pass.txt` is the regression baseline, the 2903 paths acro-ecma passes across the five subsets above. Regenerate it with the same `--subset` flags as the union, and check it with `--check`. Extend the subset list when a new area is gated.

Five `defineProperties` tests were removed from the baseline. They had passed only because `Object.defineProperties` was missing, so the `TypeError` they assert came from the missing function. They need a writable array `length`, which is the next target: `15.2.3.7-6-a-119`, `-158`, `-160`, `-184` and `-185`. Regenerate it with the same `--subset` flags as the union, and check it with `--check`. Extend the subset list when a new area is gated.

Blocker counts in the `Object` subset, from the ledger's error messages (current run):

- `Unsupported: for-in and for-of loops` (1116): the largest single blocker, and the next target. `for-in` needs no `Symbol`.
- `TypeError: value is not a function` (580): missing built-ins, such as `Object.create`, `Object.getPrototypeOf` and `Object.freeze`.
- `TypeError: value is not a constructor` (117), and missing globals `Date` (92), `Symbol` (69), `arguments` (54), `RegExp` (51), `Proxy` (39), `JSON` (36), `Function` (33).
