//! Block functions named `arguments` (ECMA-262 10.2.11 step 32 and Annex B.3.2.1). The function is
//! assigned to the binding of the arguments object, unless a parameter has the name.

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn the_function_replaces_the_implicit_arguments_object() {
    for (source, expected) in [
        (
            "(function () {
                const before = typeof arguments;
                { var inside = typeof arguments; function arguments() {} }
                return [before, inside, typeof arguments].join();
            })()",
            "object,function,function",
        ),
        (
            "(function (a) { { function arguments() {} } a = 2; return typeof arguments + a; })(1)",
            "function2",
        ),
        (
            "(function (...rest) { { function arguments() {} } return typeof arguments; })(1)",
            "function",
        ),
        (
            "({ m() { { function arguments() {} } return typeof arguments; } }).m()",
            "function",
        ),
        (
            "[...(function* () { { function arguments() {} } yield typeof arguments; })()][0]",
            "function",
        ),
        (
            "(function () { with ({ arguments: 1 }) { function arguments() {} } return typeof arguments; })()",
            "function",
        ),
        (
            "(function () { switch (1) { case 1: function arguments() {} } return typeof arguments; })()",
            "function",
        ),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn a_closure_sees_the_assignment() {
    let source = "(function () {
        const read = () => arguments;
        const before = read();
        { function arguments() { return 42; } }
        return [typeof before, typeof read(), read() === before, read()()].join();
    })()";
    assert_eq!(eval(source), "object,function,false,42");
}

#[test]
fn a_parameter_of_the_name_is_kept() {
    for (parameters, arguments, expected) in [
        ("arguments", "1", "number"),
        ("...arguments", "1", "object"),
        ("{ arguments }", "{ arguments: 1 }", "number"),
        ("[arguments]", "[1]", "number"),
        ("arguments = 1", "", "number"),
    ] {
        let source = format!(
            "(function ({parameters}) {{ {{ function arguments() {{}} }} return typeof arguments; }})({arguments})"
        );
        assert_eq!(eval(&source), expected, "{source}");
    }
}

#[test]
fn a_block_that_does_not_run_assigns_nothing() {
    let source = "(function () { if (false) { function arguments() {} } return arguments[0]; })(7)";
    assert_eq!(eval(source), "7");
}

#[test]
fn parameter_expressions_keep_the_arguments_object() {
    // The body has a variable environment of its own.
    let source = "(function (read = () => arguments) {
        const before = typeof arguments;
        { function arguments() {} }
        return [before, typeof read(), typeof arguments].join();
    })()";
    assert_eq!(eval(source), "object,object,function");
}

#[test]
fn an_arrow_function_does_not_assign_to_the_enclosing_function() {
    let source = "(function () {
        const inner = (() => { { function arguments() {} } return typeof arguments; })();
        return [inner, typeof arguments].join();
    })()";
    assert_eq!(eval(source), "function,object");
    let source = "(() => { { function arguments() {} } return typeof arguments; })()
        + typeof arguments";
    assert_eq!(eval(source), "functionundefined");
}

#[test]
fn direct_eval_shares_the_binding() {
    for (source, expected) in [
        (
            "(function () {
                const before = eval('typeof arguments');
                { function arguments() {} }
                return [before, eval('typeof arguments')].join();
            })()",
            "object,function",
        ),
        (
            "(function () { eval('{ function arguments() {} }'); return typeof arguments; })()",
            "function",
        ),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn a_lexical_declaration_is_not_assigned() {
    for (source, expected) in [
        (
            "(function () { let arguments = 1; { function arguments() {} } return typeof arguments; })()",
            "number",
        ),
        (
            "(function () { { let arguments = 1; { function arguments() {} } } return typeof arguments; })()",
            "object",
        ),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn strict_code_refuses_the_name() {
    let source = "(function () { 'use strict'; { function arguments() {} } })()";
    assert!(eval(source).contains("SyntaxError"));
}

#[test]
fn global_code_declares_an_ordinary_variable() {
    assert_eq!(
        eval(
            "var before = typeof arguments; { function arguments() {} } before + typeof arguments"
        ),
        "undefinedfunction"
    );
}
