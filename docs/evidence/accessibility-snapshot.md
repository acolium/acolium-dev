# Bounded platform-neutral accessibility snapshot

Date: 2026-11-04

## Contract

`acro_interaction::accessibility_snapshot(scene, document, focus)` builds an on-demand projection from a retained scene and its matching DOM document. The snapshot records the scene generation and document mutation revision. A focus token from another scene generation is ignored. The caller must supply the document that produced the scene; the API cannot independently prove that relationship.

The snapshot includes scene-visible links and supported controls: buttons, checkboxes, radios, text inputs, textareas, single-select comboboxes and single-select listboxes. Items expose focus, supported disabled state, checkbox/radio checkedness and the selected index for single-select controls. It does not build parent/child accessibility nodes or run during input dispatch.

Name sources include `aria-label`, bounded `aria-labelledby` references, explicit and implicit labels, visible descendant text, linked image `alt`, input button values, referenced text-control live values, selected-option labels and `title` fallback. ID references follow first-ID-in-tree-order resolution and token order; duplicate references to the same target contribute only once. Traversal skips active cycles, includes directly referenced HTML-hidden or `aria-hidden` subtrees, and falls back when reference results are empty. Nested descendant `aria-label` and `aria-labelledby` attributes are evaluated while collecting content names.

This is a bounded subset of Accessible Name computation. CSS-hidden referenced content cannot currently be distinguished from off-screen or otherwise unrendered content because the snapshot receives the scene and DOM but no computed-style visibility map. Generated CSS content, shadow/slot composition, several native host-language naming rules, all ARIA roles/states and a hierarchical platform tree are outside this contract. The `has_unsupported_name_reference` diagnostic reports reference-depth exhaustion; it is not a general conformance diagnostic.

## Bounds

- At most 2,048 logical items and 256 KiB of stored names.
- At most 1,024 UTF-8 bytes per item name.
- At most 65,536 scene entries per hit-region list, document nodes, and name-source nodes.
- At most 65,536 shared name-source visits across the snapshot.
- At most 64 active `aria-labelledby` references.
- The hidden-node index and visible-name ancestry set follow the bounded document/scene traversal rather than the complete DOM arena length.

When a limit is reached, the snapshot reports truncation. It retains complete names only; an over-budget item name is omitted rather than partially stored.

## Verification and limits

The focused accessibility tests cover name precedence, ordered and deduplicated multi-ID references, cycles, self-reference, directly referenced hidden subtrees with nested fallback, nested descendant naming attributes, current text/select values, empty and unresolved reference fallback, the reference-depth cap, roles, selected index, and existing snapshot bounds. The final focused run, after commit `f8f8107f53efbbbc76ee71940ce35d947c6d6187`, passed 9/9. The full local gate on that source tree exited 0, including all 95 interaction tests, 302 interactive-demo tests, 2 native-render example tests and strict all-target Clippy. Exact-SHA GPT-6 Luna High review accepted `f8f8107f53efbbbc76ee71940ce35d947c6d6187`; the reviewer did not run tests.

The [Accessible Name and Description Computation 1.2 Working Draft](https://www.w3.org/TR/2026/WD-accname-1.2-20261012/) defines ordered IDREF traversal, hidden referenced-subtree inclusion, recursive child text alternatives and embedded text/select values. The WAI-ARIA [Authoring Practices Guide](https://www.w3.org/WAI/ARIA/apg/practices/names-and-descriptions/) states that a repeated referenced element is processed only at its first occurrence. The 1.2 document is a Working Draft and work in progress, not a Recommendation. The implementation keeps a per-name target set, clears it between independent names, propagates hidden-reference context through nested fallback, and bounds target growth by the shared name-source budget.

No accessibility performance benchmark was run and no latency or memory improvement is claimed. The snapshot does not establish complete Accessible Name or ARIA conformance, native pointer/keyboard input, system announcements, VoiceOver, or cross-platform behavior. A separate bounded macOS tree maps this snapshot to AccessKit; its behavior and limits are recorded in [native accessibility evidence](native-accessibility.md).

## Current live text values — source commit `3479981`

The current snapshot includes bounded values for supported text inputs and textareas so the native bridge can expose their present contents. Stored value bytes are capped at 256 KiB per snapshot and 8 KiB per item. Values that do not fit are omitted and the existing snapshot truncation diagnostic is set; they are not partially copied. Native `SetValue` is exposed only for currently supported, enabled writable text controls, and each requested replacement is capped at 8,000 UTF-8 bytes before it enters the task queue. See [native accessibility evidence](native-accessibility.md#source-bound-cua-recheck-bounded-text-value-replacement).

Focused queue, ordered-chunk, read-only, and input-event tests passed on this source. The affected-package all-target run passed 198 browser, 96 interaction, and 70 macOS library tests, 304 `interactive_demo` tests, and 2 `native_render` tests; one live HTTPS test was ignored. The full local gate also exited 0. The current-source CUA run confirmed that AX `SetValue` updated both a text input and a multiline textarea. These checks do not establish complete native accessibility, VoiceOver, physical input, or cross-platform behavior.

## Historical CUA observation — pre-`SetValue` snapshot

The 2026-11-05 observation below used an older bundle whose AX tree exposed only the host window/menu and whose pointer action failed with `noWindowsAvailable`. It predates the current bounded value and `SetValue` work and must not be read as current-source behavior. Simulated keyboard focus and paste/reset worked in that run; it did not establish physical input or native accessibility acceptance.
