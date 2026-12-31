//! What the bytes of an ArrayBuffer cost, and that a collection keeps them.

use acro_ecma::{Limits, Runtime};

fn runtime(heap_bytes: usize) -> Runtime {
    Runtime::new(Limits {
        heap_bytes,
        ..Default::default()
    })
    .expect("runtime")
}

fn eval(rt: &mut Runtime, source: &str) -> String {
    match rt.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn a_byte_costs_a_byte() {
    let mut rt = runtime(64 << 20);
    let before = rt.heap_stats().used_bytes;
    eval(&mut rt, "var kept = new Uint8Array(8 << 20).fill(7); 0");
    let used = rt.heap_stats().used_bytes - before;
    assert!((8 << 20..9 << 20).contains(&used), "{used}");
}

#[test]
fn bytes_survive_collections_at_every_length_and_offset() {
    let mut rt = runtime(16 << 20);
    eval(
        &mut rt,
        "var kept = [];
         for (let n = 0; n < 200; n++) {
             new ArrayBuffer(n * 3);              // garbage between the ones that are kept
             const bytes = new Uint8Array(n);
             for (let i = 0; i < n; i++) bytes[i] = n * 31 + i * 7;
             kept.push(bytes);
         } 0",
    );
    rt.collect_garbage();
    assert_eq!(
        eval(
            &mut rt,
            "kept.every((bytes, n) => bytes.length === n
                 && bytes.every((byte, i) => byte === (n * 31 + i * 7 & 255)))"
        ),
        "true"
    );
    // Every bit pattern is data, also one that would be the handle of an object.
    assert_eq!(
        eval(
            &mut rt,
            "var bits = new BigUint64Array(4096);
             for (let i = 0; i < 4096; i++) bits[i] = BigInt(i) << 52n | BigInt(i % 64); 0"
        ),
        "0"
    );
    rt.collect_garbage();
    assert_eq!(
        eval(
            &mut rt,
            "bits.every((word, i) => word === (BigInt(i) << 52n | BigInt(i % 64)))"
        ),
        "true"
    );
}

#[test]
fn unaligned_values_cross_words() {
    let mut rt = runtime(16 << 20);
    assert_eq!(
        eval(
            &mut rt,
            "let wrong = 0;
             for (let at = 0; at <= 24; at++) {
                 const view = new DataView(new ArrayBuffer(32));
                 for (let i = 0; i < 32; i++) view.setUint8(i, 0xA5);
                 view.setBigUint64(at, 0x0102030405060708n, true);
                 for (let i = 0; i < 32; i++) {
                     const expected = i >= at && i < at + 8 ? 8 - (i - at) : 0xA5;
                     if (view.getUint8(i) !== expected) wrong++;
                 }
                 if (view.getBigUint64(at) !== 0x0807060504030201n) wrong++;
                 if (view.getUint32(at + 1, true) !== 0x04050607) wrong++;
                 if (view.getUint16(at + 5) !== 0x0302) wrong++;
             }
             wrong"
        ),
        "0"
    );
}

#[test]
fn a_resized_buffer_has_zeros_where_it_grows() {
    let mut rt = runtime(16 << 20);
    assert_eq!(
        eval(
            &mut rt,
            "let wrong = 0;
             for (let n = 0; n <= 40; n++) {
                 const buffer = new ArrayBuffer(40, { maxByteLength: 4000 });
                 new Uint8Array(buffer).fill(255);
                 buffer.resize(n);
                 buffer.resize(4000);
                 const bytes = new Uint8Array(buffer);
                 for (let i = 0; i < 4000; i++) if (bytes[i] !== (i < n ? 255 : 0)) wrong++;
             }
             wrong"
        ),
        "0"
    );
}
