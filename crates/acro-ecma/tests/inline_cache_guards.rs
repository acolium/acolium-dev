//! A warm inline cache must notice every change that makes its answer wrong. Each case runs one
//! piece of code until its caches are filled, changes something, and runs the same code again.

use acro_ecma::{Completion, Limits, Runtime};

/// Evaluates the scripts one after another in one runtime and returns the last result.
fn last(scripts: &[&str]) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let mut result = Completion::Undefined;
    for script in scripts {
        result = runtime.eval(script).expect("evaluates");
    }
    match result {
        Completion::String(text) => text,
        other => panic!("not a string: {other:?}"),
    }
}

fn check(cases: &[(&[&str], &str)]) {
    for (scripts, expected) in cases {
        assert_eq!(last(scripts), *expected, "{scripts:#?}");
    }
}

#[test]
fn global_names() {
    const READ: &str =
        "var g = 1; function read() { return g; } for (var i = 0; i < 5; i++) read();
        function kind() { return typeof g; } kind(); kind();";
    const WRITE: &str = "var g = 1; function write(v) { g = v; } write(2); write(3);";
    check(&[
        (&[READ, "g = 7; String(read())"], "7"),
        // A name of the script scope hides a property of the global object from then on.
        (
            &[
                "globalThis.h = 1; function read() { return h; } read(); read();",
                "let h = 'lexical'; read()",
            ],
            "lexical",
        ),
        (
            &[
                "globalThis.h = 1; function write(v) { h = v; } write(2); write(3);",
                "let h = 'lexical'; write('new'); h + globalThis.h",
            ],
            "new3",
        ),
        // Deleted, and then another property takes the place.
        (
            &[
                "globalThis.d = 1; function read() { return d; } read(); read();
                 delete globalThis.d; globalThis.other = 2;
                 try { read() } catch (e) { e.name }",
            ],
            "ReferenceError",
        ),
        (
            &[
                "globalThis.d = 1; function write() { 'use strict'; d = 5; } write(); write();
                 delete globalThis.d; globalThis.other = 2;
                 let r; try { write(); r = 'stored' } catch (e) { r = e.name } r + other",
            ],
            "ReferenceError2",
        ),
        // Turned into an accessor, or made read-only.
        (
            &[
                "globalThis.a = 1; function read() { return a; } read(); read();
                 Object.defineProperty(globalThis, 'a', { get() { return 'got'; } }); read()",
            ],
            "got",
        ),
        (
            &[
                "globalThis.a = 1; function write(v) { a = v; } write(1); write(2); var log = '';
                 Object.defineProperty(globalThis, 'a', { set(v) { log += v; } }); write('x'); log",
            ],
            "x",
        ),
        (
            &[
                WRITE,
                "Object.defineProperty(globalThis, 'g', { writable: false }); write(9); String(g)",
            ],
            "3",
        ),
        // The dead zone of a script-scope name, and a constant one.
        (
            &[
                "function read() { return z; } let r; try { read() } catch (e) { r = e.name }
                 let z = 'set'; r + read() + read()",
            ],
            "ReferenceErrorsetset",
        ),
        (
            &["const c = 1; function write() { c = 2; } let r = '';
                 for (let i = 0; i < 3; i++) try { write() } catch (e) { r += e.name[0] } r + c"],
            "TTT1",
        ),
    ]);
}

#[test]
fn stores_of_new_properties() {
    const POINT: &str = "function P(v) { this.x = v; } for (var i = 0; i < 5; i++) new P(i);";
    let after = |change: &'static str| -> String { last(&[POINT, change]) };
    let own = "Object.keys(new P(4)).join() + new P(4).x";
    assert_eq!(after(own), "x4");
    for (change, expected) in [
        (
            "var log = ''; Object.defineProperty(P.prototype, 'x', { set(v) { log += v; } });
             Object.keys(new P(4)).join() + log",
            "4",
        ),
        (
            "var log = ''; Object.defineProperty(Object.prototype, 'x', { set(v) { log += v; } });
             Object.keys(new P(4)).join() + log",
            "4",
        ),
        (
            "Object.defineProperty(P.prototype, 'x', { value: 'fixed', writable: false });
             Object.keys(new P(4)).join() + new P(4).x",
            "fixed",
        ),
        // First a plain property, which restricts nothing, and then the same one frozen.
        (
            "P.prototype.x = 'proto'; new P(1); Object.freeze(P.prototype);
             Object.keys(new P(4)).join() + new P(4).x",
            "proto",
        ),
        (
            "var log = ''; Object.setPrototypeOf(P.prototype,
                 new Proxy({}, { set(t, k, v) { log += k + v; return true; } }));
             Object.keys(new P(4)).join() + log",
            "x4",
        ),
        (
            "P.prototype = { __proto__: { set x(v) { this.y = v; } } }; Object.keys(new P(4)).join()",
            "y",
        ),
        // A function further up has a read-only `name`.
        (
            "function N(v) { this.name = v; } new N(1); new N(2); N.prototype = function f() {};
             Object.keys(new N(4)).join() + new N(4).name",
            "f",
        ),
        // A receiver that takes no new property, at a site that has added to others.
        (
            "function add(o) { o.y = 1; return Object.keys(o).join(); } add({}); add({});
             add(Object.freeze({})) + add(Object.preventExtensions({})) + add({})",
            "y",
        ),
        (
            "class A { set z(v) { this.log = v; } } class B extends A { constructor() { super();
             this.w = 1; this.z = 2; } } new B(); new B(); Object.keys(new B()).join()",
            "w,log",
        ),
    ] {
        assert_eq!(after(change), expected, "{change}");
    }
}

