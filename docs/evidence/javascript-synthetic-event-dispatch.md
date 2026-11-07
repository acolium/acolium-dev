# Trusted-fixture synthetic Event dispatch evidence

## Contract and supported surface

The [DOM Standard](https://dom.spec.whatwg.org/#dom-eventtarget-dispatchevent) defines synchronous `EventTarget.dispatchEvent()` and its dispatch-state checks. This evidence covers the base `Event` constructor and `Element.dispatchEvent()` in the trusted-fixture QuickJS realm. `CustomEvent` and the bounded UI, keyboard, focus, input, mouse and pointer constructor subset reuse this dispatch path; see [CustomEvent evidence](javascript-custom-event.md), [specialized event evidence](javascript-ui-mouse-pointer-events.md), [KeyboardEvent evidence](javascript-keyboard-events.md), [FocusEvent evidence](javascript-focus-events.md) and [InputEvent evidence](javascript-input-events.md). Other specialized event constructors, `Document` or `Window` EventTargets, shadow DOM, and user activation remain unsupported.

`new Event(type, init)` converts `type` using the runtime's DOMString subset and accepts an empty string. Its optional `EventInit` dictionary accepts objects/functions and treats `null`/`undefined` as empty; other primitive values throw `TypeError` under [Web IDL dictionary conversion](https://webidl.spec.whatwg.org/#es-dictionary). The three initialization flags default to false. Instances keep private state in a realm-local `WeakMap`; their `isTrusted` value is always false. The runtime's current UTF-8 DOM storage constraint rejects unpaired surrogates, and event type strings are capped at 128 UTF-8 bytes. Listener types are arbitrary and case-sensitive, including the empty string, and share the existing 64-active-listener cap per document generation.

`Element.dispatchEvent(event)` requires a branded Event instance and a live Element wrapper. It synchronously uses the existing bounded path and listener snapshot machinery for capture, target and optional bubbling phases. It sets and retains `target`, then clears `currentTarget` and `eventPhase`; it returns false when `defaultPrevented` is true. Passive listeners cannot cancel, listener exceptions do not escape the dispatch call, and reentrant dispatch of the same Event throws `InvalidStateError`. A completed Event can be dispatched again and can be reused with a current-generation Element after document replacement. A stale Element receiver is rejected.

Synthetic dispatch never invokes a user-agent default. Names such as `click`, `reset` and `submit` use the same base Event semantics and do not toggle controls, reset forms, submit forms or navigate. The host/user-agent event path remains responsible for trusted fixture defaults and its immutable event records.

## Deterministic checks

- `event_constructor_and_listener_type_names_are_bounded_and_case_sensitive` covers conversion, flags, empty and case-sensitive names, the type bound and required `new`.
- `custom_event_listener_types_share_the_document_cap_and_free_slots_on_remove` covers arbitrary types, duplicate registrations, the shared cap and slot release.
- `element_dispatch_event_honors_flags_propagation_and_cancellation` covers path order, phases, bubbling, cancellation and post-dispatch state.
- `synthetic_event_dispatch_honors_passive_and_immediate_stop_flags` and `synthetic_event_stop_propagation_finishes_current_target_listeners` cover passive cancellation, a pre-canceled Event and both propagation-stop methods.
- `synthetic_reset_and_submit_events_do_not_run_form_defaults` covers synthetic `reset` and `submit` dispatch without changing form state or trusting the events.
- `synthetic_event_dispatch_rejects_reentry_and_continues_after_listener_errors` covers dispatch-in-progress rejection, listener error continuation and repeat dispatch.
- `synthetic_event_dispatch_skips_control_defaults_and_validates_live_receivers` covers synthetic `click` without checkbox activation, stale wrapper rejection and Event reuse across generations.
- `event_and_dispatch_methods_validate_required_arguments_and_brands` covers missing arguments, invalid Event brands, wrong receiver, Symbols and unpaired surrogates.

The test-first red run failed the four new source tests before the constructor, arbitrary listener types and dispatch method were implemented. After implementation, the focused `event_` selection passed 19 tests, and `cargo test --locked -p acro-script` passed all 243 tests. The first full local check had one timeout in `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint`; that exact test passed in isolation. A final serial `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` completed workspace all-target checks, unit/doc/example tests, all 292 interactive-demo tests, strict Clippy and the no-hosted-CI guard. The strict Clippy command also exited 0 when rerun directly. Formatting and `git diff --check` passed.

These tests exercise the wrapper and host fixture paths, not native event input, an external browser, full DOM/WebIDL behavior, or full ES2026 conformance. No performance improvement or dispatch-latency claim is made.
