//! Promise.try returns the callback's result as it is when it is a promise whose constructor is
//! the receiver, and wraps anything else.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn try_returns_promises_of_the_receiver_unwrapped() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "class Sub extends Promise {}
         var p = Promise.resolve(), s = Sub.resolve();
         [Promise.try(() => p) === p, Sub.try(() => s) === s, Promise.try(() => s) === s,
          Sub.try(() => p) === p, Promise.try(() => 1) instanceof Promise].join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("true,true,false,false,true".into())
    );
}
