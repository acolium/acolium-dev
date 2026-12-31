//! An await expression is a unary expression, so it cannot be the unparenthesized base of `**`.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn await_cannot_be_the_base_of_exponentiation() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var AsyncFunction = (async function () {}).constructor;
         var errors = [];
         try { AsyncFunction('await a ** 0'); } catch (e) { errors.push(e.name); }
         AsyncFunction('(await a) ** 0'); AsyncFunction('2 ** await a');
         errors.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("SyntaxError".into())
    );
}
