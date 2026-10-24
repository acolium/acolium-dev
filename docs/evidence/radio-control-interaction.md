# Bounded radio control interaction

## Contract

Radio checkedness shares the existing compact per-node dirty-state buffer. Setting a radio to checked clears currently checked peers in a group; the group key is a nonempty exact `name`, the same document tree and the same nearest ancestor `form`. Inputs with an explicit `form` attribute are isolated because explicit form-owner resolution is not implemented. A compact radio-node index supports detached-tree fallback and is included in `DomMemoryStats`; connected checked groups use an additional scoped index from group name to checked member. Its table capacity and copied key bytes are included in memory accounting. Mutating `checked`, `name` or the explicit `form` boundary, changing `type` into or out of radio, and connecting a checked radio subtree update the index and normalize peers. A connected subtree is traversed in tree order, so the first checked radio encountered clears checked peers later in that subtree. Peers cleared by normalization become dirty-unchecked, while a clean target continues to derive its own checkedness from the content attribute.

The page task runner applies radio pre-activation before bubbling `click`. It retains the previously checked group member in a one-shot rollback token. `preventDefault()` restores that member if it remains in the group, or unchecks the target if the group changed. An interrupted click listener also restores pre-activation before retiring the worker. An allowed click or tagged Space activation dispatches bubbling, non-cancelable `input`, then `change`, before the microtask checkpoint. Script assignment to `input.checked` changes state without synthesizing either event.

The Index fixture contains two named options in one radio group. Tab enters at the checked enabled option, or the first enabled option when none is checked, and leaves the group after one stop. Left/Up and Right/Down move focus to the previous or next enabled option with wrapping; the selected option activates through the ordinary click path after its cancelable keydown result. Space and primary pointer click also activate an option. The existing `:checked` style updates after the worker snapshot. Disabled options leave pointer, keyboard and focus routes. This navigation is bounded to the two controls in the trusted fixture.

## Before and after

Before this slice, radio inputs exposed initial `checked` state for selector matching, but the JavaScript property rejected radios and user activation had no group exclusivity, cancellation rollback or automatic input/change events. The fixture had no interactive radio control.

The JavaScript `input.checked` getter/setter now supports checkboxes and radios. Radio assignments, relevant content-attribute changes and connected insertion preserve exclusivity for the bounded group key. The script bridge regression exercises `setAttribute` and `removeAttribute` for `name` and `checked`; DOM tests cover type changes, dirty checkedness, disconnected construction and both insertion APIs. The platform demo exposes the named options as one Tab stop and moves focus and selected paint with arrow keys after the worker approves the cancelable keydown.

## Verification performed

Focused Rust tests passed:

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-dom radio` — 9 tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-script checked_radio_attribute_mutations_normalize_through_element_methods` — 1 test.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` — workspace tests, example tests, formatting, strict Clippy and the no-hosted-CI guard; all 100 interactive-demo tests passed.

The embedded fixture CSS was extracted and scanned with the source-preserving CSS scanner. The strict lexical scan reported `lexical_status=OK`, balanced delimiters and `grammar_status=UNKNOWN`; a byte comparison confirmed that the existing CSS was unchanged outside the five inserted radio rules. The scanner's adversarial self-test passed.

`CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported `render trace matches fixture`; `git diff --check` and `./scripts/assert-no-ci.sh` passed. The packaged preview launched as `dev.acrolium.preview`; CUA Tab and Space input activated the second radio, and the screenshot showed its green `:checked` paint with the first radio cleared. This verifies an automated native-window keyboard path, not physical hardware input or clipboard behavior.

The optimized `radio_groups` benchmark measured `Document::set_radio_checkedness` and checked-radio insertion over seven samples per case in the optimized Cargo profile on macOS 14.7.1 arm64 with Rust 1.87.0. After adding the connected group index, the 65,536-node/two-radio selection median measured 0.125 µs, compared with 0.062 µs in the prior benchmark run; radio-index capacity remained 16 bytes. A dense synthetic group of 32,767 same-name sibling radios measured 0.129 µs per selection, compared with 1,453.158 µs before the group index; radio-index capacity was 131,072 bytes and the checkedness sidecar was 8,192 bytes. The checkedness sidecar was 16,384 bytes at 65,536 nodes. Connecting one subtree with 1,024 checked radios measured 0.138 ms for a same-name group and 0.246 ms for unique groups. Inserting 1,024 already-created checked radios one at a time measured 0.143 ms for a same-name group and 0.218 ms for unique groups; the latter retained an estimated 43,248 bytes of group-table capacity and 10,154 bytes of copied names. These local synthetic measurements exclude real-page activation latency, allocator/RSS and platform behavior. Detached groups still use live ancestry scans and can cost `O(R × D)`.

On 2026-10-25, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the local workspace/example tests, strict Clippy, formatting and no-hosted-CI guard, including 103 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported `render trace matches fixture`; pinned rustfmt, `git diff --check` and `./scripts/assert-no-ci.sh` passed. `scripts/package-preview-macos.sh` built and validated the `dev.acrolium.preview` bundle. Packaged-preview CUA used Tab to focus the checked first radio, Right to move focus and selection to the second radio, then Tab to focus the text input. This is automated native-window input, not physical keyboard or accessibility acceptance.

The radio indexes add a node-ID vector and one scoped checked-member hash map to `Document`; vector/table capacities and copied checked-group names are included in `DomMemoryStats::accounted_bytes()`. To keep the snapshot result inline without a new box allocation, the document root is derived from node index zero; `NodeId::from_index` became `const`, preserving the `Document::root()` const API. The workspace Clippy gate passes with this layout.

## Limits and continuation

Explicit `form=` owner resolution, form submission/reset, label activation, accessibility semantics, and physical native input/pixel acceptance remain open. The checked-member index retains copied group names for connected checked radios and is bounded by the document node and string-payload limits. The insertion benchmark now covers same-name and unique-name checked subtrees plus individually connected radios; it remains synthetic and does not establish page-level performance.

The group relation follows the [HTML Standard radio-button group definition and activation behavior](https://html.spec.whatwg.org/multipage/input.html#radio-button-state-(type=radio)). This bounded slice does not claim full HTML form-control conformance.
