//! A parenthesized assignment target is not an identifier reference, so it does not name an
//! anonymous function, and a parenthesized literal is not a destructuring pattern
//! (ECMA-262 13.15.1, 13.15.2).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn parenthesized_names_do_not_name_functions() {
    evaluates_to(
        "var fn; (fn) = function () {}; JSON.stringify(fn.name)",
        "\"\"",
    );
    evaluates_to("var fn; ((fn)) = () => 1; JSON.stringify(fn.name)", "\"\"");
    evaluates_to("var f; (f) ??= class {}; JSON.stringify(f.name)", "\"\"");
    evaluates_to("var fn; fn = function () {}; fn.name", "fn");
    evaluates_to("var g = (function () {}); g.name", "g");
}

#[test]
fn parenthesized_literals_are_not_patterns() {
    for script in ["({}) = 1", "([a]) = 1", "(({})) = 1"] {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let error = runtime.eval(script).expect_err(script);
        assert!(
            error.to_string().contains("SyntaxError"),
            "{script}: {error}"
        );
    }
    evaluates_to("var a; [(a)] = [1]; a", "1");
    evaluates_to("var o = {}; (o.x) = 3; o.x", "3");
}
