//! Every part of a class is strict code, including the heritage and the computed keys, which run
//! in the frame of the function around the class (ECMA-262 11.2.2).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

const TRY: &str = "function attempt(f) { try { f(); return 'no error'; } catch (e) { return e.name; } } \
                   var frozen = Object.freeze({ x: 1 });";

#[test]
fn failed_stores_and_deletes_in_class_heads_throw() {
    for part in [
        "class A { [frozen.x = 4]() {} }",
        "class A { [frozen['x'] = 4]() {} }",
        "class A { static [delete frozen.x] = 1; }",
        "class A { [undeclared_name = 'k']() {} }",
        "class A extends (frozen.x = 4, Object) {}",
        "(class { [frozen.x = 4]() {} })",
        "class A { m() {} [class B { [frozen.x = 4]() {} }]() {} }",
    ] {
        let expected = if part.contains("undeclared") {
            "ReferenceError"
        } else {
            "TypeError"
        };
        evaluates_to(
            &format!("{TRY} attempt(function () {{ {part} }})"),
            expected,
        );
    }
}

#[test]
fn code_around_a_class_stays_sloppy() {
    evaluates_to(
        &format!(
            "{TRY} attempt(function () {{ frozen.x = 2; class A {{ [1]() {{}} }} frozen.x = 3; \
             class B {{ [2]() {{}} }} delete frozen.x; made_here = 5; }}) + ' ' + made_here"
        ),
        "no error 5",
    );
}
