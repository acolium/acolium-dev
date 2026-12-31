//! Class static blocks reserve `await` as an identifier and forbid `return`. The reservation
//! covers arrow parameters but not arrow bodies or nested ordinary functions, whose own
//! grammar parameters apply (ECMA-262 15.3, 15.2, 15.7.1).
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn syntax_error(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(script) {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("{script}\n=> expected SyntaxError, got {other:?}"),
    }
}

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn await_is_reserved_in_static_block_statements_and_arrow_parameters() {
    for body in [
        "await;",
        "await: 0;",
        "var await;",
        "let await;",
        "const await = 0;",
        "var [await] = [];",
        "var {await} = {};",
        "try {} catch (await) {}",
        "function await() {}",
        "class await {}",
        "(class await {});",
        "({ await });",
        "(await => 0);",
        "((x = await) => 0);",
        "return;",
        "x: x: 0;",
    ] {
        syntax_error(&format!("class C {{ static {{ {body} }} }}"));
    }
}

#[test]
fn nested_function_scopes_restore_their_own_await_rules() {
    evaluates_to(
        "class C { static { (() => { let await = 1; })(); (function await(await) {}); \
         (function* await() {}); C.ok = (() => { return 'ok'; })(); } } C.ok",
        "ok",
    );
    evaluates_to("var await = 2; await", "2");
    syntax_error("(async function* await() {})");
    syntax_error("(async function await() {})");
    evaluates_to("function yield() { return 3; } yield()", "3");
}
