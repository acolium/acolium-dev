//! A method's parameters are inside the method: `super` property references, and `super()`
//! in a derived constructor, are valid in their defaults (ECMA-262 15.4.1, 15.7.1).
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
fn super_in_method_parameter_defaults() {
    evaluates_to(
        "var o = { __proto__: {x: 3}, m(a = super.x) { return a; } }; o.m()",
        "3",
    );
    evaluates_to(
        "class A { get x() { return 7; } } \
         class B extends A { m(a = super.x) { return a; } } new B().m()",
        "7",
    );
    evaluates_to(
        "class A { constructor(a) { this.a = a; } } \
         class B extends A { constructor(x = super(5)) {} } new B().a",
        "5",
    );
}

#[test]
fn super_outside_methods_is_still_an_error() {
    syntax_error("function f(a = super.x) {}");
    syntax_error("var o = { m(a = super()) {} };");
    syntax_error("class A { m(a = super()) {} }");
}
