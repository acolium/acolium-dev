//! A class field initializer is evaluated as a method of its own, so inside an async function
//! `await` there is an identifier reference, and `await x` is a syntax error.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn await_in_field_initializers_is_an_identifier() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var await = 7;
         var result;
         (async function () { return class { x = await; }; })().then(function (C) { result = new C().x; });
         var errors = ['async () => class { x = await 1 };', 'async () => class { [await] = 1 };']
           .map(function (c) { try { eval(c); return 'parsed'; } catch (e) { return e.name; } });
         errors.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("SyntaxError,SyntaxError".into())
    );
    assert_eq!(
        runtime.eval("result").expect("evaluates"),
        Completion::Number(7.0)
    );
}
