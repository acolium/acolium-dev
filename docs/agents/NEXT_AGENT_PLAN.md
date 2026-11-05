# Next Agent Plan

## Repository state

- Continue on `codex/product-readiness-css-js-2026-10-23`. Latest source commit: `87d1039ad484b8f697cae8e2379d4ffadfb6d95f`; this handover and the native-accessibility evidence update are the only intended changes in the next commit.
- Preserve the user-owned `.gitignore` edit, untracked `latest_code_20261030a.zip`, and `reference/`. `.github/workflows/` must remain absent. Do not push or open a PR without explicit authorization.
- Superseded plans are preserved in [the archived snapshot](NEXT_AGENT_PLAN.archive-2026-11-06-before-cjk-suffix-rule.md); prior decision history and historical pointer-focus reruns remain in [the archive ledger](NEXT_AGENT_PLAN.archive.md).

## Target pursued

Reconcile all ten third-party static-review items against committed source/tests, complete the planned bounded Turkish/Azerbaijani casing slice, and retry native acceptance using a preview built from the latest reviewed source. Treat review items as hypotheses and separate deterministic source evidence from runtime evidence.

## Completed

- Findings 1–9 remain covered by the committed source/tests: bounded FIFO focus transitions and deactivation cases in [owner_focus.rs](../../crates/acro-platform-macos/src/owner_focus.rs); safe shaped-range fallback and Final_Sigma boundaries in [acro-layout](../../crates/acro-layout/src/lib.rs); composable transforms with the legacy enum preserved in [acro-style](../../crates/acro-style/src/lib.rs); the deterministic 16 MiB fallback diagnostic in [acro-text](../../crates/acro-text/src/lib.rs); the focus-result teardown barrier in [interactive_demo.rs](../../crates/acro-platform-macos/examples/interactive_demo.rs); archived handovers; and production queue ownership outside the large example. The archive ledger retains the historical test names and reruns.
- Added inherited `tr`/`az` Latin-script `uppercase` and `capitalize` mapping for `i` → `İ`, without changing the public transform enum or default lowercase. Context-sensitive locale lowercase remains unsupported. The bounded parser rejects late scripts and repeated variants case-insensitively; it does not validate registry membership. See [CSS text-transform evidence](../evidence/css-text-transform.md).
- The latest preview built and validated from source commit `87d1039` has executable SHA-256 `7fa6f35f2bfd2f7c8574d0f1fe8667bcb7d393318641032a4da89d1537a8aa92`. CUA listed it as running, but attaching by bundle path and then by bundle ID each timed out after 60 seconds and reset the session. No window, AX tree, or interaction was obtained. Exact evidence is in [native accessibility evidence](../evidence/native-accessibility.md).

## Commits created

- `93856eeea4c13000b621864faf106954b202da4e` — `text: support bounded Turkic casing`. Exact-SHA GPT-6 Luna High review found a malformed late-script tag could enable Turkic mapping.
- `12a7386cca8d2f4e2c6f99fa60186129a1d0aa0f` — `style: reject out-of-order language subtags`. Exact-SHA review confirmed the ordering fix and found repeated variants were still accepted.
- `87d1039ad484b8f697cae8e2379d4ffadfb6d95f` — `style: reject duplicate language variants`. Exact-SHA GPT-6 Luna High review found no findings.
- This handover/evidence commit must also receive exact-SHA GPT-6 Luna High review before any later commit.

## Verification actually performed

