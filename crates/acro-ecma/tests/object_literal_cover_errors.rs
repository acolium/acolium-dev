//! Object literal early errors that apply only when the literal is not an assignment pattern:
//! a CoverInitializedName `{a = 1}` and a repeated `__proto__: value` (ECMA-262 13.2.5.1).
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn syntax_error(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(script) {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("{script}\n=> expected SyntaxError, got {other:?}"),
    }
}

#[test]
fn literals_that_stay_expressions_are_errors() {
    for script in [
        "({ a = 1 });",
        "({ a = 1 }).a;",
        "function f() {} f({ a = 1 });",
        "({ __proto__: null, other: null, '__proto__': null });",
        "({ __proto__: null, __proto__: null });",
        "[{ a = 1 }];",
    ] {
        syntax_error(script);
    }
}

#[test]
fn literals_that_become_patterns_are_valid() {
    let cases = [
        ("var a; ({ a = 1 } = {}); a", "1"),
        ("var a; for ({ a = 2 } of [{}]) ; a", "2"),
        ("var a; [{ a = 3 }] = [{}]; a", "3"),
        ("var a; ({ x: { a = 7 } } = { x: {} }); a", "7"),
        ("var f = ({ a = 1 }) => a; f({})", "1"),
        (
            "var a, b; ({ __proto__: a, __proto__: b } = {}); a === b",
            "true",
        ),
        (
            "var __proto__ = 2; var o = { __proto__, __proto__ }; o.__proto__",
            "2",
        ),
        (
            "({ __proto__: null, __proto__() {} }) instanceof Object",
            "false",
        ),
    ];
    for (script, expected) in cases {
        evaluates_to(script, expected);
    }
}
