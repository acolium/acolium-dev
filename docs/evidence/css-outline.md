# CSS Basic UI outline subset evidence

Acrolium implements a bounded subset of the CSS Basic User Interface Module Level 3 `outline` properties. The source specification is [CSS Basic User Interface Module Level 3, § 6.1](https://www.w3.org/TR/css-ui-3/#outline-props).

## Supported values

- `outline` shorthand and the `outline-color`, `outline-style`, and `outline-width` longhands participate in the existing declaration parser and cascade. The shorthand resets omitted components.
- `outline-style` supports `none` and `solid`.
- `outline-width` supports zero, the existing `thin`/`medium`/`thick` keywords, and nonnegative pixel lengths up to 4,096 CSS pixels.
- `outline-color` supports the existing CSS color subset and `currentColor`. The initial outline is `medium currentColor none`; outline values do not inherit.
- A visible outline paints outside its box without changing box, line, or text geometry. Rectangular boxes use four non-overlapping strips. Rounded boxes use a rounded ring that follows the box's existing corner radii. Outlines paint after page content and use the box's active ancestor clip context.
- An author `:focus` rule can use these properties through the existing focus-target style pass. Outline painting does not add keyboard focusability, focus arbitration, or native accessibility behavior.

## Limits and evidence

`outline-offset`, `auto`, `invert`, `hidden`, and styles other than `none` or `solid` are unsupported; invalid declarations are ignored. The width cap is an Acrolium resource bound, not a CSS specification limit. Wrapped inline elements paint a separate outline for each line fragment rather than one connected polygon. Their outlines use square corners unless that fragment already has supported corner radii. This is not full CSS UI Level 3 conformance.

Deterministic tests cover shorthand resets and invalid values, `currentColor`, non-inheritance, wrapped-inline layout invariance, outline-only inline fragments, rectangular strips on regular and degenerate boxes, rounded ring output, paint ordering, reserved clip-transition capacity, and the `:focus` style-to-paint path. `render-smoke.sh` checks the existing trace fixtures; the outline-specific visual evidence is the backend-neutral display-command test, not a native pixel baseline.
