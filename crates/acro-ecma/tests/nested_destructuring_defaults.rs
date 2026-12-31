//! A nested array or object literal with an initializer inside a destructuring assignment
//! target is an AssignmentElement with a default (ECMA-262 13.15.5).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn nested_pattern_defaults_apply_when_undefined() {
    evaluates_to("[ {} = 1 ] = [{}]; 'ok'", "ok");
    evaluates_to("var a; [ {a} = {a: 3} ] = []; a", "3");
    evaluates_to("var a; ({x: [a] = [4]} = {}); a", "4");
    evaluates_to("var a, b; [[a] = [5], {b} = {b: 6}] = []; a + b", "11");
    evaluates_to("var a; [[a] = [7]] = [[8]]; a", "8");
}
