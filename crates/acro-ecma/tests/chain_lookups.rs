//! A lookup along several prototypes is remembered. Each change to an object on the way has to
//! show in the next lookup, at the same place in the program and at others.

use acro_ecma::{Completion, Limits, Runtime};

/// Objects `o` → `a` → `b` → `c` → `Object.prototype`; `c` has `deep` and a getter `got`. Each
/// round looks twice, changes the chain, and looks again.
const SETUP: &str = r#"
    const text = (x) => typeof x === "function" ? "function" : String(x);
    const look = (o) => [o.deep, o.got, o.none, "deep" in o, "none" in o, o["deep"], o["no" + "ne"],
        Reflect.get(o, "deep"), Reflect.has(o, "none")].map(text).join();
    const make = () => {
        const c = { deep: 1, get got() { return this.mark; } };
        const b = Object.create(c), a = Object.create(b), o = Object.create(a);
        o.mark = "m";
        return { o, a, b, c };
    };
    const check = (change) => {
        const chain = make();
        look(chain.o); look(chain.o);
        const more = change(chain);
        const seen = look(chain.o);
        if (more) more();
        return seen;
    };
"#;

const BEFORE: &str = "1,m,undefined,true,false,1,undefined,1,false";

#[test]
fn every_change_of_the_chain_shows() {
    let absent = "undefined,m,undefined,false,false,undefined,undefined,undefined,false";
    let two = "2,m,undefined,true,false,2,undefined,2,false";
    let none = "1,m,3,true,true,1,3,1,true";
    let bare = "undefined,undefined,undefined,false,false,undefined,undefined,undefined,false";
    for (change, expected) in [
        ("() => {}", BEFORE),
        ("({ c }) => { c.deep = 2; }", two),
        ("({ b }) => { b.deep = 2; }", two),
        ("({ a }) => { a.deep = 2; }", two),
        ("({ o }) => { o.deep = 2; }", two),
        ("({ c }) => { delete c.deep; }", absent),
        ("({ b }) => { b.none = 3; }", none),
        ("({ c }) => { c.none = 3; }", none),
        (
            "() => { Object.prototype.none = 3; return () => delete Object.prototype.none; }",
            none,
        ),
        (
            "() => { Object.defineProperty(Object.prototype, 'none', { get() { return 3; }, configurable: true }); return () => delete Object.prototype.none; }",
            none,
        ),
        (
            "({ a }) => { Object.setPrototypeOf(a, { deep: 2, got: 'm' }); }",
            two,
        ),
        ("({ a }) => { Object.setPrototypeOf(a, null); }", bare),
        (
            "({ b }) => { b.__proto__ = Object.create({ deep: 2, got: 'm' }); }",
            two,
        ),
        (
            "({ c }) => { Object.defineProperty(c, 'deep', { get() { return 2; } }); }",
            two,
        ),
        (
            "({ c }) => { Object.defineProperty(c, 'got', { value: 'm' }); }",
            BEFORE,
        ),
        (
            "({ c }) => { for (let i = 0; i < 200; i++) c['k' + i] = i; c.deep = 2; }",
            two,
        ),
        (
            "({ b }) => { for (let i = 0; i < 200; i++) b['k' + i] = i; delete b.k7; b.none = 3; }",
            none,
        ),
        (
            "({ a, c }) => { Object.setPrototypeOf(a, new Proxy({}, { get: (t, k) => k === 'deep' ? 2 : k === 'got' ? 'm' : undefined, has: (t, k) => k === 'deep' })); }",
            two,
        ),
        (
            "({ o, a }) => { a.x = 1; o.y = 2; Object.freeze(a); }",
            BEFORE,
        ),
    ] {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let source =
            format!("(() => {{ {SETUP} return check({change}) + ';' + check(() => {{}}); }})()");
        assert_eq!(
            runtime.eval(&source),
            Ok(Completion::String(format!("{expected};{BEFORE}").into())),
            "{change}"
        );
    }
}

/// The trap of a proxy changes the chain while a lookup is on its way.
#[test]
fn a_trap_that_removes_its_proxy_leaves_no_wrong_answer() {
    let source = r#"(() => {
        const has = (o) => "far" in o;
        const seen = [];
        for (let round = 0; round < 3; round++) {
            const end = {}, start = Object.create(null);
            const proxy = new Proxy(end, {
                has() {
                    Object.setPrototypeOf(start, Object.create({ far: 1, near: 2 }));
                    return false;
                },
            });
            Object.setPrototypeOf(start, proxy);
            seen.push(has(start), has(start), start.far);
        }
        return seen.join();
    })()"#;
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let round = "false,true,1";
    assert_eq!(
        runtime.eval(source),
        Ok(Completion::String([round; 3].join(",").into()))
    );
}

/// What a kind of object has without a slot for it.
#[test]
fn names_with_rules_of_their_own() {
    let source = r#"(() => {
        const out = [];
        for (let round = 0; round < 3; round++) {
            const up = Object.create({ length: 7, prototype: 8, "1.5": 9, "-0": 10 });
            const over = (value) => Object.setPrototypeOf(value, up);
            const list = over([1, 2]), typed = over(new Int8Array(3)), plain = Object.create(up);
            const f = over(function () {}), arrow = over(() => {});
            out.push(list.length, plain.length, typed["1.5"], plain["1.5"], "1.5" in typed,
                "1.5" in plain, typed["-0"], plain["-0"], typeof f.prototype, arrow.prototype,
                "prototype" in f, "length" in list);
        }
        return out.join();
    })()"#;
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let round = "2,7,,9,false,true,,10,object,8,true,true";
    assert_eq!(
        runtime.eval(source),
        Ok(Completion::String([round; 3].join(",").into()))
    );
}

/// After a collection, the numbers of shapes and names mean something else.
#[test]
fn collections_do_not_mix_entries_up() {
    let source = r#"(() => {
        let sum = 0;
        for (let round = 0; round < 300; round++) {
            const key = "k" + round;
            let o = { [key]: round, ["other" + round]: 1 };
            for (let i = 0; i < 3; i++) o = Object.create(o, { ["l" + i + round]: { value: i } });
            for (let i = 0; i < 3; i++) {
                sum += o[key] + (("k" + (round + 1)) in o ? 1000 : 0) + (o["m" + round] === undefined ? 0 : 1000);
            }
            const junk = []; for (let i = 0; i < 200; i++) junk.push({ ["j" + round + i]: [i] });
        }
        return sum;
    })()"#;
    let limits = Limits {
        heap_bytes: 8 << 20,
        ..Limits::default()
    };
    let mut runtime = Runtime::new(limits).expect("runtime starts");
    assert_eq!(runtime.eval(source), Ok(Completion::Number(3.0 * 44_850.0)));
}
