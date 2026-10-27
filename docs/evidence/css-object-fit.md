# CSS object-fit evidence

## Target

Support a bounded CSS Images Level 3 `object-fit` subset for decoded raster `<img>` elements while preserving the element's used dimensions, layout contribution and hit target.

## Supported behavior and limits

`object-fit` is non-inherited and defaults to `fill`. The parser accepts `fill`, `contain`, `cover`, `none` and `scale-down`. `object-position` is non-inherited and defaults to `50% 50%`; this bounded subset accepts exactly two finite percentage components from 0% through 100%. For each axis, paint offsets the concrete object by `(content size - object size) × percentage / 100`. When the object overflows, paint intersects its destination with the content box and derives matching normalized source UVs from that intersection. `contain` and `scale-down` therefore support alignment within the box, while `cover` and `none` can select different source regions without changing the element or hit region. `fill` remains element-sized, so its position is unchanged. `scale-down` chooses the smaller concrete size from the intrinsic-size and contain candidates; it fits the content box and uses the full source rectangle. Image and link hit regions keep the full content-box rectangle. A missing or unresolved image keeps the existing full-box placeholder behavior.

This is limited to decoded raster `<img>` resources. `object-position` keywords, lengths, one/three/four-component forms, percentages outside 0% through 100%, and `calc()` remain unsupported. CSS-wide keywords, backgrounds, SVG and other replaced elements, and clipping image contents to rounded borders are also unsupported. This is an explicit subset of the CSS Images Level 3 `<position>` grammar, not a claim of general replaced-element conformance.

The contract follows [CSS Images Module Level 3, `object-fit`](https://www.w3.org/TR/css-images-3/#the-object-fit) and its [initial `object-position`](https://www.w3.org/TR/css-images-3/#the-object-position).

## Deterministic evidence

Parser and cascade tests cover the object-fit values, the object-position initial value, two-value finite percentages, non-inheritance, author rules, inline declarations, `!important`, and invalid or out-of-range forms. Layout uses the 32×16 decoded PNG fixture with an 80×36 content box and verifies that `contain` produces a 72×36 object, `cover` produces an 80×40 object, and `none` keeps the 32×16 intrinsic object size while retaining the specified element rectangle. `scale-down` chooses the 32×16 intrinsic size in an 80×36 box, the 16×8 contain size in a 16×8 box, and the shared 32×16 size at equality. Paint verifies centered defaults, non-centered contain and scale-down placement, the centered cover source rectangle (`v=0.05..0.95`), bottom-aligned cover cropping, both mixed-axis `none` crops with matching source UVs, and complete image/link hit bounds. The WGPU quad test verifies that normalized source rectangles reach vertex UVs. The default `fill` path retains the existing element-sized image geometry and full source rectangle.

The CPU tests establish the geometry, cascade and UV-vertex contracts. The last successful macOS native render smoke predates `scale-down` and this object-position subset; it passed all nine checked-in frames and its resource/scroll probes. Its image frame exercises centered `cover` and mixed-axis `none` crops from the 32×16 source. Native recapture after these changes remains unavailable: LaunchServices failed to open the app (`kLSServerCommunicationErr`, -10822). The current native appearance and renderer integration of `scale-down` and non-default object-position therefore remain unverified. Physical input and browser interoperability were not verified.
