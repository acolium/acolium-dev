//! A property write on a primitive goes through the prototype chain with the primitive as the
//! receiver: inherited setters and proxies see it, and anything else is a refused write
//! (ECMA-262 6.2.5.6 PutValue step 3, 10.1.9.2 OrdinarySetWithOwnDescriptor).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn inherited_setters_and_proxies_see_the_write() {
    evaluates_to(
        "'use strict'; var seen; Object.defineProperty(String.prototype, 'z', \
         { set(v) { seen = typeof this + v; }, configurable: true }); 's'.z = 1; seen",
        "string1",
    );
    evaluates_to(
        "var receiver; Object.setPrototypeOf(Number.prototype, new Proxy({}, \
         { set(t, k, v, r) { receiver = typeof r; return true; } })); 0..t = 1; receiver",
        "number",
    );
    evaluates_to(
        "var count = 0; Object.setPrototypeOf(Boolean.prototype, new Proxy({}, \
         { set() { count++; return true; } })); true.a = 1; true['b'] = 2; count",
        "2",
    );
}

#[test]
fn other_writes_are_refused() {
    evaluates_to("(1).x = 2; typeof (1).x", "undefined");
    evaluates_to(
        "'use strict'; try { (1).x = 2; 'no' } catch (e) { e.name }",
        "TypeError",
    );
    evaluates_to(
        "'use strict'; try { 'ab'.length = 2; 'no' } catch (e) { e.name }",
        "TypeError",
    );
    evaluates_to(
        "'use strict'; try { 'ab'[0] = 2; 'no' } catch (e) { e.name }",
        "TypeError",
    );
}

#[test]
fn an_index_past_the_end_of_a_string_is_read_from_the_prototype() {
    evaluates_to(
        "String.prototype[5] = 'x'; var i = 5; \
         ['a'[5], 'a'[i], 'a'['5'], 'abcdef'[i], 'a'[4], '\\u4e00'[i]].join()",
        "x,x,x,f,,x",
    );
    evaluates_to(
        "var seen; Object.defineProperty(String.prototype, 7, \
         { get() { 'use strict'; return typeof this; } }); 'ab'[7]",
        "string",
    );
}
