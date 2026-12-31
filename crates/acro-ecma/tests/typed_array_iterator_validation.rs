//! TypedArray iterator creation is not Array.prototype iterator coercion.
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
}

#[test]
fn typed_array_iterator_methods_reject_incompatible_receivers() {
    assert_eq!(
        eval(
            r#"
            let ok = true;
            const methods = [Uint8Array.prototype.values, Uint8Array.prototype.keys, Uint8Array.prototype.entries];
            const receivers = [null, undefined, 42, {}, []];
            for (let i = 0; i < methods.length; i++) {
                for (let j = 0; j < receivers.length; j++) {
                    let caught = false;
                    try { methods[i].call(receivers[j]); }
                    catch (error) { caught = error instanceof TypeError; }
                    if (!caught) ok = false;
                }
            }
            ok;
            "#
        )
        .to_js_string(),
        "true"
    );
}

#[test]
fn typed_array_iterator_creation_revalidates_resized_buffers() {
    assert_eq!(
        eval(
            r#"
            const buffer = new ArrayBuffer(2, { maxByteLength: 2 });
            const array = new Uint8Array(buffer, 0, 2);
            buffer.resize(0);
            let ok = true;
            const methods = ['values', 'keys', 'entries'];
            for (let i = 0; i < methods.length; i++) {
                let caught = false;
                try { array[methods[i]](); }
                catch (error) { caught = error instanceof TypeError; }
                if (!caught) ok = false;
            }
            ok;
            "#
        )
        .to_js_string(),
        "true"
    );
}

#[test]
fn typed_array_iterator_fails_if_resized_after_creation() {
    assert_eq!(
        eval(
            r#"
            const buffer = new ArrayBuffer(2, { maxByteLength: 2 });
            const array = new Uint8Array(buffer, 0, 2);
            const iterator = array.values();
            buffer.resize(0);
            let caught = false;
            try { iterator.next(); }
            catch (error) { caught = error instanceof TypeError; }
            caught;
            "#
        )
        .to_js_string(),
        "true"
    );
}
