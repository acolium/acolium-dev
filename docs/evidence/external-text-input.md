# Static HTTPS text-input evidence

## Supported slice

Committed static HTTPS documents can focus rendered supported text-state `<input>` elements and `<textarea>` elements with pointer input or sequential Tab navigation. The existing bounded page-task runner applies committed text, caret and selection tasks, and keyboard editing defaults. External worker creation skips the trusted fixture listener registration path. The parser does not execute external `<script>` elements or inline event-handler attributes. External Tab candidates include links, supported text controls, checkboxes, radios, submit/reset buttons and the first visible enabled rendered display-size-one select; checkable-control activation is covered separately in [external checkable-control evidence](external-check-controls.md), select interaction is covered in [external single-select evidence](external-single-select.md), and direct submitter behavior is covered in [external form-submission evidence](external-form-submission.md). General form APIs remain unsupported.

Worker document snapshots keep the current external URL target, linked stylesheet sources and decoded image resources when rebuilding style, layout and paint. Document-generation checks continue to reject stale snapshots. Value state and snapshot memory use the existing DOM and page-worker bounds.

## Deterministic coverage

`external_html_uses_a_script_free_document_worker` confirms that a committed external document is available to a script-free worker while retaining the existing no-external-script behavior.

`external_text_controls_edit_without_fixture_scripts_and_keep_resources` covers pointer activation of an explicit label, focus of its associated input, committed text insertion into an input and a textarea, disabled-control exclusion, and focused native text-input eligibility in the host adapter. The external document deliberately uses `fixture-page`, `fixture-text-input` and `script-status` IDs; it sends a keydown before committed input, then verifies the trusted fixture delegate did not change the status. It also verifies the authored inline handler attribute is retained but inert, an inline script did not mutate the document, the linked CSS color remains applied, the decoded image remains drawn, and the updated input value reaches display text.

These are deterministic CPU/model tests. They do not establish physical macOS keyboard or pointer delivery, IME composition, external script execution, live-network behavior, or complete HTML control interoperability.
