# CSS Background Shorthand Evidence

## Scope

The CSS Backgrounds and Borders Level 3 `background` shorthand accepts one value from the existing CSS color parser, or `none`, `initial` or `unset`. A supported declaration sets the computed background color and resets the modeled `background-clip` value to `border-box`; later longhands retain ordinary source order and `!important` behavior. This follows the shorthand reset rule in the [CSS Backgrounds and Borders Module Level 3](https://www.w3.org/TR/css-backgrounds-3/#background).

Unsupported values are ignored as a whole. This includes background image layers, gradients, repeat/position/size/origin/attachment components, comma-separated layers, `currentColor`, and `inherit`/`revert`. Those background longhands are not modeled.

## Before and after

Before the change, `background` had no declaration parser branch and was ignored. The style and paint pipeline now route supported shorthand colors through the existing computed `background` and `background_clip` fields. `none`, `initial` and `unset` produce a transparent background and restore border-box clipping.

The feature adds no computed-style fields or retained sidecars. It does not affect layout dimensions or paint hit geometry, and it uses the existing root/body background propagation path unchanged.

## Verification

- `acro-style` parser tests cover CSS colors, `none`, `initial`, `unset`, unsupported compound values, comma-separated layers, and `currentColor` rejection.
- `acro-style` cascade tests cover shorthand clip reset, non-inheritance, longhand order, `!important`, and transparent reset.
- `acro-paint` tests verify the parsed shorthand reaches a full border-box fill and allocates no content-box inset record.

The native demo screenshot was not changed by this feature, so no pixel-golden update is claimed. Full local verification and native interaction observations are recorded in the current agent handover.
