//! for-in over a primitive other than null or undefined enumerates the keys of its wrapper
//! object: a string's indices, and enumerable properties its prototype chain adds.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn for_in_enumerates_wrapper_keys() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "Number.prototype.q = 1;
         function keys(v) { var r = []; for (var k in v) r.push(k); return r.join(); }
         [keys('ab'), keys('9'), keys(5), keys(null), keys(undefined)].join('|')";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("0,1|0|q||".into())
    );
}
