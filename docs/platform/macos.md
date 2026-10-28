# macOS implementation contract

macOS is Acrolium's first historically runtime-verified platform. The `acro-platform-macos` crate owns a Winit application loop, one resizable native window, close/redraw handling, pointer/scroll/keyboard/focus events, logical-to-physical resize metrics and an explicit-gesture `pbcopy` text clipboard bridge. The platform-neutral `acro-interaction` crate maps pointer events to page/link/text/image actions. `acro-gpu-wgpu` creates the Metal surface and presents retained rectangles, shaped text, images and selection overlays. The fixture demo's interaction model has deterministic CPU coverage. On macOS 14.7.1 at source head `7bef6d3`, a raised packaged preview accepted synthetic CUA pointer navigation, scroll, text/image selection, Tab/Space activation and trusted-fixture JavaScript. See [the native interaction record](../evidence/native-interaction-2026-10-25.md). These observations do not verify physical pointer/keyboard input, clipboard behavior or full macOS input compatibility.

The opt-in `interactive_demo` example provides a persistent window with two compiled-in fixture routes and a bounded static HTTPS document path. Its editable address field accepts fixture routes or an absolute credential-free HTTPS URL up to 8 KiB; accepted responses must be status 200, text/html, UTF-8, identity-encoded and no larger than 8 MiB. Loading runs through an asynchronous URLSession-backed worker with cancellation and a 30-second deadline, while HTML parsing and rendering remain on the UI owner. External pages load same-origin linked stylesheets and PNG/JPEG images, navigate activated links with bounded in-memory history, and support script-free interaction with rendered text inputs, textareas, checkboxes, radios and the first visible enabled rendered display-size-one select per document. The select supports pointer option picking, keyboard navigation, Escape dismissal and committed-text type-ahead while its menu is open or closed. Later selects/listboxes do not join the external focus order. Page scripts, form submission and buttons remain unsupported. Back from an external document restores the saved fixture page and scroll. Run it with `CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo`; add `-- --verify-interactions` to print known logical pointer targets and per-event state/redraw/rebuild counters while manually exercising the native window. The reviewer refinement reprints target positions after page/navigation changes and scroll, not only resize; the updated path still requires actual native verification. The limited navigation policy and CPU evidence are recorded in [interactive demo and input-cost evidence](../evidence/interactive-demo.md). Its build and CPU replay tests do not replace native window/Metal/clipboard verification.

## Local fixture preview bundle

On macOS, `CARGO_NET_OFFLINE=true ./scripts/package-preview-macos.sh` builds the demo, copies its executable into `target/AcroliumPreview.app` and ad-hoc signs the bundle with the `dev.acrolium.preview` identifier. The script validates the bundle layout, executable copy, `Info.plist`, signature and identifier. Launch it with `/usr/bin/open -n "$PWD/target/AcroliumPreview.app"`. This local signature binds the bundle identity but is not developer signing, release signing or notarization. The app's address bar supports validated static HTTPS documents under the same bounded network and script-free interaction policy as the demo.

## Responsibilities

- application/event-loop lifecycle;
- native window creation/destruction and backing scale changes;
- keyboard, pointer, scroll, IME/text input and accessibility integration as those features are implemented;
- Metal device/queue/surface ownership;
- drawable acquisition/presentation and resize handling;
- frame capture to deterministic image buffers for visual tests;
- memory-pressure notifications routed to scene/text/image/GPU cache trimming.

The responsibility list is the platform contract, not a claim that every input/accessibility item is complete today.

## Safety

Objective-C/CoreFoundation/Metal FFI may require unsafe Rust. Keep every unsafe operation in the smallest platform module, document ownership/threading/lifetime invariants with `// SAFETY:`, and expose safe Rust APIs upward.

## Verification rule

Source written from public references is not considered verified merely because it looks equivalent to another framework. Claim macOS support only after local build, tests, window lifecycle checks, resize/scale tests, frame capture and memory/resource instrumentation run on macOS. Windows/Linux remain unverified until run on those systems.

## Current native-render boundary

`./scripts/native-render-smoke.sh` exercises one native renderer across nine canonical frames: the basic fixture at 800×600, 320×480 and 1000×600 logical pixels; a tall document before/after a 120 logical-pixel scroll; list, link, image and author-CSS fixtures at their checked-in viewport sizes. It checks a warmed zero-byte redraw with no scene/text/glyph work, a 16-byte view-transform update with no scene-generation rebuild, repeated same-size page replacements, renderer memory trimming/restoration, shaping-cache/fallback-font bounds, dirty glyph-atlas upload accounting and exact decoded RGB pixels. Per-frame phase timings, scene/resource counts, atlas/vertex/capture-target capacities, upload bytes, draw calls and submissions are recorded in JSON.

Generated captures and metadata live under `target/native-captures/`; reviewed canonical evidence lives under `docs/evidence/native-render/`. Ordinary smoke verification must not rewrite tracked evidence. Intentional visual changes require the explicit evidence-update path and review of every changed baseline.

The current evidence was produced on the available macOS/Apple Silicon machine at backing scale factor 2. A sandboxed invocation previously failed before launch with LaunchServices `NSOSStatusErrorDomain -10822`; rerunning the same smoke with normal host GUI access launched the generated app and passed all nine baselines at commit `40d0183`. See [the launch-recovery evidence](../evidence/native-render-launch.md). Direct executable attempts are not a reliable fallback: earlier attempts failed to complete after a HIServices connection error.

The current text path uses HarfRust shaping, regular/bold/italic/bold-italic system faces, lazily loaded fallback faces and Unicode bidi run segmentation. Layout preserves source byte ranges and the GPU consumes shaped glyph IDs rather than doing codepoint-level shaping. The renderer text-processing timer measures glyph lookup/rasterization/quad emission; HarfRust shaping occurs during layout. Current decoded-image support covers bounded local/in-memory PNG/JPEG resources and same-origin HTTPS PNG/JPEG loads for static documents, with intrinsic sizing and retained textures. External image discovery and response bounds are recorded in [image-reference evidence](../evidence/external-image-references.md) and [image-response evidence](../evidence/external-image-responses.md).

PR #17's author reconfirmed all nine native renderer RGB baselines on unchanged merged base `dc5cdff` with normal macOS GUI access. The PR itself adds a focus-loss modifier reset, verified by five adapter unit tests at `08e4e80`; this is not current-head pixel or live physical-device evidence. An earlier native demo CUA attach timed out. A later raised packaged preview accepted synthetic CUA navigation, scroll, text/image selection and Tab/Space activation, as recorded at [`native-interaction-2026-10-25.md`](../evidence/native-interaction-2026-10-25.md). Physical pointer/keyboard behavior, native text/IME commits, clipboard, display transitions, window blur/refocus, repeated open/close retention, allocator/RSS, GPU time, idle CPU, accessibility completeness and non-macOS runtime remain unverified.
