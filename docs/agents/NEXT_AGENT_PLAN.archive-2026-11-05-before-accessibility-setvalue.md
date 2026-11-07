# Superseded active handover snapshot — 2026-11-05 before bounded accessibility SetValue

Archived from `NEXT_AGENT_PLAN.md` before its refresh, at source HEAD `347998124dabea7a57f22c2e3dddf2aa91899104`. This snapshot preserves the prior handover's provenance; its verification and native-accessibility claims are superseded by the current [handover](NEXT_AGENT_PLAN.md) and [evidence](../evidence/native-accessibility.md).

# Next Agent Plan

## Current revision and constraints

- Branch: `codex/product-readiness-css-js-2026-10-23`. Current source commit: `890d40a8d316078ec1134d8e14db0761b58e8ea4` (`css: support explicit soft hyphen breaks`). GPT-6 Luna High reviewed that exact SHA and found no actionable findings.
- The requested commit `1f053dc985636e457e49e3639caa1a5738faa5fe` was read in this conversation. The broader CSS 3.0, ES2026 JavaScript and user-interactivity goal remains active.
- Preserve the user's `.gitignore` modification, untracked `latest_code_20261030a.zip` and `reference/`. `.github/workflows/` must remain absent. Do not push or open a PR.
- This handover supersedes [the archived prior plan](NEXT_AGENT_PLAN.archive-2026-11-05-before-explicit-soft-hyphens.md); older handovers and focus-test history remain in [the archive](NEXT_AGENT_PLAN.archive.md).

## Third-party review dispositions

1. Focus transitions use the bounded FIFO `OwnerFocusQueue` in [`owner_focus.rs`](../../crates/acro-platform-macos/src/owner_focus.rs), capacity 65 under the shared 64-default producer bound plus one native transition. Mixed producers, stale/reordered results, saturation, deactivation and replay order have deterministic tests.
2–3. `merge_case_expansion_clusters` falls back to original-source shaping for malformed/unmappable ranges; the public `TextTransform` enum stays compatible while `TextTransformComponents` composes supported operations. Regressions cover ligature and malformed ranges and lowercase/full-size-kana.
4–6. Transform budget exhaustion is deterministic identity with a bounded diagnostic; final-sigma context crosses adjacent inline text resources with documented reset boundaries; collapsed-gap adjacency uses numeric `f32` equality with signed-zero and one-ULP tests.
7. The pointer-focus shutdown race is fixed by a test-only FIFO dispatch-result barrier. All recorded post-fix focused/full-suite executions passed; append every new actual rerun to the [archived ledger](NEXT_AGENT_PLAN.archive.md#focus-test-rerun-continuation--2026-11-05-explicit-soft-hyphen-batch).
8–9. Superseded handovers are archived. Focus/input ownership and tests live in production `owner_focus.rs`, not the large demo example.
10. The current-source macOS preview now has source-bound CUA evidence for pointer checkbox activation, keyboard radio navigation, text and textarea input, and AX element-click actions. Physical-device input, VoiceOver, outbound clipboard, IME and Windows/Linux remain unverified; see [native accessibility evidence](../evidence/native-accessibility.md).

## Current batch and verification

- `890d40a8` adds inherited CSS Text `hyphens:none|manual` for explicit U+00AD breaks. `manual` measures and emits U+2010 only at a selected supported LTR break; source ranges and copy text retain U+00AD. `none` suppresses that break. `auto`, dictionary hyphenation, RTL placement, emergency-wrap glyphs and control-value layout remain unsupported. See [implementation evidence](../evidence/css-hyphens.md).
- Full local gate attempt 1 passed workspace checking, unit/doc tests and examples, including `interactive_demo` 304/304 and `native_render` 2/2, then failed strict Clippy on two new helper arity lints and a test-only dead helper. The helpers were narrowly annotated; focused `acro-layout` all-target Clippy passed. Full local gate attempt 2 exited 0 with strict workspace Clippy. Both suites include a passing pointer-focus test; their details are appended to the archive ledger.
- Current passing counts include `acro-style` 406, `acro-layout` 320, `acro-text` 87, `interactive_demo` 304 and `native_render` 2. `cargo +1.95.0 fmt --all --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed. No render-smoke/native-render-smoke run was made for this text-only slice.
- The actual 2026-11-05 synthetic line-planner benchmark reported baseline/manual medians of 189.429/176.312 µs at 4 KiB and 4,791.271/3,937.979 µs at 64 KiB, with matching line counts. This is one synthetic characterization run, not evidence of product performance improvement or render latency.
- `scripts/package-preview-macos.sh` rebuilt and validated the bundle from `890d40a8`. CUA confirmed a native coordinate checkbox click, ArrowRight radio movement, keyboard text entry, multiline textarea entry and AX-index click activation. The text field exposes no AX value/selection; CUA SetValue and the radio Pick secondary action produced no state change, while AX-index click worked. Physical input/VoiceOver and the other platform or device paths listed above remain open.

## Remaining limits and next bounded target

The `hyphens` behavior is an explicit, LTR-only CSS Text subset; it is not full hyphenation support. The broader renderer, browser shell, JavaScript/WebIDL integration, accessibility and platform gaps remain. Do not claim CSS 3.0, ES2026 or production-browser readiness from these tests.

Next target: audit and implement a bounded inherited `text-justify:none` path for the existing word-separator justification. Preserve the current default and supported inter-word output, and prove that disabling opportunities leaves unexpandable lines aligned per `text-align-last` without changing source, hit, selection or copy geometry. Cover cascade/inheritance, inline overrides, final/forced lines and mixed-node whitespace before enabling the behavior. Keep `inter-character`, `distribute` and language-specific justification out of scope unless their opportunity ownership and shaping costs can be bounded. The current CSS Text Level 3 Candidate Recommendation Draft lists `text-justify` as at-risk; verify the normative text and status before implementation. See [CSS Text Level 3 §6.4](https://www.w3.org/TR/css-text-3/#text-justify-property). Benchmark the changed planner/layout path before making performance claims.

Preserve bounded queues, Unicode context, rendered resources and layout scratch; keep output deterministic, retain source ranges/copy order, and preserve existing public APIs. Commit one coherent concern at a time and require GPT-6 Luna High review of each exact SHA before the next commit. Before stopping, update and commit this handover. Preserve CI/PR constraints and keep the overall readiness goal active.
