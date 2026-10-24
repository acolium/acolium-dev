# Disabled trusted-fixture controls

## Contract

The bounded fixture interaction layer recognizes buttons, checkbox inputs, radio inputs and supported text inputs as disabled when their own `disabled` Boolean attribute is present or when a disabled ancestor `fieldset` applies. Descendants of that fieldset's first `legend` element child are exempt. Other control types remain outside this interaction subset.

The page task runner discards user click, keyboard, caret, selection and text-commit tasks targeted at a disabled supported control or its descendants before script dispatch or control mutation. If a text commit becomes disabled between chunks, its retained partial transaction is cleared. The macOS fixture adapter leaves disabled supported controls out of Tab order, pointer focus/click routing, `:active` feedback and focused key routing; a worker snapshot that disables the currently focused fixture control clears that focus.

## Evidence

DOM tests cover direct and inherited disabled state for checkbox, radio, button and text-input nodes, descendants of disabled controls, the first-legend descendant exemption, and rejection of unsupported control types. Browser task-runner tests cover disabled button click/Enter activation, clicks on button descendants, and text-input key/caret/selection/text tasks. Interactive-demo tests cover disabled fixture controls leaving Tab order, click/key routes and pointer active-state projection, including both radio options. These checks do not claim complete HTML form-control behavior or physical keyboard/pointer acceptance.

No persistent interaction state or queue capacity was added. Disabled-state checks walk only the target's ancestor chain and the direct children needed to identify each fieldset's first legend.
