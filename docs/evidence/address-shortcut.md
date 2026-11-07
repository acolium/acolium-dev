# Address-field keyboard shortcut evidence

## Contract

Command+L on macOS and Control+L where the platform maps Control as its command modifier focus the browser's address field. The shortcut selects the complete current address, so committed text replaces it. It clears page keyboard/link focus, does not dispatch the shortcut to fixture JavaScript, and does not change the document or navigation history until the user submits. Repeating the shortcut while the address field is focused selects the current value again. Unmodified L is not mapped as a browser shortcut.

## Deterministic evidence

- `macos::tests::command_shortcuts_map_plus_minus_and_zero_to_zoom_keys` verifies Command/Control+L maps to `KeyboardKey::FocusAddress` and unmodified L is not mapped.
- `command_l_focuses_selects_and_replaces_address_without_navigating` verifies page focus clears, the full address is selected, toolbar focus and pressed state clear, repeated invocation reselects after caret movement, committed text replaces the selection, and location/history remain unchanged.
- `chrome_and_internal_command_keys_do_not_dispatch_to_the_page` verifies the focus command has no `BrowserKey` mapping.

Run the focused checks with:

```sh
RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --lib command_shortcuts_map_plus_minus_and_zero_to_zoom_keys
RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo command_l_focuses_selects_and_replaces_address_without_navigating
RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo chrome_and_internal_command_keys_do_not_dispatch_to_the_page
```

These CPU tests do not verify physical native key delivery or accessibility behavior. The desktop CUA bridge could not attach to the running demo window in this session.
