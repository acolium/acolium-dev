# Trusted-fixture DOM binding evidence

## Scope

`acro-script` now depends on `acro-dom` and binds one existing `Document` at a time to its owner-thread QuickJS runtime. The exposed JavaScript surface is `document.getElementById`, followed by `nodeType`, `nodeName`, `firstChild`, `nextSibling`, `textContent` reads and text-node `data`/`textContent` reads and writes. Lookup returns the first exact `id` match in document tree order. Missing IDs return `null`.

JavaScript node wrappers keep their node token in a private `WeakMap`; the token contains runtime identity, document generation and stable `NodeId`. A generation-scoped cache maps each node index to a `WeakRef` of its current wrapper, so repeated lookup or traversal preserves object identity while callers retain the wrapper without strongly retaining wrappers in the cache. Cache keys are cleared when a node from a replacement generation is wrapped, and at most one document generation's accessed node indices are cached. Every host operation checks token identity. Rebinding a document invalidates old JS wrappers and Rust `NodeHandle`s. Runtime identity also rejects a Rust handle passed to another runtime. Rust APIs return only copied strings, scalar metadata and opaque handles. `ScriptRuntime::with_document` and `with_document_mut` expose synchronous borrows only during a callback on the runtime's owner thread.

Text-node writes call `Document::set_text_node_data`, preserving the existing 1 MiB per-call limit, aggregate string-payload budget, mutation revision and no-op behavior. Writing `textContent` on an Element is rejected because node replacement/creation is not in scope. The runtime still copies only primitive values out of JavaScript; attempting to return a node wrapper yields `UnsupportedResult`.

## Before and after

Before this change, `acro-script` did not depend on the DOM and exposed no document or node references. Trusted fixture scripts can now locate an existing element, read nested text, traverse existing child/sibling links and update existing text-node data. This enables deterministic DOM mutation through a JS handler body, but does not execute page scripts or connect changes to style/layout/paint.

## Bounds and performance

`getElementById` traverses the existing tree in preorder with O(node count) work and no per-lookup Rust scratch allocation. Each uncached JS result creates a QuickJS wrapper and token object; the engine allocator limit bounds those objects, while the weak wrapper cache retains keys and weak-reference cells for at most the accessed nodes in one generation. Rust callback closures are installed once per runtime. A copied `textContent` result can reach the document's 8 MiB logical payload limit. No lookup benchmark, allocator/RSS measurement or page-level latency claim is made.

The document's existing maxima remain 65,536 arena nodes, 65,536 attributes, 8 MiB of aggregate tag-name/attribute/text payload, and 1 MiB per text-node update. They exclude parser scratch, allocator metadata, vector spare capacity and process RSS; see [DOM budget evidence](dom-budgets.md).

## Deterministic tests

The `acro-script` suite now contains 24 unit tests. The binding cases cover:

- Rust and JS lookup, tree traversal, stable wrapper identity within a generation, distinct wrappers across generations, copied reads, missing IDs and primitive-only result copying;
- invalid operations on non-text nodes, stale-generation wrappers, cross-runtime Rust handles and runtime reuse;
- per-call and aggregate text limits, revision changes/no-ops, and unchanged text/revision after rejection;
- construction at the minimum supported runtime memory limit.

`CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script --locked` passed all 24 tests. These fixtures do not establish parser-discovered script loading, a browser event loop, event listeners, navigation integration, DOM/WebIDL conformance, renderer invalidation, external-script safety or native input acceptance.
