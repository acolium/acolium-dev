//! A body `var arguments` does not replace the arguments object: the variable starts with it
//! (ECMA-262 10.2.11 steps 15-18 and 27-28).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn var_arguments_starts_with_the_arguments_object() {
    evaluates_to(
        "function f(a) { var arguments; return arguments.length; } f(1, 2)",
        "2",
    );
    evaluates_to(
        "function f() { return typeof arguments; var arguments; } f()",
        "object",
    );
    evaluates_to(
        "function f(a) { var arguments = 3; return arguments; } f(1, 2)",
        "3",
    );
    evaluates_to(
        "function f() { function arguments() {} return typeof arguments; } f()",
        "function",
    );
    evaluates_to("function f(arguments) { return arguments; } f(4)", "4");
}

#[test]
fn body_declarations_do_not_hide_arguments_from_defaults() {
    evaluates_to(
        "var args; var f = function (x = args = arguments) { let arguments; }; f(undefined, 2); args.length",
        "2",
    );
    evaluates_to(
        "var f = function (x = arguments) { function arguments() {} return typeof x; }; f()",
        "object",
    );
    evaluates_to(
        "var f = function (x = 1) { let arguments = 3; return arguments; }; f()",
        "3",
    );
    evaluates_to(
        "function f(a = 1, {b}) { let arguments = 2; return arguments; } f(1, {})",
        "2",
    );
}
