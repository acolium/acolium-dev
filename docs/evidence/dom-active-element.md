# Trusted-fixture `Document.activeElement` evidence

## Scope

The frozen trusted-fixture `document` object exposes a live, read-only `activeElement` accessor. It reads the exact connected element supplied through Acrolium's ordinary focus owner path and wraps that node in the current document generation. The bounded `HTMLElement.focus()` and `blur()` fixture methods can request changes through this same state; they do not create a parallel focus target. See [script focus evidence](dom-script-focus.md).

When the owner has no element focus target, the getter returns the first direct `body` or `frameset` element child of the document element. If there is no such child, it returns the document element; when the document has no element child, it returns `null`. A disconnected or invalid focus target fails closed to the same fallback. Extraction and rebinding reset owner focus, and wrappers from the prior generation become stale.

The implementation follows the Document fallback portion of the [HTML Standard `Document.activeElement` getter](https://html.spec.whatwg.org/multipage/interaction.html#dom-document-activeelement) within the fixture's supported tree. The runtime does not model shadow roots, child navigables, focused-area retargeting across those boundaries, or the distinction between general document focus and element focus. This is not general focus management, a complete DOM/WebIDL implementation, or browser conformance evidence.

## Deterministic coverage

`document_active_element_tracks_focus_and_document_fallbacks` verifies the fallback body, exact focused target, live focus changes and clearing, fallback after the target is disconnected, document-element fallback after body removal, `null` for an empty document, and stale wrapper rejection after rebinding. It also verifies that the accessor is enumerable and read-only on the frozen document object and throws `TypeError` for an illegal receiver. `focus_selectors_follow_the_owner_supplied_element_across_dom_methods` verifies that the shared owner setter rejects document-root and detached focus targets.

## Resource behavior

The getter reuses the existing focus `Option<NodeId>`, generation identity, and wrapper cache. The fallback inspects direct children using iterators and creates no temporary vector or retained cache. Its cost is proportional to the number of direct children inspected when no focused element is available. No getter-latency, allocation, RSS, native input, or browser-interoperability benchmark was run.
