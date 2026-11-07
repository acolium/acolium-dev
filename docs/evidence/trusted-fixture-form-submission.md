# Trusted-fixture GET form submission evidence

## Contract

The HTML form submission algorithm dispatches a cancelable `submit` event before validation and default submission. A submitter is the control that initiated submission. This fixture implements a restricted path using the [HTML form submission algorithm](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-algorithm) and [form data set](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constructing-the-form-data-set) as references; it does not claim general form or browser conformance.

## Shipped fixture behavior

Enabled `button[type=submit]` and `input[type=submit]` controls submit only after an uncanceled click. Direct host pointer and keyboard activation dispatch their trusted click through the page worker; `HTMLElement.click()` dispatches an untrusted synthetic click and runs the same supported default. Enter on a focused supported single-line text input first dispatches its cancelable keydown, then re-resolves the form's first enabled, rendered submit button and queues one trusted click if the keydown was allowed. That click follows the same submit path. No-button fallback is unsupported. The default resolves the activated control's current form owner, dispatches a frozen trusted, bubbling, cancelable, non-composed `submit` event, and exposes that control as `event.submitter`. Preventing either the click or submit event cancels navigation. A per-form reentry flag is set before submit listeners run and cleared after dispatch; a nested activation for that same form cannot dispatch another submit event, while submission from a different form remains independent. The resolved form stays captured across `submit` listeners: moving the submitter to another form does not retarget the active submission, while the current form controls and form/submitter attributes are read after dispatch.

After an uncanceled event, the host serializes the current successful entries in tree order using the DOM form-entry iterator. The supported controls are named text inputs, textareas, checked checkboxes/radios and only the activated submitter; disabled controls and unsupported types are omitted. The host accepts GET, `application/x-www-form-urlencoded`, an empty or `_self` target and only the compiled `fixture://local/index.html` and `fixture://local/details.html` routes. The query replaces any action query and stays before its fragment. It updates the fixture address/history and loads the local compiled page; it does not issue a network request. Encoded query data and the complete resulting address are bounded, with the full address capped at 8,192 UTF-8 bytes. Unsupported methods, encodings, targets and remote actions keep the current document in place and surface a bounded address error.

The demo's Index fixture now includes a small GET form that submits to the local Details fixture. External HTTPS documents retain their separate script-free, host-owned form path. Constraint validation, submit-event support for parser-discovered page scripts, `requestSubmit()`, `submit()`, POST, downloads, browsing-context targets, general user activation and general event interfaces remain unsupported.

## Deterministic checks

- `element_click_submit_dispatches_trusted_submit_event_with_submitter` checks click/submit trust, frozen event state, bubbling and the submitter property.
- `element_click_submit_defaults_require_uncanceled_click_and_submit_events` checks each cancellation boundary.
- `element_click_submit_listener_errors_do_not_cancel_the_default` checks later listener delivery and that a thrown listener does not suppress the queued default.
- `element_click_submit_guards_same_form_reentry_but_allows_other_forms` checks same-form recursion suppression and independent nested form submission.
- `element_click_submit_resolves_current_type_and_form_owner_after_click_listeners` checks type, connection and form-owner changes made in the click listener before the default.
- `submit_button_pointer_and_keyboard_activation_dispatch_trusted_events` checks direct pointer and Enter activation in the page runner.
- `script_submit_defaults_are_bounded_and_report_overflow` checks that one checkpoint retains no more than the configured submission capacity and records excess defaults.
- `worker_publishes_form_submission_with_task_and_generation_bound_nodes` checks the bounded worker result keeps its initiating task and node identities.
- `fixture_resolver_allows_bounded_local_routes_queries_and_fragments` checks query replacement, fragment-only preservation and exact/over-limit address lengths.
- `fixture_get_form_submission_replaces_query_and_stays_local` checks successful entry encoding and the supported submission attributes.
- `fixture_form_submission_uses_implicit_enter_once` checks keydown-before-click ordering, the correlated default submitter, one local navigation and query/fragment retention.
- `fixture_implicit_submission_re_resolves_the_current_default_button` checks that a default button disabled, changed away from submit, or removed during keydown is not activated.
- `captured_form_submission_uses_original_owner_after_submitter_moves` checks that the captured form remains the submission owner while the current entry list excludes a submitter reassigned during the event.
- `fixture_form_submission_bounds_complete_local_address` checks the exact and exceeded complete-address limits.

These deterministic tests exercise the Rust fixture path. Native macOS pointer/keyboard delivery and visual presentation are a separate runtime check and must not be inferred from the unit tests.
