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
| `test/built-ins/Boolean` | 51 | 50 | 18 | `new Boolean` wrappers (TypeError), `delete`, `for-in`/`for-of`, missing properties. |
| `test/language/statements/switch` | 111 | 108 | 24 | Async functions, generators and classes (Unsupported). |
| `test/built-ins/Math` | 327 | 327 | 174 | `delete` (Unsupported), `Math.random` and `Math.f16round` missing. |
| `test/built-ins/Array` | 3083 | 3067 | 483 | `delete` (269), array holes (147), `Symbol` (102), generic receivers (77), for-in/of (72), async (61). |

Union of the four subsets: 3572 tests, oracle passes 3552, acro-ecma passes 699, parity gap 2853.

`docs/evidence/test262-acro-pass.txt` is the regression baseline, the 699 paths acro-ecma passes across the four subsets above. Regenerate it with the same `--subset` flags as the union, and check it with `--check`. Extend the subset list when a new area is gated.

Blocker counts in the Array subset, from the ledger's error messages:

- `TypeError: value is not a function` (1013): missing built-in methods, mostly `Object` and `Object.prototype` reflection and the remaining `Array.prototype` methods.
- `Cannot read properties of undefined (reading 'call')` (426): `Object.prototype.hasOwnProperty.call` style helper calls against missing members.
- `delete` (269), array holes (147), `Symbol` (102), `arguments` (39), `Proxy` (25).
