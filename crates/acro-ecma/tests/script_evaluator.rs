//! The host script evaluation hook, `Runtime::define_script_evaluator`.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn evaluates_its_argument_as_a_new_script() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_script_evaluator("evalScript")
        .expect("defines");
    assert_eq!(
        runtime
            .eval(
                "var d = Object.getOwnPropertyDescriptor(globalThis, 'evalScript');
                 [d.writable, d.enumerable, d.configurable, evalScript.length].join()"
            )
            .expect("reads"),
        Completion::String("true,false,true,1".into())
    );
    // Script lexicals persist in the script scope; the completion value is returned.
    assert_eq!(
        runtime
            .eval("evalScript('let a = 1; const b = 2; a + b') + a + b")
            .expect("evaluates"),
        Completion::Number(6.0)
    );
    // Its global declarations are those of a script: a var is not configurable.
    assert_eq!(
        runtime
            .eval(
                "evalScript('var v = 1;');
                 Object.getOwnPropertyDescriptor(globalThis, 'v').configurable"
            )
            .expect("evaluates"),
        Completion::Bool(false)
    );
    // Early errors and declaration conflicts throw SyntaxError objects to the caller.
    assert_eq!(
        runtime
            .eval(
                "var caught = [];
                 for (const source of ['let a;', 'var b;', '(']) {
                   try { evalScript(source); } catch (e) { caught.push(e.constructor.name); }
                 }
                 caught.join()"
            )
            .expect("evaluates"),
        Completion::String("SyntaxError,SyntaxError,SyntaxError".into())
    );
}
