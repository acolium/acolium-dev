//! `let` is an identifier in sloppy code wherever it does not start a lexical declaration
//! (ECMA-262 14.3.1, 14.7.5 lookahead restrictions, 13.1.1 strict reservation).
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
fn sloppy_let_is_an_identifier() {
    evaluates_to("var let = 3; let", "3");
    evaluates_to("var let = 1; let + 1", "2");
    evaluates_to("var n = 0; for (let in {a: 1}) n++; n", "1");
    evaluates_to("var let; if (false) let\n{} 'ok'", "ok");
    evaluates_to("function f(let) { return let; } f(5)", "5");
}

#[test]
fn let_declarations_still_parse() {
    evaluates_to("let a = 1, [b] = [2], {c} = {c: 3}; a + b + c", "6");
    evaluates_to("let\nx = 4; x", "4");
}

#[test]
fn strict_and_lexical_let_bindings_are_errors() {
    for script in [
        "'use strict'; var let;",
        "'use strict'; let = 1;",
        "let let = 1;",
        "const let = 1;",
        "let [let] = [];",
        "if (true) let [a] = [1];",
    ] {
        syntax_error(script);
    }
}

#[test]
fn sloppy_yield_and_let_are_identifier_references_everywhere() {
    evaluates_to("var yield = 2; ({yield}).yield", "2");
    evaluates_to("yield: 1; 3", "3");
    evaluates_to("var f = yield => yield + 1; f(1)", "2");
    evaluates_to("let: 4", "4");
    evaluates_to("if (1) let: 5", "5");
    evaluates_to("var let = 7; ({let}).let", "7");
    evaluates_to("var f = let => let; f(8)", "8");
    evaluates_to("var yield; [{yield}] = [{yield: 9}]; yield", "9");
}

#[test]
fn reserved_yield_and_let_shorthands_are_errors() {
    for script in [
        "function* g() { ({yield}); }",
        "'use strict'; ({let});",
        "'use strict'; ({yield});",
        "if (1) let: function f() {}",
    ] {
        syntax_error(script);
    }
}
