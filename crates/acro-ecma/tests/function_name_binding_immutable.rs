//! A named function expression's own name binding is immutable: assigning it throws a
//! TypeError in strict code and is ignored in sloppy code (ECMA-262 9.1.1.1.5, 15.2.5).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn strict_writes_to_the_function_name_throw() {
    for body in ["g = 1", "g++", "(() => { g = 1; })()"] {
        let script = format!(
            "'use strict'; var f = function g() {{ {body}; }}; \
             try {{ f(); 'no' }} catch (e) {{ e.name }}"
        );
        evaluates_to(&script, "TypeError");
    }
}

#[test]
fn sloppy_writes_to_the_function_name_are_ignored() {
    for body in ["g = 1", "g++", "(() => { g = 1; })()"] {
        let script = format!("var f = function g() {{ {body}; return typeof g; }}; f()");
        evaluates_to(&script, "function");
    }
    evaluates_to(
        "var f = function g() { var g = 2; g = 3; return g; }; f()",
        "3",
    );
}
