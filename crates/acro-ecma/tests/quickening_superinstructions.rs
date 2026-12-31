//! Exercise fused instruction dispatch across repeated calls and nonnumeric type transitions.
//! These tests run the actual compiler and interpreter, including fused load/arithmetic.

use acro_ecma::{Completion, Limits, Runtime};

fn evaluate(source: &str) -> Completion {
    Runtime::new(Limits::default())
        .expect("runtime")
        .eval(source)
        .expect("evaluation")
}

#[test]
fn fused_arithmetic_preserves_observable_nonnumeric_conversions() {
    assert_eq!(
        evaluate(
            r#"
            let calls = 0;
            const numberLike = { valueOf() { calls++; return 7; } };
            function add(a, b) { return a + b; }
            function sub(a, b) { return a - b; }
            function mul(a, b) { return a * b; }
            function div(a, b) { return a / b; }
            const hot = add(3, 4) === 7 && sub(9, 4) === 5 &&
                        mul(3, 4) === 12 && div(9, 3) === 3;
            const flipped = add('x', 4) === 'x4' &&
                            sub(numberLike, 3) === 4 &&
                            mul(numberLike, 2) === 14 &&
                            div(numberLike, 2) === 3.5;
            const back = add(7, 8) === 15 && sub(7, 8) === -1 &&
                         mul(7, 8) === 56 && div(8, 2) === 4;
            hot && flipped && back && calls === 3
        "#
        ),
        Completion::Bool(true)
    );
}

#[test]
fn fused_arithmetic_preserves_throw_and_catch_semantics() {
    assert_eq!(
        evaluate(
            r#"
            let count = 0;
            const bad = { valueOf() { count++; throw new Error('expected'); } };
            function calculate(input) { return 30 - input; }
            calculate(3);
            let caught = false;
            try { calculate(bad); } catch (error) {
                caught = error.message === 'expected';
            }
            caught && count === 1 && calculate(8) === 22
        "#
        ),
        Completion::Bool(true)
    );
}

#[test]
fn fused_load_store_and_loop_arithmetic_keep_results() {
    assert_eq!(
        evaluate(
            r#"
            let sum = 0;
            for (let i = 0; i < 2500; i++) {
                const value = i;
                sum += value * 2;
            }
            sum === 6247500 && (function (x) {
                let a = x;
                let b = a;
                return b;
            })(17) === 17
        "#
        ),
        Completion::Bool(true)
    );
}

#[test]
fn fused_load_immediate_does_not_truncate_large_integer_literals() {
    assert_eq!(
        evaluate(
            r#"
            function f() { let large = 2147483647; let small = 32767; return large - small; }
            f() === 2147450880
        "#
        ),
        Completion::Bool(true)
    );
}

#[test]
fn constant_load_store_fusion_preserves_primitive_values() {
    assert_eq!(
        evaluate(
            r#"
            function f() {
                const fractional = 1.5;
                const text = 'value:';
                return text + fractional;
            }
            f()
        "#
        ),
        Completion::String("value:1.5".into())
    );
}
