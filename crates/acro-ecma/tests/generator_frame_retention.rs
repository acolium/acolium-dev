//! Completed generators must release their saved register/environment snapshots
//! even when a page retains the iterator object after its final invocation.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn completed_sync_generator_drops_unreachable_frame_values() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.iterator = (function* () {
                const payload = { nested: { value: 43 } };
                globalThis.probe = new WeakRef(payload);
                yield 1;
                return 2;
            })();
            iterator.next();
        "#,
        )
        .expect("suspend");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() !== undefined")
            .expect("live frame"),
        Completion::Bool(true)
    );
    assert_eq!(
        runtime.eval("iterator.next().value").expect("complete"),
        Completion::Number(2.0)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() === undefined")
            .expect("released frame"),
        Completion::Bool(true)
    );
}

#[test]
fn return_before_first_yield_drops_saved_generator_argument() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
            function* delayed(payload) { yield payload; }
            (function () {
                const payload = { heavy: { marker: 7 } };
                globalThis.probe = new WeakRef(payload);
                globalThis.iterator = delayed(payload);
            })();
            iterator.return(9);
        "#,
        )
        .expect("return before start");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() === undefined")
            .expect("released argument"),
        Completion::Bool(true)
    );
}

#[test]
fn completed_async_generator_drops_suspended_frame_snapshot() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.iterator = (async function* () {
                const payload = { deep: { marker: 5 } };
                globalThis.probe = new WeakRef(payload);
                yield 1;
                return 2;
            })();
            iterator.next().then(function (result) { globalThis.first = result.value; });
        "#,
        )
        .expect("first async yield");
    assert_eq!(
        runtime.eval("first").expect("first value"),
        Completion::Number(1.0)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() !== undefined")
            .expect("suspended frame"),
        Completion::Bool(true)
    );
    runtime
        .eval("iterator.next().then(function (result) { globalThis.last = result.value; });")
        .expect("complete async generator");
    assert_eq!(
        runtime.eval("last").expect("last value"),
        Completion::Number(2.0)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() === undefined")
            .expect("released snapshot"),
        Completion::Bool(true)
    );
}
