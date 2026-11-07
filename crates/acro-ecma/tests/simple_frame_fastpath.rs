//! Ordinary direct-closure entry must match generic frame setup under changing call forms.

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
fn strict_sloppy_arrow_and_object_receivers_keep_this_semantics() {
    passes(
        r#"
        function sloppy() { return this === globalThis; }
        function strict() { 'use strict'; return this === undefined; }
        const arrow = () => typeof this;
        const object = {
            value: 42,
            method: function() { return this.value; }
        };
        sloppy() && strict() && object.method() === 42 &&
        arrow() === typeof this && sloppy.call(null)
        "#,
    );
}

#[test]
fn simple_calls_and_generic_argument_materialization_agree() {
    passes(
        r#"
        function simple(a, b) { return a + b; }
        function withArguments(a) { return arguments[0] + arguments.length; }
        function withRest(a, ...tail) { return a + tail.length + tail[0]; }
        simple(3, 4) === 7 && simple(5) !== simple(5, 2) &&
        withArguments(8, 12) === 10 && withRest(4, 9, 6) === 15
        "#,
    );
}

#[test]
fn recursive_calls_and_exception_unwind_keep_frames_consistent() {
    passes(
        r#"
        function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
        function raises(n) {
            if (n === 0) throw new Error('done');
            return raises(n - 1);
        }
        let caught = false;
        try { raises(12); } catch (e) { caught = e.message === 'done'; }
        caught && fib(15) === 610 && fib(10) === 55
        "#,
    );
}

#[test]
fn retained_closures_and_class_call_refusals_remain_correct() {
    passes(
        r#"
        const fs = [];
        for (let i = 0; i < 50; i++) {
            fs.push(() => i);
        }
        class C {}
        let refused = false;
        try { C(); } catch (e) { refused = e instanceof TypeError; }
        refused && fs[0]() === 0 && fs[12]() === 12 && fs[49]() === 49 &&
        fs.length === 50
        "#,
    );
}

#[test]
fn cached_closure_shape_keeps_independent_function_descriptors() {
    passes(
        r#"
        const callbacks = [];
        for (let i = 0; i < 300; i++) {
            callbacks.push(function saved(a) { return a + i; });
        }
        const first = callbacks[0];
        const last = callbacks[299];
        const name = Object.getOwnPropertyDescriptor(first, 'name');
        const length = Object.getOwnPropertyDescriptor(first, 'length');
        Object.defineProperty(first, 'name', {
            value: 'changed',
            configurable: true
        });
        first.name === 'changed' && last.name === 'saved' &&
        first.length === 1 && last.length === 1 &&
        name.value === 'saved' && name.configurable === true &&
        name.enumerable === false && name.writable === false &&
        length.value === 1 && length.configurable === true &&
        length.enumerable === false && length.writable === false &&
        first(1) === 1 && last(1) === 300
        "#,
    );
}
