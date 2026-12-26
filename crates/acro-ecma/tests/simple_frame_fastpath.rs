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

#[test]
fn native_callbacks_use_plain_sloppy_and_generic_frames_correctly() {
    passes(
        r#"
        const values = [1, 2, 3, 4];
        const doubled = values.map(function (n) { return n * 2; });
        const total = doubled.reduce((a, b) => a + b, 0);
        const boxed = values.map(function (n) {
            return this.valueOf() + n;
        }, 12);
        const object = { base: 7 };
        const own = values.map(function (n) { return this.base + n; }, object);
        const strict = values.map(function (n) {
            'use strict';
            return this === undefined ? n : -1;
        });
        const global = values.map(function (n) {
            return this === globalThis ? n : -1;
        });
        total === 20 && boxed.join(',') === '13,14,15,16' &&
        own.join(',') === '8,9,10,11' && strict.join(',') === '1,2,3,4' &&
        global.join(',') === '1,2,3,4'
        "#,
    );
}

#[test]
fn native_callback_errors_and_nested_reentry_preserve_frame_state() {
    passes(
        r#"
        let count = 0;
        function sum(n) {
            return [n, n + 1].reduce((a, b) => a + b, 0);
        }
        const outer = [1, 2, 3].map(function (n) {
            count++;
            return sum(n);
        });
        class NotCallable {}
        let refused = false;
        try { [1].map(NotCallable); }
        catch (e) { refused = e instanceof TypeError; }
        let caught = false;
        try { [1, 2, 3].forEach(function (n) {
            if (n === 2) throw new Error('callback');
        }); } catch (e) { caught = e.message === 'callback'; }
        refused && caught && count === 3 && outer.join(',') === '3,5,7' &&
        sum(5) === 11
        "#,
    );
}

#[test]
fn closure_prototype_kinds_and_captures_stay_distinct() {
    passes(
        r#"
        function outer(x) {
            return [
                () => x,
                async function () { return x; },
                function* () { yield x; },
                async function* () { yield x; }
            ];
        }
        const first = outer(11);
        const second = outer(29);
        const types = [
            function () {},
            async function () {},
            function* () {},
            async function* () {}
        ];
        first.every((fn, i) => Object.getPrototypeOf(fn) ===
            Object.getPrototypeOf(types[i])) &&
        first[0]() === 11 && second[0]() === 29 &&
        first[2]().next().value === 11 && second[2]().next().value === 29
        "#,
    );
}
