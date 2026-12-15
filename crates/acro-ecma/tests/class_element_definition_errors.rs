//! Class methods and accessors are defined with DefinePropertyOrThrow: a static element named
//! `prototype` by a computed key cannot redefine the constructor's property (ECMA-262 10.2.8).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn static_computed_prototype_elements_throw() {
    for element in [
        "static ['prototype']() {}",
        "static *['prototype']() {}",
        "static get ['prototype']() {}",
        "static set ['prototype'](v) {}",
    ] {
        let script = format!("try {{ class C {{ {element} }} 'no' }} catch (e) {{ e.name }}");
        evaluates_to(&script, "TypeError");
    }
    evaluates_to("var o = { get ['x']() { return 1; } }; o.x", "1");
    evaluates_to("class C { static ['m']() { return 2; } } C.m()", "2");
}
