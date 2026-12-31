//! Array.from of a string goes through its @@iterator once that is patched, and reads the string
//! as array-like once it is removed.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn array_from_follows_the_string_iterator() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var clef = '\\ud834\\udd1e', out = [];
         var saved = Object.getOwnPropertyDescriptor(String.prototype, Symbol.iterator);
         out.push(Array.from(clef + 'G').length);
         String.prototype[Symbol.iterator] = function* () { yield 1; yield 2; };
         out.push(Array.from('anything').join(''));
         delete String.prototype[Symbol.iterator];
         out.push(Array.from(clef).length);
         Object.defineProperty(String.prototype, Symbol.iterator, saved);
         out.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("2,12,2".into())
    );
    let patched_next = "var proto = Object.getPrototypeOf('x'[Symbol.iterator]());
         var original = proto.next;
         proto.next = function () { return { done: true }; };
         var length = Array.from('abc').length;
         proto.next = original;
         length === 0 && Array.from('abc').length === 3";
    assert_eq!(
        runtime.eval(patched_next).expect("evaluates"),
        Completion::Bool(true)
    );
}
