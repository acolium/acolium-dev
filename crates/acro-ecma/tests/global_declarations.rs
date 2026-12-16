//! GlobalDeclarationInstantiation across scripts (ECMA-262 16.1.7).
use acro_ecma::{Completion, EvalError, Limits, Runtime, SourceErrorKind};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

/// A SyntaxError, whether the compiler reports it or GlobalDeclarationInstantiation throws it.
fn syntax_error(result: Result<Completion, EvalError>) -> bool {
    match result {
        Err(EvalError::Thrown { name, .. }) => name == "SyntaxError",
        Err(EvalError::Source(error)) => error.kind == SourceErrorKind::Syntax,
        _ => false,
    }
}

#[test]
fn a_lexical_declaration_may_shadow_a_configurable_global_var() {
    let mut runtime = runtime();
    runtime
        .eval("eval('var shadowed; function shadowedFn() {}');")
        .expect("eval declares configurable globals");
    runtime
        .eval("let shadowed = 1; const shadowedFn = 2;")
        .expect("a later script may declare the names lexically");
    assert_eq!(
        runtime.eval("shadowed + shadowedFn").expect("reads"),
        Completion::Number(3.0)
    );
}

#[test]
fn a_lexical_declaration_may_not_shadow_a_script_var() {
    let mut runtime = runtime();
    runtime
        .eval("var fixed; function fixedFn() {}")
        .expect("declares");
    assert!(syntax_error(runtime.eval("let fixed;")));
    assert!(syntax_error(runtime.eval("let fixedFn;")));
    runtime.eval("let lexical;").expect("declares");
    assert!(syntax_error(runtime.eval("var lexical;")));
}
