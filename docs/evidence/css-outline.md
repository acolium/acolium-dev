# CSS Basic UI outline subset evidence

Acrolium implements a bounded subset of the CSS Basic User Interface Module Level 3 `outline` properties. The source specification is [CSS Basic User Interface Module Level 3, §§ 4.1–4.5](https://www.w3.org/TR/css-ui-3/#outline-offset).

## Supported values

- `outline` shorthand and the `outline-color`, `outline-style`, `outline-width` and `outline-offset` longhands participate in the existing declaration parser and cascade. The shorthand resets omitted components.
- `outline-style` supports `none` and `solid`; the non-inherited `initial` and `unset` values resolve to `none`.
- `outline-width` supports zero, the existing `thin`/`medium`/`thick` keywords, and nonnegative CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels up to 4,096 CSS pixels. `initial|unset` resolves to `medium` (3 CSS pixels).
- `outline-offset` supports signed CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels from -4,096 to 4,096 CSS pixels, with `initial|unset` resolving to zero. It is a separate longhand and is not reset by the whitespace-splitting `outline` shorthand. Large negative offsets clamp independently per axis so the outside outline shape remains at least twice the outline width.
- `outline-color` supports the existing CSS color subset and `currentColor`. Because `invert` is unsupported, `initial|unset` resolves to `currentColor`. The initial outline is `medium currentColor none`.
- Exact `inherit` on the shorthand copies the parent's computed color, style and width, or those initial values on the root, while preserving the separate `outline-offset`. The four longhands can explicitly inherit only their corresponding computed field; a root longhand uses its initial value. An inherited `currentColor` remains the keyword and resolves against the inheriting element's own `color`. Outline fields remain non-inherited by default.
- `outline: initial|unset` resets the shorthand's color, style and width to their initial values while preserving the separate `outline-offset` value.
- A visible outline paints outside its box without changing box, line, or text geometry. Rectangular boxes use four non-overlapping strips. Rounded boxes use a rounded ring that follows the box's existing corner radii. Outlines paint after page content and use the box's active ancestor clip context.
- An author `:focus` rule can use these properties through the existing focus-target style pass. Outline painting does not add keyboard focusability, focus arbitration, or native accessibility behavior.

## Limits and evidence

Relative units and calc forms outside the absolute-length sum/difference subset, `auto`, `invert`, `hidden`, styles other than `none` or `solid`, and CSS-wide values other than `initial|unset|inherit` are unsupported; invalid declarations are ignored. Supported CSS absolute lengths convert to CSS pixels before the Acrolium width and offset caps are applied. Those caps are resource bounds, not CSS specification limits. Wrapped inline elements paint a separate outline for each line fragment rather than one connected polygon. Their outlines use square corners unless that fragment already has supported corner radii. This is not full CSS UI Level 3 conformance.

Deterministic tests cover shorthand resets and invalid values, exact `initial`/`unset`/`inherit` parsing and cascade isolation for all represented outline properties, root fallback, default non-inheritance, shorthand offset independence, source order and `!important`, signed offset parsing/cascade, `currentColor` resolution after explicit inheritance, inherited shorthand paint output, wrapped-inline layout invariance, outline-only inline fragments, positive/negative offsets, minimum outline extents, rectangular strips on regular and degenerate boxes, rounded ring output, paint ordering, reserved clip-transition capacity, and the `:focus` style-to-paint path. `render-smoke.sh` checks the existing trace fixtures; the outline-specific visual evidence is the backend-neutral display-command test, not a native pixel baseline.
