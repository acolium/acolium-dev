# Page zoom evidence

## Supported contract

The platform event carries a positive multiplicative zoom factor and a logical viewport anchor. The macOS adapter maps pinch deltas and Command/Control plus, minus, and zero shortcuts into this neutral contract. `PageZoomPolicy` provides configurable minimum and maximum zoom, keyboard step, and input-point or viewport-center anchoring.

The demo reflows against the scaled CSS-pixel viewport, applies zoom to content hit coordinates and scroll movement, and preserves the document point under the configured anchor. `FrameDescriptor` carries the zoom factor to the WGPU backend, which transforms document geometry, glyphs, and clip scissoring together. Browser chrome remains at the window's logical scale.

## Deterministic coverage

- `acro-platform` and `acro-platform-macos`: zoom event and shortcut mapping, pinch-factor validation, finite input handling, and keyboard mapping.
- `acro-interaction`: scaled content coordinates, policy bounds, invalid factors, and anchor preservation.
- `acro-gpu` and `acro-gpu-wgpu`: bounded frame zoom, transformed geometry, and matching clip behavior.
- `interactive_demo`: zoom reflow, scene replacement, reset, and preservation of the document point beneath the anchor.

## Limits

This is page-wide user zoom. CSS `zoom`, element transforms, browser-profile presets for Chromium/Firefox, Windows and Linux event adapters, native gesture acceptance, and physical display verification are not established. The current policy is configurable but does not claim browser-specific behavior parity.
