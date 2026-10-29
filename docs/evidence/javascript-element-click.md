# Trusted-fixture synthetic element click evidence

## Contract

The HTML Standard's `HTMLElement.click()` algorithm returns for disabled form controls and for an element whose click is already in progress; otherwise it fires a synthetic pointer click event with `isTrusted` false. The synthetic-click algorithm does not imply separate `pointerdown`, `pointerup` or `pointermove` events. Pointer Events Level 3 specifies `click` as a `PointerEvent` and gives its event-initialization defaults. See the [HTML `click()` algorithm](https://html.spec.whatwg.org/multipage/interaction.html#dom-click), [HTML event-firing algorithms](https://html.spec.whatwg.org/multipage/webappapis.html#event-firing), the [DOM `isTrusted` definition](https://dom.spec.whatwg.org/#dom-event-istrusted), and [Pointer Events Level 3 click events](https://www.w3.org/TR/pointerevents3/#the-click-auxclick-and-contextmenu-events).

## Shipped fixture behavior

The trusted-fixture element wrapper synchronously dispatches one frozen, bubbling and cancelable click event for generic elements with no modeled activation behavior. Its event is composed and untrusted; `detail` is 0, pointer defaults are `pointerId: 0`, `pointerType: ""`, `isPrimary: false`, `button: 0`, `buttons: 0`, `width: 1`, `height: 1` and `pressure: 0`, and the coordinates are `0,0`. Same-element reentry is suppressed. Disabled supported form controls, including controls disabled through a fieldset, return without dispatch.

Activation behavior is not integrated into synchronous script evaluation. Enabled `button`, `input`, `label`, `option`, `select`, `summary` and `textarea` elements, plus `a`/`area` elements with `href`, throw `NotSupportedError` before dispatch. This makes the boundary explicit; it is a nonstandard compatibility limit and not complete `HTMLElement.click()` behavior. The slice does not create an `Event` or `PointerEvent` instance and does not model user activation.

## Deterministic checks

- `element_click_dispatches_an_untrusted_synthetic_pointer_event_synchronously` checks event metadata, frozen trust, synchronous target-to-ancestor order, same-element reentry suppression and that pointerdown/up/move are not synthesized.
- `element_click_skips_disabled_controls_and_rejects_unhandled_activation_targets` checks disabled-control early return, disabled-fieldset inheritance and the unsupported activation boundary.
- `nested_element_click_listener_errors_reach_the_host_dispatch_outcome` checks that an exception in a nested synthetic click listener remains visible in the enclosing host-dispatch outcome.

These checks run through `ScriptRuntime`; they do not establish browser interoperability, native input delivery or full HTML activation behavior.
