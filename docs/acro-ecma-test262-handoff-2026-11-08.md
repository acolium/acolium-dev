# PR #19 — Test262 correction handoff (2026-11-08)

**Branch:** `acro-ecma/engine-2026-11` (no checkout, rebase or force push performed).
**Scope:** ECMAScript runtime/parser and Test262 conformance; browser integration excluded.
**Test execution:** The authoring environment has no Rust/Cargo toolchain. The commits below are source-reviewed but are **not compiled or benchmark-verified here**. Run the local gate and send back failures before claiming production/ES2026 readiness.

## Corrections committed on top of the user's format commit

| Root cause | Implementation | Focused tests |
| --- | --- | --- |
| `DataView` custom `newTarget.prototype` | Corrected an invalid test assumption: an unrelated custom prototype cannot inherit `DataView.prototype.byteLength`; invoke its intrinsic accessor explicitly to inspect the valid internal slot. | `data_view_newtarget` |
| `TypedArray.prototype.copyWithin` | Revalidate after coercion. For length-tracking arrays, skip source indices absent following a shrink and copy in overlap-safe order. The copy uses raw bytes (preserving Float16/32/64 NaN payload bits), never boxes BigInts per element and no longer allocates a snapshot of the entire typed array (O(1) temporary storage). | `typed_array_resize_coercion` |
| `TypedArray.prototype.fill` | Revalidate fixed-length views after value/start/end coercion; bound stores by the current length of a length-tracking view. | `typed_array_resize_coercion` |
| Integer-indexed `[[Set]]` | Dispatch canonical numeric keys before ordinary setters, respecting the distinct cases of identical vs alternate receiver, valid vs invalid index, ToNumber/ToBigInt conversion, and successful no-op writes to invalid indices. | `typed_array_receiver_set` |
| `new TypedArray(sourceTypedArray)` | Throw `TypeError` for a detached or out-of-bounds source instead of treating it as zero length. Valid length-tracking arrays of current length zero continue to work. | `typed_array_constructor_resizable` |
| `Error.prototype.stack` | Add accessor descriptors with standardized function names/lengths; check the non-inheritable ErrorData slot and implement proxy-observable setter semantics with strict TypeError failures. The current getter returns a minimal implementation-defined string, not a full captured frame trace. | `error_stack_accessor` |
| Error constructors with custom `newTarget` | Resolve `newTarget.prototype` before message/cause coercion and GC-root the chosen prototype and new Error instance. | `error_stack_accessor` |
| Arguments objects | Add an own `Symbol.iterator` property on mapped and unmapped arguments objects, retaining the primordial Array `values` method as a GC-rooted realm intrinsic. | `arguments_iterator` |
| Leading-zero BigInt early errors | Reject legacy decimal spellings such as `08n`, `09n` and `012348n` at tokenization, while preserving valid modern BigInt and sloppy legacy Number forms. | `numeric_bigint_early_error` |
| Directive-prologue strict mode | Scan preceding standalone string-literal statements for a later raw `"use strict"`/`'use strict'` directive, preserving escaped lookalikes and expression continuations. This makes earlier legacy octal/non-octal escape strings produce an early `SyntaxError`. | `strict_directive_prologue` |
| Mapped arguments descriptors | Preserve the argument-to-parameter map after non-configurable/non-enumerable redefinitions; route named-index reads and descriptors through live parameter bindings; update the binding on successful value definitions; disconnect only on successful accessor/nonwritable definitions and deletes. | `mapped_arguments_descriptors` |
| Custom TypedArray.from/of constructor result | Reject objects returned by invalid user constructors with JavaScript `TypeError`, rather than leaking an internal engine error. Maintain the short-result check. | `typed_array_custom_constructor` |
| Gate and diagnostics | Register all new regression suites in the ES2026 gate; add a Test262 progress runner with pinned revision checks, comparable scoped counts, and baseline regression detection. | `scripts/acro-ecma-es2026.sh`, `scripts/acro-ecma-test262-progress.sh` |

The source changes are intended to preserve native-memory limits: no full-array temporary buffer is used for `copyWithin`; other changes are constant-time validations, exotic-property dispatch, and indexed-arguments metadata changes. The mapped-arguments fix may turn a dense element into a named property, incurring one property slot for that index, but does not allocate proportional to the argument array.

## Follow-up corrections (2026-11-09)

These commits continue on the same branch, without a checkout or rebase:

| Root cause | Implementation | Focused tests |
| --- | --- | --- |
| Numeric property names in object binding patterns | A canonical array index in an object destructuring pattern now emits indexed property access, so `{0: x}` reads dense array elements, String-wrapper characters and Proxy integer-key traps correctly. Noncanonical names such as `"00"` and `"4294967295"` retain named-property access. | `destructure_numeric_properties` |
| High peak memory in array rest patterns | `ArrayPatternRest` streams iterator results directly to a GC-rooted result array, removing the intermediate `Vec<Value>` and second full copy. Iterator-step errors still leave the iterator's done state set and clean native roots. | `array_rest_memory` |
| Missing implicit `arguments` object for parameter defaults | The compiler's free-name analysis checks the defaults as well as the function body. An `arguments` reference only in a default, including a nested arrow, now causes the arguments object to be allocated. The simple-parameter fast path remains unchanged. | `default_parameter_arguments` |

