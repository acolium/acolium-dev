# Page zoom evidence

## Supported contract

The platform contract carries either a positive multiplicative zoom factor or an additive zoom delta, together with a logical viewport anchor. Winit defines pinch magnification as an additive delta, so the macOS adapter preserves that delta and `PageZoomPolicy` adds it to the current zoom before applying configured bounds. Command/Control plus, minus, and zero remain keyboard operations using the configured multiplicative step and reset value. The policy also selects input-point or viewport-center anchoring.

The demo reflows against the scaled CSS-pixel viewport, applies zoom to content hit coordinates and scroll movement, and preserves the document point under the configured anchor. `FrameDescriptor` carries the zoom factor to the WGPU backend, which transforms document geometry, glyphs, and clip scissoring together. Browser chrome remains at the window's logical scale.

The trusted-fixture preview also exposes right-aligned Zoom out, current-percent/reset, and Zoom in controls when the logical viewport is at least 640 pixels wide. They use the same bounded 1.1 step, reset value, anchor calculation, and document reflow as the keyboard shortcuts. The controls enter the toolbar's left-to-right Tab order and activate with Enter or Space; Zoom out/in disable at their zoom bounds, and reset disables at the reset value. At narrower widths the group is hidden to keep the address field usable. This is fixture-preview chrome, not a general browser UI contract.

## Deterministic coverage

- `acro-platform` and `acro-platform-macos`: multiplicative and additive zoom event contracts, raw pinch-delta preservation, finite input handling, and keyboard mapping.
- `acro-interaction`: scaled content coordinates, additive-delta and multiplicative-factor bounds, invalid inputs, and anchor preservation.
- `acro-gpu` and `acro-gpu-wgpu`: bounded frame zoom, transformed geometry, and matching clip behavior.
- `interactive_demo`: zoom reflow, scene replacement, reset, and preservation of the document point beneath the anchor. `toolbar_zoom_controls_apply_bounded_zoom_without_changing_history` checks pointer zoom in/out/reset, percent labels, and unchanged route/history; `toolbar_zoom_reset_uses_keyboard_order_and_policy_bounds` checks Tab/Enter/Space behavior and disabling at both zoom bounds; `toolbar_zoom_controls_hide_when_the_viewport_cannot_fit_them` checks narrow-width behavior and absent labels.
- The macOS native-render smoke captures the tall fixture at zoom 1.25 and the same scroll offset as its unit-zoom image. It checks that the first 48 logical viewport pixels are byte-identical while document pixels change, and records zoom in each capture's metadata. This verifies the native renderer transform and fixed viewport overlay under page zoom; it does not verify physical zoom input or native layout reflow.

## Limits

This is page-wide user zoom. CSS `zoom`, element transforms, browser-profile presets for Chromium/Firefox, Windows and Linux event adapters, physical keyboard/pointer acceptance of the new toolbar controls, native gesture acceptance, and physical display verification are not established. The current policy is configurable but does not claim browser-specific behavior parity.
