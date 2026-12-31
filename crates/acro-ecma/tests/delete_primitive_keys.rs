//! `delete` on a primitive base acts on ToObject of it: a string's characters and length are
//! non-configurable, so deleting them fails (a TypeError in strict code), and the key is
//! converted exactly once, including on a typed array whose key is not numeric.
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(source).expect("evaluates")
}

#[test]
fn deleting_string_characters_and_length_fails() {
    let source = r#"var calls = 0, key = { toString() { calls++; return '0'; } };
        function strict(f) { try { f(); return 'no'; } catch (e) { return e.constructor.name; } }
        [delete 'foo'[0], delete 'foo'.length, delete 'foo'[5], delete 'foo'.x, delete (5).x,
         delete 'foo'[key], calls, strict(function () { 'use strict'; delete 'foo'[0]; }), strict(function () { 'use strict'; delete 'foo'.length; }),
         strict(function () { 'use strict'; delete 'foo'[3]; })].join()"#;
    assert_eq!(
        eval(source),
        Completion::String("false,false,true,true,true,false,1,TypeError,TypeError,no".into())
    );
}

#[test]
fn typed_array_delete_converts_an_ordinary_key_once() {
    let source = r#"var ta = new Uint8Array(2), n = 0;
        ta.x = 1;
        var key = { toString() { return n++ === 0 ? 'x' : 'y'; } };
        [delete ta[key], n, 'x' in ta, delete ta[0], delete ta['-0'], delete ta[5]].join()"#;
    assert_eq!(
        eval(source),
        Completion::String("true,1,false,false,true,true".into())
    );
}