- An earlier `check-local.sh` shell session was no longer attachable after resuming work; its final result was discarded. A fresh `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` run passed the no-CI guard, formatting, workspace all-target check, workspace unit/doc tests, and examples (304 `interactive_demo` and 2 `native_render` tests). It stopped in strict Clippy on `unnecessary_map_or` in the new locale matcher. After changing that expression to equivalent `is_none_or`, `cargo +1.95.0 clippy --workspace --all-targets -- -D warnings` passed. `cargo +1.95.0 test --locked -p acro-style` then passed 409 tests.
- Pointer-focus test history for this work: the fresh example suite passed 304/304, including `pointer_focus_waits_for_transition_result_before_replaying_input`; one corrected focused invocation ran that test and passed 1/1. A first focused command selected the wrong package and ran no tests; a second used `--exact` without the module-qualified name and ran 0 tests (304 filtered). The original detached shell's test result is unknown and is not counted. Earlier failures and every recorded historical rerun remain in the archive ledger.
- After parser-order changes, the focused Turkic style and layout regressions each passed 1/1; the existing bounded CJK language/script test passed 1/1; strict Clippy passed for `acro-style` and `acro-layout`. After duplicate-variant rejection, the Turkic style/layout regressions again passed 1/1 each, the CJK test passed 1/1, and strict all-target Clippy passed for `acro-style`.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. `.github/workflows/` is absent. `scripts/render-smoke.sh` passed with matching render traces after the locale feature was added.
- The `text_transform_locale` optimized benchmark ran before/after the locale mapping. It records output expansion and variable timing, not a performance improvement; there is no allocator or RSS measurement. Full sample conditions and values are in [text-transform evidence](../evidence/css-text-transform.md#deterministic-evidence).
- `RUSTUP_TOOLCHAIN=1.95.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` passed for source `87d1039`; both current-source CUA attach attempts then timed out as described above.

## Verification not performed

- No current-source native pointer, keyboard, or AX interaction was observed. Physical-device input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux behavior, and native accessibility performance remain unverified.
- The full workspace test suite was not rerun after the final language-tag parser refinements; focused style/layout/CJK tests and strict relevant Clippy checks passed on those changes.
- No performance improvement is claimed. The locale benchmark does not measure allocations or RSS; no accessibility benchmark was run.
- Full CSS 3.0, ECMAScript 2026, browser interoperability, external-script safety, and cross-platform readiness are not established by these slices.

## Before/after observations

- `lang=tr` and supported `az` tags now produce dotted-I output for uppercase and capitalization while preserving original source text and range mapping. Invalid late-script and duplicate-variant forms fall back to default casing. Default and locale-sensitive lowercase behavior is unchanged.
- The transform benchmark retained 4,608 rendered bytes for `en` before and after, and 5,120 for `tr` after the feature versus 4,608 before. Timing varied across post-change runs, so no cost or speed conclusion is supported.
- Native acceptance remains unchanged: a valid latest-source app bundle exists, but the CUA bridge did not expose its window or accessibility tree.

## Known limitations / risks

- Turkish/Azerbaijani support is limited to `i` in uppercase/capitalize with absent or explicit `Latn` script. Context-sensitive Turkic lowercase, tag registry membership validation, and broader locale casing remain unsupported.
- The ten static-review items are addressed at source/test level for items 1–9; item 10 has an exact latest-source attach failure record but no runtime acceptance result.
- The broad CSS 3.0 / ES2026 JavaScript / user-interactivity readiness goal remains active and is not complete.

## Why this agent stopped

The requested static-review reconciliation and bounded locale slice are complete. A latest-source preview was packaged, and both supported CUA attach routes timed out; further interaction acceptance cannot be established through this environment. This is a bounded handover, not a readiness or conformance claim.

## Next bounded target

Implement Unicode 17 Turkish/Azerbaijani context-sensitive lowercase rules (`Not_Before_Dot`, `Before_Dot`, and `After_I`) across adjacent inline text nodes, using bounded combining-class scans. Preserve per-resource source/rendered ownership and the existing transform-component API. Add split-node, combining-mark, script override, source-range, and original-copy regressions; measure the relevant path before making any performance claim. Begin with the Unicode 17 `SpecialCasing.txt` conditions and current Final_Sigma traversal contracts; do not assume the locale contexts have identical boundary rules.

## Invariants to preserve

- Keep `TextTransform` and `TextTransformComponents` compatibility; preserve case → full-width → full-size-kana order and deterministic rendered-resource/crosswalk budgets.
- Preserve default Unicode casing and Final_Sigma behavior outside explicitly supported Turkish/Azerbaijani mappings. Keep locale context bounded and test malformed language tags.
- Keep `.github/workflows/` absent; do not push or create a PR without explicit authorization. Preserve the named user-owned paths.

## PR / CI constraints

- Do not create a new PR without explicit human instruction. Do not add hosted CI.
