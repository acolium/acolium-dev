//! A script may not lexically declare a non-configurable global property such as
//! `undefined` (ECMA-262 16.1.7 GlobalDeclarationInstantiation step 3.d). Nested scopes may.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn script_lexical_restricted_globals_are_syntax_errors() {
    for script in ["let undefined;", "const NaN = 1;", "class Infinity {}"] {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let error = runtime.eval(script).expect_err(script);
        assert!(
            error.to_string().contains("SyntaxError"),
            "{script}: {error}"
        );
    }
}

#[test]
fn nested_and_var_declarations_are_allowed() {
    evaluates_to("{ let undefined = 3; undefined }", "3");
    evaluates_to("function f() { let NaN = 2; return NaN; } f()", "2");
    evaluates_to("var undefined; typeof undefined", "undefined");
}
