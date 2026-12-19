//! IsLooselyEqual converts an object operand with ToPrimitive and no preferred type, so
//! `Symbol.toPrimitive` sees the hint "default" (ECMA-262 7.2.14 steps 11-12).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn equality_uses_the_default_hint() {
    let object =
        "var hints = []; var o = { [Symbol.toPrimitive](h) { hints.push(h); return 1; } };";
    for comparison in [
        "o == 1",
        "1 == o",
        "o == '1'",
        "o == Symbol.iterator",
        "o == 1n",
    ] {
        evaluates_to(&format!("{object} {comparison}; hints.join()"), "default");
    }
    evaluates_to("var d = new Date(0); d == d.toString()", "true");
    evaluates_to("({ valueOf() { return 2; } }) == 2", "true");
}
