# Trusted-fixture synthetic element click evidence

## Contract

The HTML Standard's `HTMLElement.click()` algorithm returns for disabled form controls and for an element whose click is already in progress; otherwise it fires a synthetic pointer click event with `isTrusted` false. The synthetic-click algorithm does not imply separate `pointerdown`, `pointerup` or `pointermove` events. Pointer Events Level 3 specifies `click` as a `PointerEvent` and gives its event-initialization defaults. See the [HTML `click()` algorithm](https://html.spec.whatwg.org/multipage/interaction.html#dom-click), [HTML event-firing algorithms](https://html.spec.whatwg.org/multipage/webappapis.html#event-firing), the [DOM `isTrusted` definition](https://dom.spec.whatwg.org/#dom-event-istrusted), and [Pointer Events Level 3 click events](https://www.w3.org/TR/pointerevents3/#the-click-auxclick-and-contextmenu-events).

## Shipped fixture behavior

The trusted-fixture element wrapper synchronously dispatches one frozen, bubbling and cancelable click event for generic elements with no modeled activation behavior. Its event is composed and untrusted; `detail` is 0, pointer defaults are `pointerId: 0`, `pointerType: ""`, `isPrimary: false`, `button: 0`, `buttons: 0`, `width: 1`, `height: 1` and `pressure: 0`, and the coordinates are `0,0`. Same-element reentry is suppressed. Disabled supported form controls, including controls disabled through a fieldset, return without dispatch.

Checkbox and radio inputs also have bounded synchronous activation paths. Checkedness is pre-activated before click listeners; cancellation rolls back according to the input's current type. A radio activation retains both the target's prior checkedness and the prior checked group member, restoring the member only if it remains in the target's current group. An uncanceled activation that remains connected after click dispatch emits trusted `input` then trusted `change`. Connectivity is checked once after click listeners, so removing the input in an `input` listener does not suppress the following `change`. Listener exceptions do not skip later listeners or the remaining default-event sequence. Interruption during click dispatch restores pre-activation checkedness/group selection and propagates; interruption during an automatic event propagates without rolling back an uncanceled activation.

Checkbox `indeterminate` and the remaining activation behavior are not implemented. Enabled buttons, labels, options, selects, summaries and textareas, plus `a`/`area` elements with `href`, throw `NotSupportedError` before dispatch. This is a constrained compatibility subset, not complete `HTMLElement.click()` behavior. The slice does not create `Event` or `PointerEvent` instances and does not model user activation.

## Deterministic checks

- `element_click_dispatches_an_untrusted_synthetic_pointer_event_synchronously` checks event metadata, frozen trust, synchronous target-to-ancestor order, same-element reentry suppression and that pointerdown/up/move are not synthesized.
- `checkbox_element_click_toggles_before_click_and_fires_trusted_input_then_change` checks pre-activation visibility, event metadata/trust/order, bubbling, reentry suppression and absence of pointer phases.
- `canceled_checkbox_element_click_restores_checkedness_and_skips_default_events`, `checkbox_element_click_uses_current_type_for_cancelled_activation` and `interrupted_checkbox_script_click_restores_preactivation_state` cover cancellation, type mutation, current-type rollback and click interruption.
- `checkbox_element_click_checks_connectivity_after_click_and_keeps_change_after_removal` checks removal/reconnection timing and continuation after an input listener removes its target; `checkbox_input_listener_errors_do_not_skip_change_or_later_listeners` checks exception continuation and host outcome reporting.
- `radio_element_click_preselects_group_and_dispatches_trusted_events` checks group pre-activation, event trust/order, reentry, group boundaries and listener-error continuation. `canceled_radio_element_click_uses_current_type_and_group`, `canceled_radio_script_click_respects_group_mutation_before_rollback` and `interrupted_radio_script_click_restores_the_previous_group_selection` cover current-type rollback, changed groups and interruption recovery.
- `uncanceled_radio_script_click_dispatches_events_for_its_current_checkbox_type` and `disconnected_radio_script_click_skips_automatic_events` cover type-dependent defaults and the connection check.
- `element_click_skips_disabled_controls_and_rejects_unhandled_activation_targets` checks disabled-control early return, disabled-fieldset inheritance and the unsupported activation boundary.
- `nested_element_click_listener_errors_reach_the_host_dispatch_outcome` checks that an exception in a nested synthetic click listener remains visible in the enclosing host-dispatch outcome.

These checks run through `ScriptRuntime`; they do not establish browser interoperability, native input delivery or full HTML activation behavior.
