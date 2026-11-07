# Native macOS accessibility bridge

Date: 2026-11-05

## Contract

The macOS platform adapter maps the bounded `acro_interaction::accessibility_snapshot` into a flat AccessKit `RootWebArea` tree. It exposes snapshot links and supported form controls with their computed names, supported disabled/checked state, focused item, and clipped viewport bounds. The tree inherits the snapshot's 2,048-item and name-storage limits and caps simultaneously retained native node IDs at 65,536. It retains IDs only for nodes in the current snapshot, preserves IDs while a node remains present, and assigns a fresh monotonically increasing ID if an absent node later returns; IDs are not reused across document generations or snapshot changes.

The adapter creates its AccessKit Winit adapter while the native window is hidden and before showing it. It processes Winit events before normal window handling, accepts actions only for the root tree and currently mapped nodes, advertises Focus and Click only when the current handler supports them, and refreshes the tree before resolving an incoming action. The interactive demo routes those actions through its current focus and page-task checks.

Bounds come from retained link and box hit regions, apply the bounded clip-context chain, then follow the page scroll, zoom, viewport and native backing scale. The accessibility revision includes these inputs so the native tree receives updated locations after resize, scroll, zoom, focus, or document changes.

## Verification

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --lib native_accessibility::tests -- --nocapture`: final run passed 5/5, including a 65,536-entry stale-ID saturation regression. Earlier attempts exposed and corrected a test assertion type mismatch and missing test import.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --example interactive_demo accessibility_bounds_follow_viewport_transform_and_backing_scale -- --nocapture`: after replacing a fixture button absent from hit testing with a rendered link, the test passed 4/4 focused reruns; the first fixture attempt failed before that correction.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --example interactive_demo pointer_focus_waits_for_transition_result_before_replaying_input -- --nocapture`: passed in 3 explicit focused reruns. It also passed within each full local-gate test run.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --example interactive_demo --no-run`: passed after each final code edit.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh`: first attempt reached strict Clippy but failed on a test-only `unnecessary_get_then_check` lint; after correction, the rerun exited 0. The successful run included 304/304 `interactive_demo` tests, 2/2 `native_render` tests, workspace checks/tests/doctests and strict Clippy. It ran before the ID-pruning correction.
- After the ID-pruning correction, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo clippy --locked -p acro-platform-macos --all-targets -- -D warnings` exited 0.
- `cargo fmt --all -- --check`, `git diff --check`, and the local no-hosted-CI guard passed on the committed source tree.
- For bounded text-value replacement, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --lib native_set_value_action_submits_ordered_value_chunks_to_the_page_queue -- --nocapture` passed 1/1. The test dispatches an AccessKit SetValue request through `NativeApplication`'s current-tree and payload checks into a handler backed by the production `BrowserTaskQueue`, then checks target, commit ID, chunk sequence and reconstructed value. It does not run the interactive demo's `PageWorker`; the source-bound CUA observation below verifies that application path.
- On the same source tree, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-platform-macos --all-targets` exited 0 with 71 library tests, 304 `interactive_demo` tests and 2 `native_render` tests passed; one live HTTPS test was ignored.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0, including workspace checks, tests, doctests, examples, strict Clippy and the no-hosted-CI guard. The pointer-focus replay test passed in this suite. No accessibility-specific performance benchmark was run.

## Scope and limits

This is a flat macOS tree for the snapshot's current role subset, not full native accessibility support. It exposes bounded values and editable `SetValue` actions for supported writable text inputs and textareas, in addition to Focus and Click. It does not create hierarchical relationships or listbox option children, expose text selection ranges, provide complete ARIA state mapping, or implement complete Accessible Name computation. Cross-platform adapters are not implemented.

## Historical CUA observations — previous source revisions

On 2026-11-05, CUA visually inspected the running Acrolium Preview bundle built from source head 0d70ead7a82b06da39df4cb4a17440d6de970e45. Its AX tree exposed only the host window and menu, not document controls. Simulated Shift+Tab focused the text input; direct typeText did not change it; paste inserted “UI probe”; then Tab and Return reset it to “Acrolium input”. A pointer click returned -10005 noWindowsAvailable. These observations establish limited UI automation behavior only. Physical pointer/keyboard, VoiceOver, document-level native accessibility navigation/actions, outbound clipboard copy, IME, and Windows/Linux runtime behavior remain unverified. No native accessibility performance benchmark was run and no performance claim is made.

