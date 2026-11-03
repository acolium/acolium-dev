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
- A test can pass for the wrong reason: a negative test that expects a TypeError passes when the method it calls is missing. When a new method makes such a test fail, the baseline check reports it as a regression. The fix belongs in the method, not in the baseline. The `defineProperties`, `map`/`filter` constructor, `shift` on a function and `Array.from` constructor cases were all found this way.

## Current status

| Subset | Files | Oracle pass | acro-ecma pass | Notes |
|---|---:|---:|---:|---|
| `test/built-ins/Boolean` | 51 | 50 | 43 | `Symbol`, `eval`, and user-defined functions' `name` and `length`. |
| `test/language/statements/switch` | 111 | 108 | 25 | Async functions, generators and classes (Unsupported), `eval`. |
| `test/built-ins/Math` | 327 | 327 | 304 | Six `typeof` checks return `undefined`, and four `Math` constants are missing their own properties. |
| `test/built-ins/Array` | 3083 | 3067 | 2368 | `@@species` (`concat`, `map`, `filter`, `splice`), `Symbol`, and `lastIndexOf` edge cases account for most of the rest. |
| `test/built-ins/Object` | 3411 | 3410 | 2521 | `Symbol`, `Date`, `RegExp`, `JSON`, `Proxy`, `Reflect`, `freeze`/`seal`/`preventExtensions` (no extensibility flag). |
| `test/built-ins/String` | 1223 | 1220 | 703 | Regular expressions (literals and `match`, `replace`, `split`), `Symbol`. |

Union of the six subsets: 8206 tests, oracle passes 8182, acro-ecma passes 5964, parity gap 2218.

`docs/evidence/test262-acro-pass.txt` is the regression baseline, the 5964 paths acro-ecma passes across the six subsets above. Regenerate it with the same `--subset` flags as the union, and check it with `--check`. Extend the subset list when a new area is gated.

Five `defineProperties` tests (`15.2.3.7-6-a-119`, `-158`, `-160`, `-184`, `-185`) had passed only because `Object.defineProperties` was missing; they now pass for the right reason, after array `length` gained a writability flag.

Blocker counts across the six subsets, from the ledger's error messages (current run):

- `TypeError: value is not a function` (437): missing built-ins. In `Object` these are the extensibility group (`Object.preventExtensions`, `freeze`, `seal`, `isExtensible`, `isFrozen`, `isSealed`) and `Object.fromEntries`. Some `Array` methods are also still absent.
- `ReferenceError` for missing globals: `Symbol` (286), `Date` (132), `RegExp` (108), `JSON` (67), `Proxy` (66) and `Reflect`.
- `Unsupported:` async functions (90), regular expression literals (77), accessor and async methods (77), and for-in and for-of loops (75, all for-of).
- `TypeError: Cannot convert undefined or null to object` (50) and `SyntaxError` (57).

Built-in functions have `name` and `length`. User-defined functions still lack both, because the `Code` struct does not carry a function name yet. Only 23 property-attribute failures remain, all in `Object.defineProperty(ies)` and `getOwnPropertyDescriptor`.
