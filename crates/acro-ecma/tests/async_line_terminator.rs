//! `async` followed by a line terminator does not start an async function: it is an
//! identifier reference, and the `function` on the next line is its own declaration
//! (ECMA-262 15.8 [no LineTerminator here]).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn async_on_its_own_line_is_an_identifier() {
    evaluates_to(
        "try { async\nfunction foo() {} 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
    evaluates_to(
        "var async = 1; async\nfunction h() {} \
         (Object.getPrototypeOf(h) === Function.prototype) + ' ' + async",
        "true 1",
    );
}

#[test]
fn async_on_the_same_line_declares_an_async_function() {
    evaluates_to(
        "async function g() {} Object.getPrototypeOf(g) === Function.prototype",
        "false",
    );
}
