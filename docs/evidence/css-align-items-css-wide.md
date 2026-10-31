# CSS-wide `align-items` evidence

`align-items` remains non-inherited by default. Exact case-insensitive CSS-wide `initial|unset` resolve to Acrolium's existing `AlignItems::Stretch` value, matching the Flexbox initial behavior; explicit `inherit` copies the parent's finalized computed alignment and uses stretch when the element has no parent. Omitted declarations remain stretch. Existing alignment keywords, flex layout eligibility and `ComputedStyle` representation are unchanged.

CSS-wide declarations follow normal source/declaration order and `!important`. The parent computed value travels through the style-pass-local inherited-value basis without adding retained per-node storage or heap buffers. Parser coverage rejects malformed combinations, `normal` and unsupported CSS-wide keywords. Cascade coverage checks root fallback, explicit parent inheritance, initial/unset, omission, source order and stylesheet/inline importance. Nested flex geometry verifies inherited end alignment reaches a child item through `align-self:auto`; initial, unset and omitted values preserve the existing stretch behavior.

The initial/non-inherited definitions follow [CSS Flexible Box Layout Level 1 §8.3](https://www.w3.org/TR/css-flexbox-1/#align-items-property) and [CSS Box Alignment Level 3 §7.2](https://www.w3.org/TR/css-align-3/#align-items-property); explicit defaulting follows [CSS Cascading and Inheritance Level 3](https://www.w3.org/TR/css-cascade-3/#defaulting).

Focused offline tests passed: 1 parser, 1 cascade and 1 nested-layout regression, alongside the existing align-items layout test. No parser/style benchmark, allocation measurement, native CSS pixel capture or external-browser comparison was run for this slice.
