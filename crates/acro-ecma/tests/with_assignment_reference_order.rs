//! Inside `with`, an assignment or `var` initializer resolves its name before evaluating the
//! value, so the object chosen then takes the write (ECMA-262 13.15.2, 14.3.2.1).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn assignment_writes_to_the_object_resolved_first() {
    evaluates_to(
        "var x = 0; var scope = { x: 1 }; with (scope) { x = (delete scope.x, 2); } \
         scope.x + ' ' + x",
        "2 0",
    );
    evaluates_to(
        "var x = 0; var scope = {}; with (scope) { x = (scope.x = 2, 1); } scope.x + ' ' + x",
        "2 1",
    );
}

#[test]
fn var_initializer_writes_to_the_object_resolved_first() {
    evaluates_to(
        "var obj = { t: 1 }; with (obj) { var t = delete obj.t; } obj.t + ' ' + t",
        "true undefined",
    );
    evaluates_to(
        "var o = {}; with (o) { var u = 3; } u + ' ' + o.u",
        "3 undefined",
    );
}
