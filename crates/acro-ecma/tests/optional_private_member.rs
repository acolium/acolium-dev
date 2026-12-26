//! `object?.#name` reads a private member when the object is not nullish, and ends the chain
//! with undefined otherwise (ECMA-262 13.3.9 OptionalChain : ?. PrivateIdentifier).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn is_syntax_error(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let error = runtime.eval(script).expect_err(script);
    assert!(
        error.to_string().contains("SyntaxError"),
        "{script}: {error}"
    );
}

#[test]
fn optional_private_reads_and_calls() {
    evaluates_to(
        "class C { #m = 1; static f(o) { return o?.#m; } } C.f(new C()) + ' ' + C.f(null)",
        "1 undefined",
    );
    evaluates_to(
        "class C { #m() { return this === c; } static f(o) { return o?.c?.#m(); } } \
         var c = new C(); C.f({ c }) + ' ' + C.f({})",
        "true undefined",
    );
    evaluates_to(
        "class C { #m() { return this; } static f(o) { return (o?.#m)(); } } \
         var c = new C(); C.f(c) === c",
        "true",
    );
    evaluates_to(
        "class C { #x = 1; static f(o) { return o?.#x.toString(); } } \
         C.f(undefined) + ' ' + C.f(new C())",
        "undefined 1",
    );
    evaluates_to(
        "class C { #x = 2; static f(o) { return o?.#x; } } try { C.f({}); 'no' } \
         catch (e) { e.name }",
        "TypeError",
    );
}

#[test]
fn optional_private_early_errors() {
    is_syntax_error("class C { #x; static f(o) { delete o?.#x; } }");
    is_syntax_error("class C { #x; static f(o) { o?.#x = 1; } }");
    is_syntax_error("class C { static f(o) { return o?.#y; } }");
}
