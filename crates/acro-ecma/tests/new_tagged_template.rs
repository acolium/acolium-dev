//! A tagged template binds tighter than `new`: `new tag`x`` constructs the tag's result
//! (ECMA-262 13.3 MemberExpression : MemberExpression TemplateLiteral).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn new_constructs_the_tagged_result() {
    evaluates_to(
        "function C(x) { this.a = x; } var strings; \
         var tag = function (s) { strings = s; return C; }; var i = new tag`first`; \
         (i instanceof C) + ' ' + strings[0] + ' ' + i.a",
        "true first undefined",
    );
    evaluates_to(
        "function C(x) { this.a = x; } var tag = function () { return C; }; new tag`x`(5).a",
        "5",
    );
    evaluates_to(
        "var o = { t() { return function D() { this.d = 1; }; } }; new o.t`z`().d",
        "1",
    );
}
