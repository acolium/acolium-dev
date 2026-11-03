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
| `test/built-ins/Boolean` | 51 | 50 | 37 | Built-in functions lack `name` and `length`, `Number.POSITIVE_INFINITY` and other Number constants are missing, `Symbol`, `eval`. |
| `test/language/statements/switch` | 111 | 108 | 25 | Async functions, generators and classes (Unsupported), `eval`. |
| `test/built-ins/Math` | 327 | 327 | 212 | `Math.random` and `Math.f16round` missing. Built-in functions lack `name` and `length`. |
| `test/built-ins/Array` | 3083 | 3067 | 640 | `forEach`, `map`, `filter`, `reduce`, `some`, `every`, `splice`, `reverse`, `sort`, `shift`, `unshift`, `flat` and `Array.from` missing. `Symbol`, `for-of`. |
| `test/built-ins/Object` | 3411 | 3410 | 2258 | `Symbol`, `Date`, `RegExp`, `JSON`, `Proxy`, `Reflect`, `freeze`/`seal`/`preventExtensions` (no extensibility flag). |
| `test/built-ins/String` | 1223 | 1220 | 610 | Regular expressions (literals and `match`, `replace`, `split`), `Symbol`. Built-in functions lack `name` and `length`. |

Union of the six subsets: 8206 tests, oracle passes 8182, acro-ecma passes 3782, parity gap 4400.

`docs/evidence/test262-acro-pass.txt` is the regression baseline, the 3782 paths acro-ecma passes across the six subsets above. Regenerate it with the same `--subset` flags as the union, and check it with `--check`. Extend the subset list when a new area is gated.

Five `defineProperties` tests (`15.2.3.7-6-a-119`, `-158`, `-160`, `-184`, `-185`) had passed only because `Object.defineProperties` was missing; they now pass for the right reason, after array `length` gained a writability flag.

Blocker counts in the `Object` subset, from the ledger's error messages (current run):

- `TypeError: value is not a function` (276): missing built-ins. The extensibility group is among them (`Object.preventExtensions`, `freeze`, `seal`, `isExtensible`, `isFrozen`, `isSealed`), along with `Object.fromEntries`.
- Missing globals: `Date` (111), `Symbol` (74), `RegExp` (65), `JSON` (47), `Proxy` (40), `Reflect` (5).
- `Unsupported: accessor and async methods` (36), `Unsupported: BigInt literals` (6), `Unsupported: finally blocks` (5), and `Unsupported: for-in and for-of loops` (5, all for-of, since for-in is implemented).

Across the six subsets, `TypeError: value is not a function` (1253 tests) and `Cannot read properties of undefined (reading 'call')` (721, 719 of them in `Array`) are the largest blockers. The second comes from calling a missing `Array.prototype` method with `.call`. Those missing methods are the next target.
