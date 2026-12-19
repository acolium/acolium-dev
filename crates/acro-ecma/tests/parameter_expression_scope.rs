//! With parameter expressions, a function's body declarations live in their own environment:
//! closures in defaults do not see body `var`s, and a body `var` starts with the value of the
//! parameter of its name (ECMA-262 10.2.11 step 28).
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn default_closures_do_not_see_body_vars() {
    evaluates_to(
        "var x = 'outside'; var pp, pb; \
         function f(_ = pp = function () { return x; }) { \
           var x = 'inside'; pb = function () { return x; }; } \
         f(); pp() + ' ' + pb()",
        "outside inside",
    );
    evaluates_to(
        "var x = 'outside'; var probe; \
         var g = (_ = probe = () => x) => { var x = 'inside'; }; g(); probe()",
        "outside",
    );
}

#[test]
fn body_vars_start_from_their_parameters() {
    let cases = [
        ("function f(a, b = 1) { var a; return a; } f(5)", "5"),
        ("function f(a = 2) { var a = a * 3; return a; } f()", "6"),
        ("function f(a = 1) { var b; return b; } f()", "undefined"),
        (
            "function f(a = 1) { function a() {} return typeof a; } f()",
            "function",
        ),
        (
            "var f = function g(a = 1) { var g; return typeof g; }; f()",
            "undefined",
        ),
        (
            "function f(a = 1) { var c = a + 1; return () => c; } f(4)()",
            "5",
        ),
        (
            "function f(a = 1) { var arguments; return arguments.length; } f(1, 2)",
            "2",
        ),
    ];
    for (script, expected) in cases {
        evaluates_to(script, expected);
    }
}

#[test]
fn lexical_body_declarations_may_not_redeclare_parameters() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval("function f(a = 1) { let a; }") {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("expected SyntaxError, got {other:?}"),
    }
}
