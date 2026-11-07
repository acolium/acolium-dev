//! Bootstrap uses the reserved name/length atoms and an exact two-slot native
//! function layout. Both properties remain ordinary observable own properties.

use acro_ecma::{Completion, Limits, Runtime};

fn check(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    assert_eq!(runtime.eval(script).expect("evaluate"), Completion::Bool(true));
}

#[test]
fn native_function_names_and_lengths_keep_their_descriptors() {
    check(r#"
        const functions = [
            [Array.prototype.push, 'push', 1],
            [Array.prototype.pop, 'pop', 0],
            [Array.prototype.shift, 'shift', 0],
            [Function.prototype.call, 'call', 1],
            [Object.prototype.toString, 'toString', 0]
        ];
        let correct = true;
        for (const [fn, expectedName, expectedLength] of functions) {
            const n = Object.getOwnPropertyDescriptor(fn, 'name');
            const l = Object.getOwnPropertyDescriptor(fn, 'length');
            if (!n || !l || n.value !== expectedName || l.value !== expectedLength ||
                n.writable || n.enumerable || !n.configurable ||
                l.writable || l.enumerable || !l.configurable) {
                correct = false;
            }
        }
        correct
    "#);
}

#[test]
fn native_functions_remain_extensible_and_property_updates_work() {
    check(r#"
        const fn = Array.prototype.push;
        fn.custom = 47;
        Object.defineProperty(fn, 'name', { value: 'append', configurable: true });
        fn.custom === 47 && fn.name === 'append' && fn.length === 1 &&
            Object.keys(fn).join() === 'custom'
    "#);
}
