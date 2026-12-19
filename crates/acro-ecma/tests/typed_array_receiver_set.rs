//! Integer-indexed exotic [[Set]]: canonical numeric keys and Receiver identity.
use acro_ecma::{Completion, Limits, Runtime};

fn truth(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result: Completion = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{source}");
}

#[test]
fn reflect_set_direct_typed_array_converts_and_succeeds_for_invalid_indices() {
    truth(
        r#"
        const array = new Uint8Array([7]);
        let calls = 0;
        const value = { valueOf() { ++calls; return 11; } };
        const valid = Reflect.set(array, '0', value);
        const invalid = Reflect.set(array, '-1', value) &&
            Reflect.set(array, '1.5', value) &&
            Reflect.set(array, '-0', value);
        valid && invalid && array[0] === 11 && calls === 4 &&
            !Object.prototype.hasOwnProperty.call(array, '-1');
        "#,
    );
}

#[test]
fn inherited_valid_index_sets_receiver_without_converting_value() {
    truth(
        r#"
        const array = new Uint8Array([7]);
        const receiver = Object.create(array);
        let calls = 0;
        const value = { valueOf() { ++calls; return 11; } };
        const result = Reflect.set(receiver, '0', value);
        result && calls === 0 && array[0] === 7 &&
            Object.prototype.hasOwnProperty.call(receiver, '0') &&
            receiver[0] === value;
        "#,
    );
}

#[test]
fn inherited_invalid_numeric_index_does_not_coerce_or_invoke_setter() {
    truth(
        r#"
        const array = new Uint8Array([7]);
        const receiver = Object.create(array);
        let calls = 0;
        let setterCalls = 0;
        Object.defineProperty(Uint8Array.prototype, '-1', {
            set(_) { ++setterCalls; }, configurable: true
        });
        let success = false;
        try {
            const value = { valueOf() { ++calls; return 11; } };
            success = Reflect.set(receiver, '-1', value);
        } finally {
            delete Uint8Array.prototype['-1'];
        }
        success && calls === 0 && setterCalls === 0 &&
            !Object.prototype.hasOwnProperty.call(receiver, '-1');
        "#,
    );
}

#[test]
fn reflect_set_with_alternate_receiver_uses_ordinary_set() {
    truth(
        r#"
        const array = new Uint8Array([7]);
        const receiver = {};
        const value = {};
        const success = Reflect.set(array, '0', value, receiver);
        success && array[0] === 7 && receiver[0] === value;
        "#,
    );
}

#[test]
fn reflect_set_invalid_with_alternate_receiver_succeeds_without_coercion() {
    truth(
        r#"
        const array = new BigInt64Array([7n]);
        const receiver = {};
        let calls = 0;
        const value = { valueOf() { ++calls; return 1n; } };
        const success = Reflect.set(array, '99', value, receiver) &&
            Reflect.set(array, '-1', value, receiver);
        success && calls === 0 && !Object.prototype.hasOwnProperty.call(receiver, '99');
        "#,
    );
}

#[test]
fn inherited_valid_index_respects_non_extensible_receiver() {
    truth(
        r#"
        const array = new Uint8Array([7]);
        const receiver = Object.preventExtensions(Object.create(array));
        const success = Reflect.set(receiver, '0', 9);
        let threw = false;
        try {
            (function () { 'use strict'; receiver[0] = 9; })();
        } catch (error) { threw = error instanceof TypeError; }
        !success && threw && array[0] === 7;
        "#,
    );
}

#[test]
fn assignment_through_typed_array_prototype_uses_receiver_for_valid_index() {
    truth(
        r#"
        const target = new Uint8Array([4]);
        const receiver = Object.create(target);
        let calls = 0;
        let setterCalls = 0;
        Object.defineProperty(Uint8Array.prototype, '0', {
            set(_) { ++setterCalls; }, configurable: true
        });
        let result = false;
        try {
            const value = { valueOf() { ++calls; return 9; } };
            receiver[0] = value;
            result = target[0] === 4 && receiver[0] === value &&
                Object.prototype.hasOwnProperty.call(receiver, '0');
        } finally {
            delete Uint8Array.prototype['0'];
        }
        result && calls === 0 && setterCalls === 0;
        "#,
    );
}

#[test]
fn assignment_through_typed_array_prototype_ignores_invalid_numeric_index() {
    truth(
        r#"
        const target = new Uint8Array([4]);
        const receiver = Object.create(target);
        let calls = 0;
        const value = { valueOf() { ++calls; return 9; } };
        // An uncached numeric index takes the indexed prototype-walk path.
        receiver[123456] = value;
        // Negative canonical numeric keys take the named property path.
        receiver['-1'] = value;
        calls === 0 &&
            !Object.prototype.hasOwnProperty.call(receiver, '123456') &&
            !Object.prototype.hasOwnProperty.call(receiver, '-1');
        "#,
    );
}
