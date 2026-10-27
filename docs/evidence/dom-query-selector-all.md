# Trusted-fixture `querySelectorAll()` evidence

## Scope

`Document.querySelectorAll()` and `Element.querySelectorAll()` use Acrolium's existing bounded simple-compound selector parser and matching rules. They return a static `NodeList` snapshot of matching element descendants in tree order. An `Element` query excludes the receiver and searches only its descendants. Attribute/class changes, removals, and later insertions do not change an existing snapshot.

The supported `NodeList` subset exposes numeric indexed reads, a read-only `length`, `item(index)` and `Symbol.iterator`. Index conversion follows the existing unsigned-long conversion helper; `item()` returns `null` out of range and absent numeric properties return `undefined`. `Array.from()` can consume the collection through its iterator. Repeated queries reuse the current generation's weak wrapper cache, so nodes already wrapped in the same generation preserve JavaScript identity. A retained collection keeps its matched wrappers alive; after document rebinding those wrapper handles are stale, while the collection's static length and membership remain readable.

The selector parser retains its existing input-byte, code-unit and term bounds. Selector lists, combinators, escapes, live collections, a global `NodeList` constructor, the remaining `NodeList` iterable methods and complete DOM/WebIDL behavior are unsupported. The static descendant result and tree-order requirements follow the [DOM Standard `ParentNode.querySelectorAll()`](https://dom.spec.whatwg.org/#dom-parentnode-queryselectorall) and [NodeList](https://dom.spec.whatwg.org/#interface-nodelist) contracts within this explicit subset.

## Bounds and memory

The DOM limits a document to 65,536 arena nodes including the document root and detached nodes. A document query therefore returns at most 65,535 element descendants. Each call uses a temporary Rust `Vec<NodeId>` and a compact JavaScript array of node IDs while constructing the result. The final collection stores one wrapper reference per match as an indexed property and its length in a `WeakMap`; it adds no retained Rust result cache, per-document collection table or second JavaScript backing list. Each retained collection still occupies QuickJS heap proportional to its result size and remains subject to the runtime heap limit. Allocator overhead and process RSS are not measured.

## Deterministic coverage

`document_query_selector_all_returns_static_tree_ordered_node_lists` covers empty and multiple results, tree order, indexed access, `length`, `item()` including an out-of-range negative index, iteration, identity, attribute/tree mutation snapshots, malformed and out-of-subset selectors, selector limits, Symbol conversion and stale wrappers after generation replacement. `element_query_selector_all_matches_only_current_descendants` covers descendant-only scope, receiver exclusion, nested tree order, static snapshots after removal, text-node absence and wrong-receiver rejection.

`RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true cargo test -p acro-script` passed all 158 tests. The focused `query_selector_all` selection passed both new tests. `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed the workspace and example tests, strict Clippy and local policy gates. `CARGO_NET_OFFLINE=true cargo +1.87.0 check --workspace --all-targets`, `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

## Performance observation

Three optimized arm64 Darwin runs of `CARGO_NET_OFFLINE=true cargo bench -p acro-script --bench evaluation` used a synthetic document with 4,096 sibling buttons. Each measured 128 `querySelectorAll()` calls, with the latest result retained globally between calls so wrappers could be reused. Returning all 4,096 buttons measured 14.90–15.37 ms/query. A no-match query measured 63.26–66.80 μs/query. These figures include selector traversal, collection materialization and QuickJS evaluation, but have no matched pre-change baseline. They do not establish allocator/RSS cost, performance on other hardware, or real-page latency.