These corrections target overlapping groups in the old ledger; their combined Test262 pass-count gain is **not measured** until the next pinned run. The current environment still has no `cargo` or `rustc`, so neither compilation nor benchmark results are asserted.

Run the new focused suites before the full gate:

```bash
cargo test -p acro-ecma --test destructure_numeric_properties
cargo test -p acro-ecma --test array_rest_memory
cargo test -p acro-ecma --test default_parameter_arguments
```

## Local compilation and focused tests

Do not switch branches. Run these commands **on the existing PR branch**, in order:

```bash
git branch --show-current
git status --short
cargo fmt -p acro-ecma -- --check
cargo check -p acro-ecma --all-targets

cargo test -p acro-ecma --test data_view_newtarget
cargo test -p acro-ecma --test typed_array_resize_coercion
cargo test -p acro-ecma --test typed_array_receiver_set
cargo test -p acro-ecma --test typed_array_constructor_resizable
cargo test -p acro-ecma --test error_stack_accessor
cargo test -p acro-ecma --test arguments_iterator
cargo test -p acro-ecma --test numeric_bigint_early_error
cargo test -p acro-ecma --test mapped_arguments_descriptors
cargo test -p acro-ecma --test typed_array_custom_constructor
cargo test -p acro-ecma --test strict_directive_prologue
cargo test -p acro-ecma --test typed_array_resize_locale
cargo test -p acro-ecma --test uint8_coding

cargo test -p acro-ecma --all-targets
cargo clippy -p acro-ecma --all-targets -- -D warnings
bash scripts/acro-ecma-es2026.sh --no-test262
```

If formatting needs adjustment, run `cargo fmt -p acro-ecma` and commit only those formatting changes on the current branch.

## Pinned Test262 before/after comparison

The earlier attached `Archive(1).zip` includes `test262-ledger.tsv`. Extract it as a **baseline**, outside the new report directory, for example:

```bash
mkdir -p target/acro-test262-baseline
unzip -p 'Archive(1).zip' test262-ledger.tsv > target/acro-test262-baseline/20261108-ledger.tsv
```

If the archive is stored elsewhere, use its actual path. Ensure `target/test262` is checked out at pinned revision `d53ebc8b1931d9f1541e43d59650776e4b766248`. The script refuses the wrong project branch or Test262 revision and **does not invoke hosted CI**.

```bash
bash scripts/acro-ecma-test262-progress.sh \
  --test262 target/test262 \
  --baseline target/acro-test262-baseline/20261108-ledger.tsv \
  --report-dir target/acro-test262-after-fixes
```

For a fast focused diagnostic:

```bash
bash scripts/acro-ecma-test262-progress.sh \
  --subset test/built-ins/TypedArray \
  --subset test/built-ins/TypedArrayConstructors \
  --subset test/built-ins/DataView \
  --report-dir target/acro-test262-typed
```

For the entire upstream Test262 `test/` tree (larger than the previously measured scope):

```bash
bash scripts/acro-ecma-test262-progress.sh \
  --full \
  --report-dir target/acro-test262-full
```

The progress runner deliberately does **not** fail on known Test262 failures; it does fail if a previously passing test regresses, the runner fails, the ledger is invalid, or coverage/revision is incomplete. The strict release gate (`scripts/acro-ecma-es2026.sh`) continues to require zero failures and zero skips.

## Performance and robustness gate

```bash
cargo run --release -p acro-ecma --example parity_bench -- \
  --samples 11 --profile-phases --no-open \
  --output target/acro-a39-after-test262-fixes.html
```

Compare correctness, native-memory/RSS, early compilation, cold runtime and warm execution against your pre-change A39 evidence. Send both `test262-summary.txt`, `test262-delta.tsv`, focused failures and the benchmark HTML for final review.

## What the original 2,822 failures represent

From the supplied baseline ledger, **30,496** tests were examined: **26,857 passed**, **2,822 failed**, **817 skipped**. The failures split into **1,767 oracle-pass/Acro-fail** and **1,055 oracle-fail/Acro-fail**. Eight tests passed in Acro while failing in the comparison oracle. This is not the count of distinct implementation bugs or exclusively ES2026-standard features.

The largest overlapping baseline failure clusters were:

| Cluster | Baseline failing tests | Caveat |
| --- | ---: | --- |
| Dynamic `import()` syntax/semantics | 966 | Requires module-loader and host-contract work; not fixed by this patch series. |
| Class declarations/expressions | 290 | Multiple independent parsing, early-error, environment and async-delegation issues. |
| Direct eval | 191 | Lexical environment, binding and early-error correctness remain. |
| Explicit resource management `using`/`await using` | 110 | Edition scope and full lifecycle still need separate specification checks. |
| Immutable-buffer proposal tests | 28 | Do not attribute all such proposal failures to ES2026 readiness. |

The additional strict-directive correction targets the ten string-literal prologue negative tests and related strictness cases; it too remains unverified until compilation and Test262 rerun. The targeted fixes above address several demonstrable Test262 root causes, including the 18-case mapped-arguments descriptor family and four leading-zero BigInt cases. The 72 async-generator delegation failures recording `TypeError: value is not iterable` also exercise `[...arguments]`, so they may already be resolved by the separate `arguments[Symbol.iterator]` correction; this remains an inference until the next ledger. These commits **do not establish closure of the remaining thousands of independent failures**. An unverified patch is not counted as a passing test. The next Test262 ledger, rather than a guessed pass count, is the source of truth.
