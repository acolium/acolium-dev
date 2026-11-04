# Static HTTPS details disclosure evidence

## Supported slice

In a committed static HTTPS document, the first direct `summary` child of each `details` element joins sequential Tab focus and toggles its owning disclosure through primary-pointer activation, Enter, or Space. HTML tag matching is ASCII-case-insensitive, including elements created directly through the DOM API. A closed disclosure hides its non-summary content from layout, paint and hit testing; opening or closing updates the `open` attribute and follows the ordinary style/layout/paint snapshot path. Layout emits a synthetic `▶` or `▼` marker for the first summary.

External workers do not install trusted-fixture event listeners. Page scripts and inline event-handler attributes remain inert. The current subset does not reflect `details.open` as a JavaScript property, queue or coalesce `toggle` events, implement named disclosure groups, or expose accessible disclosure semantics in the native tree. Only the first direct summary is interactive; the full HTML interactive-descendant rules are not implemented.

## Deterministic coverage

`external_details_summary_toggles_once_by_pointer_enter_and_space` covers external pointer, Enter and Space activation, focus order, visible/hidden content and the updated render snapshot while keeping page scripts inert. `details_summary_pointer_and_keyboard_defaults_toggle_once_and_honor_cancellation` checks the worker default and canceled-click boundary, and `stale_details_activation_cannot_mutate_the_replacement_generation` checks generation rejection.

DOM, style and layout tests cover first direct-summary ownership, the boolean `open` attribute, closed-content hiding and one live marker. `uppercase_details_and_summary_tags_keep_block_styles_and_emit_marker` creates uppercase/mixed-case tags directly and verifies block defaults plus marker output. These deterministic CPU/model checks do not establish physical native input, assistive-technology behavior, full HTML/CSS conformance or browser interoperability.
