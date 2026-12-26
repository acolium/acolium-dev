//! A copy between typed arrays of one element type copies bytes, so NaN payloads are kept
//! (ECMA-262 23.2.3.27 step 14.f, 23.2.3.26.1, 23.2.5.1.2).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

const SETUP: &str = "var bits = [0x7F800001, 0x7FBFFFFF, 0xFFC00001 | 0, 0x3F800000]; \
     var source = new Float32Array(new Int32Array(bits).buffer); \
     var show = array => new Int32Array(array.buffer).join() === bits.join();";

#[test]
fn slice_construction_and_set_keep_nan_payloads() {
    evaluates_to(&format!("{SETUP} show(source.slice())"), "true");
    evaluates_to(&format!("{SETUP} show(new Float32Array(source))"), "true");
    evaluates_to(
        &format!("{SETUP} var target = new Float32Array(4); target.set(source); show(target)"),
        "true",
    );
}

#[test]
fn set_on_an_overlapping_view_copies_the_original_elements() {
    evaluates_to(
        "var a = new Uint8Array([1, 2, 3, 4, 5]); a.set(a.subarray(0, 4), 1); a.join()",
        "1,1,2,3,4",
    );
    evaluates_to(
        "var a = new Uint8Array([1, 2, 3, 4, 5]); a.set(a.subarray(1), 0); a.join()",
        "2,3,4,5,5",
    );
}

#[test]
fn slice_into_a_shorter_window_stops_at_its_end() {
    evaluates_to(
        "var buffer = new ArrayBuffer(4, { maxByteLength: 8 }); var a = new Uint8Array(buffer); \
         a.set([1, 2, 3, 4]); \
         a.constructor = { [Symbol.species]: function (n) { buffer.resize(2); return new Uint8Array(n); } }; \
         a.slice().join()",
        "1,2,0,0",
    );
}

#[test]
fn slice_into_an_overlapping_result_copies_in_ascending_order() {
    evaluates_to(
        "var a = new Uint8Array([1, 2, 3, 4, 0, 0]); \
         a.constructor = { [Symbol.species]: function (n) { return new Uint8Array(a.buffer, 2, n); } }; \
         a.slice(0, 4); a.join()",
        "1,2,1,2,1,2",
    );
}
