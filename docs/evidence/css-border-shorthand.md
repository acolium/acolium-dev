# CSS `border` shorthand evidence

## Supported subset

The author-style parser accepts one component each, in any order:

- a nonnegative `px` width or unitless zero;
- `solid` or `none`;
- one color accepted by the existing border-color parser, including `currentColor`.

The shorthand applies one width, style and color uniformly to all four sides. An omitted component resets to the repository's existing initial border model: 3px widths, `none` style and `currentColor`. Thus `border: solid` creates a 3px current-color border, while `border: red` resets the style to `none` and remains invisible. Repeated components, unsupported keywords, negative widths, malformed functional colors and unmatched parentheses reject the entire declaration.

The parser emits the three modeled longhands in declaration order. The four `border-*-width` longhands also update their matching entry in the existing top/right/bottom/left width array. Existing cascade ordering therefore preserves shorthand/longhand source order and importance. The resulting computed border continues through the existing layout, paint, hit-test and WGPU paths.

CSS Backgrounds and Borders Level 3 defines the shorthand as optional line-width, line-style and color components in any order, with omitted values taking their initial values: [§3.4 Border Shorthands](https://www.w3.org/TR/css-backgrounds-3/#border-shorthands). This implementation is a bounded subset: named width keywords, CSS-wide keywords, side-specific style/color declarations, side shorthands, `border-image` and the broader color syntax are outside its contract. The fixed 3px width follows Acrolium's existing resolved border representation; it does not implement CSS's general `medium` width resolution.

## Verification

Deterministic parser tests cover component order, an RGB color containing internal spaces, omitted-component resets, duplicates and malformed values. Style tests cover shorthand/longhand ordering, per-side width overrides, `!important` and `currentColor`. Paint tests follow shorthand input through computed style and layout to generated border rectangles, including exact asymmetric rectangles from the per-side width longhands. These tests establish the supported local path, not full CSS Backgrounds and Borders conformance or native pixel behavior.
