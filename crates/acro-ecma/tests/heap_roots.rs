//! Objects that another object refers to through its internal slots must survive a collection,
//! and keep the right identity once the collector moves them.

use acro_ecma::{Completion, Limits, Runtime};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

#[test]
fn typed_arrays_keep_their_buffers_across_collections() {
    let mut runtime = runtime();
    runtime
        .eval("var view = new Uint8Array(new ArrayBuffer(8)); view[3] = 7;")
        .expect("view over an unreferenced buffer");
    runtime
        .eval("for (let i = 0; i < 20000; i++) { var junk = [{ a: i }]; }")
        .expect("churn");
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("view.length + ':' + view[3]").expect("read"),
        Completion::String("8:7".into())
    );
}

#[test]
fn proxies_keep_their_targets_across_collections() {
    let mut runtime = runtime();
    runtime
        .eval("var proxy = new Proxy({ answer: 42 }, { get: function (target, key) { return target[key] + 1; } });")
        .expect("proxy over an unreferenced target");
    runtime
        .eval("for (let i = 0; i < 20000; i++) { var junk = { i: i }; }")
        .expect("churn");
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("proxy.answer").expect("read"),
        Completion::Number(43.0)
    );
}

#[test]
fn script_result_remains_rooted_during_microtask_collections() {
    let mut runtime = runtime();
    let before = runtime.heap_stats().collections;
    let script = "Promise.resolve().then(function () { for (let i = 0; i < 50000; i++) { var junk = { x: i }; } }); 'kept:' + 'z'.repeat(4096)";
    assert_eq!(
        runtime.eval(script).expect("result survives pending jobs"),
        Completion::String(format!("kept:{}", "z".repeat(4096)))
    );
    assert!(
        runtime.heap_stats().collections > before,
        "test must exercise GC while draining promise jobs"
    );
}
