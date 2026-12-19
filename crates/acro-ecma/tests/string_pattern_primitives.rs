//! String.prototype.match, matchAll, replace, replaceAll, search and split consult a pattern's
//! symbol method only when the pattern is an object (ECMA-262 22.1.3).

use acro_ecma::{Limits, Runtime};

#[test]
fn a_primitive_pattern_never_reaches_its_prototype_symbol_methods() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "for (const symbol of [Symbol.match, Symbol.matchAll, Symbol.replace,
                                   Symbol.search, Symbol.split]) {
               for (const proto of [Number.prototype, String.prototype]) {
                 Object.defineProperty(proto, symbol, { get() { throw new Error('read'); } });
               }
             }
             ['a1b1c'.split(1).join(), 'a1b'.replace(1, '-'), 'a1b1'.replaceAll(1, '-'),
              'a1b'.search(1), 'a1b'.match('1').index, [...'a1b1'.matchAll('1')].length].join('|')",
        )
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(result.to_js_string(), "a,b,c|a-b|a-b-|1|1|2");
}
