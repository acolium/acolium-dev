# acro-ecma Test262 ledger

## Pins

- Test262: `1ad4043dde692c50c4fe9da7501784ff1526f403` (2026-12-15), 54,022 test files. The checkout must be unmodified.
- Before 2026-12-23 the pin was `d53ebc8b1931d9f1541e43d59650776e4b766248`, 53,616 test files. Older documents, and `docs/evidence/javascript-test262.md`, record runs at that pin.
- Oracle: QuickJS-NG `6d46d07d04041b40f4f49eaa7fdebe44c314c699` (0.17.0), bundled in `vendor/rquickjs/sys/quickjs`. The example runs it in-process as a test-only dependency.

## What counts as correct

When sources disagree, the first one in this list decides:

1. ECMA-262, ECMA-402 and the proposals Test262 covers.
2. Corrections merged by TC39.
3. The current Test262.
4. Independent implementations, such as V8.
5. Recorded results of the frozen QuickJS-NG.

There are two gates, and a run must pass both:

- **Conformance:** every test file passes, and none is skipped.
- **Parity:** no file and no mode passes in QuickJS-NG and fails here, and no path of the baseline stops passing.

## Results at `b5a8953`

The same as at `78637b2` below, but QuickJS-NG passed 44,748 files in the second build. No gap and no regression in either. A rerun of the whole with a collection at every safepoint was not made; 3,000 random programs with it had no finding.

## Results at `78637b2`

| Build | Files | acro-ecma pass | Fail | Excluded | Oracle pass | File gap | Mode gap |
|---|---:|---:|---:|---:|---:|---:|---:|
| Default | 54,022 | **54,022** | 0 | 0 | 44,771 | 0 | 0 |
| `--no-default-features`, without `Intl` and `Temporal` | 45,962 | **45,962** | 0 | 8,060 | 44,747 | 0 | 0 |

- **Excluded** are the files under `test/intl402/` and those that name an `Intl` or `Temporal` feature in their metadata. The runner reports them as skipped, with the reason, and never as passed. This applies only to a build that leaves the features out.
- With a collection at every safepoint, all files of `built-ins/String`, `DataView`, `Map`, `WeakMap`, `Array/prototype`, `Math` and `language/expressions/class` pass in the second build (9,413 files). The other folders were not run in this way at this commit.

## Results at `1977a29`

| Corpus | Files | acro-ecma pass | Fail | Skip | Oracle pass | File gap | Mode gap |
|---|---:|---:|---:|---:|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 | 0 | 44,771 | 0 | 0 |

A run with a collection every 97 allocations gave the same, and so did both at `11e0f13`, `0cfe920`, `23ce147`, `aa0ef47`, `b36f22d` and `511da92`. The two older baselines were not run at this commit.

## Results at `511bf09`

| Corpus | Files | acro-ecma pass | Fail | Skip | Oracle pass | File gap | Mode gap |
|---|---:|---:|---:|---:|---:|---:|---:|
| `1ad4043d`, unmodified (the pin) | 54,022 | **54,022** | 0 | 0 | 44,771 | 0 | 0 |
| Corrected baseline | 53,616 | 53,607 | 9 | 0 | 44,486 | 9 | 18 |
| Historical baseline | 53,616 | 53,606 | 10 | 0 | 44,487 | 10 | 19 |

- The results at `0f43ab8`, `58e1b7d`, `7bff7d9`, `abf63c6`, `5b67c5d`, `9e0f197`, `5a63610`, `5130062`, `bcedd28` and `5bb0a2e` were the same.
- The first row is the gate. The other two are kept for comparison.
- **Corrected baseline:** `d53ebc8b` with one file replaced by the upstream correction. Nothing else differs.
- **Historical baseline:** `d53ebc8b` unmodified. Its last run before the correction, at `9587ff4`, passed 53,614 files. It now fails the original Annex B test and the nine files below.

### Nine files of the old pin that upstream has reversed

The corrected baseline passed completely (53,616 of 53,616, both gaps 0) at `88e8334`, before the engine followed the newer upstream tests. Later commits (`2076fcd`, `1c628e8`) follow the new pin, and nine files of the old one contradict it:

