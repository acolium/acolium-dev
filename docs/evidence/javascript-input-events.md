# Trusted-fixture InputEvent constructor evidence

`InputEvent` extends `UIEvent` directly. The bounded constructor follows the inherited `EventInit` and `UIEventInit` dictionaries before `InputEventInit` members `data`, `isComposing` and `inputType`. Base and inherited getters run before derived members; within `InputEventInit`, member conversion follows the listed lexical order. A conversion error prevents reads of later members. UI `detail` uses the existing signed-long conversion, and `view` accepts only `null` because `Window` is unsupported.

The current [W3C UI Events Working Draft](https://www.w3.org/TR/uievents/#interface-inputevent) declares nullable `DOMString` for `InputEventInit.data` and nullable `USVString` for the exposed `InputEvent.data` attribute. The constructor therefore accepts `null`, converts non-null initialization values to strings, and exposes lone surrogates as U+FFFD. `inputType` converts to `DOMString` and defaults to the empty string; `isComposing` converts to Boolean and defaults to false. The `data`, `inputType` and `isComposing` getters are read-only and brand checked. The constructor remains bounded to these core fields and does not expose `DataTransfer`.

Constructed events remain untrusted and dispatch through `Element.dispatchEvent()` as the original InputEvent object. Construction and synthetic dispatch do not mutate a control value, caret or selection and do not synthesize host edit events. The host-generated `beforeinput` and `input` records remain frozen generic Event objects with their existing `data`, `inputType` and `isComposing` properties; host routing and editing defaults are unchanged.

## Deterministic checks

- `input_event_constructor_matches_bounded_webidl_surface` covers inheritance, branding, defaults, nullable data, USVString normalization, field conversions, inherited dictionary getter order, early conversion failure, Symbol rejection, read-only descriptors, subclassing, required arguments and same-instance untrusted synthetic dispatch.
- `event_constructors_reject_primitive_init_dictionaries` covers primitive dictionary rejection and function, `null` and `undefined` dictionary inputs for InputEvent.

These `ScriptRuntime` tests do not establish automatic trusted InputEvent dispatch, native text entry or clipboard integration, composition, DataTransfer, full Input Events/Web IDL/DOM/ES2026 conformance or cross-browser behavior. No allocation, latency, GC or RSS benchmark was run.
