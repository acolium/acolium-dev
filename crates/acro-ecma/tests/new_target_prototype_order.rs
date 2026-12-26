//! Built-in constructors read `newTarget.prototype` when they allocate the object, before the
//! arguments are converted or iterated (ECMA-262 10.1.14).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn a_collection_is_filled_through_the_subclass_method() {
    evaluates_to(
        "class S extends Set { add(v) { return super.add(v * 10); } } [...new S([1, 2])].join()",
        "10,20",
    );
    evaluates_to(
        "class M extends Map { set(k, v) { return super.set(k, v + 1); } } \
         new M([['a', 1]]).get('a')",
        "2",
    );
    evaluates_to(
        "var n = 0, o = {}; class W extends WeakSet { add(v) { n++; return super.add(v); } } \
         class X extends WeakMap { set(k, v) { n++; return super.set(k, v); } } \
         new W([o]); new X([[o, 1]]); n",
        "2",
    );
}

#[test]
fn a_throwing_subclass_method_closes_the_iterator() {
    evaluates_to(
        "var closed = 0; class S extends Set { add() { throw 'add'; } } \
         var source = { [Symbol.iterator]() { return { \
             next() { return { value: 1, done: false }; }, return() { closed++; return {}; } }; } }; \
         var caught; try { new S(source); } catch (e) { caught = e; } caught + closed",
        "add1",
    );
}

#[test]
fn the_prototype_is_read_before_the_arguments() {
    let target = "var log = []; var NT = Object.defineProperty(function () {}.bind(), 'prototype', \
                  { get() { log.push('prototype'); return null; } }); \
                  var arg = (name, value) => ({ valueOf() { log.push(name); return value; }, \
                  toString() { log.push(name); return value; } });";
    evaluates_to(
        &format!("{target} Reflect.construct(RegExp, [/a/, arg('flags', 'g')], NT); log.join()"),
        "prototype,flags",
    );
    evaluates_to(
        &format!(
            "{target} Reflect.construct(RegExp, [arg('pattern', 'a'), arg('flags', 'g')], NT); \
             log.join()"
        ),
        "prototype,pattern,flags",
    );
    evaluates_to(
        &format!(
            "{target} Reflect.construct(Int8Array, [new ArrayBuffer(8), arg('offset', 0), \
             arg('length', 1)], NT); log.join()"
        ),
        "prototype,offset,length",
    );
    evaluates_to(
        &format!(
            "{target} Object.getPrototypeOf(Reflect.construct(Set, [], NT)) === Set.prototype \
             && log.length === 1"
        ),
        "true",
    );
}
