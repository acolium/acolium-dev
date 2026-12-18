//! A back-reference in unicode mode matches whole code points: it does not end inside a surrogate
//! pair of the input, and under `i` it folds astral characters as code points.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn unicode_back_references_match_code_points() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "[
          /foo(.+)bar\\1/u.exec('foo\\uD834bar\\uD834\\uDC00') === null,
          /foo(.+)bar\\1/u.exec('foo\\uD834bar\\uD834A')[0] === 'foo\\uD834bar\\uD834',
          /foo(.+)bar\\1/.exec('foo\\uD834bar\\uD834\\uDC00')[0] === 'foo\\uD834bar\\uD834',
          /(\\u{10400})\\1/ui.test('\\u{10400}\\u{10428}'),
          !/(\\u{10400})\\1/u.test('\\u{10400}\\u{10428}'),
          /(?<=\\1(a))b/u.test('aab'),
        ].every(Boolean)";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::Bool(true)
    );
}
