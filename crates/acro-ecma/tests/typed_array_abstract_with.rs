//! Abstract TypedArray construction semantics and resize-sensitive .with().
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
}

fn truth(source: &str) {
    assert_eq!(eval(source).to_js_string(), "true", "{source}");
}

#[test]
fn abstract_typed_array_has_construct_but_rejects_direct_construction() {
    truth(
        r#"
        const Abstract = Object.getPrototypeOf(Uint8Array);
        let failed = false;
        try { new Abstract(); } catch (error) { failed = error instanceof TypeError; }
        failed && typeof Abstract.from === 'function';
        "#,
    );
}

#[test]
fn abstract_from_propagates_iterator_and_length_getter_failures() {
    truth(
        r#"
        const Abstract = Object.getPrototypeOf(Uint8Array);
        const marker = {};
        const iteratorSource = {};
        Object.defineProperty(iteratorSource, Symbol.iterator, {
            get() { throw marker; }
        });
        const lengthSource = {};
        Object.defineProperty(lengthSource, 'length', {
            get() { throw marker; }
        });
        let first = false;
        let second = false;
        try { Abstract.from(iteratorSource); } catch (error) { first = error === marker; }
        try { Abstract.from(lengthSource); } catch (error) { second = error === marker; }
        first && second;
        "#,
    );
}

#[test]
fn typed_array_with_validates_against_length_after_growth() {
    truth(
        r#"
        const buffer = new ArrayBuffer(2, { maxByteLength: 5 });
        const array = new Int8Array(buffer);
        array[0] = 11;
        array[1] = 22;
        const result = array.with(4, {
            valueOf() { buffer.resize(5); return 9; }
        });
        array.length === 5 && result.length === 2 &&
        result[0] === 11 && result[1] === 22;
        "#,
    );
}

#[test]
fn typed_array_with_allows_zero_length_output_after_growth() {
    truth(
        r#"
        const buffer = new ArrayBuffer(0, { maxByteLength: 1 });
        const array = new Uint8Array(buffer);
        const result = array.with(0, {
            valueOf() { buffer.resize(1); return 123; }
        });
        result.length === 0 && array.length === 1;
        "#,
    );
}

#[test]
fn typed_array_with_rejects_index_invalidated_by_shrink() {
    truth(
        r#"
        const buffer = new ArrayBuffer(2, { maxByteLength: 2 });
        const array = new Uint8Array(buffer);
        let caught = false;
        try {
            array.with(-1, {
                valueOf() { buffer.resize(1); return 123; }
            });
        } catch (error) { caught = error instanceof RangeError; }
        caught;
        "#,
    );
}