- `test/built-ins/DataView/prototype/byteLength/` `detached-buffer.js`, `resizable-array-buffer-auto.js`, `resizable-array-buffer-fixed.js`, and the same three in `byteOffset/`: they want a TypeError. The current files want 0.
- `test/built-ins/DataView/prototype/byteLength/instance-has-detached-buffer.js`: the same. Upstream removed it.
- `test/built-ins/RegExp/unicode_restricted_identity_escape_alpha.js` and `test/staging/sm/RegExp/unicode-disallow-extended.js`: they want `\A` to be a SyntaxError in unicode mode. The current files exclude `\A`, `\z` and `\Z`, which are now assertions.

QuickJS-NG implements the older behaviour, which is why these files count as parity gaps there. No engine can pass both versions.

## The Annex B `arguments` correction

- Tests: `test/annexB/language/function-code/block-decl-func-skip-arguments.js` contradicted two `staging/sm` tests about a function named `arguments` in a block.
- B.3.2.1 skips the function's `var` binding only when a *parameter* has the name. The implicit arguments object is not a parameter, so after the block `arguments` is the function.
- Upstream corrected the test in commit `1ad4043dde692c50c4fe9da7501784ff1526f403` (Test262 pull request 5112). That commit changes only this file.

| Version of the file | SHA-256 |
|---|---|
| Original, at `d53ebc8b` | `8a225aefbeb41d9a8f5630403141e3b718330d1e946c15a9fb35678da9a90d01` |
| Corrected, at `1ad4043d` | `907f95c793deafe992ca8240df872357878c37025a3eace99c5d9342e1fd31be` |

## Reproduce

```sh
git init -q target/test262
git -C target/test262 fetch --depth 1 https://github.com/tc39/test262.git 1ad4043dde692c50c4fe9da7501784ff1526f403
git -C target/test262 checkout -q FETCH_HEAD
cargo run -p acro-ecma --release --example test262 -- \
  --test262 target/test262 --subset test --require-parity \
  --check docs/evidence/test262-acro-pass.txt --check-scope subset \
  --ledger target/test262-ledger.tsv
```

For the corrected baseline, check out `d53ebc8b1931d9f1541e43d59650776e4b766248` instead and take the one file from the correction:

```sh
git -C target/test262 fetch --depth 1 https://github.com/tc39/test262.git 1ad4043dde692c50c4fe9da7501784ff1526f403
git -C target/test262 checkout FETCH_HEAD -- test/annexB/language/function-code/block-decl-func-skip-arguments.js
```

- The runner exits with an error for a parity gap or a baseline regression. Read `acro-ecma pass` and `skipped` in its summary for the conformance gate, or run `bash scripts/acro-ecma-es2026.sh --full-test262`, which fails for any failure or skip.
- Repeat `--subset` for more directories. `--write-baseline <file>` replaces the pass baseline.
- `docs/evidence/test262-acro-pass.txt` lists 8,182 paths of six directories (Boolean, `statements/switch`, Math, Array, Object, String) that must keep passing.

## Rules of the runner

- Each test runs in the modes its flags allow: sloppy and strict, `onlyStrict`, `noStrict`, `raw` (no harness), or `module`. The ledger records every mode.
- The harness is a script of its own, evaluated before the test in the same realm: `assert.js`, `sta.js`, `doneprintHandle.js` for `async`, then the test's `includes`.
- An unknown metadata layout, flag or phase fails the test. Keys may be quoted or uniformly indented. The metadata of all files of both pins was compared with a YAML library: no difference.
- A `negative` test passes only when the phase and the constructor of the error are the expected ones.
- An `async` test passes when one printed message is exactly `Test262:AsyncTestComplete` and none starts with `Test262:AsyncTestFailure:`. Each `print` call is one message, whatever line breaks it has. An `async` module must also have settled.
- A module whose top-level await is still pending after the event loop ran has failed. One that settles in the event loop is judged by its result.
- `$262` has `createRealm`, `evalScript`, `detachArrayBuffer`, `gc`, `IsHTMLDDA`, `AbstractModuleSource` and `agent`.
- Each run has a deadline of 10 seconds per engine and mode. A mode that exceeds the default limits is run once more with larger ones, and the ledger marks it `+retry`.
