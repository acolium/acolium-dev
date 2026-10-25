# CSS UI caret-color evidence

Acrolium implements a bounded subset of CSS Basic User Interface Module Level 3 `caret-color` for the existing focused text-state input caret. The property is inherited and initially `auto`, as specified by [CSS Basic User Interface Module Level 3, § 4.5](https://www.w3.org/TR/css-ui-3/#caret-color).

## Supported behavior

- `auto` remains inherited as `auto` and uses the current element's computed text color for the painted caret.
- `currentColor` resolves against the declaring element's computed `color` after the declaration cascade; descendants inherit that resolved color.
- Explicit values use the existing bounded CSS color parser, including the supported named colors, hex forms and color functions.
- The computed value is copied through the existing style traversal and used by the existing focused text-input caret fragment. No layout geometry, caret position, or display-list capacity changes.
- An authored `:focus` rule can override the caret color through the normal focus-target style pass.

## Limits and evidence

This does not implement automatic contrast adjustment, caret blinking, caret shape, textareas, general editing hosts, or other input types. The property does not establish full CSS UI Level 3 conformance or native caret presentation.

Deterministic parser tests cover `auto`, case-insensitive `currentColor`, named and hex colors, and invalid values. Style tests cover inherited `auto`, explicit color inheritance, declaration-order-independent `currentColor` computation, inheritance of the resolved color and focused overrides. A paint test verifies the authored focused color reaches the clipped caret display command. The tests do not measure native pixel output.
