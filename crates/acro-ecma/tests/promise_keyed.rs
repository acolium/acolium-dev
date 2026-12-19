//! Promise.allKeyed and Promise.allSettledKeyed resolve each enumerable own property of an object
//! (strings and symbols, in key order) and fulfil with a null-prototype object of the results.
//! Results that settle in fewer jobs come first.
use acro_ecma::{Completion, Limits, Runtime};

fn eval(runtime: &mut Runtime, source: &str) -> Completion {
    runtime.eval(source).expect("evaluates")
}

#[test]
fn keyed_combinators_fulfil_with_keyed_objects() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    eval(
        &mut runtime,
        "var out = [];
         var sym = Symbol('s');
         var input = { b: Promise.resolve(1), a: 2, [sym]: Promise.resolve(3) };
         Object.defineProperty(input, 'hidden', { enumerable: false, get() { throw 'read'; } });
         Promise.allKeyed(input).then(function (r) {
           out.push(Object.getPrototypeOf(r) === null, Reflect.ownKeys(r).length, r.b, r.a, r[sym]);
         });
         Promise.allSettledKeyed({ ok: 1, bad: Promise.reject('no') }).then(function (r) {
           out.push(r.ok.status + ':' + r.ok.value, r.bad.status + ':' + r.bad.reason);
         });
         Promise.allKeyed({ x: Promise.reject('first') }).catch(function (e) { out.push('rejected:' + e); });
         Promise.allKeyed(5).catch(function (e) { out.push(e.name); });
         Promise.allKeyed({}).then(function (r) { out.push('empty:' + Object.keys(r).length); });",
    );
    assert_eq!(
        eval(&mut runtime, "out.join()"),
        Completion::String(
            "TypeError,empty:0,true,3,1,2,3,fulfilled:1,rejected:no,rejected:first".into()
        )
    );
}
