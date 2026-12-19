//! Only plain sloppy functions keep the legacy `caller` and `arguments` reads; generators,
//! async functions, methods, arrows and classes reach %ThrowTypeError% (ECMA-262 17.1, 10.2.4).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn restricted_functions_throw_on_caller_and_arguments() {
    for function in [
        "(function* () {})",
        "(async function () {})",
        "(() => {})",
        "({ m() {} }).m",
        "(class {})",
    ] {
        for property in ["caller", "arguments"] {
            let script =
                format!("var f = {function}; try {{ f.{property}; 'no' }} catch (e) {{ e.name }}");
            evaluates_to(&script, "TypeError");
        }
    }
    evaluates_to("function f() {} String(f.caller)", "undefined");
}
