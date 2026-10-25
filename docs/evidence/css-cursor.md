# CSS cursor evidence

## Contract

The implementation follows the predefined keyword grammar in the [CSS Basic User Interface Module Level 3 cursor property](https://www.w3.org/TR/css-ui-3/#cursor). It accepts every predefined keyword, including `none`: `auto`, `none`, `default`, `context-menu`, `help`, `pointer`, `progress`, `wait`, `cell`, `crosshair`, `text`, `vertical-text`, `alias`, `copy`, `move`, `no-drop`, `not-allowed`, `grab`, `grabbing`, the eight directional resize keywords, `ew-resize`, `ns-resize`, `nesw-resize`, `nwse-resize`, `col-resize`, `row-resize`, `all-scroll`, `zoom-in` and `zoom-out`.

The value is inherited and `auto` is initial. The existing link user-agent style supplies `pointer`; author declarations can override it. Ordered scene hit testing chooses the cursor from the topmost painted box, text or image. `auto` resolves to `text` over selectable text and Acrolium's supported editable text inputs, and to `default` over other boxes or images.

For a pointer inside the canvas with no pointer-enabled element hit, the scene uses the root element's computed cursor while that root generates boxes. A root with `display:none` generates no box, so the scene returns the platform default; `visibility:hidden` still generates boxes and keeps the root cursor active. Cursor image URLs and URL lists remain unsupported and are ignored as a whole. On macOS, `none` hides the native cursor, a visible cursor style restores it, and pointer exit or focus loss restores the visible default. Cursor visibility does not affect activation, selection, focus or page event dispatch.

## Before and after

Before this change, the `none` keyword was rejected and empty-canvas misses always used the default cursor. Now every predefined keyword reaches style, scene and interaction resolution; the scene retains the root cursor for canvas misses, and the macOS adapter controls native cursor visibility for `none`.

## Verification

- The parser test checks every predefined keyword, ASCII-insensitive parsing, and rejection of image URL lists, multi-keyword lists and unknown values.
- Style tests preserve cursor inheritance, the user-agent link pointer and author overrides, and distinguish a root that generates boxes from one with `display:none`.
- Scene tests carry the computed root cursor through layout and paint, apply it to empty-canvas misses, and use the platform default when no root box exists. Interaction tests prove `cursor:none` does not suppress link activation and is reset on pointer leave.
- The macOS adapter test checks every visible icon mapping and the hidden/visible policy. The interactive demo test verifies that focus loss restores the default cursor and refocus reapplies the last page cursor.
- Focused tests passed for root cursor style, root-box eligibility, empty-canvas scene fallback, link activation while hidden, pointer-leave restoration, native visibility mapping, and refocus restoration.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed all workspace and example tests, strict Clippy, formatting and local policy gates; the interactive demo suite passed 128 tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` exited successfully and reported that render traces match fixtures.
- No live physical pointer movement or native cursor visibility capture was performed. CPU tests verify the style and adapter policy only.

These tests validate deterministic mapping, not live native cursor delivery on physical input.
