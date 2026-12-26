//! Escaped spellings of reserved and contextual words (ECMA-262 12.7.2): an escaped
//! contextual word is an identifier and never acts as its keyword, and reserved words stay
//! reserved however they are spelled.
use acro_ecma::{Limits, Runtime};

fn rejects(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let error = runtime
        .eval(source)
        .expect_err("source must be rejected")
        .to_string();
    assert!(error.contains("SyntaxError"), "{source}\n=> {error}");
}

fn evaluates_to(source: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let value = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    assert_eq!(value.to_js_string(), expected, "{source}");
}

#[test]
fn escaped_contextual_words_never_act_as_keywords() {
    for source in [
        r"\u0061sync function f() {}",
        r"void \u0061sync function f() {}",
        r"\u0061sync () => {}",
        r"({ \u0061sync m() {} })",
        r"({ \u0067et m() {} })",
        r"({ s\u0065t m(v) {} })",
        r"class C { st\u0061tic m() {} }",
        r"class C { \u0061sync* m() {} }",
        r"for (var x o\u0066 []) ;",
        r"function f() { new.t\u0061rget; }",
    ] {
        rejects(source);
    }
}

#[test]
fn reserved_words_stay_reserved_when_escaped() {
    for source in [
        r"var \u0065num = 1;",
        "var enum = 1;",
        r"var x = ({ \u0065num }) => {};",
        r"var x = { \u0065num } = { enum: 42 };",
        r#""use strict"; var x = ({ \u0069mplements }) => {};"#,
        r#""use strict"; var x = ({ st\u0061tic }) => {};"#,
        r"class st\u0061tic {}",
        r"var C = class st\u0061tic {};",
        r"class l\u0065t {}",
    ] {
        rejects(source);
    }
}

#[test]
fn escaped_words_that_are_identifiers_here_still_bind() {
    evaluates_to(r"this.let = 7; l\u0065t", "7");
    evaluates_to(r"yi\u0065ld: { 1 } 'ok'", "ok");
    evaluates_to(r"var \u0061sync = 3; \u0061sync", "3");
    evaluates_to(
        r"var o = { \u0067et: 1, st\u0061tic: 2 }; o.get + o.static",
        "3",
    );
    evaluates_to("var enumerable = 1; ({ enum: 2 }).enum + enumerable", "3");
}
