# Trusted-fixture `Element.replaceChildren()` evidence

## Target and scope

Expose a bounded `replaceChildren()` method on trusted-fixture Element wrappers. The DOM Standard's [ParentNode mixin](https://dom.spec.whatwg.org/#mixin-parentnode) defines the broader variadic node/string conversion behavior; Acrolium supports zero arguments or one detached same-generation Element/Text wrapper. Text and Document wrappers do not expose the method.

## Behavior and invariants

- The method has Web IDL-like function length zero and returns `undefined`.
- Zero arguments detach every direct child. An already-empty Element is unchanged.
- One detached Element or Text subtree replaces every direct child, including when the parent was empty. Detached Element parents are allowed.
- The parent/argument kinds, current sibling chain, root/parent/cycle rules and next mutation revision are validated before tree links change.
- A successful clear or replacement changes the document revision once. A no-op clear or rejected call preserves the revision and tree.
- Removed subtrees keep their arena IDs, internal links and JavaScript wrapper identity. Existing textarea, radio/form-owner, selected-option, focus and selector state is updated through the DOM and script bridge paths.
- Strings, fragments, multiple arguments, attached-child reparenting and full ParentNode/Web IDL conversion remain unsupported.

## Verification

- DOM coverage: `replace_children_with_node_preserves_order_subtrees_and_one_revision`, `replace_children_with_node_updates_textarea_radio_and_select_state`, `replace_children_with_node_rejects_invalid_trees_and_revision_exhaustion_atomically`, and `replace_children_with_node_rejects_inconsistent_existing_sibling_links`.
- Script coverage: `element_replace_children_replaces_all_children_atomically` and `element_replace_children_rejects_unsupported_inputs_atomically`.
- Focused tests passed with `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 RUST_TEST_THREADS=1 cargo +1.87.0 test -p acro-dom -p acro-script --locked replace_children` (8 DOM tests and 2 script tests).
- `LC_ALL=C RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed the full workspace, doctests, interactive demo, native-render tests, strict Clippy and no-hosted-CI assertion.
- `cargo +1.87.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- Fresh GPT-6 Luna High review of source commit `d29e1c7d575a60a6fcca489b08282f5858718f00` found no actionable findings and independently reran the focused test group and `git diff --check`.

## Evidence limits

No standalone method latency, allocation-count or RSS benchmark was run. No native app-window input or external-browser interoperability check was performed. The tests establish the supported trusted-fixture subset only; they do not establish full ParentNode, CSS 3.0, ES2026 or browser conformance.
