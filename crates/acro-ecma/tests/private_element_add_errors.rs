//! Adding private elements: a non-extensible object takes none, and an object takes a class's
//! private accessor only once (ECMA-262 7.3.31 PrivateFieldAdd, 7.3.32
//! PrivateMethodOrAccessorAdd).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

const BASE: &str = "class Base { constructor(o) { return o; } } ";

#[test]
fn private_accessors_initialize_once() {
    for element in ["get #p() {}", "set #p(v) {}", "get #p() {} set #p(v) {}"] {
        let script = format!(
            "{BASE} class C extends Base {{ {element} }} var o = {{}}; new C(o); \
             try {{ new C(o); 'no' }} catch (e) {{ e.name }}"
        );
        evaluates_to(&script, "TypeError");
    }
    evaluates_to(
        "class C { get #p() { return 1; } set #p(v) {} m() { return this.#p; } } new C().m()",
        "1",
    );
}

#[test]
fn non_extensible_objects_take_no_private_elements() {
    for element in ["#f = 1;", "#m() {}", "get #a() {}", "set #a(v) {}"] {
        let script = format!(
            "{BASE} class C extends Base {{ {element} }} \
             try {{ new C(Object.preventExtensions({{}})); 'no' }} catch (e) {{ e.name }}"
        );
        evaluates_to(&script, "TypeError");
    }
    evaluates_to(
        "class C { #f = 2; constructor() { Object.freeze(this); } g() { return this.#f; } } \
         new C().g()",
        "2",
    );
}
