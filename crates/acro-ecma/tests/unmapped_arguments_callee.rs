//! An unmapped arguments object, of strict code or of a sloppy function whose parameter list is
//! not simple, has a `callee` accessor that is %ThrowTypeError% (ECMA-262 10.4.4.6).

use acro_ecma::{Limits, Runtime};

#[test]
fn non_simple_parameters_give_arguments_a_throwing_callee() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "const thrower = Object.getOwnPropertyDescriptor(
               (function () { 'use strict'; return arguments; })(), 'callee').get;
             function simple(a) { return arguments; }
             function defaults(a = 0) { return arguments; }
             function rest(...a) { return arguments; }
             function pattern([a]) { return arguments; }
             [simple(1), defaults(), rest(), pattern([])].map(args => {
               const d = Object.getOwnPropertyDescriptor(args, 'callee');
               return 'value' in d ? typeof d.value : d.get === thrower && d.set === thrower;
             }).join()",
        )
        .expect("script runs");
    assert_eq!(result.to_js_string(), "function,true,true,true");
}
