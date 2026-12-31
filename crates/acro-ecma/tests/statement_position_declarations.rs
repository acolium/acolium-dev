//! Statement positions (if branches, loop bodies, labelled bodies, `with`) accept neither a
//! class declaration nor a labelled function (ECMA-262 14.6.1, 14.7.1.1, 14.13.1).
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
fn class_declarations_are_not_statements() {
    for script in [
        "if (true) class C {}",
        "if (false) ; else class C {}",
        "while (false) class C {}",
        "do class C {} while (false)",
        "for (;false;) class C {}",
        "for (var x in {}) class C {}",
        "for (var x of []) class C {}",
        "label: class C {}",
        "with ({}) class C {}",
    ] {
        syntax_error(script);
    }
}

#[test]
fn labelled_functions_are_not_statements() {
    for script in [
        "if (false) l1: l2: function f() {}",
        "if (true) ; else l1: function f() {}",
        "while (false) l1: l2: function f() {}",
        "do l1: function f() {} while (false)",
        "for (;false;) l1: function f() {}",
        "for (var x of []) l1: function f() {}",
        "with ({}) l1: function f() {}",
        "'use strict'; l1: l2: function f() {}",
    ] {
        syntax_error(script);
    }
}

#[test]
fn labelled_functions_and_labelled_statements_remain_valid_elsewhere() {
    // Annex B keeps a labelled function valid in a sloppy statement list.
    evaluates_to("l1: l2: function f() { return 1; } f()", "1");
    evaluates_to(
        "var n = 0; outer: while (true) { n++; break outer; } n",
        "1",
    );
    evaluates_to("if (true) l1: { 'kept' }", "kept");
}
