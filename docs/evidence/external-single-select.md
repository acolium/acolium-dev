# Static HTTPS single-select evidence

## Supported slice

Each committed static HTTPS document represents at most its first tree-order visible, enabled, rendered `<select>` whose display size is one. The represented select joins external Tab order and uses the retained face/menu overlay. Pointer activation and an explicit associated `<label>` can focus and open it; enabled option rows can be picked. Enter and Space open the menu or commit the active option, arrows and the supported menu navigation keys move the active row, and Escape dismisses the popup. Disabled options are excluded from keyboard and pointer selection.

Committed-text type-ahead works while the menu is open or closed. Its first chunk must follow an uncanceled `Other` keydown for the focused select. A complete bounded prefix searches the supported direct-option and direct-optgroup option sequence, skips disabled options, and follows the worker's selectedness update path. While open, the matched option becomes both active and selected and the popup remains visible. Worker snapshots update the selected label and `:checked` styles. Popup state carries its navigation generation and closes when a replacement document reuses the same node ID.

External workers do not install trusted fixture event listeners. Page scripts and inline event-handler attributes remain inert. This single-select slice does not cover additional selects, external listboxes, ordinary button defaults, form reset or general focus APIs. Direct submitter activation has a separate bounded GET path, documented in [external form-submission evidence](external-form-submission.md).

## Deterministic coverage

`external_single_select_pointer_and_keyboard_defaults_are_bounded_and_script_free` verifies the one-select focus bound, explicit-label focus/open, pointer opening and option picking, disabled-option suppression, Enter/Space and arrow defaults, Escape dismissal, committed-text type-ahead while closed and open, live selectedness and `:checked` styling, and script inertness. The open-menu case confirms the matched option updates both menu active state and document selectedness without closing the menu.

`external_single_select_menu_closes_when_navigation_reuses_node_ids` loads two documents that produce identical parsed node IDs and verifies that a popup from the old generation is cleared.

These are deterministic CPU/model tests. They do not establish physical macOS pointer or keyboard delivery, assistive-technology behavior, native control appearance, live-network behavior, full HTML select interoperability, or browser conformance.
