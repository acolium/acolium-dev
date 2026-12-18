//! Function.prototype.toString shows functions without source text in the NativeFunction form,
//! whose name must be a PropertyName: a private or otherwise non-identifier name is left out.
//! A callable proxy has no source text, and reports whatever name its trap returns.

use acro_ecma::{Limits, Runtime};

#[test]
fn native_form_names_are_property_names_only() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "const named = (name) => new Proxy(function () {}, {
               get: (target, key) => key === 'name' ? name : target[key],
             });
             ['#f', 'get x', '[Symbol.iterator]', 'a b', 'ok']
               .map((name) => String(named(name))).join('|')",
        )
        .expect("script runs");
    assert_eq!(
        result.to_js_string(),
        "function () { [native code] }|function get x() { [native code] }|\
         function [Symbol.iterator]() { [native code] }|function () { [native code] }|\
         function ok() { [native code] }"
    );
}
