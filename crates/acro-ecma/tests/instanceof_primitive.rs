//! OrdinaryHasInstance returns false for a primitive before it reads the constructor's
//! `prototype` (ECMA-262 7.3.21 steps 3-4).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn primitives_are_not_instances_and_prototype_is_not_read() {
    evaluates_to(
        "Function.prototype.prototype = true; 0 instanceof Function.prototype",
        "false",
    );
    evaluates_to(
        "var reads = 0; var F = function () {}.bind(); var G = new Proxy(function () {}, \
         { get(t, k) { if (k === 'prototype') reads++; return t[k]; } }); \
         (1 instanceof G) + ' ' + reads",
        "false 0",
    );
    evaluates_to(
        "function F() {} F.prototype = 3; try { ({}) instanceof F; 'no' } catch (e) { e.name }",
        "TypeError",
    );
}
