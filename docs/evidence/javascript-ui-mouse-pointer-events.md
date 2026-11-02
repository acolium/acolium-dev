# Trusted-fixture UI, mouse and pointer event constructors

The trusted-fixture QuickJS realm exposes `UIEvent`, `MouseEvent` and `PointerEvent` as constructors with the prototype chain `Event` → `UIEvent` → `MouseEvent` → `PointerEvent`. Their getters use realm-local `WeakMap` state and brand checks. They inherit `Event` initialization and synchronous `Element.dispatchEvent()` behavior, and report `isTrusted === false`.

`UIEvent.view` is always `null` because this runtime has no `Window` object; a non-null `view` initialization value throws `TypeError`. `detail` uses the Web IDL `long` conversion and defaults to zero. `MouseEvent` exposes `screenX`, `screenY`, `clientX`, `clientY`, `button`, `buttons` and `relatedTarget`. Coordinates and `detail` use signed 32-bit conversion, `button` uses signed 16-bit conversion, and `buttons` uses unsigned 16-bit conversion. `relatedTarget` accepts `null`/`undefined` or a live Element wrapper in the active document generation; unsupported values and stale/cross-generation wrappers throw `TypeError`.

The mouse modifier dictionary supports `ctrlKey`, `shiftKey`, `altKey`, `metaKey` and the ten `modifier*` flags in UI Events `EventModifierInit`. `getModifierState()` maps those flags to the corresponding UI Events key names and returns false for unrecognized names. Its argument uses the bounded runtime's DOMString conversion.

`PointerEvent` adds `pointerId`, `width`, `height`, `pressure`, `tangentialPressure`, `tiltX`, `tiltY`, `twist`, `altitudeAngle`, `azimuthAngle`, `pointerType` and `isPrimary`. Integer fields use their declared Web IDL conversions; double/float fields reject non-finite values, and float fields are rounded to binary32. Defaults are `pointerId: 0`, `width: 1`, `height: 1`, zero pressure/tilt/twist, `altitudeAngle: Math.PI / 2`, `azimuthAngle: 0`, an empty `pointerType` and `isPrimary: false`.

The implementation follows the [UI Events specification](https://www.w3.org/TR/uievents/), [Pointer Events Level 3 Recommendation](https://www.w3.org/TR/pointerevents3/) and [Web IDL conversions](https://webidl.spec.whatwg.org/#es-dictionary) for the listed subset. Pointer Events `coalescedEvents` and `predictedEvents` sequences and `getCoalescedEvents()`/`getPredictedEvents()` are unsupported. Legacy `layerX`/`layerY`, `WheelEvent`, pointer capture, native pointer stream generation, `Document`/`Window` EventTargets and external-page scripts are also unsupported.

Constructed mouse/pointer events can be synchronously dispatched through `Element.dispatchEvent()`. That path retains the event target, clears current target and phase afterward, and honors propagation and cancellation, but never runs click, checkbox, reset, submit, navigation or user-activation defaults. Host-generated fixture events and native input routing are unchanged. See [synthetic Event evidence](javascript-synthetic-event-dispatch.md) for dispatch rules.

## Verification

- `ui_mouse_and_pointer_events_expose_bounded_inherited_interfaces` checks constructor availability, prototype and `instanceof` relationships, default values, modifier defaults, read-only descriptors, brand checks, required arguments, construction with `new`, and the absence of unsupported coalesced/predicted fields and methods.
- `specialized_event_dictionaries_preserve_webidl_conversion_and_getter_order` checks inherited getter order, signed/unsigned conversions, float/double behavior and errors, every exposed pointer field, modifier mappings, valid and invalid `view`/`relatedTarget`, and string conversion errors.
- `synthetic_pointer_event_dispatch_uses_existing_path_without_control_defaults` checks cancellation, listener-visible event identity/fields, dispatch-state cleanup, untrusted state and unchanged checkbox checkedness for synthetic `click`.
- `mouse_event_related_target_rejects_stale_generation_wrappers` checks rejection after document replacement.
- `event_constructors_reject_primitive_init_dictionaries` checks that `Event`, `UIEvent`, `MouseEvent`, `PointerEvent` and `CustomEvent` reject primitive init dictionaries and accept functions, `null` and `undefined`.

These are deterministic `ScriptRuntime` checks. They do not establish external-browser interoperability, native pointer delivery, pointer capture, complete UI Events/Pointer Events/Web IDL behavior, external-page script execution or ES2026 conformance. No allocation, latency or retained-heap benchmark was run, so no performance claim is made.
