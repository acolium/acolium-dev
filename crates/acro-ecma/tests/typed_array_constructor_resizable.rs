//! Copy construction from fixed and length-tracking resizable typed arrays.
use acro_ecma::{Completion, Limits, Runtime};

fn truth(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result: Completion = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{source}");
}

#[test]
fn copy_constructor_rejects_fixed_view_after_buffer_shrink() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const fixed = new Uint8Array(buffer, 0, 4);
        buffer.resize(2);
        let threw = false;
        try { new Uint8Array(fixed); }
        catch (error) { threw = error instanceof TypeError; }
        threw;
        "#,
    );
}

#[test]
fn copy_constructor_rejects_length_tracking_view_outside_shrunk_buffer() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const trackingOffset = new Uint8Array(buffer, 2);
        buffer.resize(1);
        let threw = false;
        try { new Uint8Array(trackingOffset); }
        catch (error) { threw = error instanceof TypeError; }
        threw;
        "#,
    );
}

#[test]
fn copy_constructor_accepts_length_tracking_zero_length_view() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const tracking = new Uint8Array(buffer);
        buffer.resize(0);
        const copy = new Uint8Array(tracking);
        copy.length === 0 && copy.byteLength === 0;
        "#,
    );
}

#[test]
fn copy_constructor_observes_current_length_after_resize() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const tracking = new Uint8Array(buffer);
        tracking.set([1, 2, 3, 4]);
        buffer.resize(3);
        const copy = new Uint16Array(tracking);
        copy.length === 3 && copy.join() === '1,2,3';
        "#,
    );
}

#[test]
fn float16_copy_constructor_rejects_fixed_out_of_bounds_source() {
    truth(
        r#"
        const buffer = new ArrayBuffer(8, { maxByteLength: 16 });
        const fixed = new Float16Array(buffer, 0, 4);
        buffer.resize(4);
        let threw = false;
        try { new Float16Array(fixed); }
        catch (error) { threw = error instanceof TypeError; }
        threw;
        "#,
    );
}

#[test]
fn buffer_constructor_rechecks_detachment_after_length_coercion() {
    truth(
        r#"
        const buffer = new ArrayBuffer(8);
        const length = { valueOf() { buffer.transfer(); return 1; } };
        let threw = false;
        try { new Uint8Array(buffer, 0, length); }
        catch (error) { threw = error instanceof TypeError; }
        threw;
        "#,
    );
}
