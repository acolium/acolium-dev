# macOS implementation contract

macOS is Acrolium's first runtime-verified platform. The `acro-platform-macos` crate owns a Winit application loop, one resizable native window, close/redraw handling, pointer and scroll events, and logical-to-physical resize metrics. `acro-gpu-wgpu` creates the native surface through WGPU's Metal backend and draws retained rectangles and fixture text before presenting.

## Responsibilities
- application/event-loop lifecycle;
- native window creation/destruction and backing scale changes;
- keyboard, pointer, scroll, IME/text input and accessibility integration;
- Metal device/queue/surface ownership;
- drawable acquisition/presentation and resize handling;
- frame capture to deterministic image buffers for visual tests;
- memory-pressure notifications routed to scene/text/image/GPU cache trimming.

## Safety
Objective-C/CoreFoundation/Metal FFI is expected to require unsafe Rust. Keep every unsafe operation in the smallest platform module, document ownership/threading/lifetime invariants with `// SAFETY:`, and expose safe Rust APIs upward.

## Verification rule
Source written from public references is not considered verified merely because it looks equivalent to another framework. Claim macOS support only after local build, tests, window lifecycle checks, resize/scale tests, frame capture and memory/resource instrumentation run on macOS.

## Current native-render boundary
`./scripts/native-render-smoke.sh` builds and launches the local app bundle, captures the basic fixture at 800×600, 320×480 and 1000×600 logical pixels, captures a tall document before/after a 120 logical-pixel scroll, captures the list fixture at 400×500, the link fixture at 420×520, the image-sizing fixture at 440×540 and author-CSS fixture at 500×520 logical pixels. The smoke checks a warmed zero-byte redraw with no scene/text/glyph work, a 16-byte view-transform update with no scene-generation rebuild, and 16 repeated same-size CSS page replacements through the live renderer. Per-frame phase timings, scene/resource counts, atlas/vertex/target capacities, upload bytes, draw calls and submissions are recorded in JSON. Captures and metadata are written under `target/native-captures/`; reviewed PNGs and a summarized metrics snapshot are recorded under `docs/evidence/native-render/`.

The current run has only been verified at backing scale factor 2 on the available macOS machine. Phase durations are single-run CPU timings with instrumentation overhead; text-processing time measures the renderer's codepoint loop, not shaping. Accounted capacities do not measure driver-retained or process RSS memory. Moving a live window between displays, physical wheel/trackpad interaction, repeated open/close retention, allocator counts and idle CPU measurements remain unverified. Text is codepoint-level from one system sans-serif face; complex shaping, fallback and broad Unicode coverage are not claimed.
