# Trusted-fixture KeyboardEvent evidence

## Implemented contract

`KeyboardEvent` extends `UIEvent` directly, so keyboard instances are not `MouseEvent` instances. The constructor exposes read-only, realm-local branded getters for `key`, `code`, `location`, `ctrlKey`, `shiftKey`, `altKey`, `metaKey`, the ten `EventModifierInit` flags, `repeat` and `isComposing`. `getModifierState()` maps the supported modifier names and returns false for unknown names. `DOM_KEY_LOCATION_STANDARD`, `DOM_KEY_LOCATION_LEFT`, `DOM_KEY_LOCATION_RIGHT` and `DOM_KEY_LOCATION_NUMPAD` are available on both the interface object and prototype.

The constructor follows the bounded UI Events dictionary inheritance chain: `KeyboardEventInit` inherits `EventModifierInit`, which inherits `UIEventInit`, which inherits `EventInit`. Members are converted from least-derived to most-derived dictionaries and in lexicographical order within each dictionary. A field conversion failure prevents reads of later members. `detail` is converted as a signed long; `view` accepts only null because Window objects are unsupported. Missing `detail` defaults to zero, `view` to null, key/code to empty strings, location to zero, and modifiers/repeat/composition to false. `bubbles`, `cancelable` and `composed` use ordinary Event defaults.

Constructed keyboard events remain untrusted and dispatch through `Element.dispatchEvent()` as the original KeyboardEvent instance. Host fixture keydown and keyup are frozen trusted KeyboardEvent instances. They preserve the current bounded key and Shift values, bubble and compose, use an empty `code`, standard `location`, and false defaults for modifiers other than Shift, `repeat` and `isComposing`. Both keydown and keyup are cancelable, and `preventDefault()` sets `defaultPrevented` on each. The host task record and routing are unchanged.

## Tests

- `keyboard_event_constructor_matches_bounded_webidl_surface` covers inheritance and brand boundaries, defaults, all fields, modifier mapping, constants, read-only access, dictionary getter/conversion order and early failure, required arguments and untrusted synthetic dispatch.
- `host_key_events_are_trusted_keyboard_event_instances` covers host event identity/trust, preserved key and Shift data, unspecified-field defaults, frozen state, bubbling/composed flags, cancelability, `preventDefault()` behavior and post-dispatch target cleanup.
- Existing keydown/keyup and browser task tests continue to cover propagation, listener errors, cancellation, activation ordering and worker task routing.

## Limits

The host transport carries a finite semantic key and Shift state only. Physical `code`/`location`, Ctrl/Alt/Meta and other modifier transport, repeat state and IME composition are not inferred. Native owner focus changes do not dispatch focus events; programmatic Element focus/blur events are covered separately. `CompositionEvent`, legacy `charCode`/`keyCode`/`which`, user activation changes, external-page script execution and full UI Events/Web IDL/ES2026 conformance remain unsupported. The bounded FocusEvent constructor and InputEvent constructor/host text-edit behavior are documented separately in [FocusEvent evidence](javascript-focus-events.md) and [InputEvent evidence](javascript-input-events.md). These are deterministic `ScriptRuntime` checks; no native keyboard interaction or performance benchmark was performed.

Compatibility baseline: [UI Events](https://www.w3.org/TR/uievents/) and [Web IDL dictionary conversion](https://webidl.spec.whatwg.org/#es-dictionary).
