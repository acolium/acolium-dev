# macOS implementation contract

macOS is Acrolium's first runtime-verified platform. The `acro-platform-macos` crate currently owns a Winit application loop, one resizable native window, close/redraw handling, pointer events and logical-to-physical resize metrics. It has no scene presentation path yet.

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
