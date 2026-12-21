//! The parameters and the body given to `Function` must each parse alone, so neither can close
//! or comment out the text between them (ECMA-262 20.2.1.1.1 steps 14 to 17).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn parts_that_only_parse_together_are_rejected() {
    for (params, body) in [
        ("/*", "*/) {"),
        ("//", ") {"),
        ("a = `", "` ) {"),
        (") { var x = function (", "} "),
        ("x = function (", "}) {"),
        ("a) { }, function (b", ""),
    ] {
        evaluates_to(
            &format!("try {{ new Function({params:?}, {body:?}); 'ok' }} catch (e) {{ e.name }}"),
            "SyntaxError",
        );
    }
}

#[test]
fn complete_parts_are_accepted() {
    evaluates_to("new Function('a', 'b = 2', 'return a + b')(1)", "3");
    evaluates_to("new Function('a, b', 'return a * b')(3, 4)", "12");
    evaluates_to("new Function('a // first', 'return a')(5)", "5");
    evaluates_to("new Function('/* none */', '// nothing')()", "undefined");
    evaluates_to(
        "new Function('{ a }', '[b]', 'return a + b')({ a: 1 }, [2])",
        "3",
    );
}
