//! Real-world async-heavy bundles create many promises which are never observed by `.then`.
//! Empty reaction lists should not cost two retained heap objects per Promise.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn unobserved_pending_promises_do_not_retain_empty_reaction_arrays() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime.eval("globalThis.pending = []").expect("array");
    runtime.collect_garbage();
    let before = runtime.heap_stats().objects;
    runtime
        .eval("for (let i = 0; i < 256; i++) pending.push(new Promise(function () {}));")
        .expect("allocate promises");
    runtime.collect_garbage();
    let added = runtime.heap_stats().objects - before;
    assert!(
        added <= 512,
        "256 unobserved promises should not retain two empty arrays each: {added} objects"
    );
    assert_eq!(
        runtime.eval("pending.length").expect("length"),
        Completion::Number(256.0)
    );
}

#[test]
fn settled_promises_without_reactions_preserve_behavior_and_bounded_retention() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime.eval("globalThis.done = []").expect("array");
    runtime.collect_garbage();
    let before = runtime.heap_stats().objects;
    runtime
        .eval("for (let i = 0; i < 256; i++) done.push(Promise.resolve(i));")
        .expect("allocate settled promises");
    runtime.collect_garbage();
    let added = runtime.heap_stats().objects - before;
    assert!(
        added <= 512,
        "256 settled promises should not retain two empty arrays each: {added} objects"
    );
    assert_eq!(
        runtime.eval("done[255] instanceof Promise").expect("type"),
        Completion::Bool(true)
    );
}

#[test]
fn late_and_pending_handlers_preserve_fulfilment_rejection_and_fifo_order() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
        globalThis.events = [];
        globalThis.pending = new Promise(function(resolve, reject) {
            globalThis.resolvePending = resolve;
            globalThis.rejectPending = reject;
        });
        pending.then(function(x) { events.push('one:' + x); },
                     function(x) { events.push('wrong:' + x); });
        pending.then(function(x) { events.push('two:' + x); },
                     function(x) { events.push('wrong2:' + x); });
        resolvePending(17);
        pending.then(function(x) { events.push('late:' + x); });
    "#,
        )
        .expect("fulfil");
    assert_eq!(
        runtime.eval("events.join(',')").expect("FIFO"),
        Completion::String("one:17,two:17,late:17".into())
    );

    runtime
        .eval(
            r#"
        globalThis.rejected = new Promise(function(resolve, reject) {
            globalThis.rejectLater = reject;
        });
        rejected.then(function() { events.push('wrong3'); },
                      function(x) { events.push('reject:' + x); });
        rejectLater('reason');
        rejected.then(undefined, function(x) { events.push('lateReject:' + x); });
    "#,
        )
        .expect("reject");
    assert_eq!(
        runtime
            .eval("events.slice(-2).join(',')")
            .expect("rejection order"),
        Completion::String("reject:reason,lateReject:reason".into())
    );
}
