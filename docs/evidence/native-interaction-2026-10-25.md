# Acrolium Preview native interaction record

Date: 2026-10-25

## Run

- Source head: `7bef6d3` on `codex/product-readiness-css-js-2026-10-23`.
- Built with `./scripts/package-preview-macos.sh`; launched the packaged `AcroliumPreview.app` binary with `--verify-interactions` and raised its window before input.
- Host: macOS 14.7.1, `MacBookPro18,3`, Apple M1 Pro.
- Window: 800×600 logical points, scale factor 2.0. Interaction trace reported corresponding physical and logical pointer coordinates.

## Observed actions

| Action | Visible result and trace state |
| --- | --- |
| Click the Index link to `details.html`, then click toolbar Back | Route changed to `details.html`, then returned to `index.html`; the link trace reported activation. |
| Scroll down | Document moved to `scroll_y=93.576965`. A scroll-only trace retained scene generation 26 and rebuild count 26. |
| Drag across page text | Selection highlight appeared; the interaction trace reported a text selection change and changed offsets. |
| Click the local fixture image | The trace reported an image hit and selection change; the image selection outline appeared and overlay revision advanced. |
| Click the trusted JavaScript fixture | Page text reported one execution. The fixture is local and does not load network resources. |
| Click the checkbox and press Space | The checkbox appeared checked after both actions. |
| Click the second radio caption | The second option appeared selected and the first unselected. |
| Click the text-input label | The input received visible focus. |

CUA `typeText`, `pressKey("x")` and paste left the focused input unchanged; the verification counter remained `text:0`. No platform text-commit event reached the app through those CUA actions, so this run does not establish native text-entry or IME behavior. The full streaming console output and screenshots were not retained; this is a condensed record of directly observed actions, not a raw trace artifact or a physical-hardware test. The verification terminal session was interrupted after observation, while CUA still showed an Acrolium window; this record makes no app-termination claim.

## Replay limits

Repeat on the packaged preview with `--verify-interactions`, raise the native window, and perform the action sequence above. Compare the visible route/control/selection state and the verification trace's route, scroll, scene generation, text/image selection and overlay fields. Do not treat synthetic CUA input as proof of physical touchpad, IME, system clipboard, blur/refocus or display-scale behavior.

## 2026-10-27 packaged-preview launch attempt

- Source head: `8e3213a84b8d00f3a5edf075114ad43f1c30305e` on `codex/product-readiness-css-js-2026-10-23`.
- `./scripts/package-preview-macos.sh` completed successfully, including bundle validation and ad-hoc signing. `/usr/bin/open -n target/AcroliumPreview.app --args --verify-interactions` returned success, and CUA inventory reported `Acrolium Preview` running with bundle identifier `dev.acrolium.preview`.
- CUA binding timed out after 45 seconds by bundle identifier and again after 45 seconds by the absolute `.app` path. No screenshot, accessibility tree, or native input action was obtained. This confirms package and launch only; interaction acceptance remains unverified.
- The app launch was explicitly authorized by the user. No alternate UI-driving path was used after the CUA bridge failed.

## 2026-10-30 packaged-preview interaction attempt

- The user confirmed that the Mac was unlocked and authorized application runs. `./scripts/package-preview-macos.sh` completed successfully, including bundle validation and ad-hoc signing.
- `/usr/bin/open -n target/AcroliumPreview.app --args --verify-interactions` returned `kLSServerCommunicationErr` (-10822). CUA inventory subsequently listed `Acrolium Preview` as running, but `cua.getApp("dev.acrolium.preview")` timed out after 30 seconds and again after 90 seconds.
- No window accessibility tree, screenshot, pointer action, keyboard action, or verification trace was obtained. This attempt does not establish native interaction or appearance. The existing deterministic `interactive_demo` tests remain model/event-path evidence only.
- No alternate UI-driving path was used after the CUA bridge timed out.

## 2026-11-02 packaged-preview diagnostic attempt

