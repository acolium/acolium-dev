# Interactive fixture demo and input-cost evidence

## Persistent local demo

Run the opt-in macOS example with:

```sh
CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo
```

The window remains open until the user closes it. Its two HTML pages and one image are compiled-in fixtures. A fixed 48-logical-pixel navigation strip displays Back, Forward and Reload controls plus an editable address field for the allowlisted local routes. Address entry accepts at most 256 UTF-8 bytes, supports grapheme-safe deletion and selection movement, and submits only through the two-route fixture resolver. Unsupported addresses leave route/history unchanged and display a bounded status message. Address text is a separate viewport overlay, so editing it updates the chrome geometry without rebuilding the page scene. The full strip consumes pointer events; page input and document rendering begin below it, and maximum scroll uses the reduced content viewport without changing measured document height. Toolbar controls precede page links in Tab order, disabled history actions are skipped, focus clears at sequence ends, Enter submits the address or activates a page control on key-down and Space activates buttons on key-up. The window title tracks the current fixture page. The strip stays fixed while the page scrolls. Eligible same-page Index link activations and primary clicks on non-link scene targets reach one fixed trusted-fixture click listener on the fixture body. The listener records generic clicks in the status text; the `#run-script` link also changes the status class, selecting a fixture rule that makes its text green after the full style/layout/paint rebuild. A single Index button participates in Tab/Shift+Tab order with links, receives focus after pointer activation, activates with Enter on key-down or Space on key-up, and shows the authored `:focus` background. Focused button, checkbox and text-input controls also receive a clipped blue outline in the transient selection overlay, which preserves any active text/image selection rectangles. Holding Space applies the authored `:active` background and redraws on key-down; key-up restores the focus background, redraws and queues the click. The button also uses the pointer cursor and shows an authored `:active` background during a primary press. Its trusted worker click hides it and updates the status; the resulting snapshot clears the now-invalid focus. Worker snapshots retag still-valid text caret/selection, image selection and link focus; full page replacement clears stale state. The demo does not execute parser-discovered scripts or external scripts and has no network loader, external-browser launch, file access or system URL handler. The trusted fixture worker registers click, keydown and keyup listeners on elements, bubbles them through ancestor elements, and caps active registrations at 64 per document generation. The bounded platform route submits click tasks and focused keydown/keyup tasks for visible elements on the Index fixture. Keyup includes the current Shift state and is queued before Space release activates the focused button. Native device acceptance remains subject to the evidence below. Capture-phase listeners and non-null abort signals are unsupported; once and passive options are supported.

Controls:

