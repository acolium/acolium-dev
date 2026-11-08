//! TypedArray coercion, per-element locale calls and resized-buffer indexing.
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
fn to_locale_string_calls_each_elements_method() {
    truth(
        r#"
        const old = Number.prototype.toLocaleString;
        Number.prototype.toLocaleString = function () { return 'n' + String(this); };
        let actual;
        try { actual = new Uint8Array([4, 5]).toLocaleString(); }
        finally { Number.prototype.toLocaleString = old; }
        actual === 'n4,n5';
        "#,
    );
}

#[test]
fn to_locale_string_propagates_user_exceptions() {
    truth(
        r#"
        const marker = {};
        const old = Number.prototype.toLocaleString;
        Number.prototype.toLocaleString = function () { throw marker; };
        let caught;
        try { new Uint8Array([7]).toLocaleString(); }
        catch (error) { caught = error; }
        finally { Number.prototype.toLocaleString = old; }
        caught === marker;
        "#,
    );
}

#[test]
fn shrink_during_locale_callback_keeps_original_length_but_empty_missing_items() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 4 });
        const array = new Uint8Array(buffer);
        array.set([1, 2, 3, 4]);
        const old = Number.prototype.toLocaleString;
        Number.prototype.toLocaleString = function () {
            buffer.resize(0);
            return 'first';
        };
        let actual;
        try { actual = array.toLocaleString(); }
        finally { Number.prototype.toLocaleString = old; }
        actual === 'first,,,';
        "#,
    );
}

#[test]
fn join_renders_resized_out_of_bounds_items_as_empty_fields() {
    truth(
        r#"
        const buffer = new ArrayBuffer(3, { maxByteLength: 3 });
        const array = new Uint8Array(buffer);
        array.set([1, 2, 3]);
        array.join({ toString() { buffer.resize(0); return '-'; } }) === '--';
        "#,
    );
}

#[test]
fn index_of_and_last_index_of_skip_absent_typed_array_indices() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 4 });
        const array = new Uint8Array(buffer);
        const first = array.indexOf(undefined, {
            valueOf() { buffer.resize(0); return 0; }
        });
        const last = array.lastIndexOf(undefined);
        first === -1 && last === -1 && array.includes(undefined);
        "#,
    );
}
