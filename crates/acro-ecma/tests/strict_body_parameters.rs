//! A `'use strict'` directive in a function body makes the parameter list and the function's
//! own name strict code, and is illegal after a non-simple list; arrow parameters are always
//! unique (ECMA-262 15.1.1, 15.2.1, 15.3.1).
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn syntax_error(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(script) {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("{script}\n=> expected SyntaxError, got {other:?}"),
    }
}

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn strict_body_constrains_name_and_parameters_retroactively() {
    for script in [
        "function eval() { 'use strict'; }",
        "function arguments() { 'use strict'; }",
        "(function eval() { 'use strict'; });",
        "function f(eval) { 'use strict'; }",
        "function f(a, arguments) { 'use strict'; }",
        "function f(a, a) { 'use strict'; }",
        "void { set x(eval) { 'use strict'; } };",
        "((eval) => { 'use strict'; });",
    ] {
        syntax_error(script);
    }
}

#[test]
fn use_strict_needs_a_simple_parameter_list_in_arrows() {
    for script in [
        "var f = (a = 0) => { 'use strict'; };",
        "var f = ([a]) => { 'use strict'; };",
        "var f = ({a}) => { 'use strict'; };",
        "var f = (a, ...rest) => { 'use strict'; };",
        "var f = async (a = 1) => { 'use strict'; };",
        "var f = (x, ...x) => 1;",
        "var f = (x, x) => 1;",
    ] {
        syntax_error(script);
    }
}

#[test]
fn sloppy_functions_without_directives_are_unchanged() {
    evaluates_to("function f(eval) { return eval; } f(4)", "4");
    evaluates_to("function f(a, a) { return a; } f(1, 2)", "2");
    evaluates_to("((a, b = 2) => a + b)(1)", "3");
    evaluates_to("((a) => { 'use strict'; return a; })(5)", "5");
}
