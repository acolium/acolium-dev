# Trusted-fixture DOM binding evidence

## Scope

`acro-script` binds one existing `Document` at a time to its owner-thread QuickJS runtime. The exposed JavaScript surface is `document.getElementById`, followed by `nodeType`, `nodeName`, `firstChild`, `nextSibling`, `textContent` reads and text-node `data`/`textContent` reads and writes. Lookup returns the first exact `id` match in document tree order. Missing IDs return `null`. Element wrappers support only `addEventListener("click", callback)`: callbacks must be functions, there are at most 64 registrations per document generation, and duplicate callback identity on one element is ignored.

JavaScript node wrappers keep their node token in a private `WeakMap`; the token contains runtime identity, document generation and stable `NodeId`. A generation-scoped cache maps each node index to a `WeakRef` of its current wrapper, so repeated lookup or traversal preserves object identity while callers retain the wrapper without strongly retaining wrappers in the cache. Cache keys are cleared on document rebinding before the new generation becomes active, and at most one document generation's accessed node indices are cached. Every host operation checks token identity. Rebinding a document invalidates old JS wrappers and Rust `NodeHandle`s. Runtime identity also rejects a Rust handle passed to another runtime. Rust APIs return only copied strings, scalar metadata and opaque handles. `ScriptRuntime::with_document` and `with_document_mut` expose synchronous borrows only during a callback on the runtime's owner thread.

Text-node writes call `Document::set_text_node_data`, preserving the existing 1 MiB per-call limit, aggregate string-payload budget, mutation revision and no-op behavior. Writing `textContent` on an Element is rejected because node replacement/creation is not in scope. The runtime still copies only primitive values out of JavaScript; attempting to return a node wrapper yields `UnsupportedResult`.

`ScriptRuntime::dispatch_click` accepts an existing `NodeId`, validates it against the current document generation and invokes only that node's registered listeners. The dispatcher and document-reset function are retained as private Rust-side QuickJS handles; evaluated scripts cannot call them or clear the registry to bypass the 64-listener cap. Each callback receives a frozen `{ type, target, currentTarget }` event object with `this` set to the target. Dispatch is direct-target only: there is no bubbling, capture phase, listener removal, options object or support for another event type. The dispatch call uses the runtime's interrupt budget. A callback exception does not skip later callbacks on the same target; the first callback error is propagated after the listener list has been attempted. Rebinding or taking the document synchronously clears listener and wrapper maps before changing the active document. This drops registry-held callback references immediately; references retained elsewhere by script remain subject to normal JavaScript reachability.

## Before and after

Before this change, `acro-script` did not depend on the DOM and exposed no document or node references. Trusted fixture scripts can now locate an existing element, read nested text, traverse existing child/sibling links, update existing text-node data and register bounded direct click listeners. The demo uses one fixed trusted-fixture listener for its action link. This does not enable parser-discovered page scripts, general browser event dispatch or incremental style/layout/paint.

## Bounds and performance

`getElementById` traverses the existing tree in preorder with O(node count) work and no per-lookup Rust scratch allocation. Each uncached JS result creates a QuickJS wrapper and token object; the engine allocator limit bounds those objects, while the weak wrapper cache retains keys and weak-reference cells for at most the accessed nodes in one generation. Rust callback closures are installed once per runtime. Click-listener storage holds at most 64 callback references per generation and is emptied on document replacement/extraction; callback closure graphs remain subject to the QuickJS heap limit. A copied `textContent` result can reach the document's 8 MiB logical payload limit. No lookup or dispatch benchmark, allocator/RSS measurement or page-level latency claim is made.

The document's existing maxima remain 65,536 arena nodes, 65,536 attributes, 8 MiB of aggregate tag-name/attribute/text payload, and 1 MiB per text-node update. They exclude parser scratch, allocator metadata, vector spare capacity and process RSS; see [DOM budget evidence](dom-budgets.md).

## Deterministic tests

The `acro-script` suite now contains 34 unit tests. The binding cases cover:

- Rust and JS lookup, tree traversal, stable wrapper identity within a generation, distinct wrappers across generations, copied reads, missing IDs and primitive-only result copying;
- invalid operations on non-text nodes, stale-generation wrappers, cross-runtime Rust handles and runtime reuse;
- per-call and aggregate text limits, revision changes/no-ops, and unchanged text/revision after rejection;
- construction at the minimum supported runtime memory limit.

`CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-script` passed all 34 tests for this implementation. The click cases cover direct event fields and `this`, document mutation, repeated dispatch, unsupported types, non-function callbacks, non-element rejection, duplicate handling, the exact listener cap, resistance to page-triggered cap reset, private dispatcher access, continued listener calls after one throws, intrinsic capture after global mutation, unregistered elements, immediate callback collection on rebind, document extraction and interrupt-budget enforcement with runtime reuse. These fixtures do not establish parser-discovered script loading, a general browser event loop, full DOM/WebIDL conformance, renderer invalidation, external-script safety or native input acceptance.
