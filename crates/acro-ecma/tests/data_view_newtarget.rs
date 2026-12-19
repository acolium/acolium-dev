//! DataView constructor must observe newTarget.prototype before its final
//! buffer bounds check; the getter can resize the backing ArrayBuffer.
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
fn reflect_construct_respects_custom_data_view_prototype() {
    truth(
        r#"
        const Target = function Target() {};
        const prototype = { marker: 'custom' };
        Target.prototype = prototype;
        const view = Reflect.construct(DataView, [new ArrayBuffer(3)], Target);
        // The unrelated prototype does not inherit DataView.prototype's getter.
        const getLength = Object.getOwnPropertyDescriptor(DataView.prototype, 'byteLength').get;
        Object.getPrototypeOf(view) === prototype &&
            view.byteLength === undefined &&
            getLength.call(view) === 3;
        "#,
    );
}

#[test]
fn prototype_getter_shrink_invalidates_explicit_view_length() {
    truth(
        r#"
        const buffer = new ArrayBuffer(3, { maxByteLength: 3 });
        const Target = function() {}.bind(null);
        let gets = 0;
        Object.defineProperty(Target, 'prototype', {
            get() {
                gets++;
                buffer.resize(2);
                return undefined;
            }
        });
        let caught = false;
        try { Reflect.construct(DataView, [buffer, 1, 2], Target); }
        catch (error) { caught = error instanceof RangeError; }
        caught && gets === 1;
        "#,
    );
}

#[test]
fn prototype_getter_shrink_invalidates_view_offset() {
    truth(
        r#"
        const buffer = new ArrayBuffer(3, { maxByteLength: 3 });
        const Target = function() {}.bind(null);
        let gets = 0;
        Object.defineProperty(Target, 'prototype', {
            get() {
                gets++;
                buffer.resize(1);
                return undefined;
            }
        });
        let caught = false;
        try { Reflect.construct(DataView, [buffer, 2], Target); }
        catch (error) { caught = error instanceof RangeError; }
        caught && gets === 1;
        "#,
    );
}

#[test]
fn prototype_getter_exception_propagates() {
    truth(
        r#"
        const marker = {};
        const Target = function() {}.bind(null);
        Object.defineProperty(Target, 'prototype', {
            get() { throw marker; }
        });
        let caught;
        try { Reflect.construct(DataView, [new ArrayBuffer(3)], Target); }
        catch (error) { caught = error; }
        caught === marker;
        "#,
    );
}
