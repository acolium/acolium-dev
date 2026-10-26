# Trusted-fixture listbox type-ahead

## Behavior

Before the chunked path, committed text moved a focused fixture listbox only when the entire native commit fit one 128-byte task. The macOS fixture now routes each nonempty chunk with its commit ID, index and count. The worker accepts the first chunk only after an uncanceled `BrowserKey::Other` keydown for the same listbox target, then waits for all chunks before matching the assembled prefix.

Matching scans enabled direct options after the current selection and wraps to the beginning. A nonempty `label` attribute takes precedence over collapsed option text. ASCII letters compare without case; non-ASCII scalars compare exactly. A changed selected index dispatches bubbling `input` then `change`; the worker snapshot carries selectedness into `option:checked` paint. A no-match or unchanged result dispatches neither event. Listbox chunks do not dispatch text-edit `beforeinput` events or modify a text control's value, caret or selection.

## Bounds and failure behavior

Each task carries at most 128 UTF-8 bytes, each commit has at most 64 chunks and 8,000 logical bytes, and the runner reuses at most eight pending commit slots capped at 8,000 logical bytes each. Actual `String` capacities and allocator overhead are not included in that logical-payload bound. The same slots serve editable text-input commits and carry a kind tag so chunks from the two paths cannot be combined. Queue rejection, missing tails, canceled keydowns, wrong targets, count/order mismatches and oversized sequences do not partially select an option. An unmatched commit ID cannot complete another ID's pending transaction. A non-text task clears incomplete transactions; generation retirement clears all pending state. Separate commit IDs are not combined into a rapid-typing prefix.

## Verification

Rust 1.87 tests cover label and collapsed-text matching, wraparound and disabled-option skipping, three-chunk completion with no selection or events before the final chunk, malformed commit ID/target/count/order metadata, the 8,000-byte limit, prevented keydown, no-match/no-op event suppression, final demo snapshot paint, and a full 64-task queue rejecting a later chunk without changing selection or dispatching `input`/`change`. The focused demo route test confirms all chunks preserve their commit metadata. The serialized local gate `RUST_TEST_THREADS=1 RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace formatting, all-target checks, workspace and example tests, all-target Clippy with warnings denied and the no-hosted-CI guard, including all 138 interactive-demo tests. `./scripts/assert-no-ci.sh` passed and `.github/workflows/` remains absent. These CPU tests verify the fixture contract and queue flow; they do not verify native keyboard, IME or physical-device delivery. No type-ahead latency benchmark was run.
