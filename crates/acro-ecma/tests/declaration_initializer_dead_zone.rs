//! A lexical binding stays in its temporal dead zone until its own initializer has run, so a
//! read inside the initializer or a pattern default throws a ReferenceError (ECMA-262 14.3.1).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn throws_reference_error(body: &str) {
    evaluates_to(
        &format!("try {{ {body}; 'no error' }} catch (e) {{ e.constructor.name }}"),
        "ReferenceError",
    );
}

#[test]
fn reads_inside_the_initializer_throw() {
    throws_reference_error("{ let x = x + 1; }");
    throws_reference_error("(function () { const x = x; })()");
    throws_reference_error("{ let [a = a] = []; }");
    throws_reference_error("{ const { b = b } = {}; }");
    throws_reference_error("{ let { [c]: c } = {}; }");
    throws_reference_error("for (let i = i; ; ) break");
    throws_reference_error("try { throw []; } catch ([d = d]) {}");
    throws_reference_error("for (let [e = e] of [[]]) {}");
    throws_reference_error("(function ([f = f]) {})([])");
}

#[test]
fn reads_after_the_initializer_see_the_value() {
    evaluates_to("let y = 1; y + 1", "2");
    evaluates_to("let [z = 3] = []; z", "3");
    evaluates_to("class K { static m() { return K; } } K.m() === K", "true");
}
