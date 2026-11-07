# Pending external-load Stop control evidence

## Contract

While a static HTTPS main-document request is pending, the toolbar's existing Reload slot is labeled **Stop**. Pointer activation and Tab focus followed by Enter cancel that request. Stopping clears the pending history action and loading status, retains the attempted address, and leaves the last committed document and history unchanged. A completion arriving after cancellation is rejected by the pending request identity check. Once idle, the same slot is labeled **Reload** and keeps its existing reload behavior.

The behavior uses the existing main-document cancellation path. It does not cancel linked-resource batches or change URL, network, timeout, or script policy.

## Deterministic evidence

The interactive-demo CPU model tests cover pointer Stop, focused Enter Stop, cancellation effects, preservation of the committed page and history, retention of the attempted address, clearing loading state, restoration of the Reload label, and rejection of a late response:

- `pending_external_load_can_be_stopped_by_pointer_without_replacing_the_committed_page`
- `pending_external_load_can_be_stopped_from_tab_focus_with_enter`

Run them with:

```sh
RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo pending_external_load_can_be_stopped
```

These tests exercise the deterministic model and event routing. They do not verify physical macOS pointer or keyboard delivery, a live URLSession cancellation, or native rendering.
