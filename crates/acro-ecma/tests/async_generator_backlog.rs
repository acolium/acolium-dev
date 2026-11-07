//! Queueing many requests while an async generator awaits must not cause
//! quadratic dequeues or native recursion proportional to request count.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn thousands_of_pending_next_requests_drain_in_order() {
    let limits = Limits {
        heap_bytes: 64 * 1024 * 1024,
        ..Limits::default()
    };
    let mut runtime = Runtime::new(limits).expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.unblock = undefined;
            globalThis.gate = new Promise(function (resolve) { unblock = resolve; });
            globalThis.received = 0;
            globalThis.total = 0;
            globalThis.first = -1;
            globalThis.last = -1;
            globalThis.iter = (async function* () {
                await gate;
                for (let i = 0; i < 1400; i++) yield i;
            })();
            for (let i = 0; i < 1400; i++) {
                iter.next().then(function (result) {
                    if (received === 0) first = result.value;
                    last = result.value;
                    total += result.value;
                    received++;
                });
            }
            unblock(1);
        "#,
        )
        .expect("drain backlog");
    assert_eq!(
        runtime.eval("received").expect("count"),
        Completion::Number(1400.0)
    );
    assert_eq!(
        runtime.eval("first").expect("first"),
        Completion::Number(0.0)
    );
    assert_eq!(
        runtime.eval("last").expect("last"),
        Completion::Number(1399.0)
    );
    assert_eq!(
        runtime.eval("total").expect("sum"),
        Completion::Number(979_300.0)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("received").expect("stable"),
        Completion::Number(1400.0)
    );
}

#[test]
fn completion_drains_remaining_requests_after_queue_rebase() {
    let limits = Limits {
        heap_bytes: 64 * 1024 * 1024,
        ..Limits::default()
    };
    let mut runtime = Runtime::new(limits).expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.release = undefined;
            const gate = new Promise(function (resolve) { release = resolve; });
            globalThis.iter = (async function* () {
                await gate;
                yield 11;
                return 12;
            })();
            globalThis.yields = 0;
            globalThis.done = 0;
            globalThis.undefinedResults = 0;
            for (let i = 0; i < 1300; i++) {
                iter.next().then(function (result) {
                    if (result.done) done++;
                    else yields++;
                    if (result.value === undefined) undefinedResults++;
                });
            }
            release();
        "#,
        )
        .expect("complete and drain");
    assert_eq!(
        runtime.eval("yields").expect("yielded"),
        Completion::Number(1.0)
    );
    assert_eq!(
        runtime.eval("done").expect("done"),
        Completion::Number(1299.0)
    );
    assert_eq!(
        runtime.eval("undefinedResults").expect("missing values"),
        Completion::Number(1298.0)
    );
}
