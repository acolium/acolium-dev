//! An array destructuring pattern closes its iterator when a generator `return()` leaves the
//! pattern at a `yield` inside it (ECMA-262 13.15.5.2, 8.6.2: IteratorClose on abrupt
//! completion), and requires an object from `return`.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

const ITERABLE: &str = "var returns = 0; var result = {}; \
    var iterable = { [Symbol.iterator]() { return { \
      next() { return { done: false, value: undefined }; }, \
      return() { returns++; return result; } }; } };";

#[test]
fn generator_return_inside_a_pattern_closes_its_iterator() {
    for pattern in [
        "var x; [ x = yield ] = iterable;",
        "var x; [ {} = yield ] = iterable;",
        "var [ y = yield ] = iterable;",
        "var x; [ x = yield, ...x ] = iterable;",
    ] {
        let script = format!(
            "{ITERABLE} function* g() {{ {pattern} }} var it = g(); it.next(); \
             var r = it.return(7); returns + ' ' + r.value + ' ' + r.done"
        );
        evaluates_to(&script, "1 7 true");
    }
}

#[test]
fn a_non_object_return_result_throws() {
    let script = format!(
        "{ITERABLE} result = null; function* g() {{ var x; [ x = yield ] = iterable; }} \
         var it = g(); it.next(); try {{ it.return(1); 'no' }} catch (e) {{ e.name + returns }}"
    );
    evaluates_to(&script, "TypeError1");
}

#[test]
fn finished_patterns_are_not_closed_again() {
    let script = format!(
        "{ITERABLE} function* g() {{ var x; [ x ] = iterable; yield; }} \
         var it = g(); it.next(); it.return(); returns"
    );
    evaluates_to(&script, "1");
}
