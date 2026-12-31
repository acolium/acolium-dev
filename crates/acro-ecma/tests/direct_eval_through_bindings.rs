//! A call of `eval` is a direct eval whenever the name resolves to %eval%, also through a
//! parameter or local variable named `eval`; the eval code then sees the caller's bindings.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn eval_bindings_holding_eval_make_direct_calls() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var a = 9;
         function viaParameter(eval, s) { var a = 1; return eval(s); }
         function viaVariable(f, s) { var eval = f; var a = 1; return eval(s); }
         function viaNested(eval, s) { var a = 2; return (function () { return eval(s); })(); }
         function notEval(eval, s) { var a = 3; return eval(s); }
         [viaParameter(eval, 'a + 1'), viaVariable(eval, 'a + 1'), viaNested(eval, 'a + 1'),
          notEval(function (s) { return s; }, 'a')].join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("2,2,3,a".into())
    );
}