- Click Back, Forward or Reload in the top strip. Back/Forward are disabled when fixture history has no matching entry. Every point in the strip blocks page input.
- Click the address field or use Tab/Shift+Tab to focus it. Focus selects the current address; committed text replaces the selection. Long values stay inside the field's clipped text area, and horizontal scrolling uses full-run cursor positions at UTF-8 boundaries, including kerning before the next glyph, to keep the caret visible. Left/Right, Shift+Left/Right, Home/End, Backspace/Delete and Command+C operate on the grapheme-safe editor. Enter submits only the local fixture routes; Escape restores the current route. Unsupported entries keep the current page and show an error below the address.
- Use Tab/Shift+Tab to move through enabled toolbar controls before page links. Focus clears beyond either end; Enter submits an address or activates a control on key-down, and Space activates buttons on key-up.
- The fixture button has authored pointer-cursor and `:hover` styles; leaving clears its hover-specific background and requests a redraw to reveal the focus or default style. When pointer hover and keyboard focus overlap, the focus background stays visible.
- Move over a link to show its outline and link cursor.
- Hold the primary pointer over the trusted-fixture status text to show its `:active` background; release, pointer leave, window deactivation or full scene replacement clears the state. The demo records pointer-down against the pre-press scene, then retags pending text/image/link gestures across the same-document active restyle when their target remains available; a hidden or moved target cannot redirect the initial press to content that reflows beneath it.
- Click a local link, or focus it with Tab/Shift+Tab and activate it with Enter. Activating the `Run the trusted JavaScript fixture` link dispatches a click through the page worker to its delegated body listener, incrementing the visible count.
- Use Tab/Shift+Tab to move through links and the fixture button in document order; focus clears when moving beyond either end. Enter activates the button on key-down and Space activates on key-up. Holding Space shows the pressed background until release, then restores the focus background while activating the button. The button also shows a pointer cursor when hovered and a pressed background while the primary pointer is held.
- Click an unlinked text element to place its caret and dispatch a trusted-fixture click; the resulting worker snapshot preserves the caret only while its text node data is unchanged. Clicking an unlinked image dispatches the click and preserves that image's selection through the snapshot.
- Click the fixture text input to focus it and place its caret at the nearest supported shaped-cluster or grapheme stop. Shift+Left/Right extends a visible grapheme-safe range; Left/Right collapses it toward the corresponding edge. Backspace/Delete remove a selected range, and committed text replaces it. Keydown listeners run before defaults. Each complete edit emits cancelable bubbling composed `beforeinput` with its data and input type; `preventDefault()` suppresses the edit. Changed edits emit one typed bubbling composed `input` after mutation, while caret/selection movement emits neither edit event. Fixture scripts can read and update `selectionStart` and `selectionEnd` and call `setSelectionRange()` for supported text-state inputs. Offsets use unsigned-long conversion, clamp to the sanitized value and snap backward to a preceding grapheme boundary; unsupported input types return `null` for reads and reject writes. `selectionDirection` reports `none`, `forward` or `backward`; changed text-input ranges and directions enqueue a bubbling, non-cancelable, non-composed `select` task after the triggering task’s microtask checkpoint. This trusted-fixture event path has fixed-capacity queues with observable overflow. Physical native keyboard acceptance remains open.
- Press Command+[ to go Back through the in-memory history.
- Drag across text to select it; Command+C copies the selected text.
- Click an unlinked image to select it. A short click on the linked image follows its allowlisted fixture route, while dragging either image selects it; Command+C copies its alt text when present. This does not copy image pixels.
- Scroll to move the document transform while retaining the current scene.

## Explicit fixture label activation — 2026-10-25

The Index fixture's explicit `label[for]` captions target its checkbox, two radio inputs and text input. A supported caption click dispatches the label click and associated control click through the bounded page worker. Checkbox/radio state is pre-activated before control listeners; prevented label clicks skip the control click, while prevented or interrupted control activation restores checkedness and suppresses `input`/`change`. For a text-input label, the demo applies focus only after a matching worker result. When pending-default tracking is full, the app holds one bounded label activation and queues later input until it can submit the click with a result ID.

DOM and runner tests cover tree-order target resolution, unresolved and non-control targets, disabled targets, click ordering, cancellation and rollback. The text-input label demo test follows scene hit testing through pointer-down/pointer-up, correlated worker focus and a Unicode committed-text update observed by the input listener. In the packaged-preview CUA run, clicking the second radio caption visibly changed selection; repeated checkbox-caption attempts did not visibly change checkedness. The later diagnostic run observed pointer-down/up at the text-label hit region but did not confirm worker status updates or committed native text. Native checkbox-caption response and native text entry remain unconfirmed. This evidence does not establish physical-device input, implicit-label behavior, general HTML form conformance or accessibility semantics.

## Native committed-text adapter contract — 2026-10-25

The macOS event adapter routes a committed IME string only when the window handler allows text input. One accepted string receives one commit ID and becomes ordered UTF-8-safe chunks; a focus-rejected or oversized string emits no chunk and does not consume an ID. The deterministic adapter test exercises the maximum 8,000-byte boundary, confirms at most 64 chunks, and reconstructs the original bytes in order. This verifies the adapter mapping contract, not native keyboard/IME delivery or event-loop acceptance.

## Navigation chrome continuation — 2026-10-24

The interactive demo renders its top strip through a bounded viewport-overlay pass and draws hover, focus, pressed and disabled-control feedback through a separate bounded transient rectangle buffer. Editing address text advances only the viewport-overlay revision; the renderer rebuilds its bounded overlay vertex buffer while retaining the page vertex buffer and scene generation. CPU coverage verifies overlay revision updates, toolbar hit blocking, route/history synchronization, rejected-address containment, Tab order and disabled-control skipping, Enter/Space activation timing, secondary-button events preserving a primary toolbar press, the fixed viewport position and reduced scroll range. The interactive-demo example suite passed all 58 tests after the original toolbar and test-coordinate updates; current address-feature counts are recorded in the handover.

The native renderer smoke was extended to assert the feedback rectangle count, draw call, retained GPU buffer accounting, unchanged viewport pixels after document scroll, and reuse of the cached feedback buffer during scroll. The canonical tall-fixture captures are expected to change because they now include the visible navigation strip and its focused-control marker. Capture results and the complete local-gate outcome are recorded in the current handover; pixel capture verifies renderer output only and does not establish live pointer, keyboard or accessibility acceptance.

## Local macOS preview bundle

Build and launch the fixture preview on macOS with:

```sh
CARGO_NET_OFFLINE=true ./scripts/package-preview-macos.sh
/usr/bin/open -n "$PWD/target/AcroliumPreview.app"
```

On 2026-10-24 the packaging script built the locked `interactive_demo` target offline, passed `plutil -lint`, checked the required `Info.plist` values, confirmed the executable is copied rather than symlinked, and compared it byte-for-byte with Cargo's output. LaunchServices started `Acrolium Preview` with the unique `dev.acrolium.preview` identity; app inventory showed it separately from the older duplicate-ID demo bundles. CUA attachment timed out after 30 seconds by bundle ID and 60 seconds by bundle path, so no native pointer, keyboard, clipboard or pixel-change interaction was observed. The bundle/launch check does not establish native interaction or release readiness.

The resolver accepts only `index.html`, `details.html`, `./` forms of those routes, the exact `fixture://local/` origin, and fragments containing at most 128 ASCII letters, digits, `_`, `-` or `.`. It rejects query strings, percent escapes, path traversal, backslashes, protocol-relative URLs and every other scheme. History retains at most 16 locations. Pointer/key interaction uses the current scene generation; stale requests are discarded.

Each page layout logs its route, rebuild count, parse/style/layout/paint durations and DOM/text/image counts. Pointer movement and scroll do not call the HTML/style/layout pipeline. Resize and cross-page navigation do.

For native input review, launch the separate diagnostic mode:

```sh
CARGO_NET_OFFLINE=true cargo run -p acro-platform-macos --example interactive_demo -- --verify-interactions
```

The terminal prints logical window coordinates for the current link, text and image targets. It refreshes that target map on resize, scene/page navigation (including Back), and a changed scroll offset, so the printed coordinates are not left describing an earlier page/viewport position. After each event, the opt-in trace prints event counts, pointer button and logical position when the event is a pointer move/down/up, the most recent native physical sample and its conversion/current window scales, content viewport, topmost box/text/image scene hit, controller outcome flags, redraw intent, hover/focus state, pointer-active target, current active-style target and rendered active-style target, text/image selection, overlay rectangle count and revision, scene generation, pipeline rebuild count and scroll offset. Before the first native cursor sample, the physical position and conversion scale are absent; button events use the last cursor sample because Winit's `MouseInput` event has no coordinates. Button values use the normalized `PointerButton` contract. The window shows hover, active-state, text-selection and image-selection feedback. Raw physical sample data is retained only while verification is enabled, and the adapter stores only one latest sample without event history. Event records are printed only in this opt-in mode. Existing scalar page-rebuild summaries continue to print in normal mode. Use the printed centers to exercise hover, primary press/release, link activation, text drag/copy, image click/drag/copy, scrolling, Back and resize; confirm pointer motion/scroll keep the rebuild count unchanged. Diagnostic output is instrumentation, not automated input and not proof that a gesture reached the window.

## CPU verification

The example's CPU replay suite runs without opening a native window. The merged implementation head passed 16 example tests. The continuation branch added a linked-image fixture and replay for allowlisted activation, Back to its scrolled fragment, drag selection without navigation and alt-text copy; it also clicks after focus regain and at 2× backing scale. Commit `2475e9d` adds a pointer-detail diagnostic regression, bringing that earlier checkpoint to 18 passing example tests. The latest bounded keyboard-button slice covers combined link/button order and end boundaries, focus styling, Enter/Space timing and cancellation, pointer focus and redraw, page/window loss, and worker-snapshot invalidation. At reviewed commit `3a1445ffe58c25929fc5ed8f6295297f2b5cbfd1`, the focused suites passed 37 `acro-interaction`, 7 macOS adapter, and 51 interactive-demo tests; the full workspace local gate, strict Clippy, render smoke, formatting, diff check and no-hosted-CI assertion also passed. The pointer-feedback follow-up adds checks for inherited pointer-cursor mapping, painted pressed feedback, release cleanup, redraw and click/focus continuity; the example suite passed 52 tests and the full local gate and render smoke passed. The hover-feedback replay checks painted `:hover` entry and pointer-leave cleanup with redraw requests. A focused-state replay confirms the keyboard focus background survives pointer entry and leave; the example suite passes 54 tests and the full local gate and render smoke pass.

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo
```

It covers bounded fixture resolution/history, pointer hover without scene rebuild, primary-press active styling and clearing on release, pointer leave, focus loss and full scene replacement, secondary-button exclusion, preserving the original press across active restyles that reflow or hide its target, overlap-order hit targeting, text/image element resolution, drag and target-change cancellation, retagging across valid active restyles, text drag/copy, Shift-click extension, fragment-only navigation, combined Tab focus, Enter/Space button activation, pointer focus transfer, button pointer cursor and painted pressed-background cleanup, verification-counter classification and stale-generation cancellation. Worker-backed regressions prove generic non-link text and image clicks reach the fixture listener, update the status snapshot, and preserve a caret only while its text node data is unchanged or preserve a still-valid image selection; the button snapshot hides its target and clears focus. Another test proves the `#run-script` link remains `event.target`, the fixture body remains `event.currentTarget`, and the action snapshot contains the `script-ran` class with green computed status. Snapshot coverage also retains unchanged text selection and valid link focus, rejects stale generations/revisions, and clears state on full replacement. These CPU tests do not prove Winit delivered a real native click or key release or that Metal presented changed pixels. At reviewed commit `4d6a8a8`, the pointer-caret mapping and atomic caret-plus-click task passed the focused browser and platform suites, all 79 interactive-demo tests, and the full local workspace gate. This session launched the verification demo; it logged the Index fixture, target map, resize and window-focus events. CUA saw the app inventory but timed out binding the demo path after 30 seconds, so no pointer/key input or changed-pixel presentation was observed. The process was stopped. At `c2a1098`, deterministic coverage also verifies Unicode word selection after a second primary press matches the same focused input, document generation, 500 ms time limit and 4 logical-pixel slop. Winit does not provide native click counts or timestamps here, so the demo uses that fixed fallback. Native double-click delivery remains unverified; see [text-input selection evidence](text-input-selection.md).

## Synthetic input workload baseline

Command:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload
```

The historical baseline below builds one-character text regions and one link per fragment at 1,000 and 10,000 fragments. The current release-profile benchmark adds 100,000 fragments and a separate 10,000-grapheme deterministic mixed-bidi shaped line. It collects 10 warmups and 101 individual operation samples, reporting p50/p95/p99 latency. Pointer-miss checks traverse all retained hit items; the overlap case returns the last-painted region. The scroll case changes the content transform before pointer hit testing. Drag selects across the full text fixture. First ArrowDown includes any lazy navigation-index construction; the 16-move vertical batches start on a warmed controller at the first line and page midpoint. The shaped-line ArrowRight case starts in its RTL run. The bench also prints retained scene, selection-rectangle and caret-index capacities. These synthetic workloads are comparison evidence, not browser latency targets.

Baseline from macOS arm64, Rust 1.95.0, before caret-navigation optimization:

| Fragments | Pointer miss p50/p95 (µs) | Overlap hit p50/p95 (µs) | Link focus p50/p95 (µs) | Full drag p50/p95 (µs) | First ArrowDown p50/p95 (µs) | 16× ArrowDown p50/p95 (µs) | Copy p50/p95 (µs) | Scene hit/link/text capacities | Text selection rect capacity (bytes) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | 2.083 / 2.167 | 0.041 / 0.042 | 0.167 / 0.209 | 1.583 / 1.667 | 163.959 / 176.625 | 2,651.459 / 2,720.041 | 7.333 / 7.708 | 1,000 / 1,000 / 1,000 | 16,384 |
| 10,000 | 20.542 / 23.792 | 0.041 / 0.042 | 5.083 / 5.167 | 13.333 / 14.625 | 1,645.458 / 1,711.583 | 26,597.042 / 27,109.000 | 68.208 / 81.208 | 10,000 / 10,000 / 10,000 | 262,144 |

Image selection rectangles retain 64 bytes in both cases. The text selection buffer grows with the selected fixture and retains its high-water capacity after the operation. The baseline caret-navigation result scales materially in this synthetic case; the indexed-path comparison appears below. The benchmark does not measure allocator metadata, process RSS, native event-loop latency or actual user pages.

### Current input workload extension

The benchmark now covers 100,000 one-character fragments, pointer hit testing after scroll transforms, and a deterministic 10,000-grapheme shaped line containing 5,000 Latin and 5,000 Hebrew graphemes in separate LTR/RTL runs. This changes only benchmark coverage and reporting; it makes no runtime optimization. The overlap fixture resolves to the last-painted hit and does not measure scan cost through a dense overlapping stack. Synthetic shaped glyphs exercise caret traversal but do not measure a system shaper.

Environment: macOS 14.7.1 arm64, Rust 1.95.0. Command, run twice:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-interaction --bench input_workload
```

| Run | Pointer miss p50/p95/p99 (µs) | Pointer after scroll p50/p95/p99 (µs) | First ArrowDown p50/p95/p99 (µs) | 16× ArrowDown p50/p95/p99 (µs) | Copy p50/p95/p99 (µs) | Caret index capacity (bytes) | Text selection rect capacity (bytes) |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 225.083 / 258.583 / 270.958 | 95.834 / 205.916 / 223.458 | 157.084 / 228.000 / 347.458 | 10.584 / 10.750 / 10.792 | 687.708 / 757.625 / 791.667 | 800,000 | 2,097,152 |
| 2 | 226.625 / 260.000 / 269.750 | 96.333 / 189.666 / 217.708 | 157.000 / 179.333 / 212.250 | 10.625 / 10.792 / 31.333 | 694.250 / 771.333 / 804.625 | 800,000 | 2,097,152 |

The first ArrowDown includes index construction; the warm 16-key vertical batches use the already-built index. The scroll case samples pointer hit testing at varying content offsets through the 100k-row fixture, not OS scroll dispatch. The measured p99 is the second-highest of 101 samples and is sensitive to scheduler outliers. These results do not establish a speedup, allocator/RSS cost, real-site behavior or native event-loop latency.

The shaped-line run reported 10,000 graphemes, 15,000 source bytes and 10,000 synthetic shaped glyphs. First ArrowRight from the RTL run measured p50/p95/p99 at 189.250/212.708/222.000 µs and 189.292/208.458/221.459 µs. The 16-key ArrowRight batch measured 3,056.375/3,138.833/3,168.875 µs and 3,065.666/3,135.958/3,179.667 µs; its caret index retained 32 bytes for the single text region. This is controller traversal over synthetic runs, not actual font shaping or browser typing latency.

## Caret-region index comparison

The controller now lazily sorts text-hit-region indices by line Y on the first caret move for each scene generation. Caret lookup, collapsed-caret geometry and subsequent line navigation use only the indexed line's regions. The controller retains one `usize` per text-hit region, not per character or grapheme, and releases excess capacity toward the new scene's region count after scene replacement. The regression suite verifies navigation after a large-to-small replacement on the same retained `Scene`.

The benchmark now reports first-key and 16-key batch timings from both the first line and the middle of the page. The pre-change midpoint was measured at commit `83cda59` with the same Rust 1.95.0/macOS arm64 host, release profile, fixture sizes and sample count; the current run used this branch's updated implementation.

| Fragments | Start | First ArrowDown baseline p50/p95 (µs) | First ArrowDown indexed p50/p95 (µs) | 16× batch baseline p50/p95 (µs) | 16× batch indexed p50/p95 (µs) | Index capacity (bytes) |
|---:|:---|---:|---:|---:|---:|---:|
| 1,000 | First line | 163.959 / 176.625 | 2.166 / 2.208 | 2,651.459 / 2,720.041 | 7.750 / 7.875 | 8,000 |
| 1,000 | Midpoint | 164.958 / 176.875 | 2.125 / 2.208 | 2,642.583 / 2,870.375 | 7.750 / 8.125 | 8,000 |
| 10,000 | First line | 1,645.458 / 1,711.583 | 16.291 / 16.416 | 26,597.042 / 27,109.000 | 9.375 / 9.500 | 80,000 |
| 10,000 | Midpoint | 1,665.541 / 1,722.416 | 16.375 / 16.708 | 26,751.125 / 54,339.834 | 9.375 / 9.500 | 80,000 |

At 10,000 fragments the midpoint batch p50 fell from 26.75 ms to 9.38 µs; its baseline p95 was highly variable, so the p50 is the more useful comparison. The indexed path retains 8 bytes per fragment on this 64-bit target. These results show reduced work in this synthetic layout, not an end-to-end typing-latency or real-page claim. The benchmark does not measure allocator metadata, process RSS, native event-loop latency or actual user pages.

## Reviewer correctness follow-up

The PR #13 review found that the demo's image-drag path applied `ImageSelectionController::pointer_moved` but failed to use its `changed` flag as a redraw trigger unless a pre-existing text selection was cancelled. In the ordinary case with no text selection and no link-hover change, this could suppress the image selection outline even after the user finished dragging. Review commit `181c316` propagates the image-selection change to overlay/redraw while still cancelling any text selection. The CPU replay asserts that an image drag requests redraw, fills four outline rectangles and does not rerun HTML/style/layout. It passed on the merged head and remains covered by the expanded replay suite.

## PR #15 reviewer correction

The new on-demand semantic snapshot initially read link focus and text selection without validating the controllers' scene generations. After replacing a page, compact node IDs can be reused; querying semantic fragments before the next input-controller sync could incorrectly mark new content as focused or selected. Review commit `6399b85` checks current scene and text-position generations, and adds a regression replacing the scene with identical IDs. This reviewer code has **not been compiled or executed**; the 28 interaction tests reported by the author predate it. The semantic query borrows text/alt labels but builds an output vector and, for noncollapsed text selection, a temporary node-order map. It does not measure allocator/RSS or implement VoiceOver.

## Native acceptance boundary

The historical PR #14 native-render smoke passed and matched all nine checked-in pixel baselines; that evidence does not cover this continuation branch. The smoke initially exposed a stale image-fixture total draw-call expectation: it expected 4 while the unchanged merged `main` and PR #14 both report 6. The fixture still reports exactly 2 image draw calls, and its rendered pixels are unchanged. The local assertion was corrected from 4 to 6; no capture baseline was regenerated.

The direct `cargo run ... -- --verify-interactions` process emitted LaunchServices/HIServices connection errors before any fixture event log was observed. Launching the same binary through a temporary `.app` bundle registered the app as running, but the available CUA accessibility/screenshot call timed out; the test process was closed afterward. The diagnostic mode compiles and its counters are unit-tested, but the printed target map and real input path were not manually exercised. Native hover, click, text selection, clipboard and Back input remain unverified; passing the canonical smoke proves renderer capture behavior, not live demo input. Windows/Linux remain unverified.

On the earlier continuation checkpoint, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`, the 17-test demo replay, all 28 `acro-interaction` tests, the 18 engine tests, seven paint tests, eight scene tests, `./scripts/render-smoke.sh`, formatting, diff checks and `./scripts/assert-no-ci.sh` passed, while the native smoke stopped at sandboxed LaunchServices `-10822`. That native result was later superseded by the outside-sandbox run at `40d0183` recorded in [launch-recovery evidence](native-render-launch.md). The detailed 1k/10k/100k and shaped mixed-bidi benchmark evidence is recorded above. The 10k-fragment historical comparison measured pointer-miss p50/p95 at 20.584/20.667 µs, full drag at 13.334/13.375 µs, first ArrowDown at 16.292/16.375 µs, and the warmed 16-move ArrowDown batch at 9.375/9.458 µs; the caret index retained 80,000 bytes. These synthetic observations support no general performance claim.

## Latest navigation-controller continuation

At commit `40d0183`, `check-local.sh` passed; `acro-browser` had seven passing tests, the macOS adapter had four, and the interactive demo replay had 17. `render-smoke.sh`, formatting, `git diff --check` and `assert-no-ci.sh` also passed. The app-level bounded history and exact test scope are documented in [navigation-controller evidence](browser-navigation-controller.md).

The same session packaged the interactive demo as a temporary `.app`; `plutil -lint` passed and `/usr/bin/open -n` returned success. The available CUA bridge then timed out after 120 seconds while attaching to the app and again after 30 seconds while listing apps. No real touchpad click, text drag-selection, clipboard or keyboard action was observed. The user's report that touchpad click/text selection does not work therefore remains unresolved and must be checked in a functioning native UI session. The renderer smoke's pixel pass is separate and is not evidence of demo input correctness.

## Post-merge native interaction follow-through — 2026-10-21

The continuation branch started at merged `main` commit `dc5cdff73358f8281a0dc27b26b8ae257b0c3007`. The interactive demo built successfully with `CARGO_NET_OFFLINE=true cargo build --locked -p acro-platform-macos --example interactive_demo`. A temporary `.app` bundle passed `plutil -lint` and launched with `/usr/bin/open -n -W`; the app stayed running in its native event loop. CUA attachment to both the temporary bundle and the prior demo bundle timed out after 120 seconds, and app inventory timed out once at 30 seconds. No real click, drag-selection, clipboard, or keyboard result was observed. The process started for this check was closed; a separate pre-existing demo process was left untouched. This remains an environment limitation, not evidence that native input works or fails.

Source inspection found that the Winit adapter retained Shift and Command/Control state after `Focused(false)`. If a modifier release is delivered while another app owns focus, the next key in Acrolium could inherit that stale state. Commit `08e4e80` resets both flags on focus loss; `cargo test -p acro-platform-macos --lib` passed all five adapter tests, including the new regression. Review commit `131f836` strengthens that source-level regression: after focus reset, an ordinary `C` must **not** map to the Copy command, while a fresh Command modifier update must map it to Copy. This reviewer change has not been compiled/executed. The fix does not establish touchpad click or text-selection behavior.

`CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed at `08e4e80`, including workspace checks/tests, formatting and no-CI validation. The first run stopped at a Rust 1.95 rustfmt difference in the merged navigation-owner closure; commit `2cfff99` applies that formatter's canonical layout. `git diff --check` also passed. The native renderer smoke was re-run at the unchanged renderer base `dc5cdff` outside the command sandbox: all nine canonical RGB baselines matched and tracked evidence remained unchanged. Keep that renderer result separate from native input acceptance.

## Fixture control focus outlines — 2026-10-25

Focused button, checkbox and text-input controls now draw a clipped blue four-edge outline through the existing transient selection overlay. The outline uses the control's box when present; inline controls fall back to the clipped bounds of their visible box/text/image descendants in the retained document. The scene appends the outline rectangles to existing text/image selections in its reusable vector, so the update does not create a temporary combined list. Focus invalidation or window focus loss clears the outline with the existing controller state. This remains fixture-specific and does not add generalized HTML focusability or an accessibility tree.

Focused regression commands passed:

- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-interaction element_keyboard_focus_outline`
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-scene selection_overlay_appends_focus_outline`
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo focused_fixture_controls_show_clipped_outlines_on_the_selection_overlay`

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and the no-hosted-CI guard; the interactive-demo example passed all 93 tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported `render trace matches fixture`. The native-render smoke was attempted, but LaunchServices returned `-10822` before launching the capture app; no native pixel comparison or live keyboard acceptance was obtained. No performance benchmark was run.
