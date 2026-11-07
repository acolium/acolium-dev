# Bounded trusted-fixture timeout evidence

## Contract

`acro-script` exposes global `setTimeout` and `clearTimeout` to the trusted fixture runtime. `setTimeout` accepts a function callback and an optional JavaScript-number-coerced delay; omitted, negative, non-finite and zero delays become zero, and positive fractional milliseconds truncate toward zero. Acrolium caps the resulting finite delay at 2,147,483,647 ms; this resource limit does not implement Web IDL `long` modulo conversion for larger values. Nested timers use the HTML timer nesting rule and receive a 4 ms minimum after nesting level five. Callbacks run with the global object as `this`.

Each document generation has a fixed registry of 64 active callbacks. Positive IDs in the range 1–64 may be reused once an entry is canceled or fires. Each registry has a process-unique identity and each scheduled incarnation has a monotonic internal token, so a timer handle cannot cross runtimes and an already queued timer task cannot dispatch a newer timer that reused the same ID. Deadlines use a monotonic `Instant`; equal deadlines are ordered by token. Saturated capacity or exhausted identities/tokens return zero. Intervals, string callbacks, extra callback arguments, and general HTML timer/fully-active-document behavior are unsupported.

The page worker creates timer tasks internally, parks until the next deadline, and wakes when input or shutdown unparks it. A timer callback is one browser task: its ordinary bounded microtask checkpoint completes before another task runs and before the changed document snapshot is published. Callback roots are released on cancellation, firing, document replacement, runtime retirement and runtime destruction.

## Deterministic coverage

`acro-script` covers delay conversion and nesting, equal-deadline order, cancellation and ID reuse, stale tokens, the 64-entry limit, callback-root release, global `this`, microtask ordering, document replacement and string-callback rejection. `acro-browser` covers internal task dispatch, exception diagnostics with checkpoint completion, snapshot publication after callback microtasks, input/shutdown wakeup while parked, navigation retirement and rejection of caller-submitted internal timer tasks.

The targeted command is:

```sh
CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-browser -p acro-script --locked timeout
```

Timer registry unit tests are also run with:

```sh
CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script --locked timers::tests
```

These deterministic tests do not measure native event-loop latency or prove general HTML timer conformance. The nesting rule and truncation of fractional values follow the [WHATWG HTML timer API](https://html.spec.whatwg.org/multipage/timers-and-user-prompts.html) and its [Web IDL integer conversion](https://webidl.spec.whatwg.org/#es-integer-types); Acrolium's finite-delay cap is a documented resource limit that differs from full `long` conversion.
