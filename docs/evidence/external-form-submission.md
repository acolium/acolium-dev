# Static HTTPS GET form evidence

## Supported slice

Committed external HTTPS documents support direct activation of enabled, visible, rendered `<button type="submit">`, Auto-state submit buttons and `<input type="submit">` controls. Pointer release, Enter and Space activation enter the existing page-worker click path. After the matching click result is available, the host accepts one submission candidate only when its dispatch result ID, document generation and source URL still match the current document.

The DOM iterator emits successful string entries in tree order for named text-state inputs, textareas, checked checkboxes/radios and the activated submitter. It uses current live values, includes the submitter's name/value only when activated, defaults checked controls without a `value` attribute to `on`, and omits disabled controls, controls in datalists, empty names, unsupported input states and non-activated buttons. A submitter must be enabled, connected, supported and associated with a form in the current tree. Explicit `form` ownership follows the bounded first-ID-match rule; otherwise the nearest ancestor form owns the control.

The host honors the submitter's `formaction`, `formmethod`, `formenctype` and `formtarget` overrides when present. It supports absent or GET method, absent or `application/x-www-form-urlencoded` encoding, and an empty or `_self` target. Other methods, encodings and targets are rejected. A missing or empty action uses the current page URL; an explicit action resolves against the supported direct-`head` base subset. Only credential-free HTTPS is accepted. Form data replaces the action's existing query, preserves its fragment, normalizes line endings and is bounded by the 8,192-byte navigation URL limit. The resulting URL follows the existing asynchronous main-document loader and external history path.

External documents remain script-free. Constraint validation and the `submit` event do not run; inline handlers and parser-discovered scripts cannot observe or cancel submission. Explicit label activation of submit inputs, implicit submission from text fields, POST, files, image submitters, arbitrary browsing contexts and general form APIs remain unsupported. Form controls outside the listed subset do not enter the entry list.

## Deterministic coverage

The interactive-demo tests `external_get_forms_encode_current_controls_in_document_order`, `external_get_forms_accept_pointer_enter_and_space_submitter_activation`, `external_get_forms_honor_submitter_overrides_and_reject_unsupported_modes` and `external_form_defaults_match_click_dispatch_and_reject_prevented_or_stale_results` cover current values, tree order, supported pointer/keyboard activation, submitter overrides, rejected modes, dispatch cancellation and stale generation/source URL results. Existing DOM tests `form_submission_entries_follow_tree_order_and_only_include_supported_successful_controls` and `form_submission_entries_require_an_enabled_owned_submitter` cover the bounded iterator and owner rules.

`acro-browser` navigation URL tests cover form encoding, query replacement, fragment retention, line-ending normalization, empty entries, the URL-size boundary, the DOM iterator entry point and owned `AsRef<str>` values. The full local check passed on the source commit; see [the current handover](../agents/NEXT_AGENT_PLAN.md) for exact commands and results.

## Evidence limits and security boundary

These tests exercise deterministic CPU/model events and build the candidate passed to the existing loader. They do not demonstrate physical macOS input, native accessibility behavior, a successful HTTPS form request, server-side effects or external-browser interoperability. No POST or cookie path exists. The existing URL/transport layer validates credential-free HTTPS and rejects redirects, but this preview does not restrict loopback/private addresses, ports or DNS rebinding; it is not a production network security boundary.
