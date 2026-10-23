# CSS Color 3 colors

The shared `color`, `background-color` and `border-color` parser accepts all 16 CSS Color 3 basic named color keywords, plus the `grey` alias and `transparent`. Names are ASCII case-insensitive. It also accepts 3- and 6-digit hexadecimal colors and CSS Color 3 comma-separated `rgb()`, `rgba()`, `hsl()` and `hsla()` functions. The full extended keyword set remains unsupported.

RGB channels must be all integers or all percentages; out-of-range channels are clipped and percentages convert to the nearest 8-bit value. HSL accepts a numeric hue in implicit degrees and percentage saturation and lightness. Hue wraps around the color circle; saturation and lightness are clipped to 0–100%, then converted with the CSS Color 3 HSL-to-sRGB algorithm. `rgba()` and `hsla()` accept a numeric alpha value, clip it to 0–1 and convert it to the nearest 8-bit value. Function names are ASCII case-insensitive.

Whitespace around color components is limited to CSS whitespace: space, tab, line feed, carriage return and form feed. Mixed RGB channel types, fractional integer channels, non-percentage HSL saturation or lightness, angle units, alpha percentages, unsupported space-separated syntax and malformed functions are rejected, so an invalid declaration does not replace an earlier valid declaration.

The style parser tests cover all basic keyword mappings, ASCII-insensitive names, RGB and HSL conversion, hue wrapping, percentage and alpha clipping, sign handling, floating-point overflow, function-name case, unsupported/malformed forms and atomic declaration omission. The native `author-css` fixture uses a 35% alpha HSLA panel background equivalent to the preceding RGBA color. Its 1000×1040 pixels remain identical to the committed RGBA baseline, and all nine native frames pass without changing tracked render evidence.

This does not add extended CSS Color 3 keywords, CSS Color 4 syntax or the `opacity` property. The implementation follows the [CSS Color Module Level 3 color definitions](https://www.w3.org/TR/css-color-3/).
