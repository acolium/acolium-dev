//! An object assignment pattern evaluates a property reference target before it reads the
//! source property (ECMA-262 13.15.5.6 KeyedDestructuringAssignmentEvaluation step 1).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn target_is_evaluated_before_the_read() {
    evaluates_to(
        "var log = []; var t = { set x(v) { log.push('set' + v); } }; \
         function target() { log.push('target'); return t; } \
         var source = { get a() { log.push('get'); return 1; } }; \
         ({ a: target().x } = source); log.join()",
        "target,get,set1",
    );
    evaluates_to(
        "var log = []; var source = { get [1]() { log.push('get'); return 2; } }; var o = {}; \
         ({ [(log.push('key'), 1)]: o[(log.push('target'), 'k')] } = source); \
         log.join() + ' ' + o.k",
        "key,target,get 2",
    );
}

#[test]
fn patterns_still_bind() {
    evaluates_to(
        "var o = {}; ({ 0: o.a, ['b']: o.b, c: o.c = 5 } = { 0: 1, b: 2 }); o.a + o.b + o.c",
        "8",
    );
    evaluates_to(
        "var { a, b: [c], ...r } = { a: 1, b: [2], d: 3 }; a + c + r.d",
        "6",
    );
}
