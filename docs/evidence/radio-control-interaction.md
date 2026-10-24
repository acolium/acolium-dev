# Bounded radio control interaction

## Contract

Radio checkedness shares the existing compact per-node dirty-state buffer. Setting a radio to checked clears currently checked peers in a group; the group key is a nonempty exact `name`, the same document tree and the same nearest ancestor `form`. Inputs with an explicit `form` attribute are isolated because explicit form-owner resolution is not implemented. A compact radio-node index avoids scanning unrelated DOM nodes and is included in `DomMemoryStats`; type changes maintain the index.

The page task runner applies radio pre-activation before bubbling `click`. It retains the previously checked group member in a one-shot rollback token. `preventDefault()` restores that member if it remains in the group, or unchecks the target if the group changed. An interrupted click listener also restores pre-activation before retiring the worker. An allowed click or tagged Space activation dispatches bubbling, non-cancelable `input`, then `change`, before the microtask checkpoint. Script assignment to `input.checked` changes state without synthesizing either event.

The Index fixture contains two named options. Each option is a separate Tab stop and activates through a primary pointer click or Space. The existing `:checked` style updates after the worker snapshot. Disabled options leave pointer and keyboard routes and the focus sequence. Arrow-key radio navigation is not implemented.

## Before and after

Before this slice, radio inputs exposed initial `checked` state for selector matching, but the JavaScript property rejected radios and user activation had no group exclusivity, cancellation rollback or automatic input/change events. The fixture had no interactive radio control.

The JavaScript `input.checked` getter/setter now supports checkboxes and radios. Radio assignments and user activation preserve exclusivity for the bounded group key. The platform demo includes two individually reachable controls, and a worker snapshot moves the selected paint between them.

## Verification performed

Focused Rust tests passed:

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-dom radio` — 6 tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-script checked_property` — 2 tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-browser radio_` — 4 tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo radio_` — 2 tests.
- Interactive-demo tests passed for ordered Tab/Shift+Tab focus, disabled controls and clipped focus outlines.

The embedded fixture CSS was extracted and scanned with the source-preserving CSS scanner. The strict lexical scan reported `lexical_status=OK`, balanced delimiters and `grammar_status=UNKNOWN`; a byte comparison confirmed that the existing CSS was unchanged outside the five inserted radio rules. The scanner's adversarial self-test passed.

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace tests, example tests, formatting, strict Clippy and no-hosted-CI guard. The 100 interactive-demo tests passed, including queued Tab replay, disabled routing and clipped focus outlines. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported `render trace matches fixture`; `git diff --check` and `./scripts/assert-no-ci.sh` passed. CUA reported the Mac locked and required a manual unlock, so no live window, physical input or pixel capture was observed.

The optimized `radio_groups` benchmark measured `Document::set_radio_checkedness` over seven samples per case in the optimized Cargo profile on macOS 14.7.1 arm64 with Rust 1.87.0. For a 65,536-node document with two radios, the current median was 0.062 µs per selection and radio-index capacity was 16 bytes; the pre-index implementation measured 5,708.979 µs for the same shape. A dense synthetic group of 32,767 same-name sibling radios measured 1,453.158 µs, with 131,072 bytes of radio-index capacity. The checkedness sidecar was 16,384 bytes at 65,536 nodes and 8,192 bytes at 32,768 nodes. The current benchmark showed two-radio medians of 0.061–0.062 µs as unrelated document nodes grew from 64 to 65,536. These local synthetic setter measurements exclude deeply nested dense groups, end-to-end activation latency and real-page behavior; each candidate's live ancestry check can make that shape cost `O(R × D)` for radio count `R` and depth `D`.

The radio index adds one node-ID vector to `Document`, while its retained capacity is included in `DomMemoryStats::accounted_bytes()`. To keep the snapshot result inline without a new box allocation, the document root is derived from node index zero; `NodeId::from_index` became `const`, preserving the `Document::root()` const API. The workspace Clippy gate passes with this layout.

## Limits and continuation

Explicit `form=` owner resolution, arrow-key movement, form submission/reset, label activation, accessibility semantics, and physical native input/pixel acceptance remain open. The current DOM contract does not normalize every preexisting checked group after checked-attribute, name, type or tree changes. Content-attribute and tree normalization is a separate follow-up; the current setter and activation paths enforce exclusivity when they set a radio to checked.

The group relation follows the [HTML Standard radio-button group definition and activation behavior](https://html.spec.whatwg.org/multipage/input.html#radio-button-state-(type=radio)). This bounded slice does not claim full HTML form-control conformance.
