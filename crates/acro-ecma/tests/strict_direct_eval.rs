//! A direct `eval(...)` from strict code runs strict eval code (ECMA-262 13.3.6.1 step 6.a,
//! 19.2.1.1), whose declarations stay in a variable environment of their own.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn strict_callers_run_strict_eval_code() {
    evaluates_to(
        "'use strict'; eval('var leaked = 1; function f() {}'); typeof leaked + typeof f",
        "undefinedundefined",
    );
    evaluates_to("'use strict'; let x; eval('var x = 2; x')", "2");
    evaluates_to(
        "'use strict'; var r; try { eval('undeclared = 1'); } catch (e) { r = e.name; } r",
        "ReferenceError",
    );
}

#[test]
fn indirect_and_sloppy_calls_are_unchanged() {
    evaluates_to(
        "'use strict'; (0, eval)('var shared = 1'); typeof shared",
        "number",
    );
    evaluates_to("eval('var shared = 1'); typeof shared", "number");
    // A callee named `eval` that is not %eval% is an ordinary call.
    evaluates_to(
        "'use strict'; var calls = 0; globalThis.eval = function (s) { calls++; return this; }; \
         (eval('x') === undefined) + ':' + calls",
        "true:1",
    );
}

#[test]
fn strict_eval_code_is_parsed_as_strict() {
    for code in [
        "var public = 1;",
        "function f() { eval = 42; }",
        "(function (eval) {})",
        "(function () { arguments = 10; })",
        "010",
    ] {
        let script = format!(
            "'use strict'; var r = 'none'; try {{ eval({code:?}); }} catch (e) {{ r = e.name; }} r"
        );
        evaluates_to(&script, "SyntaxError");
    }
}
