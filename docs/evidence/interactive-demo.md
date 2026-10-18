# Interactive fixture demo and input-cost evidence

## Persistent local demo

Run the opt-in macOS example with:

```sh
CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo
```

The window remains open until the user closes it. Its two HTML pages and one image are compiled-in fixtures. It has no script execution, network loader, external-browser launch, file access or system URL handler.

Controls:

- Move over a link to show its outline and link cursor.
- Click a local link, or focus it with Tab/Shift+Tab and activate it with Enter.
- Press Command+[ to go Back through the in-memory history.
- Drag across text to select it; Command+C copies the selected text.
- Click or drag an image to select it; Command+C copies its alt text when present. This does not copy image pixels.
- Scroll to move the document transform while retaining the current scene.

The resolver accepts only `index.html`, `details.html`, `./` forms of those routes, the exact `fixture://local/` origin, and fragments containing at most 128 ASCII letters, digits, `_`, `-` or `.`. It rejects query strings, percent escapes, path traversal, backslashes, protocol-relative URLs and every other scheme. History retains at most 16 locations. Pointer/key interaction uses the current scene generation; stale requests are discarded.

Each page layout logs its route, rebuild count, parse/style/layout/paint durations and DOM/text/image counts. Pointer movement and scroll do not call the HTML/style/layout pipeline. Resize and cross-page navigation do.

## CPU verification

The example's CPU replay suite runs without opening a native window:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo
```

It covers bounded fixture resolution/history, pointer hover without scene rebuild, text drag and copy, image selection and alt-text copy, fragment-only navigation, click/keyboard activation, Back, and stale-generation cancellation. This proves model/controller behavior only; it does not prove that macOS delivered a real gesture, that Metal presented pixels, or that `pbcopy` ran.

## Synthetic input workload baseline

Command:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload
```

The release-profile benchmark builds one-character text regions and one link per fragment at 1,000 and 10,000 fragments. It collects 10 warmups and 101 individual operation samples, reporting median and p95 latency. Pointer-miss checks traverse all retained hit items; the overlap case returns the last-painted region. Drag selects across the full text fixture. First ArrowDown includes any lazy navigation-index construction; the batch measures 16 moves on a warmed controller. The bench also prints retained scene capacities and selection-controller rectangle capacities. This synthetic workload is a comparison point, not a browser latency target.

Baseline from macOS arm64, Rust 1.95.0, before caret-navigation optimization:

| Fragments | Pointer miss p50/p95 (µs) | Overlap hit p50/p95 (µs) | Link focus p50/p95 (µs) | Full drag p50/p95 (µs) | First ArrowDown p50/p95 (µs) | 16× ArrowDown p50/p95 (µs) | Copy p50/p95 (µs) | Scene hit/link/text capacities | Text selection rect capacity (bytes) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | 2.083 / 2.167 | 0.041 / 0.042 | 0.167 / 0.209 | 1.583 / 1.667 | 163.959 / 176.625 | 2,651.459 / 2,720.041 | 7.333 / 7.708 | 1,000 / 1,000 / 1,000 | 16,384 |
| 10,000 | 20.542 / 23.792 | 0.041 / 0.042 | 5.083 / 5.167 | 13.333 / 14.625 | 1,645.458 / 1,711.583 | 26,597.042 / 27,109.000 | 68.208 / 81.208 | 10,000 / 10,000 / 10,000 | 262,144 |

Image selection rectangles retain 64 bytes in both cases. The text selection buffer grows with the selected fixture and retains its high-water capacity after the operation. The arrow-navigation result scales materially in this synthetic case and is the target for the measured optimization in this branch. The benchmark does not measure allocator metadata, process RSS, native event-loop latency or actual user pages.

## Native acceptance boundary

The interactive example has not yet produced a current-head native gesture or pixel result. The previous merged head's native smoke failed before app launch with LaunchServices `NSOSStatusErrorDomain -10822`; a current-head attempt is still required. Do not treat CPU replay or a successful compile as native UI evidence.
