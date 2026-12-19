//! A suspended generator or async body keeps its bindings that are still in the temporal dead
//! zone: resuming must not turn them into undefined.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(runtime: &mut Runtime, script: &str, expected: &str) {
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn generator_bindings_stay_in_the_dead_zone_across_yield() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    evaluates_to(
        &mut runtime,
        "function* g() { yield 1; x; let x = 2; } var it = g(); it.next(); \
         try { it.next(); 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
    evaluates_to(
        &mut runtime,
        "function* h() { let y; yield 1; return y; } var it2 = h(); it2.next(); \
         String(it2.next().value)",
        "undefined",
    );
}

#[test]
fn async_bindings_stay_in_the_dead_zone_across_await() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    evaluates_to(
        &mut runtime,
        "globalThis.out = ''; (async function () { await 0; z; let z = 1; })() \
         .then(() => out = 'fulfilled', e => out = e.name); 0",
        "0",
    );
    evaluates_to(&mut runtime, "out", "ReferenceError");
}
