//! Destructured parameters bind in order with the defaults (ECMA-262 10.2.11): a later default
//! sees an earlier pattern's names, an earlier default sees a later pattern's names in the dead
//! zone, and with parameter expressions the body's `var`s, functions and direct-eval `var`s live
//! in an environment of their own that closures in the parameters do not see.
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(completion) => completion.to_js_string(),
        Err(error) => format!("ERR {error}"),
    }
}

#[test]
fn patterns_bind_before_later_defaults() {
    let cases = [
        ("function f({x}, y = x) { return y } f({x: 1})", "1"),
        ("function f({x = 1}, y = x) { return y } f({})", "1"),
        ("function f([a], b = a, c = b) { return c } f([1])", "1"),
        (
            "function f(a = () => b, {b} = {b: 3}) { return a() } f()",
            "3",
        ),
        (
            "var n = 0; function f({x = (n = n * 10 + 1)}, y = (n = n * 10 + 2)) { return n } f({})",
            "12",
        ),
        (
            "function f(a = b, {b}) {} try { f(undefined, {b: 1}) } catch (e) { e.constructor.name }",
            "ReferenceError",
        ),
        (
            "function f({a = b}, b) {} try { f({}, 1) } catch (e) { e.constructor.name }",
            "ReferenceError",
        ),
        (
            "function* g({x}, y = x) { yield y } g({x: 5}).next().value",
            "5",
        ),
        ("var f = ({x}, y = x) => y; f({x: 6})", "6"),
        (
            "async function f({x}, y = x) { return y } var r; f({x: 7}).then(v => r = v); 0",
            "0",
        ),
        ("function f(...[a, b = a]) { return b } f(8)", "8"),
    ];
    for (source, expected) in cases {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn body_declarations_are_hidden_from_parameter_closures() {
    let cases = [
        (
            "function f({x}, g = () => x) { var x = 9; return g() } f({x: 1})",
            "1",
        ),
        (
            "function f({x = 2, g = () => x}) { var x = 9; return g() } f({})",
            "2",
        ),
        (
            "function f([a], g = () => a) { var a = 5; return [g(), a].join() } f([2])",
            "2,5",
        ),
        (
            "var o = {p: 1}; function f({p}, g = () => p) { function p() {} return g() } f(o)",
            "1",
        ),
        (
            "var x = 'outer'; function f({b = () => x}) { var x = 'inner'; return b() } f({})",
            "outer",
        ),
        (
            "function f({a}, b = () => a) { eval('var a = 4'); return [b(), a].join() } f({a: 3})",
            "3,4",
        ),
        (
            "function f(a, b = () => a) { eval('var a = 4'); return [b(), a].join() } f(3)",
            "3,4",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn pattern_names_are_parameter_names() {
    let cases = [
        ("function f({x}) { let x } 0", "ERR"),
        ("function f(x, {x}) {} 0", "ERR"),
        ("function f({x}, ...x) {} 0", "ERR"),
        (
            "function f({arguments}) { return arguments } f({arguments: 1})",
            "1",
        ),
        (
            "function f({x}) { { function x() {} } return typeof x } f({x: 1})",
            "number",
        ),
    ];
    for (source, expected) in cases {
        let result = eval(source);
        if expected == "ERR" {
            assert!(result.starts_with("ERR"), "{source} => {result}");
        } else {
            assert_eq!(result, expected, "{source}");
        }
    }
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval("var r; (async function ({x}, y = x) { return y })({x: 7}).then(v => r = v)")
        .expect("evaluates");
    assert_eq!(runtime.eval("r").expect("reads"), Completion::Number(7.0));
}
