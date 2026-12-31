//! A derived class without a constructor passes its arguments to the parent without array
//! iteration (ECMA-262 15.7.14 step 10.a), so patching `Array.prototype[Symbol.iterator]`
//! is not observed.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn arguments_are_forwarded_without_iteration() {
    evaluates_to(
        "Array.prototype[Symbol.iterator] = function () { throw new Error('iterated'); }; \
         class B { constructor(v, w) { this.v = v + w; } } class D extends B {} new D(2, 3).v",
        "5",
    );
    evaluates_to(
        "class B { constructor(...a) { this.n = a.length; } } class D extends B {} \
         class E extends D {} new E(1, 2, 3).n",
        "3",
    );
    evaluates_to(
        "class B { constructor() { this.t = new.target.name; } } class D extends B {} new D().t",
        "D",
    );
}
