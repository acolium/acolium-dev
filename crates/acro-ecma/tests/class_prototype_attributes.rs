//! A class constructor's `prototype` is neither writable, enumerable nor configurable
//! (ECMA-262 15.7.14 step 16), unlike an ordinary function's.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn class_prototype_is_read_only() {
    evaluates_to(
        "class C {} var d = Object.getOwnPropertyDescriptor(C, 'prototype'); \
         [d.writable, d.enumerable, d.configurable].join()",
        "false,false,false",
    );
    evaluates_to(
        "class D {} var p = D.prototype; D.prototype = 1; D.prototype === p",
        "true",
    );
    evaluates_to(
        "'use strict'; class E {} try { E.prototype = 1; 'no' } catch (e) { e.name }",
        "TypeError",
    );
    evaluates_to(
        "function f() {} Object.getOwnPropertyDescriptor(f, 'prototype').writable",
        "true",
    );
}
