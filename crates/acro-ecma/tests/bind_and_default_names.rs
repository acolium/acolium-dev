//! Function.prototype.bind asks a proxy target whether it owns `length`, and an anonymous
//! function given as a parameter's default is named after the parameter.
use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::Bool(true),
        "{source}"
    );
}

#[test]
fn bind_reads_length_through_proxy_traps() {
    check(
        "var asked = [];
         var proxy = new Proxy(function () {}, {
           getOwnPropertyDescriptor(target, name) { asked.push(name); return { value: 3, configurable: true }; },
           get(target, name) { return name === 'length' ? 3 : name === 'name' ? 'p' : undefined; },
         });
         var bound = Function.prototype.bind.call(proxy, null, 1);
         bound.length === 2 && bound.name === 'bound p' && asked.join() === 'length'",
    );
}

#[test]
fn default_parameters_name_anonymous_functions() {
    check(
        "var names = [
           (function (a = function () {}) { return a; })().name,
           (function (b = class {}) { return b; })().name,
           ((c = () => 0) => c)().name,
           (function (d = function named() {}) { return d; })().name,
           (function (e = function () {}) { return e; })(function () {}).name,
         ];
         names.join() === 'a,b,c,named,'",
    );
}
