//! toLowerCase and toUpperCase keep lone surrogates and the context of Final_Sigma.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn lone_surrogates_survive_case_mapping() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "'\\ud800'.toUpperCase() === '\\ud800' && 'a\\udc00b'.toUpperCase() === 'A\\udc00B'
        && '\\ud83d\\ude00x'.toUpperCase() === '\\ud83d\\ude00X'
        && 'A\\ud800\\u00df'.toLowerCase() === 'a\\ud800\\u00df'
        && 'A\\ud800\\u00df'.toUpperCase() === 'A\\ud800SS'
        && 'A\\u03a3'.toLowerCase() === 'a\\u03c2' && 'A\\u03a3\\ud800'.toLowerCase() === 'a\\u03c2\\ud800'
        && 'A\\u03a3B'.toLowerCase() === 'a\\u03c3b'";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::Bool(true)
    );
}
