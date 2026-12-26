//! Constructors supplied to TypedArray.from/of and species must return a typed array.
use acro_ecma::{Limits, Runtime};

fn check(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{script}");
}

#[test]
fn from_rejects_a_non_typed_array_result() {
    check(
        r#"
        let threw = false;
        function Bad(length) { return {length}; }
        try { Uint8Array.from.call(Bad, [1, 2]); }
        catch (error) { threw = error instanceof TypeError; }
        threw
        "#,
    );
    check(
        r#"
        let threw = false;
        function Bad(length) { return {length}; }
        try { BigInt64Array.from.call(Bad, [1n]); }
        catch (error) { threw = error instanceof TypeError; }
        threw
        "#,
    );
}

#[test]
fn of_rejects_a_non_typed_array_result() {
    check(
        r#"
        let threw = false;
        function Bad(length) { return {length}; }
        try { Uint8Array.of.call(Bad, 1, 2); }
        catch (error) { threw = error instanceof TypeError; }
        threw
        "#,
    );
    check(
        r#"
        let threw = false;
        function Bad(length) { return {length}; }
        try { BigInt64Array.of.call(Bad, 1n); }
        catch (error) { threw = error instanceof TypeError; }
        threw
        "#,
    );
}

#[test]
fn of_rejects_short_typed_array_result() {
    check(
        r#"
        let threw = false;
        function Short(length) { return new Uint8Array(0); }
        try { Uint8Array.of.call(Short, 3); }
        catch (error) { threw = error instanceof TypeError; }
        threw
        "#,
    );
}

#[test]
fn custom_constructor_can_return_sufficient_typed_array() {
    check(
        r#"
        function Good(length) { return new Uint8Array(length); }
        const result = Uint8Array.of.call(Good, 3, 4);
        result.length === 2 && result[0] === 3 && result[1] === 4
        "#,
    );
}
