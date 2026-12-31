//! An array pattern's property-reference target is evaluated before the iterator step that
//! reads its value (ECMA-262 13.15.5.5 AssignmentElement step 1, 13.15.5.6).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn targets_are_evaluated_before_steps() {
    let script = "var log = []; \
        var iterable = { [Symbol.iterator]() { return { \
          next() { log.push('next'); return { done: false, value: 1 }; }, \
          return() { log.push('return'); return {}; } }; } }; \
        var o = { set p(v) { log.push('set ' + v); } }; \
        function obj() { log.push('obj'); return o; } \
        function key() { log.push('key'); return 'p'; } \
        [ obj()[key()] = 5, obj().p ] = iterable; log.join()";
    evaluates_to(script, "obj,key,next,set 1,obj,next,set 1,return");
}

#[test]
fn a_throwing_target_closes_the_iterator_without_a_step() {
    let script = "var nexts = 0, returns = 0; \
        var iterable = { [Symbol.iterator]() { return { \
          next() { nexts++; return { done: true }; }, \
          return() { returns++; return {}; } }; } }; \
        function thrower() { throw new RangeError(); } \
        try { [ {}[thrower()] ] = iterable; } catch (e) { } \
        try { [ ...{}[thrower()] ] = iterable; } catch (e) { } \
        nexts + ' ' + returns";
    evaluates_to(script, "0 2");
}

#[test]
fn defaults_still_apply_to_property_targets() {
    evaluates_to(
        "var o = {}; [ o.a = 3, o['b'] = 4 ] = [undefined, 5]; o.a + o.b",
        "8",
    );
    evaluates_to(
        "class C { #x; m() { [ this.#x = 6 ] = []; return this.#x; } } new C().m()",
        "6",
    );
}
