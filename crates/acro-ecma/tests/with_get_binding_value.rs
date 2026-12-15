//! Reading a name that a `with` object provides asks the object again whether it has the
//! name before reading it, since an `@@unscopables` getter may have removed it
//! (ECMA-262 9.1.1.2.6 GetBindingValue).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

const LOGGING_PROXY: &str = "var log = []; var p = new Proxy({ Object }, { \
    has(t, k) { log.push('has:' + String(k)); return Reflect.has(t, k); }, \
    get(t, k, r) { log.push('get:' + String(k)); return Reflect.get(t, k, r); } });";

#[test]
fn reads_check_the_binding_again() {
    let expected = "has:Object,get:Symbol(Symbol.unscopables),has:Object,get:Object";
    evaluates_to(
        &format!("{LOGGING_PROXY} with (p) {{ Object; }} log.join()"),
        expected,
    );
    evaluates_to(
        &format!("{LOGGING_PROXY} with (p) {{ typeof Object; }} log.join()"),
        expected,
    );
}

#[test]
fn a_removed_binding_reads_undefined() {
    evaluates_to(
        "var o = { x: 1, get [Symbol.unscopables]() { delete o.x; return undefined; } }; \
         var r; with (o) { r = x; } String(r)",
        "undefined",
    );
    evaluates_to(
        "var o = { a: 2 }; var r; with (o) { r = typeof a + a; } r",
        "number2",
    );
}
