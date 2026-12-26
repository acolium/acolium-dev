//! Resizable TypedArray argument-coercion and overlapping-copy regressions.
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
fn copy_within_revalidates_fixed_length_after_target_coercion() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const array = new Uint8Array(buffer, 0, 4);
        let calls = '';
        let threw = false;
        try {
            array.copyWithin(
                { valueOf() { calls += 't'; buffer.resize(2); return 0; } },
                { valueOf() { calls += 's'; return 0; } },
                { valueOf() { calls += 'e'; return 1; } }
            );
        } catch (error) { threw = error instanceof TypeError; }
        threw && calls === 'tse';
        "#,
    );
}

#[test]
fn copy_within_revalidates_fixed_length_after_end_coercion() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const array = new Uint8Array(buffer, 0, 4);
        let threw = false;
        try {
            array.copyWithin(0, 1, {
                valueOf() { buffer.resize(2); return 3; }
            });
        } catch (error) { threw = error instanceof TypeError; }
        threw;
        "#,
    );
}

#[test]
fn copy_within_skips_missing_source_after_shrink() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const array = new Uint8Array(buffer);
        array.set([0, 1, 2, 3]);
        array.copyWithin(1, {
            valueOf() { buffer.resize(3); return 2; }
        });
        array.join() === '0,2,2';
        "#,
    );
}

#[test]
fn copy_within_overlapping_forward_and_backward_after_shrink() {
    truth(
        r#"
        const firstBuffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const first = new Uint8Array(firstBuffer);
        first.set([0, 1, 2, 3]);
        first.copyWithin({
            valueOf() { firstBuffer.resize(3); return 2; }
        }, 1);
        const secondBuffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const second = new Uint8Array(secondBuffer);
        second.set([0, 1, 2, 3]);
        second.copyWithin(0, {
            valueOf() { secondBuffer.resize(3); return 2; }
        });
        first.join() === '0,1,1' && second.join() === '2,1,2';
        "#,
    );
}

#[test]
fn fill_revalidates_fixed_length_after_value_and_start_coercion() {
    truth(
        r#"
        const valueBuffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const valueArray = new Uint8Array(valueBuffer, 0, 4);
        let valueError = false;
        try {
            valueArray.fill({
                valueOf() { valueBuffer.resize(2); return 9; }
            }, 1, 2);
        } catch (error) { valueError = error instanceof TypeError; }
        const startBuffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const startArray = new Uint8Array(startBuffer, 0, 4);
        let startError = false;
        try {
            startArray.fill(9, {
                valueOf() { startBuffer.resize(2); return 1; }
            }, 2);
        } catch (error) { startError = error instanceof TypeError; }
        valueError && startError;
        "#,
    );
}

#[test]
fn fill_revalidates_fixed_length_after_end_coercion() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const array = new Uint8Array(buffer, 0, 4);
        let threw = false;
        try {
            array.fill(9, 1, {
                valueOf() { buffer.resize(2); return 3; }
            });
        } catch (error) { threw = error instanceof TypeError; }
        threw;
        "#,
    );
}

#[test]
fn fill_length_tracking_stops_at_current_length_after_shrink() {
    truth(
        r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const array = new Uint8Array(buffer);
        array.set([0, 1, 2, 3]);
        const result = array.fill(9, {
            valueOf() { buffer.resize(2); return 1; }
        }, 4);
        result === array && array.join() === '0,9';
        "#,
    );
}

#[test]
fn fixed_bigint_view_revalidates_after_value_coercion() {
    truth(
        r#"
        const buffer = new ArrayBuffer(32, { maxByteLength: 64 });
        const array = new BigInt64Array(buffer, 0, 4);
        let threw = false;
        try {
            array.fill({
                valueOf() { buffer.resize(16); return 1n; }
            });
        } catch (error) { threw = error instanceof TypeError; }
        threw;
        "#,
    );
}

#[test]
fn copy_within_preserves_float_nan_payload_bits() {
    truth(
        r#"
        const f32Buffer = new ArrayBuffer(8);
        const f32Words = new Uint32Array(f32Buffer);
        f32Words[0] = 0x7fc00001;
        new Float32Array(f32Buffer).copyWithin(1, 0, 1);

        const f16Buffer = new ArrayBuffer(4);
        const f16Words = new Uint16Array(f16Buffer);
        f16Words[0] = 0x7e01;
        new Float16Array(f16Buffer).copyWithin(1, 0, 1);

        const f64Buffer = new ArrayBuffer(16);
        const f64Words = new BigUint64Array(f64Buffer);
        f64Words[0] = 0x7ff8000000000042n;
        new Float64Array(f64Buffer).copyWithin(1, 0, 1);

        f32Words[1] === 0x7fc00001 &&
            f16Words[1] === 0x7e01 &&
            f64Words[1] === 0x7ff8000000000042n;
        "#,
    );
}
