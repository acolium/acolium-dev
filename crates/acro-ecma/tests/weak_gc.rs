//! Deterministic explicit-GC coverage for weak targets and deferred cleanup.
//! These are engine tests, not assumptions about when a browser must collect.

use acro_ecma::{Completion, Limits, Runtime};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

#[test]
fn weakref_does_not_retain_an_unreachable_object() {
    let mut runtime = runtime();
    runtime
        .eval("var weak = new WeakRef({ answer: 42 });")
        .expect("construct");
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("weak.deref() === undefined").expect("deref"),
        Completion::Bool(true)
    );
}

#[test]
fn weakref_constructor_and_deref_keep_a_target_through_microtasks() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
        var aliveInJob = false;
        var aliveInMicrotask = false;
        var weak = new WeakRef({ marker: 7 });
        aliveInJob = weak.deref().marker === 7;
        Promise.resolve().then(function () {
            for (let i = 0; i < 10000; i++) { var garbage = { i: i }; }
            aliveInMicrotask = weak.deref().marker === 7;
        });
    "#,
        )
        .expect("microtask checkpoint");
    assert_eq!(
        runtime
            .eval("aliveInJob && aliveInMicrotask")
            .expect("check"),
        Completion::Bool(true)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("weak.deref() === undefined").expect("cleared"),
        Completion::Bool(true)
    );
}

#[test]
fn live_weakmap_key_and_weakset_member_survive_compaction() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
        var key = { id: 1 };
        var wm = new WeakMap([[key, { value: 27 }]]);
        var ws = new WeakSet([key]);
    "#,
        )
        .expect("collections");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("wm.get(key).value === 27 && ws.has(key)")
            .expect("lookup"),
        Completion::Bool(true)
    );
}

#[test]
fn finalization_callbacks_run_only_in_a_later_host_task() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
        var finalized = [];
        var registry = new FinalizationRegistry(function (held) {
            finalized.push(held);
        });
        (function () { registry.register({ tag: 1 }, "finished"); })();
    "#,
        )
        .expect("registry registration");
    runtime.collect_garbage();
    assert!(runtime.has_pending_finalization_cleanup());
    assert_eq!(
        runtime.eval("finalized.length").expect("not in gc"),
        Completion::Number(0.0)
    );
    assert_eq!(
        runtime
            .run_finalization_cleanup_task(64)
            .expect("host task"),
        1
    );
    assert_eq!(
        runtime.eval("finalized[0]").expect("callback"),
        Completion::String("finished".into())
    );
    assert!(!runtime.has_pending_finalization_cleanup());
}

#[test]
fn unregister_prevents_cleanup_and_releases_held_values() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
        var called = 0;
        var registry = new FinalizationRegistry(function () { called++; });
        var token = {};
        registry.register({}, { large: 'x'.repeat(1000) }, token);
        var removed = registry.unregister(token);
        token = null;
    "#,
        )
        .expect("unregister");
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("removed && called === 0").expect("result"),
        Completion::Bool(true)
    );
    assert!(!runtime.has_pending_finalization_cleanup());
}

#[test]
fn finalization_queue_survives_unregistration_and_batched_cleanup_swaps() {
    let mut runtime = runtime();
    runtime
        .eval(
            r#"
        var seen = [];
        var registry = new FinalizationRegistry(function (held) { seen.push(held); });
        var token = {};
        var live = {};
        registry.register(live, "still-live", token);
        registry.register({}, "gone-a");
        registry.register({}, "gone-b");
    "#,
        )
        .expect("register three cells");
    runtime.collect_garbage();
    assert!(
        runtime.has_pending_finalization_cleanup(),
        "cleared targets must schedule a task"
    );
    assert_eq!(
        runtime
            .eval("registry.unregister(token)")
            .expect("unregister live cell"),
        Completion::Bool(true)
    );
    assert!(
        runtime.has_pending_finalization_cleanup(),
        "compaction must preserve cleared slots"
    );
    assert_eq!(
        runtime
            .run_finalization_cleanup_task(1)
            .expect("first task"),
        1
    );
    assert!(
        runtime.has_pending_finalization_cleanup(),
        "swapped final cell is still eligible"
    );
    assert_eq!(
        runtime
            .run_finalization_cleanup_task(64)
            .expect("second task"),
        1
    );
    assert!(!runtime.has_pending_finalization_cleanup());
    assert_eq!(
        runtime
            .eval("seen.sort().join(',')")
            .expect("both callbacks"),
        Completion::String("gone-a,gone-b".into())
    );
}
