//! IEEE-754 binary16 TypedArray and DataView conformance regressions.
use acro_ecma::{EvalError, Limits, Runtime};

fn text(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

fn thrown_name(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Err(EvalError::Thrown { name, .. }) => name,
        other => panic!("{source}\n=> expected exception: {other:?}"),
    }
}

#[test]
fn float16_constructor_and_ties_even() {
    assert_eq!(
        text("Float16Array.BYTES_PER_ELEMENT + ':' + Float16Array.prototype.BYTES_PER_ELEMENT"),
        "2:2"
    );
    assert_eq!(
        text("new Float16Array([1.5, 1.00048828125, 1.00146484375]).join(',')"),
        "1.5,1,1.001953125"
    );
    assert_eq!(
        text("new Float16Array([65504,65520,-65520])[0] + ':' + new Float16Array([65520])[0]"),
        "65504:Infinity"
    );
    assert_eq!(
        text("Object.is(new Float16Array([-0])[0], -0)"),
        "true"
    );
    assert_eq!(
        text("Number.isNaN(new Float16Array([NaN])[0])"),
        "true"
    );
    assert_eq!(
        text("new Float16Array([5.960464477539063e-8])[0]"),
        "5.960464477539063e-8"
    );
    assert_eq!(
        text("new Float16Array([2.9802322387695312e-8])[0]"),
        "0"
    );
}

#[test]
fn float16_dataview_endianness_and_bounds() {
    assert_eq!(
        text(
            "const d=new DataView(new ArrayBuffer(4));\
             d.setFloat16(0,1.5,true);d.setFloat16(2,-0);\
             [d.getUint16(0,true),d.getFloat16(0,true),\
              d.getUint16(2,false),Object.is(d.getFloat16(2),-0)].join(':')"
        ),
        "15872:1.5:32768:true"
    );
    assert_eq!(
        text(
            "const b=new ArrayBuffer(2);const a=new Float16Array(b);\
             new DataView(b).setUint16(0,15360,true); a[0]"
        ),
        "1"
    );
    assert_eq!(
        thrown_name("new DataView(new ArrayBuffer(1)).getFloat16(0)"),
        "RangeError"
    );
    assert_eq!(
        thrown_name("new DataView(new ArrayBuffer(1)).setFloat16(0,1)"),
        "RangeError"
    );
    assert_eq!(
        thrown_name("new Float16Array(new ArrayBuffer(1))"),
        "RangeError"
    );
}

#[test]
fn float16_shared_operations_are_not_atomic_integer_operations() {
    assert_eq!(
        thrown_name("Atomics.add(new Float16Array(new SharedArrayBuffer(2)),0,1)"),
        "TypeError"
    );
    assert_eq!(
        text("ArrayBuffer.isView(new Float16Array(1))"),
        "true"
    );
    assert_eq!(
        text("new Float16Array([1,2]).map(x=>x*2).join(':')"),
        "2:4"
    );
}
