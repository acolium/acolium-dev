//! The callee of `new` is a MemberExpression, which includes private members and `new.target`
//! but no optional chain (ECMA-262 13.3), and an arrow function in a `for` head is parsed
//! without the `in` operator (ECMA-262 15.3).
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
    let error = runtime
        .eval(script)
        .err()
        .unwrap_or_else(|| panic!("{script} was accepted"));
    let text = error.to_string();
    assert!(text.contains("SyntaxError"), "{script} => {text}");
}

#[test]
fn new_accepts_private_members_and_new_target() {
    evaluates_to(
        "class A { #C = class { constructor(x) { this.x = x; } }; m() { return new this.#C(7).x; } } \
         new A().m()",
        "7",
    );
    evaluates_to(
        "function F(depth) { this.depth = depth; if (depth < 2) return new new.target(depth + 1); } \
         new F(0).depth",
        "2",
    );
    evaluates_to(
        "function F() { return new new.target.Inner; } F.Inner = function () { this.i = 1; }; \
         new F().i",
        "1",
    );
}

#[test]
fn new_rejects_an_optional_chain_callee() {
    for script in [
        "class C {} new C?.();",
        "class C {} new C?.x;",
        "const o = { C: class {} }; new o?.C();",
        "const o = { C: class {} }; new o?.['C']();",
        "class C {} new new C()?.x;",
    ] {
        is_syntax_error(script);
    }
    evaluates_to("class C { x = 1 } new C()?.x", "1");
    evaluates_to("class C { static D = class { y = 2 } } new C.D()?.y", "2");
}

#[test]
fn arrow_in_a_for_head_takes_no_in_operator() {
    is_syntax_error("for (x => 0 in 1;;) break;");
    is_syntax_error("for (async x => 0 in 1;;) break;");
    is_syntax_error("for (var f = x => 0 in 1;;) break;");
    evaluates_to(
        "var n = 0; for (var f = x => (x in [1]); n < 1; n++) {} f(0)",
        "true",
    );
    evaluates_to("(x => x in [1])(0)", "true");
}
