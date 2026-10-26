# Scrollbar geometry and behavior policy

`acro-interaction::compute_scrollbar_layout` computes horizontal and vertical page-scrollbar tracks and thumbs from a viewport, content extent, scroll offset, CSS `scrollbar-width`, and an explicit `ScrollbarPolicy`.

The accepted CSS width values and inheritance rules are described in [CSS scrollbar style evidence](css-scrollbars.md), which links the CSS Scrollbars Styling Level 1 specification.

The policy selects overlay or reserved-space placement, normal and thin logical thicknesses, a minimum thumb length, and page or jump-to-position track clicks. No Chromium, Firefox, or operating-system profile is selected implicitly. A platform or product layer can choose these values without changing the geometry calculation. `scrollbar-width:none` suppresses tracks while preserving the scroll range.

The geometry model is covered by deterministic interaction unit tests for overlay and reserved-space layouts, the cross-axis overflow induced by reserved space, hidden tracks, thin width, page/jump clicks, thumb dragging, and invalid inputs. The macOS interactive demo maps the root style to viewport-feedback track/thumb rectangles, routes primary track clicks and thumb drags to page scrolling, and preserves the retained scene without a layout rebuild. Its fixture tests cover CSS thin/none/color, independent continued scrolling with hidden bars, track-click paging, and thumb dragging. Once a scrollbar thumb press captures the pointer, page input stays suppressed through pointer exit and re-entry until the matching primary release; a regression test covers this sequence over a page checkbox.

The demo is the only current rendering/input consumer. It selects overlay placement and page clicks explicitly; it does not select a Chromium or Firefox profile. Nested scroll containers and vendor pseudo-elements remain unsupported. The geometry and policy APIs are platform-neutral, but Windows runtime behavior and interactive native visual acceptance have not been verified.
