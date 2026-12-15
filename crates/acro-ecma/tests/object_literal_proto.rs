//! `__proto__: value` in an object literal sets the prototype with [[SetPrototypeOf]], not
//! through an inherited setter; a shorthand or method named `__proto__` is an own property
//! (ECMA-262 13.2.5.5, B.3.1).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn proto_properties_set_the_prototype_directly() {
    let cases = [
        (
            "Object.getPrototypeOf({ __proto__: null }) === null",
            "true",
        ),
        (
            "var p = {}; Object.getPrototypeOf({ '__proto__': p }) === p",
            "true",
        ),
        ("({ __proto__: 1 }) instanceof Object", "true"),
        ("({ __proto__: 1 }).hasOwnProperty('__proto__')", "false"),
        (
            "Object.defineProperty(Object.prototype, '__proto__', \
               { set() { throw new Error('setter'); } }); \
             var p = {}; var o = { __proto__: p }; \
             (Object.getPrototypeOf(o) === p) + ' ' + o.hasOwnProperty('__proto__')",
            "true false",
        ),
    ];
    for (script, expected) in cases {
        evaluates_to(script, expected);
    }
}

#[test]
fn shorthand_methods_and_accessors_are_own_properties() {
    let cases = [
        (
            "var __proto__ = 2; var o = { __proto__ }; o.hasOwnProperty('__proto__') + ' ' + o.__proto__",
            "true 2",
        ),
        (
            "var o = { __proto__() { return 4; } }; o.hasOwnProperty('__proto__') + ' ' + o.__proto__()",
            "true 4",
        ),
        ("({ __proto__() {} }).__proto__.name", "__proto__"),
        ("({ get __proto__() { return 5; } }).__proto__", "5"),
        ("({ ['__proto__']: 6 }).hasOwnProperty('__proto__')", "true"),
    ];
    for (script, expected) in cases {
        evaluates_to(script, expected);
    }
}
