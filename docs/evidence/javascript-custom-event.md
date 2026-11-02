# Trusted-fixture `CustomEvent` evidence

## Contract and supported surface

The [DOM Standard `CustomEvent` interface](https://dom.spec.whatwg.org/#interface-customevent) extends `Event` with a read-only `detail` value. Its [CustomEventInit dictionary](https://dom.spec.whatwg.org/#dictdef-customeventinit) inherits `EventInit` and defaults `detail` to `null`.

The trusted-fixture runtime exposes `new CustomEvent(type, init)` as an `Event` subclass. It shares the base constructor's bounded DOMString conversion and event-name cap. Its `CustomEventInit` dictionary accepts objects/functions, treats `null`/`undefined` as empty, and rejects other primitive values with `TypeError`, following [Web IDL dictionary conversion](https://webidl.spec.whatwg.org/#es-dictionary). Event initialization flags are converted first; `detail` is then captured once, with absent or `undefined` values becoming `null`. The getter returns the original JavaScript value without copying or stringifying it, including objects, symbols and primitives. `CustomEvent.prototype` inherits from `Event.prototype`, and instances retain normal subclass and `instanceof` behavior. Private details are stored in a realm-local `WeakMap`; invalid getter receivers throw `TypeError`.

Custom events report `isTrusted === false` and dispatch through the existing synchronous `Element.dispatchEvent()` path. They share its listener cap, cancellation, propagation, event-state cleanup and completed-event reuse. Synthetic `click` dispatch does not activate controls, even when an uncanceled `CustomEvent` is used. `initCustomEvent()`, other EventTargets, shadow DOM and user activation remain unsupported. The bounded UI, mouse and pointer constructor subset is documented separately in [specialized event evidence](javascript-ui-mouse-pointer-events.md).

## Deterministic checks

- `custom_event_inherits_event_and_preserves_read_only_detail` checks inheritance, prototype branding, string tag, constructor validation, dictionary getter order, default and undefined detail, object/primitive/symbol identity, read-only access and invalid receivers.
- `event_constructors_reject_primitive_init_dictionaries` checks `EventInit` and `CustomEventInit` primitive rejection while accepting functions and treating `null`/`undefined` as empty dictionaries.
- `custom_event_dispatches_detail_and_keeps_click_default_isolated` checks listener-visible identity, inherited event flags, cancellation, untrusted state, dispatch cleanup, completed-event reuse and a non-canceled synthetic click that leaves checkbox state unchanged.
- `custom_event_listener_types_share_the_document_cap_and_free_slots_on_remove` covers the existing arbitrary-name listener cap shared by custom event types.

The test-first focused run failed both new `CustomEvent` tests while the API was absent. The subsequent standards review found that primitive initialization dictionaries were being boxed instead of rejected; a test failed before the fix and now checks both constructors. Focused CustomEvent and dictionary-conversion results, broader checks and exact-SHA review are recorded in the current handover when this slice is complete. These deterministic `ScriptRuntime` tests do not establish native input delivery, browser interoperability, complete DOM/WebIDL support or ES2026 conformance. No performance improvement is claimed.
