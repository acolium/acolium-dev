//! Array rest patterns collect into a bounded, GC-rooted result array.
use acro_ecma::{Limits, Runtime};

fn check(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{script}");
}

#[test]
fn rest_collects_large_iterables_in_order() {
    check(
        r#"
        const input = Array.from({ length: 2048 }, (_, i) => i);
        const [...rest] = input;
        rest.length === 2048 && rest[0] === 0 &&
            rest[1024] === 1024 && rest[2047] === 2047
        "#,
    );
}

#[test]
fn nested_rest_keeps_objects_live_during_iteration() {
    check(
        r#"
        const input = Array.from({ length: 512 }, (_, i) => ({ value: i }));
        const [...{ 0: first, 511: last, length: len }] = input;
        len === 512 && first.value === 0 && last.value === 511
        "#,
    );
}

#[test]
fn iterator_step_throw_does_not_close_already_done_rest_record() {
    check(
        r#"
        let closed = 0;
        const iterable = {
            [Symbol.iterator]() {
                return {
                    next() { throw new Error("step failed"); },
                    return() { closed++; return { done: true }; }
                };
            }
        };
        let caught = false;
        try { const [...rest] = iterable; }
        catch (error) { caught = error.message === "step failed"; }
        caught && closed === 0
        "#,
    );
}
