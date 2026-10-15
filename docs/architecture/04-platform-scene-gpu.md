# Platform, scene and GPU boundary

Acrolium separates three concerns that are often accidentally coupled:

1. `acro-platform` owns logical window/event contracts, sizes and device scale.
2. `acro-scene` owns retained paint state and its lifetime/generation.
3. `acro-gpu` consumes only scene + surface metrics and reports upload/submission accounting.

The DOM, CSS/style and layout layers must never import OS or GPU APIs. Metal/DX12/Vulkan implementations live below these traits and may use unsafe code only inside narrowly audited FFI modules.

The initial `Scene::replace` deliberately reuses command-vector capacity but replaces all commands and the scene-scoped text-source table together. The immutable source strings are shared through reference-counted storage; command IDs are valid only with the table in the same scene generation. This gives the project a stable lifetime boundary immediately. Incremental scene diffing, damage tracking, command interning and GPU upload reuse can evolve behind the same ownership boundary after benchmarks exist.

`FrameStats` starts performance accounting at the renderer interface so later agents can measure whether supposedly incremental designs actually reduce transfers/submissions.

`SurfaceMetrics` keeps CSS-pixel viewport dimensions and backing scale separate from bounded integer drawable dimensions. It rounds fractional drawable extents up and caps a surface at 32,768 pixels per axis and 64 Mi pixels total. `FrameDescriptor` binds those metrics to the scene generation, canvas clear color and full-viewport scissor. Captures use explicit RGBA8/BGRA8 format, row stride and owned pixel bytes.
