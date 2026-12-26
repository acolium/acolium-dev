//! Case-insensitive unicode matching uses simple case folding, which is not always the lower
//! case: U+00B5 MICRO SIGN folds to U+03BC, and Cherokee folds to its capitals.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn unicode_ignore_case_uses_simple_folding() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "[
          /\\u039C/ui.test('\\xB5'), /\\xB5/ui.test('\\u039C'), /\\u03BC/ui.test('\\xB5'),
          /[\\xB5]/ui.test('\\u039C'), /\\u039C/i.test('\\xB5'),
          /\\u13A0/ui.test('\\uAB70'), /\\uAB70/ui.test('\\u13A0'), /\\u13F8/ui.test('\\u13F0'),
          /\\u1C80/ui.test('\\u0412'), !/\\xB5/u.test('\\u039C'),
        ].every(Boolean)";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::Bool(true)
    );
}
