# Next Agent Plan

## Current checkpoint — 2026-11-04

- Branch: `codex/product-readiness-css-js-2026-10-23`. Latest code commit: `ba52c77c099c97ed36b1be10b6765566f8be0e33` (`text: use Letter and Number for capitalize selection`), parent `545058c121df481c67afb0142b6907aa0d623750`. Exact-SHA GPT-6 Luna High review ACCEPTED it; the reviewer inspected the full diff and ran `git diff --check`, but did not run tests or regenerate tables.
- The review correction replaces Unicode `Alphabetic` with Letter-or-Number selection plus the `Lowercase` property, so a leading U+0345 mark is skipped and a number-first word remains unchanged. The titlecase generator now pins both Unicode 17 UCD input digests and emits the category ranges. Before/after: the prior code used the broader Alphabetic property and accepted an unpinned UnicodeData input; the committed table matches the pinned generator output.
- Commit `1f053dc985636e457e49e3639caa1a5738faa5fe` was read as requested; the listed findings were checked against this descendant tree.
- The previous active handover, including its then-current verification and now-completed `capitalize` target, is archived in [`NEXT_AGENT_PLAN.archive.md`](NEXT_AGENT_PLAN.archive.md#superseded-active-handover-snapshot-2026-11-04-before-capitalize-category-correction). Earlier history remains in that archive.
- Preserve the user-modified `.gitignore` and untracked `latest_code_20261030a.zip` and `reference/`; none was staged or changed. `.github/workflows/` is absent. Do not push or open a PR without authorization.

## Third-party static review disposition

All ten findings were rechecked against the committed tree. Findings 1–9 have code/tests or documented bounded contracts:

1. **Focus transitions:** `crates/acro-platform-macos/src/owner_focus.rs` uses a bounded FIFO. Tests cover mixed producers, saturation, stale/reordered results, and deactivation while pending; hard saturation stops the demo rather than applying stale focus.
2. **Shaped ranges:** invalid/empty transformed ranges request original-text shaping. Tests cover malformed, mid-codepoint, out-of-range, empty, and ligature-shaped ranges.
3. **Transform composition:** the six-variant public `TextTransform` API remains; `TextTransformComponents` composes case, full-width, and full-size-kana, including lowercase/full-size-kana.
4. **16 MiB cap:** identity fallback is deterministic and increments bounded `TextResources::transform_budget_fallback_count()`.
5. **Final sigma:** bounded context crosses adjacent ordinary inline text nodes and ignores hidden/out-of-flow content. Supported flow, break, and replaced-inline boundaries are documented and covered; the replaced-inline boundary is a stated subset.
6. **Collapsed gaps:** numeric position equality merges signed zero and distinguishes one-ULP differences, with deterministic boundary tests.
7. **Worker-wake failures:** the pointer-focus shutdown race was fixed with a FIFO completion barrier. A separate listbox wake issue was fixed in the retry helper; reruns are recorded below.
8. **Handover history:** superseded active sections are archived with provenance; this active file is concise and its links are checked.
9. **Queue extraction:** focus/input queue storage and core operations/tests live in `owner_focus`, outside the 38k-line demo.
10. **Native acceptance:** unavailable. The latest CUA inventory listed `dev.acrolium.preview` as running, but app-name attachment returned invalid-app and bundle-ID attachment timed out after 30 seconds; `dev.acrolium.native-render` was not running. No inspectable window or accessibility tree was obtained. Physical pointer, keyboard, text/IME, clipboard, VoiceOver, and Windows/Linux acceptance remain unverified.

## Verification and rerun record

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` exited 0 on the final code tree before commit: workspace check, tests/doctests, formatting, strict Clippy, and no-CI guard passed; `interactive_demo` passed 303/303 and `native_render` 2/2. The live HTTPS test remains environment-gated/ignored.
- Focused package tests passed: 305 `acro-layout`, 400 `acro-style`, and 80 `acro-text` tests. Both Unicode generators passed 3/3 synthetic tests; the lowercase and titlecase generated tables matched fresh output byte-for-byte from the pinned Unicode 17 inputs. `cargo fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. Render smoke passed; it is trace evidence, not a native pixel or interaction test.
- Pointer-focus rerun ledger: the pre-barrier 20-run stress failed at iteration 4/20; post-barrier stress passed 50/50; two later focused reruns passed 1/1 each; the test passed in both documented full-gate example runs, including the latest 303/303 suite. No focus code changed in `ba52c77c`, so there was no new focused rerun for that commit. One earlier deactivation-filter invocation had no captured result and is not counted.
- Listbox history: one full gate failed at 302/303 on `listbox_tab_keyboard_and_pointer_updates_reach_checked_paint`. Its qualified focused rerun passed before and after the helper fix; `deferred_input_retries_in_order_and_preserves_final_text_selection` passed 1/1 after the fix, and the final full gate passed. An unqualified exact attempt selected zero tests and is not a pass. The earlier handover archive preserves the broader worker-test chronology.
- `cargo bench --locked -p acro-layout --bench final_sigma_context` measured 292.371 µs/layout for 2,649 source bytes, 394 nodes, 386 fragments, and 2,458 bytes context capacity. This is workload characterization only; there is no matched baseline, allocation, or RSS comparison, so make no performance claim. No benchmark was needed for the Unicode table correction.
- Not performed: physical/native acceptance, accessibility bridge/VoiceOver, Windows/Linux runtime acceptance, allocator/RSS comparison, full CSS 3.0 or ES2026 conformance. Selected QuickJS-NG Test262 results do not prove Acrolium ES2026 conformance.

## Stop reason and next bounded target

The ten static-review dispositions are complete. Native acceptance cannot proceed until the CUA bridge can attach to an inspectable running app; record it as unavailable, not passed. The broader CSS 3.0, ES2026 JavaScript, and user-interactivity readiness goal remains active, and the product is not claimed ready.

Next target: implement the CSS Text Level 3 `text-indent: <length-percentage> each-line` subset for supported block containers and table cells, without `hanging`. The keyword indents the first line and lines after forced breaks, but not soft-wrapped lines ([CSS Text Level 3, §8.1](https://www.w3.org/TR/css-text-3/#text-indent-property)). Add parser/cascade and deterministic layout regressions for first line, `<br>`, soft wrap, and inherited values. Preserve current default `text-indent` behavior, inline-axis start semantics, source/copy/caret mapping, and existing bounds. Run focused style/layout tests, render smoke, then the full local gate; benchmark only if the layout hot path changes. Commit one coherent change and obtain an exact-SHA GPT-6 Luna High review before another commit. Retry native acceptance when the application can be attached.

## Invariants and constraints

- Keep focus, transform, traversal, resource, and queue work bounded; preserve source ranges/copy, grapheme and shaping-cluster atomicity, and the public `TextTransform` API.
- Keep external-page scripts disabled and `.github/workflows/` absent. Preserve `.gitignore`, `latest_code_20261030a.zip`, and `reference/`.
- Do not push or create a pull request without explicit authorization. Do not claim full CSS 3.0, ES2026, native accessibility, comparative performance, or production-browser readiness.
