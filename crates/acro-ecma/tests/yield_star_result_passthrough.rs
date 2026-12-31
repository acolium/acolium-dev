//! A sync generator's `yield*` yields the inner iterator's result object itself, without
//! reading its `value` until the delegation is done (ECMA-262 14.4.14).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn inner_results_pass_through_untouched() {
    evaluates_to(
        "var reads = 0; var result = Object.defineProperty({ done: false }, 'value', \
           { get() { reads++; return 1; } }); \
         var inner = { [Symbol.iterator]() { return { next() { return result; } }; } }; \
         function* g() { yield* inner; } var it = g(); \
         var r1 = it.next(); var r2 = it.next(); \
         (r1 === result) + ' ' + (r2 === result) + ' ' + reads",
        "true true 0",
    );
    evaluates_to(
        "function* a() { yield 1; yield 2; return 3; } \
         function* b() { var r = yield* a(); yield r; } [...b()].join()",
        "1,2,3",
    );
}