- Source head: `56387f38eaee787e7b6a2513fea7787975ba3171` on `codex/product-readiness-css-js-2026-10-23`. `package-preview-macos.sh` built, plist-validated and ad-hoc signed `target/AcroliumPreview.app`.
- Sandboxed LaunchServices returned `kLSServerCommunicationErr` (-10822). The authorized elevated launch `/usr/bin/open -n target/AcroliumPreview.app --args --verify-interactions` returned success. Process inspection confirmed a branch-built process with `--verify-interactions`.
- CUA attachment by bundle ID and by package path returned a window titled `Acrolium Interactive Demo — Acrolium interactive demo`, not the diagnostic title `Acrolium Interaction Verification — Acrolium interactive demo`. The attachment therefore did not establish that CUA controlled the newly launched diagnostic process. In that visible older window, clicking the local details link and toolbar Back worked; clicking the text input showed focus. CUA `typeText`, a printable key and paste did not change its value. An earlier handover records a paste changing the value, so the different outcomes remain unresolved and do not prove a browser defect.
- The elevated `native-render-smoke.sh` run separately passed ten visual baselines, the zoom overlay and block-scroll probe, with tracked evidence unchanged. It does not verify the preview's native text-entry path. No physical keyboard, clipboard or IME acceptance is claimed.
- At this point the diagnostic window was still unbound; the isolated follow-up below resolves that identification issue.

## 2026-11-02 isolated diagnostic follow-up

- The branch-built preview was launched directly from `/private/tmp/AcroliumPreviewDiagnostic.app/Contents/MacOS/AcroliumPreview` with `--verify-interactions`. The temporary diagnostic copy used bundle identifier `dev.acrolium.codex.diagnostic`, which let CUA attach to the exact window titled `Acrolium Interaction Verification — Acrolium interactive demo`. The older same-bundle preview was left open and untouched.
- Clicking the fixture text input showed focus. CUA `typeText("Keyboard probe")` left the value unchanged and did not increment the `TextInput` counter. `verifiedPreview.paste("Committed probe")` inserted committed text at the caret, changed the field and fixture status, and emitted `paste-text` followed by `text:1` in the current-tree diagnostic output.
- The successful paste resolves the prior ambiguity: the branch-built trusted fixture accepts the CUA paste path when the diagnostic window is selected. The `typeText` result only shows that this automation call did not produce a platform text-commit event; it does not establish a source defect. The run does not verify physical keyboard, system clipboard or IME behavior.
- The temporary diagnostic process was stopped after capturing the result. No product source changed for this check. Broader native input acceptance remains open.

## 2026-11-02 unlocked retry after relative word-spacing

- Source head: `ca264f932f52086cc9c1a4367db8fb5b74feab24` on `codex/product-readiness-css-js-2026-10-23`. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` rebuilt and validated the current branch package, including ad-hoc signing.
- A temporary package copy at `/private/tmp/AcroliumPreviewDiagnostic.app` received the unique bundle identifier `dev.acrolium.codex.diagnostic` and was ad-hoc signed. LaunchServices started it with `--verify-interactions` and CUA inventory reported it running. CUA attachment by bundle ID timed out after 30 seconds and again after 60 seconds; display-name lookup returned `Invalid app`.
- The exact temporary app binary was then launched directly with `--verify-interactions`. Its terminal output reported the initial `index.html` scene, focus/resize state and logical diagnostic targets. CUA inventory continued to show the app running, but attachment by bundle ID timed out after 30 seconds. No screenshot, accessibility tree or pointer/keyboard input was obtained.
- The direct diagnostic process was stopped with Ctrl+C and the separate LaunchServices process was stopped after the attachment failure. No product source changed. Successful build/startup and printed targets do not establish a visible window, native interaction, physical text input, clipboard or IME behavior.

## 2026-11-02 unlocked retry after synthetic Event dispatch

- Source head: `29fa67d9fa3bccf3727afaa4f1b20efe0a2af081` on `codex/product-readiness-css-js-2026-10-23`. `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` rebuilt, validated and ad-hoc signed `target/AcroliumPreview.app`.
- `/usr/bin/open -n target/AcroliumPreview.app --args --verify-interactions` returned success. CUA app inventory listed `Acrolium Preview` (`dev.acrolium.preview`) as running.
- CUA attachment by bundle identifier timed out twice after 30 seconds, including after the user confirmed the Mac was unlocked. A System Events accessibility query returned `-10822`.
- No window accessibility tree, screenshot, pointer action, keyboard action or verification trace was obtained. This package and launch check does not establish native interaction or appearance. The wrapper and browser-task tests remain deterministic model/event-path evidence only.
