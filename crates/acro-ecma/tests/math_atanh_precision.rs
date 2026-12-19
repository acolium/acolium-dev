//! Math.atanh keeps its precision for arguments near -1 and 1, and its special values.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn atanh_is_precise_near_the_poles() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "String([Math.atanh(-0.9999983310699463), Math.atanh(0.9999983310699463),
           1 / Math.atanh(-0), Math.atanh(1), Math.atanh(-1), Math.atanh(2), Math.atanh(0.5),
           Math.atanh(1e-300)])";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String(
            "-6.998237084679027,6.998237084679027,-Infinity,Infinity,-Infinity,NaN,\
             0.5493061443340548,1e-300"
                .into()
        )
    );
}
