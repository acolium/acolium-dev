//! A script may not lexically declare a non-configurable global property such as
//! `undefined` (ECMA-262 16.1.7 GlobalDeclarationInstantiation step 3.d). Nested scopes may.
//! The error is not an early one: it is thrown when the script is instantiated.
use acro_ecma::{EvalError, Limits, Runtime};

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
            matches!(&error, EvalError::Thrown { name, .. } if name == "SyntaxError"),
            "{script}: {error}"
        );
    }
}

#[test]
fn the_restricted_global_check_depends_on_the_global_at_run_time() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    // A host-defined configurable global may be shadowed; once it is made non-configurable,
    // the same declaration is refused.
    runtime
        .eval("Object.defineProperty(globalThis, 'hostValue', { value: 1, configurable: true })")
        .expect("defines");
    runtime.eval("let hostValue = 2;").expect("may shadow");
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval("Object.defineProperty(globalThis, 'hostValue', { value: 1 })")
        .expect("defines");
    let error = runtime.eval("let hostValue = 2;").expect_err("refused");
    assert!(
        matches!(&error, EvalError::Thrown { name, .. } if name == "SyntaxError"),
        "{error}"
    );
}

#[test]
fn nested_and_var_declarations_are_allowed() {
    evaluates_to("{ let undefined = 3; undefined }", "3");
    evaluates_to("function f() { let NaN = 2; return NaN; } f()", "2");
    evaluates_to("var undefined; typeof undefined", "undefined");
}
