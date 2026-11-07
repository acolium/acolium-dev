# Static HTTPS checkable-control evidence

## Supported slice

Static HTTPS pages support pointer activation of rendered, enabled checkboxes and radios. An explicit `<label for>` for a supported text or checkable control dispatches its click through the page worker, then focuses the associated control. Sequential Tab focus includes checkboxes and one stop for each enabled radio group. Space activates a focused checkbox or radio, and the existing radio arrow default moves focus and checkedness through the radio group. Worker snapshots update checkedness selectors and rendered styles. External document workers do not install trusted fixture listeners; page scripts and inline event-handler attributes remain inert.

This checkable-control slice does not implement ordinary button defaults or general form submission. Direct external submitter activation has a separate bounded GET path, documented in [external form-submission evidence](external-form-submission.md). Static HTTPS single-select support is limited to one represented select per document and is covered separately in [external single-select evidence](external-single-select.md). Disabled controls are excluded from focus and activation. The CPU fixture supplies authored width, height and display declarations for its checkboxes and radios; this evidence does not establish default native control appearance.

## Deterministic coverage

`external_checkable_controls_support_pointer_and_keyboard_defaults_without_scripts` verifies a checkbox label click and focus, checkbox Space activation, radio pointer activation and arrow navigation, the one-radio-group Tab stop, disabled and submit-button exclusion, checkedness and `:checked` style updates, and inert inline script and click-handler content. The test uses fixture-shaped IDs to ensure external content cannot inherit the trusted demo's event delegates.

These are deterministic CPU/model tests. They do not establish physical macOS keyboard or pointer delivery, assistive-technology behavior, live-network behavior or complete HTML control interoperability.