#[test]
fn receivers_of_new() {
    check(&[
        (
            &[
                "function F() {} for (var i = 0; i < 3; i++) new F(); F.prototype = { tag: 'new' };
               new F().tag",
            ],
            "new",
        ),
        (
            &["function F() {} new F(); F.prototype = 3;
               String(Object.getPrototypeOf(new F()) === Object.prototype)"],
            "true",
        ),
        (
            &["function F() { return arguments.length ? { r: 1 } : 5; }
               function G(a) { this.a = a; return a; } var o = {};
               [new F(1).r, new F() instanceof F, new G(o) === o, new G(2).a].join()"],
            "1,true,true,2",
        ),
        (
            &["function T() { this.same = new.target === T; } var arrow = () => 1; var names = [];
               for (const f of [arrow, async function () {}, function* () {}, { m() {} }.m, 1])
                   try { new f() } catch (e) { names.push(e.name) }
               [new T().same, ...names].join()"],
            "true,TypeError,TypeError,TypeError,TypeError,TypeError",
        ),
        (
            &["function deep() { new deep(); } try { deep() } catch (e) { e.name }"],
            "RangeError",
        ),
    ]);
}

/// `a[i] += v` keeps an index as a number. Everything that sees the key still sees a string.
#[test]
fn converted_keys_that_are_indices() {
    check(&[
        (&["const a = [1, 2, 3]; for (let i = 0; i < 3; i++) a[i] += 10; a[-0]++; a.join()"], "12,12,13"),
        (
            &["const log = []; const p = new Proxy([5], {
                 get(t, k) { log.push(typeof k + k); return t[k]; },
                 set(t, k, v) { log.push(typeof k + k); t[k] = v; return true; } });
               p[0] += 1; p[-0]++; p[1.5] ??= 2; p[4294967295] = 1; log.join()"],
            "string0,string0,string0,string0,string1.5,string1.5,string4294967295",
        ),
        (
            &["let q = {}, r; ({ [0]: q.a, ...r } = { 0: 'x', 1: 'y', b: 'z' });
               q.a + JSON.stringify(r)"],
            "x{\"1\":\"y\",\"b\":\"z\"}",
        ),
        (
            &["const t = new Uint8Array(2), s = Object('ab'), o = { 7: 1, get 8() { return 5; }, set 8(v) { this.w = v; } };
               t[1] += 300; t[2] += 1; s[2] ??= 'c'; o[7] *= 3; o[8] += 1;
               [t, 2 in t, s[0], s[2], o[7], o.w].join()"],
            "0,44,false,a,c,3,6",
        ),
        (&["try { null[0] += 1 } catch (e) { e.name }"], "TypeError"),
    ]);
}

/// More sites than an operand can number: the ones past the table must not share an entry.
#[test]
fn sites_past_the_last_cache() {
    let mut script = String::from("var a = { x: 1, y: 2 }, s = 0; function f(o) {");
    for _ in 0..33_000 {
        script.push_str("s += o.x;");
    }
    script
        .push_str("return o.x + ':' + o.y + ':' + (o.z = 3) + ':' + o.z + ':' + s; } f(a) + f(a)");
    assert_eq!(last(&[&script]), "1:2:3:3:330001:2:3:3:66000");
}
