# Bounded single-select listbox interaction

## Contract

The trusted Index fixture renders one `<select size="2">` with three direct options, including one disabled option. Selectedness remains in the DOM-owned single-select state and is copied into document snapshots. The supported script properties are `.value` and `.selectedIndex`; script writes do not synthesize user events.

An enabled visible listbox contributes one DOM-order Tab stop. Shift+Tab follows the same candidate order in reverse. Clicking an enabled direct option focuses its select and selects that option. ArrowUp and ArrowDown select the adjacent enabled direct option in DOM order; navigation stops at each end and skips disabled options. Home and End select the first and last enabled direct option. This fixture has no separate option-focus state, so those common option-focus keys map to selectedness as an Acrolium subset; the [HTML Standard](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element) describes option focus and notes common key mappings but does not require that option focus immediately changes selectedness. Disabled selects and disabled options are removed from user routes. A changed selection dispatches bubbling `input`, followed by `change`, after the cancelable click or keydown. A canceled default or stale navigation generation leaves selection unchanged. Live selectedness reaches `option:checked` styling through the worker snapshot.

The selectedness model follows the bounded single-select subset of the [HTML Standard select element](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element). This does not claim full form-control conformance.

## Before and after

Before the first listbox slice, DOM selectedness and script reflection existed, but the trusted fixture had no visible listbox, focus stop, pointer/keyboard default action or user-generated `input`/`change` sequence. The fixture now exposes a size-two listbox, preserves its focus across interaction restyles, updates live selection after pointer, arrow and Home/End defaults without moving the page text caret, and paints the selected option from the resulting snapshot.

## Verification

Focused checks passed for the Home/End extension: four browser listbox tests and the integrated interactive-demo listbox test. The serialized Rust 1.87 local gate passed workspace formatting, all-target checks, workspace tests, example tests, and all-target Clippy with warnings denied; all 137 interactive-demo tests passed. The demo test verifies Tab, ArrowDown, Home/End, pointer selection, selected `:checked` paint, and preservation of an existing page-text selection through worker snapshots. The first parallel full-gate run encountered a timing-sensitive worker-queue assertion (`Contended` instead of `Queued`); that exact test passed in isolation and the serialized full-gate run passed. The source-preserving CSS scanner reported a balanced, lexically valid embedded fixture stylesheet before and after the exact CSS insertion in the previous slice. The scanner is not a complete CSS grammar oracle.

The Application Run compiled and opened the interactive demo with `--verify-interactions`. The desktop accessibility bridge timed out while binding the preview window, and macOS reported an invalid HID service connection; no native key or pointer action was observed. No performance improvement is claimed. The option scan is linear in direct child count, bounded by the document node limit, and runs only for listbox input tasks. Deterministic tests do not establish physical keyboard or mouse acceptance.

## Limits

This is a trusted-fixture interaction subset. Collapsed popup UI, typeahead, PageUp/PageDown, separate option-focus state, `multiple`, `optgroup`, form submission, constraint validation, general focus APIs, assistive-technology semantics and broad CSS/HTML conformance remain unsupported or unverified. Native interaction acceptance remains unverified because the UI automation bridge could not deliver an input event.
