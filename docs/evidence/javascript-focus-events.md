# Trusted-fixture FocusEvent constructor evidence

`FocusEvent` extends `UIEvent` directly. The bounded constructor implements the inherited `EventInit` and `UIEventInit` dictionaries followed by `FocusEventInit.relatedTarget`: getters are observed in base-to-derived dictionary order, and a failed inherited conversion prevents later dictionary member reads. UI `detail` uses the existing signed-long conversion; `view` accepts only `null` because `Window` is unsupported. `relatedTarget` defaults to `null` and accepts either `null` or a live Element wrapper from the current document generation. Unsupported EventTargets and stale-generation wrappers throw `TypeError`.

The `relatedTarget` getter is read-only and brand checked. Constructed instances remain untrusted, expose `[object FocusEvent]`, and dispatch as the original FocusEvent object through the existing synchronous Element path. Construction or synthetic dispatch does not update focus state or cause host focus, blur, focusin or focusout events. The existing `Element.focus()` and `Element.blur()` behavior and owner handoff are unchanged.

## Deterministic checks

- `focus_event_constructor_matches_bounded_webidl_surface` covers inheritance, branding, defaults, a live Element, nullable related targets, rejected unsupported EventTargets, getter order, early conversion failure, required arguments, read-only access and same-instance untrusted synthetic dispatch.
- `focus_event_related_target_rejects_stale_generation_wrappers` covers current-generation validation after document replacement.
- `event_constructors_reject_primitive_init_dictionaries` covers the FocusEvent dictionary's rejection of primitive values and acceptance of function, `null` and `undefined` dictionaries.

These `ScriptRuntime` tests do not establish automatic trusted focus event dispatch, focus options, scrolling, accessibility behavior, native input delivery or full UI Events/DOM/Web IDL/ES2026 conformance. No allocation, latency, GC or RSS benchmark was run.
