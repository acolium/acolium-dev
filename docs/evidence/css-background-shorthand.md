# CSS Background Shorthand Evidence

## Scope

Acrolium's supported CSS Backgrounds and Borders Level 3 `background` shorthand subset recognizes one value from the existing CSS color parser, `currentColor`, the CSS-wide keyword `inherit`, or `none`, `initial` and `unset`. The `background-color` longhand also recognizes `currentColor`, `inherit`, `initial` and `unset`. `currentColor` resolves to the element's final computed `color` after cascade resolution; explicit inheritance uses the parent's computed background color. `background: inherit` also copies the parent's computed `background-clip`. CSS Cascade Level 3 applies a CSS-wide value on a shorthand to its subproperties; this implementation covers the represented background color and clip fields, while image and layer properties remain unsupported. Backgrounds remain non-inherited by default. The `background-color` initial value is transparent, and `unset` resolves to that initial value because the property is non-inherited. These longhand values do not change `background-clip`. A supported shorthand sets the background color and modeled clip; other supported values reset clip to `border-box`, and later longhands retain ordinary source order and `!important` behavior. See the [CSS Cascading and Inheritance Level 3 shorthand rule](https://www.w3.org/TR/css3-cascade/#shorthand), [CSS Cascade `initial`](https://www.w3.org/TR/css3-cascade/#valdef-all-initial), [CSS Cascade `unset`](https://www.w3.org/TR/css3-cascade/#valdef-all-unset), [background-color definition](https://www.w3.org/TR/css-backgrounds-3/#background-color), [CSS Backgrounds and Borders Module Level 3](https://www.w3.org/TR/css-backgrounds-3/#background), and [CSS Color Module Level 3 `currentColor` definition](https://www.w3.org/TR/css-color-3/#currentcolor).

Unsupported values are ignored as a whole. This includes `background: revert`, compound or comma-separated values, background image layers, gradients, repeat/position/size/origin/attachment components, and `revert` on `background-color`. Those background longhands are not modeled.

## Before and after

Before the shorthand support commit, `background` had no declaration parser branch and was ignored. Supported shorthand colors and `inherit` now route through the existing computed `background` and `background_clip` fields. Follow-on behavior resolves `currentColor` after the element's color cascade, and explicit `background-color: inherit` or `background: inherit` reads the parent's computed background color through transient style-pass state. The shorthand also copies the parent's computed clip; `none`, `initial` and `unset` produce a transparent background and restore border-box clipping. On the longhand, `initial` and `unset` resolve to transparent without changing the modeled clip.

The feature adds no computed-style fields or retained sidecars. It does not affect layout dimensions or paint hit geometry, and it uses the existing root/body background propagation path unchanged.

## Verification

- `acro-style` parser tests cover CSS colors, `currentColor`, exact case-insensitive `inherit`, `initial` and `unset`, shorthand resets, and unsupported compound or layered values.
- `acro-style` cascade tests cover shorthand clip reset, default background non-inheritance, explicit parent-computed color and clip inheritance, transparent longhand reset without clip changes, source/declaration order, `!important`, and body-to-canvas propagation.
- `acro-paint` tests verify solid and current-color shorthands reach a full border-box fill, explicit inheritance reaches child fills, and transparent longhand reset emits no fill while retaining border and hit geometry.

The native demo screenshot was not changed by this feature, so no pixel-golden update is claimed. Full local verification and native interaction observations are recorded in the current agent handover.
