//! Runtime TypeErrors from property definition and deletion: `delete` converts its base to an
//! object (ECMA-262 13.5.1.2), and class elements use DefinePropertyOrThrow (10.2.8).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn throws(script: &str, name: &str) {
    let wrapped = format!("try {{ {script}; 'no' }} catch (e) {{ e.name }}");
    evaluates_to(&wrapped, name);
}

#[test]
fn delete_of_a_nullish_base_throws() {
    throws("delete null.x", "TypeError");
    throws("var base; delete base[0]", "TypeError");
    throws("delete Object[0][0]", "TypeError");
    evaluates_to("var o = null; delete o?.x", "true");
    evaluates_to("delete 1..x", "true");
}
