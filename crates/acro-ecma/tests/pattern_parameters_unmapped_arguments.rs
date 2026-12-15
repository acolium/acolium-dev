//! A destructured parameter makes the parameter list not simple, so the arguments object is
//! unmapped (ECMA-262 10.2.11 step 22).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn destructured_parameters_unmap_arguments() {
    evaluates_to(
        "var v; function d(a, [b]) { arguments[0] = 2; v = a; } d(1, []); v",
        "1",
    );
    evaluates_to(
        "function d(a, { b }) { a = 5; return arguments[0]; } d(1, {})",
        "1",
    );
}

#[test]
fn simple_parameters_stay_mapped() {
    evaluates_to(
        "var v; function d(a, b) { arguments[0] = 2; v = a; } d(1, []); v",
        "2",
    );
}
