//! Captured bindings and recursive frame handoffs use the same checked paths
//! after a shallow-environment lookup specialization.

use acro_ecma::{Completion, Limits, Runtime};

fn passes(source: &str) {
    assert_eq!(
        Runtime::new(Limits::default())
            .expect("runtime")
            .eval(source)
            .expect("evaluation"),
        Completion::Bool(true),
    );
}

#[test]
fn nested_closures_read_outer_bindings_across_multiple_depths() {
    passes(
        r#"
        function outer(a) {
            let b = 1;
            return function next(c) {
                let d = 2;
                return function deeper(e) {
                    let f = 3;
                    return function inner(g) {
                        return a + b + c + d + e + f + g;
                    };
                };
            };
        }
        const first = outer(10)(20)(30);
        const second = outer(1)(2)(3);
        first(4) === 70 && first(5) === 71 &&
        second(4) === 16 && second(5) === 17
        "#,
    );
}

#[test]
fn shared_and_independent_nested_mutable_bindings_stay_distinct() {
    passes(
        r#"
        function outer() {
            let a = 0;
            function middle() {
                let b = 0;
                return v => {
                    a += v;
                    b += v;
                    return a * 100 + b;
                };
            }
            return [middle(), middle()];
        }
        const pair = outer();
        pair[0](1) === 101 &&
        pair[1](2) === 302 &&
        pair[0](3) === 604
        "#,
    );
}

#[test]
fn call_return_and_exception_unwind_preserve_caller_state() {
    passes(
        r#"
        function recur(n) {
            if (n === 0) return 0;
            return 1 + recur(n - 1);
        }
        function throwDeep(n) {
            if (n === 0) throw new Error('caught');
            return throwDeep(n - 1);
        }
        let caught = false;
        try { throwDeep(14); }
        catch (e) { caught = e.message === 'caught'; }
        const calls = [];
        for (let i = 0; i < 60; i++) calls.push(() => i);
        let sum = 0;
        for (const fn of calls) sum += fn();
        caught && recur(120) === 120 &&
        sum === 1770 && calls[0]() === 0 && calls[59]() === 59
        "#,
    );
}
