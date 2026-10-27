# Trusted-fixture `HTMLElement.tabIndex` evidence

## Source contract

The [HTML Standard `tabIndex` getter](https://html.spec.whatwg.org/multipage/interaction.html#dom-tabindex) parses an existing `tabindex` attribute as an integer and returns it only when the result fits Web IDL `long`. An invalid or out-of-range value falls through to the element-type default: zero for `a`, `area`, `button`, `frame`, `iframe`, `input`, `object`, `select` and `textarea`, and for a `summary` that is the first `summary` element child of its parent `details`; other elements default to −1. The trusted fixture does not expose SVG or MathML element namespaces.

The binding uses HTML's signed integer-prefix parsing rules: it skips the five HTML ASCII whitespace bytes, accepts an optional sign, requires at least one ASCII digit, and stops at the first non-digit. It checks magnitude while scanning, so a signed-long overflow falls through to the element default without allocating or copying the attribute value. The setter converts its JavaScript value to signed Web IDL `long` using the runtime's existing `ToInt32` helper and stores the canonical base-ten value in the lowercase `tabindex` content attribute.

## Interactive fixture behavior

The property is inherited by generic and specialized element wrappers and uses the current document generation's receiver checks. Attribute and property changes share the existing document mutation revision and snapshot mechanism. After the demo refreshes its focus candidates, the existing sequential navigation reads the updated attribute: positive values precede missing, invalid, zero and negative values; positive ties retain DOM order; negative targets remain available for pointer focus but are skipped by sequential Tab navigation. The one-stop radio-group representative is unchanged.

The `tabIndex` getter's signed-long return range is distinct from the demo's existing sequential-focus parser, which can order a valid positive attribute larger than signed `long`. Thus, for example, a button with `tabindex="2147483648"` returns its default `tabIndex` of zero while the demo still treats the attribute as a large positive ordering value. This reflects the separate standard algorithms.

This slice exposes reflection only. The demo still creates focus candidates only for rendered links and its supported button, checkbox, radio, select and text controls; setting `tabIndex` on a generic element does not yet make it sequentially or pointer focusable. General focusability, editing hosts, draggable elements, shadow trees, accessibility behavior and external-page scripts remain outside this fixture contract.

## Verification

- `element_tab_index_reflects_html_defaults_and_long_attributes` covers type defaults, first and later `summary` children, generic/specialized wrappers, leading HTML whitespace, signs, digit prefixes, negative/zero values, signed-long boundaries and overflow, invalid values, vertical-tab rejection, JavaScript setter conversion, canonical attribute writes, descriptor accessors and receiver validation.
- `element_tab_index_wrappers_are_generation_bound` verifies stale wrapper rejection after rebinding.
- `tabindex_property_updates_script_driven_keyboard_order` verifies property writes flow into demo Tab order, including positive sorting and negative-index exclusion. Existing tests cover DOM-order ties, radio-group stops and pointer focus for negative-index controls.
- Source commit `abf34da` (`dom: reflect HTMLElement tabIndex`) passed the focused script and interactive-demo tests, then `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh`, `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh`. The full gate passed 191 `acro-script` tests and 211 interactive-demo tests, along with the workspace tests and strict Clippy.
- A fresh GPT-6 Luna High review of exact commit `abf34da` against `a19f2bc` found no actionable findings; it inspected the diff but did not rerun tests.

No performance benchmark, allocator/RSS measurement, render smoke, physical native keyboard test or external-browser interoperability test was run. The property adds no retained focus state or candidate scratch; the getter scans the bounded attributes on its element, while the setter uses the existing document mutation path.
