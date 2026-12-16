//! Function.prototype.toString shows functions in the NativeFunction form, whose name must be a
//! PropertyName: a private or otherwise non-identifier name is left out.

use acro_ecma::{Limits, Runtime};

#[test]
fn native_form_names_are_property_names_only() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "const c = new (class { #f() {} get g() { return this.#f; } });
             const o = { get x() {}, [Symbol.iterator]() {}, ['a b']() {}, ok() {} };
             [c.g, Object.getOwnPropertyDescriptor(o, 'x').get, o[Symbol.iterator], o['a b'], o.ok]
               .map(String).join('|')",
        )
        .expect("script runs");
    assert_eq!(
        result.to_js_string(),
        "function () { [native code] }|function get x() { [native code] }|\
         function [Symbol.iterator]() { [native code] }|function () { [native code] }|\
         function ok() { [native code] }"
    );
}
