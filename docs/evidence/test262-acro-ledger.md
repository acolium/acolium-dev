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
- A test can pass for the wrong reason: a negative test that expects a TypeError passes when the method it calls is missing. When a new method makes such a test fail, the baseline check reports it as a regression. The fix belongs in the method, not in the baseline. Cases found this way: `defineProperties`, the `map`/`filter` constructor check, `shift` on a function, `Array.from` constructors, `Reflect.construct` in `isConstructor`, and `__proto__` in an object literal.

## Current status

| Subset | Files | Oracle pass | acro-ecma pass | Notes |
|---|---:|---:|---:|---|
| `test/built-ins/Boolean` | 51 | 50 | 50 | None. |
| `test/language/statements/switch` | 111 | 108 | 108 | None. |
| `test/built-ins/Math` | 327 | 327 | 327 | None. |
| `test/built-ins/Array` | 3083 | 3067 | 2946 | Typed arrays (87 files name one), `Array.fromAsync` (22, async generators and `yield*`), and destructuring in `for`-`of` bindings (13, most in `prototype/entries` and `toLocaleString`). |
| `test/built-ins/Object` | 3411 | 3410 | 3378 | `Object.seal` over typed arrays (about 20), mapped `arguments` in `defineProperty` (5), and a few `Proxy` invariants. |
| `test/built-ins/String` | 1223 | 1220 | 1182 | Regular-expression syntax (the `v` flag and duplicate named groups, 10), `String.raw` template syntax (4), and `normalize` (3, which needs Unicode tables). |

Union of the six subsets: 8206 tests, oracle passes 8182, acro-ecma passes 7991, parity gap 191.

Outside the gate, `test/built-ins/Date` (594 files) passed 575 of the oracle's 583 when it was last measured. It is not part of the union.

`docs/evidence/test262-acro-pass.txt` is the regression baseline, the 7991 paths acro-ecma passes across the six subsets above. Regenerate it with the same `--subset` flags as the union, and check it with `--check`.

Blocker counts across the six subsets, from the ledger's error messages (current run):

- `ReferenceError: Uint8Array is not defined` (78), with `Float64Array` (12), `Int32Array` (3) and `ArrayBuffer` (2). Most typed-array tests also use resizable or transferable buffers, so basic typed arrays alone unlock only a few.
- `SyntaxError` (10), syntax the parser rejects. Its causes are not yet classified.
- Destructuring in `for`-`in` and `for`-`of` bindings (13).
- `ReferenceError: Map`, `Set`, `WeakMap` or `WeakSet` is not defined: none left in these subsets.
- Mapped `arguments`: a parameter is not updated by a write to `arguments[i]` (5).
- `Unsupported: class heritage` (3), `new.target` (2), and `yield delegation` (2).
- Async generator objects (3), which throw the `not supported yet` TypeError.
- `String.prototype.normalize` (3), which needs Unicode tables.

The next target is typed arrays with `ArrayBuffer` and resizable buffers (about 100 gate tests), then destructuring in `for`-`in` and `for`-`of` (13), mapped `arguments` (5), class heritage with `super` and `new.target`, `yield*`, and async generator objects (3).
