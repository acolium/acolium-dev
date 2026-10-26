# Bounded single-select listbox interaction

## Contract

The trusted Index fixture renders one `<select size="2">` with three direct options, including one disabled option. Selectedness remains in the DOM-owned single-select state and is copied into document snapshots. The supported script properties are `.value` and `.selectedIndex`; script writes do not synthesize user events.

An enabled visible listbox contributes one DOM-order Tab stop. Shift+Tab follows the same candidate order in reverse. Clicking an enabled direct option focuses its select and selects that option. ArrowUp and ArrowDown select the adjacent enabled direct option in DOM order; navigation stops at each end and skips disabled options. Disabled selects and disabled options are removed from user routes. A changed selection dispatches bubbling `input`, followed by `change`, after the cancelable click or keydown. A canceled default or stale navigation generation leaves selection unchanged. Live selectedness reaches `option:checked` styling through the worker snapshot.

The selectedness model follows the bounded single-select subset of the [HTML Standard select element](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element). This does not claim full form-control conformance.

## Before and after

Before this slice, DOM selectedness and script reflection existed, but the trusted fixture had no visible listbox, focus stop, pointer/arrow default action or user-generated `input`/`change` sequence. The fixture now exposes a size-two listbox, preserves its focus across interaction restyles, updates live selection after approved pointer/keyboard defaults and paints the selected option from the resulting snapshot.

## Verification

The Rust 1.87 local gate passed: workspace formatting, all-target checks, workspace tests, example tests, and all-target Clippy with warnings denied. The interactive demo example passed all 137 tests, including integrated Tab, ArrowDown, pointer selection and `:checked` paint through worker snapshots. The source-preserving CSS scanner reported a balanced, lexically valid embedded fixture stylesheet before and after the exact CSS insertion. The scanner is not a complete CSS grammar oracle.

The Application Run compiled and opened the interactive demo with `--verify-interactions`. The desktop accessibility bridge timed out while binding the preview window, and macOS reported an invalid HID service connection; no native key or pointer action was observed. No performance improvement is claimed. The option scan is linear in direct child count, bounded by the document node limit, and runs only for listbox input tasks. Deterministic tests do not establish physical keyboard or mouse acceptance.

## Limits

This is a trusted-fixture interaction subset. Collapsed popup UI, typeahead, Home/End/Page keys, `multiple`, `optgroup`, form submission, constraint validation, general focus APIs, assistive-technology semantics and broad CSS/HTML conformance remain unsupported or unverified. Native interaction acceptance remains unverified because the UI automation bridge could not deliver an input event.
