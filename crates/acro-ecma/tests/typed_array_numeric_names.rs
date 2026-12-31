//! `NaN` and `Infinity` are canonical numeric strings, so a typed array has no such property, also
//! when the name follows a dot or a warm cache knows it from other objects.

use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source).expect("evaluates") {
        Completion::String(text) => text,
        other => panic!("not a string: {other:?}"),
    }
}

#[test]
fn writes_are_ignored_and_reads_are_undefined() {
    for name in ["NaN", "Infinity"] {
        for warm in [
            "",
            "for (let i = 0; i < 5; i++) { set({}); get({}); get(set({})); }",
        ] {
            for strict in ["", "'use strict';"] {
                let source = format!(
                    "function set(o) {{ {strict} o.{name} = 1; return o; }}
                    function get(o) {{ return o.{name}; }}
                    {warm}
                    Object.prototype.{name} = 'inherited';
                    const array = new Int8Array(2);
                    set(array);
                    const {{ {name}: pattern }} = array;
                    array.{name} += 1;
                    [get(array), pattern, Reflect.ownKeys(array).join(), '{name}' in array,
                     get(Object.create(array)), get(set({{}})), get({{}})].join(' ')"
                );
                assert_eq!(eval(&source), "  0,1 false  1 inherited", "{source}");
            }
        }
    }
}

/// The value is converted before the index is found to be invalid.
#[test]
fn the_value_is_still_converted() {
    assert_eq!(
        eval(
            "let log = [];
            const value = { valueOf() { log.push('converted'); return 1; } };
            new Int8Array(2).NaN = value;
            try { new BigInt64Array(2).Infinity = 1; } catch (e) { log.push(e.name); }
            log.join()"
        ),
        "converted,TypeError"
    );
}

/// Through a prototype chain: the store on the object below ends at the typed array.
#[test]
fn a_typed_array_as_prototype() {
    assert_eq!(
        eval(
            "function set(o) { o.NaN = 1; }
            for (let i = 0; i < 5; i++) set({});
            const below = Object.create(new Int8Array(2));
            set(below);
            [Reflect.ownKeys(below).length, below.NaN, delete below.NaN].join()"
        ),
        "0,,true"
    );
}
