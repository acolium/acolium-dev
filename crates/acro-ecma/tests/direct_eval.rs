//! A direct `eval(...)` runs its code in the scope of the call (ECMA-262 19.2.1.1 PerformEval,
//! 19.2.1.3 EvalDeclarationInstantiation).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn throws(script: &str, name: &str) {
    let wrapped = format!("var r = 'none'; try {{ {script} }} catch (e) {{ r = e.name; }} r");
    evaluates_to(&wrapped, name);
}

#[test]
fn eval_code_reads_and_writes_the_callers_bindings() {
    evaluates_to(
        "function f(a) { let b = 2; var c = 3; eval('c = a + b + c'); return c; } f(1)",
        "6",
    );
    evaluates_to("{ let blk = 5; eval('blk * 2') }", "10");
    evaluates_to(
        "function outer() { var x = 'outer'; return function () { return eval('x'); }; } outer()()",
        "outer",
    );
    evaluates_to(
        "function f() { return eval('arguments.length'); } f(1, 2, 3)",
        "3",
    );
    evaluates_to(
        "var o = { m() { return eval('this') === o; } }; o.m()",
        "true",
    );
}

#[test]
fn sloppy_eval_vars_join_the_callers_variable_environment() {
    evaluates_to(
        "function f() { eval('var v = 1; function g() { return v + 1; }'); return g() + v; } \
         f() + ':' + typeof v + typeof g",
        "3:undefinedundefined",
    );
    evaluates_to("eval('var top = 7'); top", "7");
    // An eval `var` is configurable, so `delete` removes it.
    evaluates_to(
        "function f() { eval('var d = 1'); var before = typeof d; delete d; \
         return before + typeof d; } f()",
        "numberundefined",
    );
    // A name the function declares keeps its binding.
    evaluates_to(
        "function f() { var s = 1; eval('var s = 2'); return s; } f()",
        "2",
    );
}

#[test]
fn strict_eval_vars_stay_in_the_eval_code() {
    evaluates_to(
        "function f() { 'use strict'; var a = 1; eval('var a = 2; var b = 3'); \
         return a + typeof b; } f()",
        "1undefined",
    );
    evaluates_to(
        "function f() { eval('\"use strict\"; var hidden = 1'); return typeof hidden; } f()",
        "undefined",
    );
}

#[test]
fn eval_vars_may_not_hoist_past_lexical_declarations() {
    throws("function f() { let x; eval('var x'); } f();", "SyntaxError");
    throws("{ let y; eval('var y'); }", "SyntaxError");
    throws("(function (a = eval('var a')) {})();", "SyntaxError");
    throws(
        "(function (p = eval('var arguments')) {})();",
        "SyntaxError",
    );
    evaluates_to(
        "((p = eval('var arguments = 1')) => typeof p)()",
        "undefined",
    );
}

#[test]
fn eval_code_keeps_the_context_of_the_call() {
    evaluates_to(
        "class B { get v() { return 'super'; } } \
         class C extends B { m() { return eval('super.v'); } } new C().m()",
        "super",
    );
    evaluates_to(
        "class C { #p = 4; get() { return eval('this.#p'); } } new C().get()",
        "4",
    );
    evaluates_to(
        "function f() { return eval('new.target') === f; } new f() ? 1 : 0",
        "1",
    );
    throws("eval('new.target');", "SyntaxError");
    throws("function f() { eval('super.x'); } f();", "SyntaxError");
    throws("class C { x = eval('arguments'); } new C();", "SyntaxError");
    evaluates_to(
        "class C { static f = 'test'; static g = eval('this.f') + '262'; } C.g",
        "test262",
    );
}

#[test]
fn other_eval_calls_are_unchanged() {
    // An indirect eval runs in the global scope.
    evaluates_to(
        "var x = 'global'; function f() { var x = 'local'; return (0, eval)('x'); } f()",
        "global",
    );
    // `eval` bound to another function is an ordinary call.
    evaluates_to(
        "function f() { var eval = function (s) { return 'mine:' + s; }; return eval('1'); } f()",
        "mine:1",
    );
    // A non-string argument is returned as it is.
    evaluates_to(
        "function f() { var o = {}; return eval(o) === o; } f()",
        "true",
    );
}

#[test]
fn spread_arguments_keep_a_direct_eval() {
    evaluates_to(
        "var x = 'global'; function f() { var x = 'local'; \
         return [eval(...['x']), eval(...[], 'x'), eval(...['x'], 1)].join(); } f()",
        "local,local,local",
    );
}

/// A function that a direct eval declares is called with an undefined `this`: the variables of
/// eval code are declarative bindings, which provide no base object (ECMA-262 9.1.1.1.10).
#[test]
fn calling_an_eval_declared_function_passes_no_receiver() {
    for script in [
        "(function () { return eval(\"function g() { 'use strict'; return this; } g()\"); })()",
        "(function () { eval(\"function g() { 'use strict'; return this; }\"); return g(); })()",
        "(function () { eval(\"var g = function () { 'use strict'; return this; }\"); with ({}) { return g(); } })()",
        "(function (a = eval(\"function g() { 'use strict'; return this; } with ({}) { g() }\")) { return a; })()",
    ] {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let result = runtime
            .eval(script)
            .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
        assert_eq!(result.to_js_string(), "undefined", "{script}");
    }
}
