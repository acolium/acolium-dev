# Trusted-fixture `Element.append()` and `prepend()` evidence

## Target and scope

Expose `append()` and `prepend()` on trusted-fixture Element wrappers using the existing insertion bridge. Support zero arguments as a no-op and one detached same-generation Element or Text wrapper. Do not expose these methods on Text or Document wrappers.

## Behavior and invariants

- Both methods have function length zero and return `undefined`.
- A detached Element may be used as the parent. `append()` places the supplied child after existing children; `prepend()` places it before existing children and appends when the parent is empty.
- Successful insertion preserves the child wrapper/subtree identity and advances the document mutation revision once.
- Zero-argument calls and rejected operations leave tree links and the revision unchanged.
- Strings, multiple arguments, invalid/stale wrappers, Document-root children, and already-parented children are rejected. No one-step reparenting, `DocumentFragment`, variadic ParentNode surface, or string conversion is implemented.
- Insertion uses existing textarea and radio sidecar maintenance. No new retained state or node storage is added.

## Verification

- `element_append_prepend_preserve_order_and_support_detached_parents` and `element_append_prepend_validate_unsupported_inputs_atomically` passed in `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 RUST_TEST_THREADS=1 cargo +1.87.0 test -p acro-script --locked element_append_prepend`.
- `cargo +1.87.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed.
- `LC_ALL=C RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed the workspace gate on retry. Its first run hit the existing intermittent `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint` timeout; the isolated test then passed 1/1 before the successful full retry.
- Fresh GPT-6 Luna High review of source commit `cd56a991ebb6da5c2c9624b66bf1c82bb2179a79` found no actionable findings, verified branch and parent, checked the complete diff, and reran the focused two-test group.

## Evidence limits

No standalone latency, allocation-count, RSS, app-window interaction, physical-input, or external-browser interoperability check was performed. These fixture tests do not establish full ParentNode/Web IDL behavior, CSS 3.0, ES2026, or browser readiness.
