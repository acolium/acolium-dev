//! A call through a name that a `with` object provides passes that object as `this`; other
//! names inside a `with` pass undefined (ECMA-262 9.1.1.2.10, 13.3.6.1).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn with_object_is_the_receiver() {
    evaluates_to(
        "var o = { f() { return this === o; } }; var r; with (o) { r = f(); } r",
        "true",
    );
    evaluates_to(
        "var o = { f(...a) { return this === o && a.length; } }; var r; \
         with (o) { r = f(...[1, 2]); } r",
        "2",
    );
    evaluates_to(
        "var inner = { g() { return this === inner; } }; var r; \
         with ({}) { with (inner) { r = g(); } } r",
        "true",
    );
}

#[test]
fn other_names_get_an_undefined_receiver() {
    evaluates_to(
        "function f() { 'use strict'; return this; } var r; with ({}) { r = f(); } String(r)",
        "undefined",
    );
}
