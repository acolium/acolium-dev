//! Early errors in loop heads, catch clauses, `delete`, arrows and async methods
//! (ECMA-262 14.7.4.1, 14.7.5.1, 14.15.1, 13.5.1.1, 15.3.1, 15.8.1).
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn syntax_error(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(script) {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("{script}\n=> expected SyntaxError, got {other:?}"),
    }
}

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn loop_heads_reject_conflicts_comma_objects_and_async_of() {
    for script in [
        "for (let x; false; ) { var x; }",
        "for (const x = 0; false; ) { var x; }",
        "for (let x in {}) { var x; }",
        "for (const x of []) { var x; }",
        "for (let [a, b] of []) { var b; }",
        "for (var x of [], []) {}",
        "for (let x of [], []) {}",
        "var x; for (x of [], []) {}",
        "var async; for (async of [1]) ;",
    ] {
        syntax_error(script);
    }
}

#[test]
fn catch_parameters_and_delete_and_arrow_line_breaks() {
    for script in [
        "try {} catch (x) { let x; }",
        "try {} catch ([x]) { const x = 1; }",
        "function f() { try {} catch (e) { function e() {} } }",
        "'use strict'; delete x;",
        "'use strict'; delete ((x));",
        "var f = x\n=> x;",
        "var f = ()\n=> {};",
        "({ async\n foo() {} })",
    ] {
        syntax_error(script);
    }
}

#[test]
fn valid_neighbours_still_evaluate() {
    evaluates_to(
        "var n = 0; for (let x of [1, 2]) { var y = x; n += y; } n",
        "3",
    );
    evaluates_to("var s = 0; for (var x of [1, 2]) s += x; s", "3");
    evaluates_to(
        "var r; try { throw 1; } catch (e) { var e = 2; r = e; } r",
        "2",
    );
    evaluates_to("var o = { a: 1 }; delete o.a", "true");
    evaluates_to("var async = [7]; for ((async) of [[8]]) ; async[0]", "8");
    evaluates_to(
        "class C { async\n m() { return 9; } } typeof new C().async + new C().m()",
        "undefined9",
    );
    evaluates_to(
        "var t = 0; async function f() { for await (async of [1]) t = async; } 1",
        "1",
    );
}
