# `Node.appendChild()` reparenting evidence

`Node.appendChild(child)` now accepts a same-generation node that already has a parent in the bound document. The operation detaches that node root from its current sibling chain and attaches it at the destination's end, retaining the arena IDs, descendants and JavaScript wrapper. The DOM tree links are updated as one mutation: a successful move advances the document revision once, while appending the existing last child is a no-op. Cycles, text parents and revision exhaustion leave the prior links unchanged.

Before the move, the DOM records whether the subtree can affect connected radio groups. It then updates textarea ancestry and value state against the final tree and rebuilds connected radio indexes when a moved radio or referenced form element can affect them. Deterministic regressions cover cross-parent moves, same-parent reordering, descendant links, wrapper identity, cycle and revision-exhaustion rejection, checked radios with distinct explicit form owners, and textarea ancestry/value state across moves.

`Element.append()`, `prepend()`, `insertBefore()` and `replaceChild()` retain their detached-node restrictions in this increment. This scoped binding implements the node-move behavior of the DOM Standard's [appendChild algorithm](https://dom.spec.whatwg.org/#dom-node-appendchild); it does not establish general DOM conformance.

On 2026-11-06, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-dom --lib` passed 140 tests and `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-script --lib` passed 264 tests. These are deterministic unit tests; no performance benchmark, allocator profile or native UI acceptance was performed for this change.
