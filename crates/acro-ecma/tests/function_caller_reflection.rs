//! `caller` and `arguments` read on a running non-strict function (ECMA-262 17.1 leaves both to
//! the implementation). The accessors on `Function.prototype` stay %ThrowTypeError%.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn caller_is_the_calling_function() {
    evaluates_to(
        "function f() { return f.caller; } function g() { return f(); } g() === g",
        "true",
    );
    evaluates_to(
        "function f() { return arguments.callee.caller; } \
         var o = { m() { return f(); } }; o.m() === o.m",
        "true",
    );
    evaluates_to(
        "function f() { return f.caller; } function g() { return eval(\"eval('f()')\"); } \
         g() === g",
        "true",
    );
}

#[test]
fn caller_is_null_when_it_may_not_be_revealed() {
    for call in [
        "f()",
        "[0].map(f)[0]",
        "Reflect.apply(f, undefined, [])",
        "(function () { 'use strict'; return f(); })()",
        "(function* () { yield f(); })().next().value",
        "(function () { return (0, eval)('f()'); })()",
        "f.caller",
        "new class { m() { return f(); } }().m()",
    ] {
        evaluates_to(
            &format!("function f() {{ return f.caller; }} String({call})"),
            "null",
        );
    }
}

#[test]
fn arguments_are_read_through_the_functions_own_name() {
    evaluates_to(
        "function f(a) { a = 9; return [f.arguments.length, f.arguments[0], f.arguments[1]] + ''; } \
         f(5, 6) + ' ' + f.arguments",
        "2,5,6 null",
    );
    evaluates_to(
        "var o = { test: function () { return o.test.arguments[1]; } }; o.test(1, 2)",
        "2",
    );
    evaluates_to(
        "function g() { return f.arguments; } function f() { arguments; return g() === arguments; } \
         f(1)",
        "true",
    );
}

#[test]
fn restricted_functions_still_throw() {
    for function in [
        "function () { 'use strict'; }",
        "() => 1",
        "class {}",
        "async function () {}",
        "function* () {}",
    ] {
        for key in ["caller", "arguments"] {
            evaluates_to(
                &format!("try {{ ({function}).{key}; 'read' }} catch (e) {{ e.name }}"),
                "TypeError",
            );
        }
    }
    evaluates_to(
        "var get = key => Object.getOwnPropertyDescriptor(Function.prototype, key).get; \
         get('caller') === get('arguments')",
        "true",
    );
}

#[test]
fn the_accessor_throws_under_any_other_name_and_when_called() {
    let setup = "var get = Object.getOwnPropertyDescriptor(Function.prototype, 'caller').get; \
         var name = read => { try { return String(read()); } catch (e) { return e.name; } }; \
         Object.defineProperty(Function.prototype, 'x', { get }); ";
    for (script, expected) in [
        (
            "function f() { return arguments && f.x[0]; } name(() => f(123))",
            "TypeError",
        ),
        ("function f() {} name(() => f.x)", "TypeError"),
        ("function f() {} name(() => get.call(f))", "TypeError"),
        ("function f() { return get.call(f); } name(f)", "TypeError"),
        (
            "function f() {} name(() => Reflect.apply(get, f, []))",
            "TypeError",
        ),
        ("function f() {} name(() => f.caller)", "null"),
        ("function f() {} name(() => f['arguments'])", "null"),
        (
            "function f() {} name(() => Reflect.get(f, 'caller'))",
            "null",
        ),
    ] {
        evaluates_to(&format!("{setup}{script}"), expected);
    }
}
