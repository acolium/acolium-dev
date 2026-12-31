//! A label is a LabelIdentifier: `enum` is never one, and strict code reserves `static`,
//! `implements` and the other future reserved words, spelled with escapes or not.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn reserved_words_are_not_labels() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r#"var bad = ['enum: 1;', '"use strict"; static: 1;', '"use strict"; st\\u0061tic: 1;',
           '"use strict"; implements: 1;'];
         var errors = bad.map(function (code) {
           try { Function(code); return 'parsed: ' + code; } catch (e) { return e.name; }
         });
         Function('static: 1; implements: 2; st\\u0061tic: 3;');
         errors.join()"#;
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("SyntaxError,SyntaxError,SyntaxError,SyntaxError".into())
    );
}
