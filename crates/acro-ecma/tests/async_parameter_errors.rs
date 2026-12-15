//! An async function initializes its parameters inside its evaluation: an error from a
//! default rejects the returned promise instead of throwing (ECMA-262 15.8.4, 27.7.5.1).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(runtime: &mut Runtime, script: &str, expected: &str) {
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn default_errors_reject_the_promise() {
    for function in [
        "async function (a = b, b) {}",
        "async function (a = a) {}",
        "async function (a = (() => { throw new TypeError(); })()) {}",
        "async (a = b, b) => {}",
        "({ async m(a = b, b) {} }).m",
    ] {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let script = format!(
            "globalThis.log = []; var f = {function}; var p; \
             try {{ p = f(); log.push('returned'); }} catch (e) {{ log.push('threw'); }} \
             p.then(() => log.push('fulfilled'), (e) => log.push(e.name)); 0"
        );
        evaluates_to(&mut runtime, &script, "0");
        let log = runtime.eval("log.join()").expect("log").to_js_string();
        assert!(
            log == "returned,ReferenceError" || log == "returned,TypeError",
            "{function}: {log}"
        );
    }
}

#[test]
fn async_functions_with_valid_defaults_still_resolve() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    evaluates_to(
        &mut runtime,
        "globalThis.out = 0; (async function (a, b = a + 1) { return b; })(2).then(v => out = v); 0",
        "0",
    );
    evaluates_to(&mut runtime, "out", "3");
}
