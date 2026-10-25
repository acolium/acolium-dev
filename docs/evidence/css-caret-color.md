# CSS UI caret-color evidence

Acrolium implements a bounded subset of CSS Basic User Interface Module Level 3 `caret-color` for the existing focused text-state input caret. The property is inherited and initially `auto`, as specified by [CSS Basic User Interface Module Level 3, § 4.5](https://www.w3.org/TR/css-ui-3/#caret-color).

## Supported behavior

- `auto` remains inherited as `auto` and uses the current element's computed text color for the painted caret.
- `currentColor` remains the computed value when inherited; the focused element resolves it against its own computed `color` when the caret color is used.
- Explicit values use the existing bounded CSS color parser, including the supported named colors, hex forms and color functions.
- The computed value is copied through the existing style traversal and used by the existing focused text-input caret fragment. No layout geometry, caret position, or display-list capacity changes.
- An authored `:focus` rule can override the caret color through the normal focus-target style pass.

## Limits and evidence

This does not implement automatic contrast adjustment, caret blinking, caret shape, general editing hosts, or other input types. Textarea caret geometry is covered by the separate [textarea keyboard editing evidence](textarea-keyboard-editing.md); this input-focused property evidence does not establish full CSS UI Level 3 conformance or native caret presentation.

Deterministic parser tests cover `auto`, case-insensitive `currentColor`, named and hex colors, and invalid values. Style tests cover inherited `auto`, explicit color inheritance, and inherited `currentColor`. Paint tests verify authored focused color and inherited `currentColor` reach the clipped caret display command using the focused element's text color. The tests do not measure native pixel output.
