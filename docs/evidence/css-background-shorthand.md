# CSS Background Shorthand Evidence

## Scope

The CSS Backgrounds and Borders Level 3 `background` shorthand accepts one value from the existing CSS color parser, `currentColor`, or `none`, `initial` and `unset`. The `background-color` longhand also accepts `currentColor`. It resolves to the element's final computed `color` after cascade resolution. A supported shorthand sets the background color and resets the modeled `background-clip` value to `border-box`; later longhands retain ordinary source order and `!important` behavior. This follows the shorthand reset rule in the [CSS Backgrounds and Borders Module Level 3](https://www.w3.org/TR/css-backgrounds-3/#background) and the [CSS Color Module Level 3 `currentColor` definition](https://www.w3.org/TR/css-color-3/#currentcolor).

Unsupported values are ignored as a whole. This includes background image layers, gradients, repeat/position/size/origin/attachment components, comma-separated layers, and `inherit`/`revert`. Those background longhands are not modeled.

## Before and after

Before the shorthand support commit, `background` had no declaration parser branch and was ignored. Supported shorthand colors now route through the existing computed `background` and `background_clip` fields. This follow-on also resolves `currentColor` for both supported background properties after the element's color cascade, using transient style-pass state. `none`, `initial` and `unset` produce a transparent background and restore border-box clipping.

The feature adds no computed-style fields or retained sidecars. It does not affect layout dimensions or paint hit geometry, and it uses the existing root/body background propagation path unchanged.

## Verification

- `acro-style` parser tests cover CSS colors, `currentColor`, `none`, `initial`, `unset`, and unsupported compound or layered values.
- `acro-style` cascade tests cover shorthand clip reset, background non-inheritance, declaration-order independent current-color resolution, `!important`, transparent reset, and body-to-canvas propagation.
- `acro-paint` tests verify solid and current-color shorthands reach a full border-box fill and allocate no content-box inset record.

The native demo screenshot was not changed by this feature, so no pixel-golden update is claimed. Full local verification and native interaction observations are recorded in the current agent handover.
