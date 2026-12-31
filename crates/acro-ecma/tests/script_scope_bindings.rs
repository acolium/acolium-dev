//! A script's top-level `let`, `const` and `class` bindings live in the global environment's
//! declarative record (ECMA-262 9.1.1.4, 16.1.7), so later scripts, indirect eval and dynamic
//! functions see them, without making them global object properties.
use acro_ecma::{Limits, Runtime};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

fn evaluates_to(runtime: &mut Runtime, script: &str, expected: &str) {
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn fails_with(runtime: &mut Runtime, script: &str, kind: &str) {
    let error = runtime.eval(script).expect_err(script).to_string();
    assert!(error.contains(kind), "{script}: {error}");
}

#[test]
fn later_scripts_eval_and_functions_share_script_bindings() {
    let mut runtime = runtime();
    evaluates_to(
        &mut runtime,
        "let q = 5; const c = 1; class K {} function read() { return q; } 0",
        "0",
    );
    evaluates_to(
        &mut runtime,
        "[typeof q, typeof c, typeof K, (0, eval)('q'), Function('return q')(), 'q' in globalThis].join()",
        "number,number,function,5,5,false",
    );
    evaluates_to(&mut runtime, "q = 7; read()", "7");
    evaluates_to(&mut runtime, "delete q", "false");
    evaluates_to(
        &mut runtime,
        "let lx = 1; { let lx = 2; (0, eval)('lx') }",
        "1",
    );
}

#[test]
fn code_compiled_before_a_declaration_sees_it() {
    let mut runtime = runtime();
    evaluates_to(
        &mut runtime,
        "function late() { return z; } function check() { return typeof z; } 0",
        "0",
    );
    fails_with(&mut runtime, "check(); let z = 3;", "ReferenceError");
    fails_with(&mut runtime, "late()", "ReferenceError");
    evaluates_to(&mut runtime, "let Array = 3; 0", "0");
    evaluates_to(&mut runtime, "function f() { return Array; } f()", "3");
}

#[test]
fn script_bindings_keep_their_dead_zone_and_constness() {
    let mut runtime = runtime();
    fails_with(&mut runtime, "throw 1; let late = 2;", "1");
    fails_with(&mut runtime, "late", "ReferenceError");
    evaluates_to(&mut runtime, "const k = 1; 0", "0");
    fails_with(&mut runtime, "k = 2", "TypeError");
    fails_with(&mut runtime, "(0, eval)('k = 2')", "TypeError");
}

#[test]
fn global_declarations_may_not_clash() {
    let mut runtime = runtime();
    evaluates_to(&mut runtime, "let x; var v; 0", "0");
    fails_with(&mut runtime, "var x;", "SyntaxError");
    fails_with(&mut runtime, "let x;", "SyntaxError");
    fails_with(&mut runtime, "let v;", "SyntaxError");
    fails_with(&mut runtime, "(0, eval)('var x;')", "SyntaxError");
    evaluates_to(
        &mut runtime,
        "(0, eval)('let x = 2; x') + ':' + (x === undefined)",
        "2:true",
    );
    fails_with(&mut runtime, "let undefined;", "SyntaxError");
}
