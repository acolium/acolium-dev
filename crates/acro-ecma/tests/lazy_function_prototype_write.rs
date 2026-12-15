//! A function's `prototype` is an own property from creation, even when created lazily: an
//! assignment before the first read replaces it, keeps its attributes, and a generator
//! function's write is not refused by the inherited read-only `prototype` (ECMA-262 10.2.5,
//! 27.3.4).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn first_writes_replace_the_lazy_prototype() {
    evaluates_to("function* f() {} f.prototype = 5; String(f.prototype)", "5");
    evaluates_to(
        "async function* f() {} f.prototype = 6; String(f.prototype)",
        "6",
    );
    evaluates_to(
        "function f() {} f.prototype = 3; \
         var d = Object.getOwnPropertyDescriptor(f, 'prototype'); \
         [d.value, d.writable, d.enumerable, d.configurable].join()",
        "3,true,false,false",
    );
}

#[test]
fn generators_fall_back_to_the_intrinsic_prototype() {
    evaluates_to(
        "var g = function* () {}; var GP = Object.getPrototypeOf(g).prototype; \
         g.prototype = null; Object.getPrototypeOf(g()) === GP",
        "true",
    );
}
