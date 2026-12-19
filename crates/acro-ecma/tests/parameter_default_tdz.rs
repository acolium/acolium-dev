//! Parameters of a list with defaults are bound in order: a default that reads its own
//! parameter, a later one or the rest parameter throws a ReferenceError (ECMA-262 10.2.11).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn defaults_reading_unbound_parameters_throw() {
    for head in ["a = b, b", "a = a", "a = r, ...r", "a, b = c, c = 1"] {
        let script = format!(
            "var n = 0; function f({head}) {{ n++; }} \
             try {{ f(); 'no' }} catch (e) {{ e.name + n }}"
        );
        evaluates_to(&script, "ReferenceError0");
        let arrow = format!("var g = ({head}) => 1; try {{ g(); 'no' }} catch (e) {{ e.name }}");
        evaluates_to(&arrow, "ReferenceError");
    }
}

#[test]
fn bound_parameters_and_body_keep_their_values() {
    evaluates_to(
        "function f(a, b = a + 1, c) { return [a, b, c].join(); } f(1, undefined, 3)",
        "1,2,3",
    );
    evaluates_to(
        "function f(a = 1, ...r) { return a + r.length; } f(undefined, 2, 3)",
        "3",
    );
    evaluates_to("function f(a = () => b, b = 2) { return a(); } f()", "2");
    evaluates_to("function f(a = 1) { var a; return a; } f()", "1");
    evaluates_to("function f(a = 1) { a++; return a; } f(5)", "6");
    evaluates_to(
        "function f(a = 1, b = a) { return () => a + b; } f(undefined, 4)()",
        "5",
    );
}
