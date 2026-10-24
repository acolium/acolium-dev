# Trusted-fixture keydown default cancellation

## Contract

The trusted-fixture `keydown` event is cancelable and exposes `cancelable`, `defaultPrevented` and `preventDefault()`. `ScriptRuntime::dispatch_key_down_with_outcome` reports listener presence, cancellation and listener errors separately. The legacy `dispatch_key_down` method retains its boolean listener-presence result and maps listener exceptions to `ScriptError::EvaluationFailed`.

`PageTaskRunner` consumes the detailed result for its worker-owned text-input defaults. A prevented `ArrowLeft`, `ArrowRight`, `Home` or `End` keydown skips caret movement. A prevented `Backspace` or `Delete` skips grapheme deletion and the resulting `input` event. The macOS fixture worker uses detailed keydown dispatch. Callbacks returning only `()` or a legacy boolean result preserve uncanceled defaults.

## Evidence

`acro-script` tests verify the frozen event fields, cancellation state before and after `preventDefault()`, preservation of cancellation when a listener throws, execution of later listeners, detailed error reporting and legacy error mapping. `acro-browser` tests dispatch prevented `ArrowRight`, `Backspace` and `Delete` tasks and verify the value, caret and input status remain unchanged.

The focused command `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test -p acro-script -p acro-browser --locked` passed: 66 script tests, 79 browser unit tests, 10 navigation URL tests and 12 stylesheet-reference tests.

## Limits

The keydown event is sent to the fixture worker asynchronously. UI-owned Tab traversal, Enter/Space activation, browser navigation and separately delivered native text commits do not consume this worker cancellation result. Composition and a keydown-to-IME-commit association are unsupported. This evidence does not claim full UI Events conformance or native keyboard acceptance. See the [UI Events keydown definition](https://www.w3.org/TR/uievents/#keydown).
