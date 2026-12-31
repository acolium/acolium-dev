//! The built-in iterators' `next` methods require an object with the iterator's own internal
//! slots: an object that inherits from an iterator, or another object, is a TypeError.

use acro_ecma::{Limits, Runtime};

#[test]
fn iterator_next_rejects_receivers_without_its_internal_slots() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "const cases = [
               [[0][Symbol.iterator](), x => Object.create(x)],
               [''[Symbol.iterator](), x => Object.create(x)],
               [/./[Symbol.matchAll](''), x => Object.create(x)],
               [new Map([[1, 2]]).entries(), () => new Map()],
               [new Set([1]).values(), () => ({})],
               [[0].keys(), () => new Proxy([0].keys(), {})],
             ];
             cases.map(([iterator, other]) => {
               try { iterator.next.call(other(iterator)); return 'no'; }
               catch (e) { return e.name + ':' + JSON.stringify(iterator.next()); }
             }).join('|')",
        )
        .expect("script runs");
    assert_eq!(
        result.to_js_string(),
        "TypeError:{\"value\":0,\"done\":false}|TypeError:{\"done\":true}|\
         TypeError:{\"done\":true}|TypeError:{\"value\":[1,2],\"done\":false}|\
         TypeError:{\"value\":1,\"done\":false}|TypeError:{\"value\":0,\"done\":false}"
    );
}

#[test]
fn regexp_string_iterators_and_symbol_to_primitive_have_their_spec_attributes() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "const d = Object.getOwnPropertyDescriptor(Symbol.prototype, Symbol.toPrimitive);
             [Object.prototype.toString.call(/./[Symbol.matchAll]('')),
              d.writable, d.enumerable, d.configurable].join()",
        )
        .expect("script runs");
    assert_eq!(
        result.to_js_string(),
        "[object RegExp String Iterator],false,false,true"
    );
}
