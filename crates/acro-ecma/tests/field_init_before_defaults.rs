//! A base class constructor initializes its instance fields when it is entered, before its
//! parameter defaults run, so a default can read a field and a throwing field initializer wins.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn fields_initialize_before_parameter_defaults() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var log = [];
         class A { x = log.push('field'); constructor(o = log.push('default')) { log.push('body'); } }
         new A;
         class B { #y = 1; constructor(a = this.#y + 1) { log.push(a); } }
         new B;
         class C { f = (() => { throw 'field'; })(); constructor(a = (() => { throw 'default'; })()) {} }
         try { new C; } catch (e) { log.push(e); }
         log.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("field,default,body,2,field".into())
    );
}
