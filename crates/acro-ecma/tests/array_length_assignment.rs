//! Assigning a read-only array length fails without converting the value (a TypeError in
//! strict code), while a writable length still converts its value twice (ArraySetLength).
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn a_read_only_length_refuses_assignment_without_conversion() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r#"var a = Object.freeze([1]), n = 0, v = { valueOf() { n++; return 1; } };
        function strict(f) { try { f(); return 'no'; } catch (e) { return e.constructor.name; } }
        a.length = v;
        var b = [1, 2], m = 0;
        b.length = { valueOf() { m++; return 1; } };
        var c = [1];
        var w = { valueOf() { Object.defineProperty(c, 'length', { writable: false }); return 1; } };
        [strict(function () { 'use strict'; a.length = 1; }), strict(function () { 'use strict'; a['length'] = 1; }), n, a.length,
         Reflect.set(a, 'length', 1), m, b.length, Reflect.set(c, 'length', w)].join()"#;
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("TypeError,TypeError,0,1,false,2,1,true".into())
    );
}
