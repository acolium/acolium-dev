//! Real-world-style Promise, timer-adapter and listener closures must retain
//! only environments that their code (including nested functions) can reach.
//! Explicit collection is deterministic only in this engine integration test.

use acro_ecma::{Completion, Limits, Runtime};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime")
}

#[test]
fn pending_callback_without_outer_reads_does_not_pin_sibling_captures() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
            globalThis.pending = new Promise(function (resolve) {
                globalThis.finish = resolve;
            });
            (function install() {
                const expensive = { child: { marker: 31 } };
                globalThis.probe = new WeakRef(expensive);
                // Forces an environment slot for expensive in this invocation.
                const temporary = function () { return expensive.child.marker; };
                pending.then(function noCapture() { globalThis.completed = true; });
            })();
        "#,
        )
        .expect("setup");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() === undefined")
            .expect("weak lookup"),
        Completion::Bool(true),
        "a pending callback must not pin a sibling's discarded capture"
    );
    runtime.eval("finish(1)").expect("settle");
    assert_eq!(
        runtime.eval("completed").expect("callback"),
        Completion::Bool(true)
    );
}

#[test]
fn live_nested_grandchild_keeps_outer_binding_across_intermediate_call() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
            (function () {
                const payload = { nested: { count: 19 } };
                globalThis.probe = new WeakRef(payload);
                globalThis.make = function middle() {
                    return function inner() { return payload.nested.count; };
                };
            })();
        "#,
        )
        .expect("setup");
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("make()()").expect("transitive capture"),
        Completion::Number(19.0)
    );
    runtime
        .eval("globalThis.keep = make(); make = undefined")
        .expect("retain inner");
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("keep()").expect("retained value"),
        Completion::Number(19.0)
    );
    runtime.eval("keep = undefined").expect("drop last owner");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() === undefined")
            .expect("weak lookup"),
        Completion::Bool(true)
    );
}

#[test]
fn with_statement_callback_preserves_dynamic_scope() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
            (function () {
                const receiver = { selected: 23 };
                with (receiver) {
                    globalThis.callback = function () { return selected; };
                }
            })();
        "#,
        )
        .expect("setup");
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("callback()").expect("dynamic with"),
        Completion::Number(23.0)
    );
}

#[test]
fn per_iteration_lexical_captures_remain_distinct() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
            globalThis.callbacks = [];
            for (let i = 0; i < 3; i++) {
                callbacks.push(function () { return i; });
            }
        "#,
        )
        .expect("setup");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("callbacks[0]() + callbacks[1]() + callbacks[2]()")
            .expect("values"),
        Completion::Number(3.0)
    );
}

#[test]
fn large_nested_scopes_resolve_shadowed_capture_names() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
        function outer() {
            let a0 = 0, a1 = 1, a2 = 2, a3 = 3, a4 = 4,
                a5 = 5, a6 = 6, a7 = 7, a8 = 8, a9 = 9,
                a10 = 10, a11 = 11;
            function middle() {
                let a0 = 900, m0 = 0, m1 = 1, m2 = 2, m3 = 3,
                    m4 = 4, m5 = 5, m6 = 6, m7 = 7, m8 = 8,
                    m9 = 9, m10 = 10;
                return function inner() {
                    return a0 + a11 + m10;
                };
            }
            return middle();
        }
        globalThis.largeScopeClosure = outer();
    "#,
        )
        .expect("large nested lexical scopes");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("largeScopeClosure()")
            .expect("shadowed captures after GC"),
        Completion::Number(921.0)
    );
}
