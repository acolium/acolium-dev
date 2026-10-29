# CSS `border` shorthand evidence

## Supported subset

The author-style parser accepts one component each, in any order:

- a nonnegative CSS absolute length, unitless zero, or `thin`, `medium` or `thick`; absolute lengths convert to CSS pixels;
- `solid`, `none` or `hidden`;
- one color accepted by the existing border-color parser, including `currentColor`.

The shorthand applies one width, style and color uniformly to all four sides. Width keywords resolve to 1px (`thin`), 3px (`medium`) and 5px (`thick`), as specified by CSS Backgrounds and Borders Level 3. An omitted component resets to the repository's existing initial border model: 3px widths, `none` style and `currentColor`. Thus `border: solid` creates a 3px current-color border, while `border: red` resets the style to `none` and remains invisible. Repeated components, unsupported keywords, negative widths, malformed functional colors and unmatched parentheses reject the entire declaration. The `hidden` style has zero used border width, like `none`; its distinct collapsed-border conflict behavior for tables is unsupported. The `border-width` shorthand and each per-side width longhand accept the same width keywords.

The parser emits the three modeled longhands in declaration order. The four `border-*-width` longhands also update their matching entry in the existing top/right/bottom/left width array. Existing cascade ordering therefore preserves shorthand/longhand source order and importance. The resulting computed border continues through the existing layout, paint, hit-test and WGPU paths.

CSS Backgrounds and Borders Level 3 defines the shorthand as optional line-width, line-style and color components in any order, with omitted values taking their initial values: [§3.4 Border Shorthands](https://www.w3.org/TR/css-backgrounds-3/#border-shorthands). Its width values define `thin`, `medium` and `thick` as 1px, 3px and 5px, respectively: [§3.2 Line Patterns](https://www.w3.org/TR/css-backgrounds-3/#border-style), [§3.3 Line Thickness](https://www.w3.org/TR/css-backgrounds-3/#border-width). The separate `border-style` shorthand accepts one to four `none|hidden|solid` values with standard side expansion, and each side-style longhand is supported. `border-color` separately accepts one to four values and each side-color longhand is supported; see [CSS border box-model evidence](css-border-box-model.md). This implementation remains a bounded subset: the four physical side shorthands use the same supported optional-component grammar, while CSS-wide keywords, `border-image` and broader color syntax remain outside its contract.

## Verification

Deterministic parser tests cover component order, an RGB color containing internal spaces, case-insensitive style and width keywords, four-side expansion, omitted-component resets, duplicates and malformed values. Style tests cover shorthand/longhand ordering, per-side width overrides, `!important` and `currentColor`. Paint tests follow shorthand input through computed style and layout to generated border rectangles, including exact asymmetric rectangles from the per-side width longhands using keyword widths and zero-width/no-paint behavior for `hidden`. Side-shorthand tests cover all four sides, initial-value resets, malformed and duplicate components, source order, `!important` and `currentColor`. A paint test follows mixed per-side shorthand values through layout into a border ring with exact color and width arrays. These tests establish the supported local path, not full CSS Backgrounds and Borders conformance or native pixel behavior.
