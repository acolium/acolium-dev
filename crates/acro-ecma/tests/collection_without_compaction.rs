//! A collection that finds almost nothing dead leaves the heap as it is. What dies later must
//! still go, within the same memory, and nothing may notice a collection that freed nothing.

use acro_ecma::{Completion, Limits, Runtime};

fn number(runtime: &mut Runtime, script: &str) -> f64 {
    match runtime.eval(script).expect("evaluates") {
        Completion::Number(value) => value,
        other => panic!("not a number: {other:?}"),
    }
}

const GROW: &str = "var kept = []; for (let i = 0; i < 60000; i++) kept.push(() => i);";
const CHECK: &str = "let sum = 0; for (const f of kept) sum += f(); sum";

#[test]
fn a_heap_that_only_grows_is_seldom_compacted() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let before = runtime.heap_stats().collections;
    runtime.eval(GROW).expect("evaluates");
    let during = runtime.heap_stats().collections - before;
    assert!(during <= 2, "compacted {during} times with nothing dead");
    assert_eq!(number(&mut runtime, CHECK), 1_799_970_000.0);
    runtime.eval("kept = undefined;").expect("evaluates");
    let full = runtime.heap_stats().used_bytes;
    // The garbage is found without being asked for.
    runtime
        .eval("for (let i = 0; i < 300000; i++) ({ i });")
        .expect("evaluates");
    let after = runtime.heap_stats().used_bytes;
    assert!(after < full / 2, "{full} bytes went down to only {after}");
}

/// A part of what is allocated dies all the time, less at once than a collection acts on.
#[test]
fn slow_garbage_does_not_pile_up() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(GROW).expect("evaluates");
    runtime.collect_garbage();
    let live = runtime.heap_stats().used_bytes;
    for _ in 0..40 {
        runtime
            .eval("for (let i = 0; i < 6000; i++) kept[(i * 7919) % 60000] = () => i % 60000;")
            .expect("evaluates");
        let used = runtime.heap_stats().used_bytes;
        assert!(used < live * 5 / 2, "{live} bytes grew to {used}");
    }
}

#[test]
fn weak_targets_and_dead_code() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    // The only copy of a function dies while the heap grows, and other code follows it.
    runtime
        .eval(
            "var weak = new WeakRef(eval('(function f() { return \"weak\"; })'));
             var cells = new WeakMap(), key = {}; cells.set(key, 'value');",
        )
        .expect("evaluates");
    runtime.eval(GROW).expect("evaluates");
    let answer = runtime
        .eval(
            "for (let i = 0; i < 50; i++) eval('(function () { return ' + i + '; })()');
             (() => { const f = weak.deref(); return f === undefined || f() === 'weak'; })()
             && cells.get(key)",
        )
        .expect("evaluates");
    assert_eq!(answer, Completion::String("value".into()));
    runtime.collect_garbage();
    let answer = runtime.eval("weak.deref() === undefined && cells.get(key)");
    assert_eq!(
        answer.expect("evaluates"),
        Completion::String("value".into())
    );
    assert_eq!(number(&mut runtime, CHECK), 1_799_970_000.0);
}