A later CUA pass in this work session reused that running bundle; it was not rebuilt from current HEAD `1ae473e99e9d5c942093adc3fc47293102f2dbaf`. The page remained visually available. Simulated Tab moved the visible focus outline from the text input to the Reset button and then into page links; the fixture focus-event count advanced from 49 to 57. Return on a focused local link changed the address to `fixture://local/index.html#top` and the fixture reported `Trusted fixture received click 9.` A further coordinate click at `[18, 520]` again failed with `-10005 noWindowsAvailable`, and the system AX tree still exposed only the host window and menu. The source adapter does process `InitialTreeRequested` and calls `sync_accessibility_tree`, but the current CUA surface does not expose the resulting document tree. These results verify simulated keyboard routing on the previously packaged preview only; they do not verify this commit's runtime, physical input, or native document accessibility.

The AccessKit Winit adapter must be initialized before the window becomes visible; see the [versioned adapter documentation](https://docs.rs/accesskit_winit/0.34.1/accesskit_winit/struct.Adapter.html). The platform-specific bounds conversion follows the [AccessKit macOS adapter implementation](https://docs.rs/accesskit_macos/0.27.2/accesskit_macos/).

## Source-bound CUA recheck

On 2026-11-05, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0. It built and validated `target/AcroliumPreview.app` from the current worktree; the source code revision was `14e2e83ff8555aa508ce0a2934a73b99a7b03947` (the parent of docs-only HEAD `deed428479adaa5e0f1126dd87e77475e4400f6b`). CUA opened that bundle and returned an AX tree containing a `RootWebArea`, links, a checkbox, two radio buttons, text fields, a button, and a list.

Simulated pointer input activated the Reset button and checkbox. `typeText` changed the focused text field and its fixture output; Tab followed by Return activated Reset and restored the initial value. Space toggled the checkbox, Tab plus Right moved selection from the first radio to the second, and clicking the first radio through its AX node selected it. These checks confirm current-source UI routing through CUA; they do not establish physical-device acceptance.

The CUA `setValue` action failed because the text field is not exposed as settable. The AX tree exposes the text field role, name and focus state, but the current adapter does not expose text values, selection ranges, or SetValue actions. VoiceOver itself, physical pointer/keyboard, outbound clipboard copy, IME, and Windows/Linux runtime acceptance remain unverified. No performance benchmark was run and no performance claim is made.

## Historical source-bound CUA recheck — explicit soft-hyphen source

On 2026-11-05, `scripts/package-preview-macos.sh` exited 0 after building source commit `890d40a8d316078ec1134d8e14db0761b58e8ea4`; the script validated the app bundle and byte-compared its executable with the Cargo example binary. CUA opened the rebuilt `Acrolium Preview` and exposed a `RootWebArea`, links, checkbox, radio buttons, text field, multiline textarea, button, list and popup button.

At the displayed scale, coordinate click `[18,495]` changed the checkbox from off to on. ArrowRight from the first focused radio selected the second radio. Keyboard text entry replaced the text input with “Acrolium native input” and the fixture displayed the corresponding live input status. Multiline entry displayed “Native textarea row” and “second row” on separate lines. AX-index clicks activated checkbox and radio controls; AX SetValue and the radio `Pick` secondary action did not change their state in this run.

These are source-bound simulated UI observations on the pre-SetValue source. They verify the available CUA pointer, keyboard and AX element-click paths, not physical-device behavior or VoiceOver. Text values and selection ranges were absent from that AX snapshot; outbound clipboard copy, IME, and Windows/Linux runtime acceptance were unverified. No interaction-performance benchmark was run.

## Source-bound CUA recheck: bounded text value replacement

On 2026-11-05, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 and validated the preview built from tracked source matching commit `347998124dabea7a57f22c2e3dddf2aa91899104`. The AX tree exposed a `RootWebArea`, links, checkbox, radios, text input, textarea, button, list, and popup button. CUA `setValue` on the text input and textarea updated their AX values and the displayed text. A coordinate click toggled the checkbox, and `Tab` followed by `Right` moved radio selection from the first radio to the second.

These are simulated pointer, keyboard, and accessibility actions on the packaged macOS app. They verify the available integrated CUA path, not physical-device behavior, VoiceOver, or broader system AX navigation. Text-value storage is bounded to 256 KiB per snapshot and 8 KiB per item; each replacement is capped at 8,000 UTF-8 bytes. Native payload validation, queue bounds, ordered chunk assembly, editability checks, and input-event semantics have separate deterministic Rust tests. No single Rust test exercises the complete native-action → demo-handler → worker-queue route; the CUA run observed that integrated route.

Physical pointer/keyboard, VoiceOver announcements/navigation, outbound clipboard copy, IME/composition, and Windows/Linux runtime acceptance remain unverified. No accessibility snapshot or value-replacement performance benchmark was run, and no performance claim is made.

## Current-source CUA acceptance

On 2026-11-06, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 build --locked -p acro-platform-macos --example interactive_demo` exited 0 for source commit `7af042d7e52a0e4cbbe470b36e3a59ad4f45d525`. The unsigned example binary SHA-256 was `0972911c014a810eee9aded726171d91fd1a913e660b459636a3d565e5fc947b`. It was packaged at `/private/tmp/AcroliumPreviewReadiness-20261105-corrected.app` with bundle ID `dev.acrolium.preview.readiness.corrected`, signed ad hoc, and passed `codesign --verify --deep --strict` and `plutil -lint`. The signed bundle executable SHA-256 was `7eec45a42ce4d387ce4f857a17afb7af1371d54388a331e35a3432585521d264`.

The CUA accessibility tree exposed the document, checkbox, radio buttons, editable text input and textarea. Pointer clicks toggled the checkbox off→on→off; Right/Left moved radio selection to the second option and restored the first. Native AX `SetValue` changed the text input to “Accessibility probe”; End plus keyboard text entry appended “ keyboard”; `SetValue` restored “Acrolium input”. A pointer drag visibly selected a substring in the corrected one-span `<span>日本語の文字間隔を確認</span>` sample. At 100% page zoom, the screenshot showed characters distributed across the sample's 240 CSS-pixel width. The captured app window was 1600×1256 pixels. The screenshot was inspected in-session but was not saved in the repository.

These are synthesized CUA actions through the current-source macOS preview. They verify the available pointer, keyboard, native accessibility value-editing, and CJK selection/rendering paths. Physical-device pointer/keyboard, VoiceOver, outbound clipboard copy, IME/composition, and Windows/Linux remain unverified. No accessibility or CJK performance benchmark was run, and no performance claim is made.

## Running-preview CUA acceptance — 2026-11-05

The running `Acrolium Preview` window exposed the document `RootWebArea`, checkbox, radio buttons, editable text input and textarea through the CUA accessibility tree. The bundle was built from tracked source `347998124dabea7a57f22c2e3dddf2aa91899104`; current source `da9948b986c71f9478c8b4899cdf68780556349b` adds only the native queue regression test and documentation, so the runtime code is unchanged.

- A coordinate click at `[18, 520]` toggled the checkbox from on to off; a second click restored it.
- `Tab` focused the selected second radio; `Left` selected the first and `Right` restored the second.
- Native AX `SetValue` changed the text field to “Native AX verification”. `End` plus keyboard text entry appended `!`. A final `SetValue` restored the original “AX replacement value”. The final full tree confirmed the checkbox, selected radio, input value and textarea contents were restored.

This verifies simulated native pointer, keyboard, and accessibility actions through this packaged macOS preview. It does not establish physical-device input or VoiceOver behavior. Outbound clipboard, IME/composition, and Windows/Linux acceptance remain unavailable or unverified. No performance benchmark was run and no performance claim is made.

## Current CUA recheck — 2026-11-05

The current desktop inventory listed `Acrolium Preview` as running. Looking it up by display name failed; binding by bundle ID `dev.acrolium.preview` succeeded and exposed the document `RootWebArea`, checkbox, radio buttons, editable text input and textarea. This recheck used the already-running packaged preview; it did not rebuild the app. Existing packaging evidence identifies that bundle as source commit `347998124dabea7a57f22c2e3dddf2aa91899104`. Commits after that source commit changed tests or documentation only; the current uncommitted `text-justify` work was not in the bundle.

- Coordinate click `[18, 520]` changed the checkbox from on to off; a second click restored it.
- Clicking the first radio and pressing `Right` restored the original second-radio selection.
- AX `SetValue` changed the text input to “Native AX value”; `End` plus keyboard typing appended “ keyboard”. The value was restored to “AX replacement value”.
- AX `SetValue` changed the textarea to two probe lines. The original “AX first row” and “AX second row” values were restored. The final full accessibility tree confirmed the original checkbox, selected radio, text input and textarea values.

These are simulated CUA pointer, keyboard and accessibility actions, not physical-device or VoiceOver acceptance. The tree is flat and does not establish complete ARIA mapping, accessible-name computation, hierarchy or text selection. Physical pointer/keyboard, VoiceOver, outbound clipboard, IME/composition, and Windows/Linux acceptance remain unverified. No accessibility performance benchmark was run, and no performance claim is made.

## Current-source preview attach attempt — 2026-11-06

`RUSTUP_TOOLCHAIN=1.95.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 at source commit `f63e04f18666c9333e1af05060d3c0eb686dc9db`. The script validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; the packaged executable SHA-256 was `2732d035a6d77d4bcf9ded3c9245bace81b5bc1b9e641bd02982c015c8ce9b68`.

The CUA inventory reported `Acrolium Preview` running after launch, but it could not bind to the window: lookup by bundle path timed out after 30 seconds, lookup by bundle ID timed out after 60 seconds, and display-name lookup returned `Invalid app: Acrolium Preview`. No accessibility tree or interaction result was obtained for this build. Current-source native pointer, keyboard, and accessibility behavior therefore remains unverified. Earlier successful CUA results in this document are tied to their recorded older source revisions.

The CUA inventory again listed `Acrolium Preview` as running during a follow-up on 2026-11-06. `cua.getApp("dev.acrolium.preview")` timed out after 30 seconds and reset the CUA session. No window, accessibility tree, or interaction was obtained. This retry does not change the current-source acceptance status.

## Latest-source CUA attach attempt — 2026-11-06

`RUSTUP_TOOLCHAIN=1.95.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 at reviewed source commit `87d1039ad484b8f697cae8e2379d4ffadfb6d95f`. It validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; the packaged executable SHA-256 was `7fa6f35f2bfd2f7c8574d0f1fe8667bcb7d393318641032a4da89d1537a8aa92`.

The CUA inventory listed `Acrolium Preview` as running. `getApp` by bundle path timed out after 60 seconds and reset the CUA session. After reinitializing CUA, the inventory still listed the app as running, but `getApp` by bundle ID also timed out after 60 seconds and reset the session. No current-source window, accessibility tree, or interaction result was obtained. Current-source native pointer, keyboard, and accessibility acceptance therefore remains unavailable through this CUA bridge. Physical-device input, VoiceOver, outbound clipboard, IME/composition, Windows/Linux behavior, and accessibility performance also remain unverified; no performance claim is made.

## Current-source preview attach attempt: bounded Turkic lowercase (2026-11-06)

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 from source commit `8a6f8bb1038d3bca838dd03681ea5feb7d09fa0d`. The script rebuilt and validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; its executable SHA-256 was `97d4629a07ed6b2867cc91f4bd22e9ceb012fd934fcd6e118f3f6c21e0a8d14e`.

The CUA inventory listed `Acrolium Preview` as running. `getApp("dev.acrolium.preview")` timed out after 60 seconds and reset the session. After reinitializing CUA, `getApp("/Users/cyfung/Documents/GitHub/acolium-dev/target/AcroliumPreview.app")` also timed out after 60 seconds and reset the session. The documented `cua.computer.launch_app` helper returned `is not a function`. No window, accessibility tree, screenshot, or interaction was obtained for this source. Native pointer, keyboard, and accessibility acceptance therefore remains unverified; physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux, and accessibility performance also remain unverified. No performance claim is made.

On a later reattach attempt, `cua.getState()` still listed the same bundle as running, but `cua.getApp("dev.acrolium.preview")` timed out again after 60 seconds and reset the CUA kernel. The executable still on disk has the same SHA-256 above, so this retry tested the existing 8a bundle, not the uncommitted deferred-input extraction. No native GUI acceptance for that extraction was attempted or claimed.

## Preview attach retry 2026-11-06

At source HEAD `bb842a979b66ae98dab54b67c9024ceec8204aa8`, `cua.getState()` listed `Acrolium Preview` (`dev.acrolium.preview`) as running. `cua.getApp("dev.acrolium.preview")` timed out after 60 seconds and reset the CUA session. No current-source window, accessibility tree, screenshot, or interaction was obtained. Native pointer, keyboard, accessibility, clipboard, and IME acceptance for this source remain unavailable through this bridge; physical-device and VoiceOver acceptance are also unverified. This retry did not build or identify the running bundle's source revision. No performance benchmark was run and no performance claim is made.

## Latest-source CUA attach attempt: live-input transform work (2026-11-06)

The worktree was based on `f631af3a38ac2f6f451fc062c1e905f68ee48782` with the live-input transform changes uncommitted. The CUA inventory listed `Acrolium Preview` (`dev.acrolium.preview`) as running. `cua.getApp("dev.acrolium.preview")` timed out after 90 seconds and reset the CUA session; after reinitialization, `cua.getApp("Acrolium Preview")` returned `Invalid app: Acrolium Preview`.

No preview package was rebuilt for this source state. The executable on disk had SHA-256 `97d4629a07ed6b2867cc91f4bd22e9ceb012fd934fcd6e118f3f6c21e0a8d14e`, matching the existing artifact recorded under [the earlier Turkic-lowercase source attempt](#current-source-preview-attach-attempt-bounded-turkic-lowercase-2026-11-06), so it does not establish the live-input changes. No current-tree window, screenshot, accessibility tree, pointer, or keyboard result was obtained. Native acceptance for this source remains unavailable through CUA; VoiceOver, physical-device input, clipboard, IME/composition, and Windows/Linux acceptance also remain unverified. No performance benchmark was run and no performance claim is made.

## Current branch CUA attach attempt — 2026-11-06

At branch HEAD `a5603168b57afe56b3384a0b79071255a6702abf`, the CUA inventory listed `Acrolium Preview` (`dev.acrolium.preview`) as running. No preview bundle was rebuilt for this branch head. `cua.getApp("dev.acrolium.preview")` timed out after 120 seconds and reset the CUA session. No window, screenshot, accessibility tree, or pointer/keyboard interaction was obtained; the running app could not be bound to this source revision. Native acceptance for the current branch therefore remains unverified. Physical-device input, VoiceOver, outbound clipboard, IME/composition, and Windows/Linux acceptance also remain unverified. No benchmark was run and no performance claim is made.

## Current-source CUA attach attempt — 2026-11-06 radio normalization

`./scripts/package-preview-macos.sh` exited 0 at source commit `6bada51c0b8b9f18e3455faeb058d57f275c774c`. It validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; the packaged executable SHA-256 was `4aa8490ecf9c02864091da0c43e24cca4797ee78dd5588cad8eed23942f8f477`.

`cua.getState()` listed `Acrolium Preview` as running. `cua.getApp("dev.acrolium.preview")` timed out after 120 seconds and reset the CUA session. No source-bound window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. Current-source native acceptance therefore remains unavailable through this CUA bridge. Physical-device input, VoiceOver, outbound clipboard, IME/composition, and Windows/Linux acceptance also remain unverified. No performance benchmark was run and no performance claim is made.

## Current-source CUA attach attempt — 2026-11-06 normal word-break preflight

`./scripts/package-preview-macos.sh` exited 0 at source commit `c0a28a574575b0227ca87080efd82f000f36bbf9`. It validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; the packaged executable SHA-256 was `6d2c9ab2aa0ae9b9dbf46c32dddef1b332ed5cb34af955e1c406d99d14a5aa68`.

`cua.getState()` listed `Acrolium Preview` as running. `cua.getApp("dev.acrolium.preview")` timed out after 60 seconds and reset the CUA session. No source-bound window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. Current-source native pointer, keyboard, and accessibility acceptance remains unavailable through this CUA bridge. Physical-device input, VoiceOver, outbound clipboard, IME/composition, and Windows/Linux acceptance remain unverified. No performance claim is made.

## Current-source CUA attach attempt — 2026-11-07 1 KiB normal-wrap boundary correction

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 at committed source `f6cfd988bd2c163e439152ad3765ed9ab3e19ddc`. The script validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; the packaged executable SHA-256 was `45efbdbe6d424af8b80bf4b6fb7ec7b9986c07e3f8cf53232f8b983eb01ec784`.

`cua.getState()` listed `Acrolium Preview` (`dev.acrolium.preview`) as running after packaging. `cua.getApp("dev.acrolium.preview")` timed out after 65 seconds and reset the CUA kernel. After reinitialization, the inventory again listed the app as running. `cua.computer.launch_app` was unavailable (`is not a function`). No source-bound app object, window, screenshot, accessibility tree, pointer action, or keyboard action was obtained. Current-source native pointer, keyboard, and accessibility acceptance remains unavailable through this bridge. Physical-device input, VoiceOver, clipboard, IME/composition, and Windows/Linux acceptance remain unverified; no accessibility performance benchmark or performance claim is made.

## Superseded-source CUA attach attempt — 2026-11-07 1 KiB preflight

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 from commit `e5b009018ecfb833ad733fc6e2f908738d4276b5` and validated the preview bundle. The executable SHA-256 was `90fa6735b5d91a97fa668031e14afcd4db07caa93c323da36185ed68b60e75d2`.

`cua.getState()` listed the preview as running. `cua.getApp("dev.acrolium.preview")` timed out after 60 seconds and reset the CUA session. After reinitialization, display-name lookup returned `Invalid app: Acrolium Preview`. No current-source window, screenshot, accessibility tree, or interaction was obtained. This attempt predates the f6cfd988 boundary-cap correction and is not evidence for that source.

## Current-source CUA attach attempt — 2026-11-07 2 KiB normal-wrap context

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 at source commit `e1d8d731e746b80b813a485cf5f10c169164faaf`. It validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; the packaged executable SHA-256 was `a68108be0e3685bb94bb910f1f064f853e3e7f54ce6a788ce06a227f2d8ce2a9`.

`cua.getState()` listed `Acrolium Preview` (`dev.acrolium.preview`) as running. `cua.getApp("dev.acrolium.preview")` timed out after 65 seconds and reset the CUA kernel. The inventory's running-app entry did not provide a source-bound window. No screenshot, accessibility tree, pointer action, or keyboard action was obtained. Current-source native pointer, keyboard, and accessibility acceptance therefore remains unavailable through this bridge. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux, and accessibility performance remain unverified; no native performance claim is made.

## Current-source CUA attach attempt — 2026-11-07 ASCII normal-wrap continuation

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` exited 0 at source commit `f3e9fb8194f0c540b92488b310e783ad5a02dad3`. It validated `target/AcroliumPreview.app` with bundle ID `dev.acrolium.preview`; executable SHA-256 was `0a2f58e8acda2b158197f26da2757ffae52c5c7247523d78f27be6188b15e8b5`.

`cua.getState()` listed `Acrolium Preview` as running. Attachment by bundle ID and by direct package path each timed out after 70 seconds and reset the CUA kernel. No source-bound window, screenshot, accessibility tree, pointer action or keyboard action was obtained. Current-source native acceptance remains unavailable through this bridge. Physical-device input, VoiceOver, clipboard, IME/composition, Windows/Linux and accessibility performance remain unverified; no native performance benchmark or claim is made.
