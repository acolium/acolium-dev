# Trusted-fixture double-click event evidence

## Contract

The trusted Index fixture derives a double-click pair from two primary pointer gestures. The first press must complete a click on an eligible visible element. The next press must resolve to the same `NodeId` in the same `NavigationGeneration`, begin no more than 500 ms after the first press, and land within 4 logical pixels of the first release. Time and distance thresholds are injectable in deterministic tests. Winit 0.30.13 does not expose native click counts or event timestamps, so these fixed thresholds are a fallback rather than a claim about platform settings.

The UI submits the second activation as one `BrowserTaskEvent::ClickAndDoubleClick` in the existing 64-slot queue. This keeps queue use fixed and leaves ordinary clicks undispatched until their own task runs. The page runner applies the optional text-input caret, dispatches the second `click`, performs its existing label or checkable-control defaults, dispatches `dblclick`, and only then runs that task's microtask checkpoint. Word selection on the focused fixture text input still occurs on the second pointer press and is preserved through the paired task.

The runtime accepts `dblclick` listeners under the shared 64-listener cap. The host dispatch bubbles through the normal captured ancestor path, supports the existing capture/target/bubble listener order and propagation controls, and exposes the frozen base event fields. The event is cancelable and composed; `defaultPrevented` and `preventDefault()` work, and the runtime outcome reports listener presence, cancellation and listener errors. The current runner has no `dblclick` default action. The event is generated only by the trusted Index fixture host path; scripts cannot invoke the private dispatcher. The bridge does not expose `isTrusted`, `detail`, coordinates, buttons, or a general `MouseEvent` constructor.

Cross-page navigation replaces the document generation and does not dispatch into the replacement document. Same-document fixture clicks can use the pair. General page event dispatch, system click thresholds, native event delivery and external-page scripts remain unsupported.

## Before and after

Before this slice, the focused text input could select a Unicode default word segment on a qualifying second press, but the script runtime did not dispatch a DOM `dblclick`. Now an eligible same-element primary-click pair submits one bounded compound task and the fixture event bubbles after the second click's defaults. Non-input elements use the same path. Link pairs can qualify when their activation does not change the current fixture location; fragment changes clear the candidate, and cross-page navigation replaces the generation. Text-input caret/word selection and ordinary single clicks remain intact.

## Verification

Deterministic coverage includes event type registration/removal and shared listener-cap accounting, frozen event fields, capture/target/bubble order, cancellation, listener-error continuation, one-slot queue saturation, checkbox `click`/`input`/`change`/`dblclick` ordering before microtasks, same-target non-input event routing, threshold edges, target mismatch, non-finite positions and generation invalidation.

The focused `acro-script` and `acro-browser` suites passed on Rust 1.87: 95 script tests, 113 browser unit tests, 10 navigation URL tests and 12 stylesheet-reference tests. The full `interactive_demo` example suite passed 126 tests. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace all-target check, workspace tests and example tests, strict Clippy, formatting and the no-hosted-CI guard. Render and native-render smoke were not rerun because this slice changes no rendering code or captures. No physical native double-click was observed; these results establish deterministic host/runtime behavior only.
