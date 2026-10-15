# Framework boundary study: egui and GPUI

Acrolium may study the public source and documentation of egui and GPUI for architectural lessons about native event loops, GPU presentation, platform separation, text, state and testing.

References:
- https://github.com/emilk/egui
- https://github.com/zed-industries/zed/tree/main/crates/gpui

Only general separation principles are adopted. Acrolium does not depend on either framework and must not copy or mechanically translate their implementation, comments, shaders or naming structures.

Useful principle for this phase: isolate platform lifecycle from drawing semantics, and isolate drawing semantics from the concrete GPU API. Browser-specific DOM/style/layout behavior remains above both layers.
