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
- A test can pass for the wrong reason: a negative test that expects a TypeError passes when the method it calls is missing. When a new method makes such a test fail, the baseline check reports it as a regression. The fix belongs in the method, not in the baseline. The `defineProperties` and `map`/`filter` constructor cases were both found this way.

## Current status

| Subset | Files | Oracle pass | acro-ecma pass | Notes |
|---|---:|---:|---:|---|
| `test/built-ins/Boolean` | 51 | 50 | 38 | Built-in functions lack `name` and `length`, `Symbol`, `eval`. |
| `test/language/statements/switch` | 111 | 108 | 25 | Async functions, generators and classes (Unsupported), `eval`. |
| `test/built-ins/Math` | 327 | 327 | 224 | `Math.random` and `Math.f16round` missing. Built-in functions lack `name` and `length`. |
| `test/built-ins/Array` | 3083 | 3067 | 1926 | `splice`, `sort`, `copyWithin`, `shift`, `unshift`, `reverse`, `flat`, `flatMap`, `Array.from` and the ES2023 copy methods missing. Existing methods such as `indexOf`, `push` and `pop` reject array-like receivers. `Symbol`, `for-of`. |
| `test/built-ins/Object` | 3411 | 3410 | 2282 | `Symbol`, `Date`, `RegExp`, `JSON`, `Proxy`, `Reflect`, `freeze`/`seal`/`preventExtensions` (no extensibility flag). |
| `test/built-ins/String` | 1223 | 1220 | 617 | Regular expressions (literals and `match`, `replace`, `split`), `Symbol`. Built-in functions lack `name` and `length`. |

Union of the six subsets: 8206 tests, oracle passes 8182, acro-ecma passes 5112, parity gap 3070.

`docs/evidence/test262-acro-pass.txt` is the regression baseline, the 5112 paths acro-ecma passes across the six subsets above. Regenerate it with the same `--subset` flags as the union, and check it with `--check`. Extend the subset list when a new area is gated.

Five `defineProperties` tests (`15.2.3.7-6-a-119`, `-158`, `-160`, `-184`, `-185`) had passed only because `Object.defineProperties` was missing; they now pass for the right reason, after array `length` gained a writability flag.

Blocker counts across the six subsets, from the ledger's error messages (current run):

- `TypeError: value is not a function` (640): missing built-ins. The largest share is in `Array` (`splice`, `sort`, `copyWithin`, `toSpliced`, `shift`, `reverse`, `unshift`, `toSorted`, `toReversed`, `with`, `flat`, `flatMap`, `Array.from`), then `Object` (`freeze`, `seal`, `preventExtensions`, `isExtensible`, `isFrozen`, `isSealed`, `fromEntries`), and `Math.random`.
- `ReferenceError` for missing globals: `Symbol` (285), `Date` (132), `RegExp` (108), `JSON`, `Proxy` and `Reflect`.
- `TypeError: Array.prototype method called on a non-array` (118): existing methods such as `indexOf`, `push`, `pop` and `join` reject array-like receivers, which the specification allows.
- `name` and `length` own properties missing on built-in functions (105 and 85).
- `Unsupported:` async functions (90), accessor and async methods (77), regular expression literals (77), and for-in and for-of loops (75, all for-of).

The Array callback methods (`forEach`, `map`, `filter`, `some`, `every`, `reduce`, `reduceRight`) were the previous target. They account for most of the change from 3782 to 5112.
