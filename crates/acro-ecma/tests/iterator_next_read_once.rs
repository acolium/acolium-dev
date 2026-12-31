//! An iterator's `next` method is read once, when the iterator is opened, and that method is
//! called for every step (ECMA-262 7.4.2 GetIteratorFromMethod, 7.4.8 IteratorStep).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

/// An iterable of three ones whose `next` getter counts its reads in `reads`.
const COUNTING: &str = "var reads = 0; var it = { [Symbol.iterator]() { this.i = 0; return this; }, \
    get next() { reads++; var self = this; \
    return function () { return { done: self.i++ > 2, value: 1 }; }; } };";

#[test]
fn every_consumer_reads_next_once() {
    for (consumer, expected) in [
        (
            "(function () { var s = 0; for (var v of it) s += v; return s; })()",
            "3 1",
        ),
        (
            "(function () { var [a, ...rest] = it; return rest.length + 1; })()",
            "3 1",
        ),
        ("[...it].length", "3 1"),
        ("Array.from(it).length", "3 1"),
        ("new Set(it).size + 2", "3 1"),
    ] {
        evaluates_to(&format!("{COUNTING} ({consumer}) + ' ' + reads"), expected);
    }
}

#[test]
fn a_replaced_next_is_not_seen() {
    evaluates_to(
        "var log = []; var iter = { [Symbol.iterator]() { return this; }, i: 0, \
         next() { log.push('a'); return { done: this.i++ > 1, value: 0 }; } }; \
         for (var v of iter) iter.next = function () { throw new Error('re-read'); }; \
         log.join('')",
        "aaa",
    );
}

#[test]
fn a_non_callable_next_throws_when_stepped() {
    evaluates_to(
        "var it = { [Symbol.iterator]() { return { next: 5 }; } }; \
         try { for (var x of it); 'no' } catch (e) { e.name }",
        "TypeError",
    );
}
