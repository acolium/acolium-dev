# CSS object-fit evidence

## Target

Support a bounded CSS Images Level 3 `object-fit` subset for decoded raster `<img>` elements while preserving the element's used dimensions, layout contribution and hit target.

## Supported behavior and limits

`object-fit` is non-inherited and defaults to `fill`. The parser accepts `fill` and `contain`; `contain` preserves the decoded image's intrinsic ratio, fits it inside the image fragment's content box and centers it with the initial `object-position` of `50% 50%`. The element box and image/link hit regions keep their full content-box rectangle. Paint receives a separate object rectangle. A missing or unresolved image keeps the existing full-box placeholder behavior.

This is limited to decoded raster `<img>` resources. `cover`, `none`, `scale-down`, CSS-wide keywords, non-default `object-position`, backgrounds, SVG and other replaced elements, and clipping image contents to rounded borders are unsupported. No claim of general replaced-element conformance is made.

The contract follows [CSS Images Module Level 3, `object-fit`](https://www.w3.org/TR/css-images-3/#the-object-fit) and its [initial `object-position`](https://www.w3.org/TR/css-images-3/#the-object-position).

## Deterministic evidence

Parser and cascade tests cover the supported values, unsupported-value omission, non-inheritance, author rules, inline declarations and `!important`. Layout uses the 32×16 decoded PNG fixture with an 80×36 content box and verifies that `contain` produces a centered 72×36 object while retaining the 80×36 element rectangle. Paint verifies the object draw rectangle and preserves the complete element rectangle for image and link hits. The default `fill` path retains the existing element-sized image geometry.

These CPU tests establish the geometry and cascade contracts. Native pixel output remains unverified: `scripts/native-render-smoke.sh` built the renderer but macOS LaunchServices failed to open the app with `NSOSStatusErrorDomain Code=-10822` (`kLSServerCommunicationErr`); direct executable launch produced no captures, and the CUA attachment timed out. Physical input and browser interoperability were not verified.
