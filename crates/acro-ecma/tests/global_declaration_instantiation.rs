//! Global `var` and function declarations follow GlobalDeclarationInstantiation and, for
//! indirect eval, EvalDeclarationInstantiation (ECMA-262 16.1.7, 19.2.1.3).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn descriptor(name: &str) -> String {
    format!(
        "(d => [d.writable, d.enumerable, d.configurable].join())\
         (Object.getOwnPropertyDescriptor(globalThis, '{name}'))"
    )
}

#[test]
fn script_bindings_are_not_configurable() {
    evaluates_to(
        &format!(
            "var v; function f() {{}} {} + '|' + {}",
            descriptor("v"),
            descriptor("f")
        ),
        "true,true,false|true,true,false",
    );
}

#[test]
fn indirect_eval_bindings_are_configurable() {
    evaluates_to(
        &format!(
            "(0, eval)('var v = 1; function f() {{ return 2; }}'); {} + '|' + {} + '|' + f()",
            descriptor("v"),
            descriptor("f")
        ),
        "true,true,true|true,true,true|2",
    );
    evaluates_to("(0, eval)('var v = 1'); delete v; typeof v", "undefined");
}

#[test]
fn a_configurable_global_is_redefined_by_a_function_declaration() {
    evaluates_to(
        &format!(
            "Object.defineProperty(globalThis, 'f', {{ get() {{ return 1; }}, configurable: true }}); \
             (0, eval)('function f() {{ return 3; }}'); f() + '|' + {}",
            descriptor("f")
        ),
        "3|true,true,true",
    );
}

#[test]
fn undeclarable_globals_throw_before_any_binding_is_created() {
    evaluates_to(
        "var caught; try { (0, eval)('function a() {} function NaN() {} function b() {}'); } \
         catch (e) { caught = e.constructor === TypeError; } \
         caught + '|' + ('a' in globalThis) + '|' + ('b' in globalThis)",
        "true|false|false",
    );
    evaluates_to(
        "Object.preventExtensions(globalThis); var caught; \
         try { (0, eval)('var fresh;'); } catch (e) { caught = e.constructor === TypeError; } \
         caught + '|' + ('fresh' in globalThis)",
        "true|false",
    );
}

#[test]
fn strict_indirect_eval_keeps_its_declarations() {
    evaluates_to(
        "(0, eval)('\"use strict\"; var v = 1; function f() {}'); typeof v + typeof f",
        "undefinedundefined",
    );
    evaluates_to(
        "(0, eval)('\"use strict\"; var v = 4; function f() { return v; } f()')",
        "4",
    );
}
