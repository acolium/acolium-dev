//! Assigning a read-only array length fails without converting the value (a TypeError in
//! strict code), while a writable length still converts its value twice (ArraySetLength).
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn a_read_only_length_refuses_assignment_without_conversion() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r#"var a = Object.freeze([1]), n = 0, v = { valueOf() { n++; return 1; } };
        function strict(f) { try { f(); return 'no'; } catch (e) { return e.constructor.name; } }
        a.length = v;
        var b = [1, 2], m = 0;
        b.length = { valueOf() { m++; return 1; } };
        var c = [1];
        var w = { valueOf() { Object.defineProperty(c, 'length', { writable: false }); return 1; } };
        [strict(function () { 'use strict'; a.length = 1; }), strict(function () { 'use strict'; a['length'] = 1; }), n, a.length,
         Reflect.set(a, 'length', 1), m, b.length, Reflect.set(c, 'length', w)].join()"#;
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("TypeError,TypeError,0,1,false,2,1,true".into())
    );
}

/// A long array keeps its length apart from its elements, and the descriptor reports that one.
#[test]
fn the_length_descriptor_of_an_array_with_gaps() {
    let source = r"
        const lengths = array => [array.length, Object.getOwnPropertyDescriptor(array, 'length').value,
            Object.getOwnPropertyDescriptors(array).length.value,
            Object.create(null, { copy: Object.getOwnPropertyDescriptor(array, 'length') }).copy].join();
        const grown = [1, 2, 3]; grown.length = 100000;
        const far = []; far[5000000] = 1;
        const shrunk = [1, 2, 3]; shrunk.length = 4294967295; shrunk.length = 2;
        const fixed = new Array(100000);
        Object.defineProperty(fixed, 'length', { writable: false });
        const proxy = new Proxy(fixed, { get: (target, key) => Reflect.get(target, key) });
        [lengths(grown), lengths(new Array(4000000000)), lengths(far), lengths(shrunk), lengths([]),
            proxy.length, Object.getOwnPropertyDescriptor(fixed, 'length').writable].join(' ')";
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let four = |length: u32| format!("{length},{length},{length},{length}");
    let expected = format!(
        "{} {} {} {} {} 100000 false",
        four(100_000),
        four(4_000_000_000),
        four(5_000_001),
        four(2),
        four(0)
    );
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String(expected)
    );
}
