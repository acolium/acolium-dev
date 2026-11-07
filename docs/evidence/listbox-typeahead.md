# Trusted-fixture single-select type-ahead

## Behavior

Before the chunked path, committed text moved a focused fixture listbox only when the entire native commit fit one 128-byte task. The macOS fixture now routes each nonempty chunk for a focused visible listbox or enabled display-size-one select with its commit ID, index and count. The worker accepts the first chunk only after an uncanceled `BrowserKey::Other` keydown for the same select target, then waits for all chunks before matching the assembled prefix.

Matching scans enabled options in the supported direct/direct-optgroup list after the current selection and wraps to the beginning. A nonempty `label` attribute takes precedence over collapsed option text. ASCII letters compare without case; non-ASCII scalars compare exactly. Options disabled directly or by a direct optgroup are skipped. A changed selected index dispatches bubbling `input` then `change`; the worker snapshot carries selectedness into `option:checked` paint. A no-match or unchanged result dispatches neither event. Select chunks do not dispatch text-edit `beforeinput` events or modify a text control's value, caret or selection. The collapsed control popup remains unsupported.

## Bounds and failure behavior

Each task carries at most 128 UTF-8 bytes, each commit has at most 64 chunks and 8,000 logical bytes, and the runner reuses at most eight pending commit slots capped at 8,000 logical bytes each. Actual `String` capacities and allocator overhead are not included in that logical-payload bound. The same slots serve editable text-input commits and carry a kind tag so chunks from the two paths cannot be combined. Queue rejection, missing tails, canceled keydowns, wrong targets, count/order mismatches and oversized sequences do not partially select an option. An unmatched commit ID cannot complete another ID's pending transaction. A non-text task clears incomplete transactions; generation retirement clears all pending state. Separate commit IDs are not combined into a rapid-typing prefix.

## Verification

The size-one regression covers a complete committed-text value, a two-chunk commit that changes selection only after its final chunk, cancellation of the preceding keydown, an out-of-order first chunk, disabled-option matching and input/change ordering. Existing listbox tests cover label and collapsed-text matching, wraparound, three-chunk completion, malformed commit IDs/targets/counts/order, the 8,000-byte limit, no-match/no-op suppression, final demo snapshot paint and full-queue tail rejection/retry. The demo route tests confirm committed-text routing for both select display modes and native text-input eligibility. The serialized local gate and exact test counts are recorded in this handover after verification. These CPU tests verify the fixture contract and queue flow; they do not verify native keyboard, IME or physical-device delivery. No type-ahead latency benchmark was run.
