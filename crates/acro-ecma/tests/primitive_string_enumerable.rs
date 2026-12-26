//! `propertyIsEnumerable` on a primitive string sees the properties of its wrapper object
//! (ECMA-262 20.1.3.4 step 2).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn characters_are_enumerable_and_length_is_not() {
    for (receiver, key, expected) in [
        ("'ab'", "1", "true"),
        ("'ab'", "'0'", "true"),
        ("'ab'", "2", "false"),
        ("'ab'", "'length'", "false"),
        ("12", "0", "false"),
        ("true", "'toString'", "false"),
    ] {
        evaluates_to(
            &format!("Object.prototype.propertyIsEnumerable.call({receiver}, {key})"),
            expected,
        );
    }
}
