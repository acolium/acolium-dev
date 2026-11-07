# Scoped Test262 feature evidence

## Run identity

- Test262: `d53ebc8b1931d9f1541e43d59650776e4b766248`.
- QuickJS-NG: `6d46d07d04041b40f4f49eaa7fdebe44c314c699` (0.17.0).
- Runner: the pinned QuickJS-NG `run-test262` C runner, freshly built in a temporary directory.
- Host: macOS 14.7.1 arm64; Apple clang 16.0.0; Python 3.13.2.
- Result: 498 feature-tagged test files, 990 strict/non-strict executions, 990 passed, 0 failed, 0 skipped.
- Standard: [ECMA-262 2026 keyed collections](https://tc39.es/ecma262/2026/multipage/keyed-collections.html) defines the seven Set composition methods covered below.

## Per-feature results

| Feature bucket | Test262 tag | Selected files | Executions | Passed | Failed | Skipped |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `Math.sumPrecise` | `Math.sumPrecise` | 10 | 20 | 20 | 0 | 0 |
| `Iterator.concat` | `iterator-sequencing` | 32 | 64 | 64 | 0 | 0 |
| `Array.fromAsync` | `Array.fromAsync` | 95 | 186 | 186 | 0 | 0 |
| `Error.isError` | `Error.isError` | 12 | 24 | 24 | 0 | 0 |
| Map default retrieval | `upsert` | 33 | 65 | 65 | 0 | 0 |
| WeakMap default retrieval | `upsert` | 39 | 77 | 77 | 0 | 0 |
| Uint8Array hexadecimal/Base64 | `uint8array-base64` | 70 | 140 | 140 | 0 | 0 |
| JSON reviver source access | `json-parse-with-source` | 5 | 10 | 10 | 0 | 0 |
| `JSON.rawJSON` | `json-parse-with-source` | 16 | 32 | 32 | 0 | 0 |
| `Set.prototype.difference` | `set-methods` | 28 | 56 | 56 | 0 | 0 |
| `Set.prototype.intersection` | `set-methods` | 28 | 56 | 56 | 0 | 0 |
| `Set.prototype.isDisjointFrom` | `set-methods` | 25 | 50 | 50 | 0 | 0 |
| `Set.prototype.isSubsetOf` | `set-methods` | 23 | 46 | 46 | 0 | 0 |
| `Set.prototype.isSupersetOf` | `set-methods` | 25 | 50 | 50 | 0 | 0 |
| `Set.prototype.symmetricDifference` | `set-methods` | 28 | 56 | 56 | 0 | 0 |
| `Set.prototype.union` | `set-methods` | 29 | 58 | 58 | 0 | 0 |
| **Total** | | **498** | **990** | **990** | **0** | **0** |

## Selection and execution contract

[`scripts/test262_feature_report.py`](../../scripts/test262_feature_report.py) verifies both exact Git revisions and rejects modifications under the selected Test262 `test/` and `harness/` trees or the QuickJS source tree. It selects only files carrying the listed tag beneath these built-in directories: `Math/sumPrecise`, `Iterator/concat`, `Array/fromAsync`, `Error/isError`, both `Map/prototype/getOrInsert*` directories, both corresponding `WeakMap` directories, six `Uint8Array` hex/Base64 method directories, `JSON/parse`, `JSON/rawJSON` plus `JSON/isRawJSON`, and the seven Set composition method directories under `Set/prototype`.

The reporter copies only the pinned engine configuration's `[features]` section. It sets Test262 mode to `all` and enables async and module tests. It does not load the engine's known-error file, exclude list or full-suite test list. The normal Test262 harness is used for selected tests, but no standalone harness-only test batch was run. Each bucket is limited to 120 selected files and 30 seconds; selection is capped at 800 files total. CMake configure/build steps have 120/180-second timeouts and the runner uses one worker thread per bucket.

To reproduce, check out Test262 and QuickJS-NG at the revisions above, then provide their local paths. Python's standard library, Git, CMake and a C compiler are required; the script does not fetch sources or add dependencies.

```sh
python3 scripts/test262_feature_report.py \
  --test262-dir /path/to/test262 \
  --quickjs-source /path/to/quickjs-ng \
  --output /tmp/javascript-test262-report.md
```

## Limits

This is evidence for upstream QuickJS-NG through its C runner, not for Acrolium's Rust `ScriptRuntime`; the adjacent wrapper tests cover the seven Set methods with representative operands and a generic set-like object. Separate runtime-path regressions verify `Iterator.concat` eager method lookup with lazy inner-iterator opening and early close, plus `Array.fromAsync` normal completion, async `next()` rejection without close, awaited mapper-rejection close with preserved rejection identity, and synchronous yielded-promise rejection whose synchronous `return()` result is not awaited. The tests use a bounded job-pump checkpoint. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-script` passed 263 tests on 2026-11-04. These tests do not establish browser task/page-microtask semantics, DOM/WebIDL integration, user interaction, external-script safety, process isolation or full ECMAScript 2026 conformance. The selected directories cover the named language additions, not the complete Test262 corpus or all prerequisites/edge cases.
