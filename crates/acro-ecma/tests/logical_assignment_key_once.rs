//! `obj[key] op= value` for the logical operators converts the key once: the converted key
//! serves both the read and the store, and a nullish base throws before the key converts.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn logical_assignment_converts_the_key_once() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var n = 0; var pk = { toString() { n++; return 'p'; } };
         var o = { p: true };
         o[pk] &&= false; var a = n;
         o[pk] ||= 1; var b = n;
         o[pk] ??= 2; var c = n;
         var base = null, thrown;
         try { base[{ toString() { throw 'key'; } }] &&= 1; } catch (e) { thrown = e instanceof TypeError; }
         [a, b, c, o.p, thrown].join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("1,2,3,1,true".into())
    );
}
