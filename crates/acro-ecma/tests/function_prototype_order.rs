//! A function's `prototype` object is made on first use, and nothing may tell that from outside.

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

const FUNCTIONS: [&str; 4] = [
    "function f() {}",
    "function* f() {}",
    "async function* f() {}",
    "var f = function () {};",
];

#[test]
fn freezing_covers_an_unused_prototype() {
    for function in FUNCTIONS {
        for used in ["", "f.prototype;"] {
            let source = format!(
                "{function} {used} Object.freeze(f);
                var before = f.prototype, log = [Object.isFrozen(f)];
                f.prototype = {{ evil: 1 }};
                log.push(f.prototype === before, f.prototype.evil);
                try {{ (function () {{ 'use strict'; f.prototype = 1; }})(); }} catch (e) {{ log.push(e.name); }}
                log.push(Reflect.defineProperty(f, 'prototype', {{ value: 5 }}));
                log.push(Object.getOwnPropertyDescriptor(f, 'prototype').writable, Object.isFrozen(f));
                log.join()"
            );
            assert_eq!(
                eval(&source),
                "true,true,,TypeError,false,false,true",
                "{source}"
            );
        }
    }
}

#[test]
fn sealing_and_preventing_extensions_leave_it_writable() {
    for function in FUNCTIONS {
        for method in ["seal", "preventExtensions"] {
            for used in ["", "f.prototype;"] {
                let source = format!(
                    "{function} {used} Object.{method}(f);
                    var log = [Object.isFrozen(f), Object.isSealed(f), Object.getOwnPropertyNames(f)];
                    f.prototype = 5; f.other = 1;
                    log.concat(f.prototype, 'other' in f, Object.isExtensible(f)).join()"
                );
                let sealed = method == "seal";
                assert_eq!(
                    eval(&source),
                    format!("false,{sealed},length,name,prototype,5,false,false"),
                    "{source}"
                );
            }
        }
    }
}

/// The order that the keys are made in: `length`, `name`, `prototype`, then everything else.
#[test]
fn keys_are_in_the_order_of_creation() {
    for (change, expected) in [
        ("", "length,name,prototype"),
        ("f.x = 1;", "length,name,prototype,x"),
        ("f.x = 1; f.prototype;", "length,name,prototype,x"),
        ("f.prototype.y = 1; f.x = 1;", "length,name,prototype,x"),
        (
            "Object.defineProperty(f, 'x', { value: 1 });",
            "length,name,prototype,x",
        ),
        (
            "Object.assign(f, { x: 1, 3: 1 });",
            "3,length,name,prototype,x",
        ),
        ("delete f.name;", "length,prototype"),
        (
            "delete f.name; Object.defineProperty(f, 'name', { value: 1 });",
            "length,prototype,name",
        ),
        ("delete f.length; f.x = 1;", "name,prototype,x"),
        (
            "Object.defineProperty(f, 'name', { value: 'g' }); f.x = 1;",
            "length,name,prototype,x",
        ),
        (
            "f.x = 1; delete f.x; f.prototype; f.z = 1;",
            "length,name,prototype,z",
        ),
    ] {
        for function in FUNCTIONS {
            for list in [
                "Reflect.ownKeys(f)",
                "Object.getOwnPropertyNames(f)",
                "Reflect.ownKeys(new Proxy(f, {}))",
                "Object.keys(Object.getOwnPropertyDescriptors(f))",
            ] {
                let source = format!("{function} {change} {list}.join()");
                assert_eq!(eval(&source), expected, "{source}");
            }
        }
    }
    // One site that adds to functions of several kinds.
    let source = "var add = (f) => { f.x = 1; return Reflect.ownKeys(f).join(); };
        [() => 1, Math.max, function () {}, () => 2, class {}, { m() {} }.m, async () => 1,
         function* () {}].map(add).join(' ')";
    let plain = "length,name,x";
    let constructor = "length,name,prototype,x";
    assert_eq!(
        eval(source),
        [
            plain,
            plain,
            constructor,
            plain,
            constructor,
            plain,
            plain,
            constructor
        ]
        .join(" ")
    );
}

#[test]
fn functions_without_a_prototype_stay_without() {
    for function in [
        "var f = () => 1;",
        "var f = { m() {} }.m;",
        "async function f() {}",
        "var f = async () => 1;",
        "var f = Math.max;",
        "var f = (function () {}).bind();",
    ] {
        let source = format!(
            "{function} Object.freeze(f); [Reflect.ownKeys(f), 'prototype' in f, Object.isFrozen(f)].join()"
        );
        assert_eq!(eval(&source), "length,name,false,true", "{source}");
    }
}

#[test]
fn classes_keep_their_order() {
    let source = "var k = 'dyn';
        class A { static #p = 1; static m() {} static x = 1; static [k]() {} static get g() { return this.#p; } }
        Object.freeze(A);
        [Reflect.ownKeys(A), Object.getOwnPropertyDescriptor(A, 'prototype').writable, A.g].join()";
    assert_eq!(eval(source), "length,name,prototype,m,dyn,g,x,false,1");
}

/// A private member that a function gets comes after its `prototype` too.
#[test]
fn private_members_do_not_change_the_order() {
    let source = "class Base { constructor(o) { return o; } }
        class Stamp extends Base { #a = 1; #m() {} get #g() { return 1; } static has(o) { return #a in o; } }
        function f() {} new Stamp(f); f.x = 1;
        [Stamp.has(f), Reflect.ownKeys(f)].join()";
    assert_eq!(eval(source), "true,length,name,prototype,x");
}

/// An ordinary object can have the shape of a new function, and a site that added a property to
/// one must still create the function's `prototype` first.
#[test]
fn a_warm_cache_keeps_the_order_of_a_functions_keys() {
    assert_eq!(
        eval(
            "function add(o) { o.foo = 1; }
            function like() {
                const o = {};
                Object.defineProperty(o, 'length', { value: 0, configurable: true });
                Object.defineProperty(o, 'name', { value: '', configurable: true });
                return o;
            }
            for (let i = 0; i < 5; i++) add(like());
            function g() {}
            Object.setPrototypeOf(g, {});
            add(g);
            Reflect.ownKeys(g).join()"
        ),
        "length,name,prototype,foo"
    );
}
