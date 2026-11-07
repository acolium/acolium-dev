# Same-document snapshot interaction evidence

Date: 2026-11-01

## Change

The interactive macOS preview can receive a same-document worker snapshot between pointer down and pointer up. Snapshot installation now preserves pending gestures through the existing controller retarget checks and keeps the current page scroll position. It does not seek the current fragment again after a same-document DOM update; full navigation and reload still seek their fragment target.

The regression `worker_snapshot_preserves_pending_link_activation_when_target_survives` covers link and button presses across a worker snapshot and verifies that a fragment-bearing document scrolled to the top stays at the top. Before removing the repeated fragment seek, the scroll assertion failed with an offset of 350px; it passed after the change. The test also releases each press and checks that the matching click task is produced.

## Native preview observation

`CARGO_INCREMENTAL=0 ./scripts/package-preview-macos.sh` built and validated the current app bundle. It was launched with `--verify-interactions` in an 800×600 logical-pixel window at scale factor 2.0. After focusing the window with Tab, the diagnostic run showed:

- With `#script-action` still in the address, scrolling to the document top and clicking the checkbox left the viewport at `scroll_y=0.0` across pointer down/up. Both trace records reported logical position `(9, 232)`, physical position `(18, 464)`, and `Box(NodeId(26))` as the topmost hit. The checkbox rendered green, and the fixture status reported `Trusted fixture received click 1.`.
- Clicking the trusted JavaScript link reported `link_activated: true`; the visible fixture status reported `Trusted fixture JavaScript ran 2 time(s).`.

The packaged preview closed cleanly after the observation. This was CUA-synthesized desktop input, not a physical mouse or trackpad test. It does not establish physical keyboard, text-entry or IME delivery, other display scales, or behavior on another platform.
