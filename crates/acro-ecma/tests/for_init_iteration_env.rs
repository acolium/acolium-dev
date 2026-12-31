//! A `for` loop with a `let` declaration copies its bindings into a fresh environment after
//! the initializer, before the first test, so closures created in the initializer keep the
//! initial environment (ECMA-262 14.7.4.2 ForLoopEvaluation, 14.7.4.3 ForBodyEvaluation).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn initializer_closures_keep_the_initial_environment() {
    evaluates_to(
        "var before, test, body, incr; var run = true; \
         for (let x = 'outside', _ = before = function () { return x; }; \
              run && (x = 'inside', test = function () { return x; }); \
              incr = function () { return x; }) \
           body = function () { return x; }, run = false; \
         [before(), test(), body(), incr()].join()",
        "outside,inside,inside,inside",
    );
}

#[test]
fn iterations_still_get_their_own_bindings() {
    evaluates_to(
        "var fs = []; for (let i = 0; i < 3; i++) fs.push(() => i); fs.map(f => f()).join()",
        "0,1,2",
    );
    evaluates_to(
        "var get; for (let i = 0, g = () => i; i < 2; i++) get = g; get()",
        "0",
    );
}
