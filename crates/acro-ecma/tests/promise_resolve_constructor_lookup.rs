//! PromiseResolve reads a promise's `constructor` and keeps the promise only when it is
//! %Promise% (ECMA-262 27.2.4.7.1), so Await and async iteration observe the lookup.
use acro_ecma::{Limits, Runtime};

fn run(scripts: &[&str]) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let mut last = String::new();
    for script in scripts {
        last = runtime
            .eval(script)
            .unwrap_or_else(|error| panic!("{script}\n=> {error}"))
            .to_js_string();
    }
    last
}

#[test]
fn for_await_reads_constructor_as_specified() {
    let setup = "var actual = []; \
        async function f() { var p = Promise.resolve(0); actual.push('pre'); \
          for await (var x of [p]) { actual.push('loop'); } actual.push('post'); } \
        Promise.resolve(0).then(() => actual.push('tick 1')).then(() => actual.push('tick 2')) \
          .then(() => actual.push('tick 3')).then(() => actual.push('tick 4')); \
        Object.defineProperty(Promise.prototype, 'constructor', \
          { get() { actual.push('constructor'); return Promise; }, configurable: true }); \
        f(); 0";
    assert_eq!(
        run(&[setup, "actual.join()"]),
        "pre,constructor,constructor,tick 1,tick 2,loop,constructor,tick 3,tick 4,post"
    );
}

#[test]
fn await_wraps_a_promise_with_another_constructor() {
    let setup = "var seen = []; var p = Promise.resolve(1); \
        Object.defineProperty(p, 'constructor', { value: function () {} }); \
        var then = p.then; p.then = function (a, b) { seen.push('then'); \
          return then.call(this, a, b); }; \
        (async function () { seen.push(await p); })(); 0";
    assert_eq!(run(&[setup, "seen.join()"]), "then,1");
}
