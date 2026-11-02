# Trusted-fixture `Event.isTrusted` evidence

## Contract

The DOM Standard defines `Event.isTrusted` as a read-only Boolean initialized by the event creation/dispatch path. User-agent-dispatched events are trusted; the legacy `HTMLElement.click()` method is a specified exception that dispatches an untrusted click. See the [DOM Standard](https://dom.spec.whatwg.org/#dom-event-istrusted) and [HTML Standard `HTMLElement.click()`](https://html.spec.whatwg.org/multipage/interaction.html#dom-click).

## Shipped fixture behavior

The trusted-fixture host dispatcher creates frozen event records. Host/user-agent click, double-click, keyboard, pointer, text-edit, paste, reset and submit paths explicitly set `isTrusted` to `true`. Programmatic `HTMLElement.click()` dispatches an untrusted synthetic click, while a successful submit default dispatches a separate trusted `submit` event. The frozen record makes the value immutable during and after dispatch. Public `Event`, `CustomEvent`, `UIEvent`, `MouseEvent` and `PointerEvent` instances use realm-local WeakMap-backed state and always report `isTrusted === false`; details are in [synthetic Event evidence](javascript-synthetic-event-dispatch.md), [CustomEvent evidence](javascript-custom-event.md) and [specialized event evidence](javascript-ui-mouse-pointer-events.md).

Other specialized event constructors and a user-activation model remain unsupported. The `true` value identifies the current host/user-agent fixture path; it does not prove that a physical operating-system input event reached the application.

## Deterministic checks

- `registered_click_listener_receives_direct_target_and_mutates_the_bound_document` checks `isTrusted === true`, frozen state and rejected mutation for click events.
- `click_and_double_click_expose_bounded_frozen_detail_and_client_coordinates` checks trusted click events from pointer and keyboard task paths and trusted `dblclick` events.
- `element_click_submit_dispatches_trusted_submit_event_with_submitter` checks that the synthetic click remains untrusted and its uncanceled default dispatches a frozen trusted event with the activated submitter.

The checks run through `ScriptRuntime` and its host-dispatch helpers, not a native event loop. Physical input acceptance and browser interoperability remain unverified.
