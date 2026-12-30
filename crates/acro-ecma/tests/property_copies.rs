//! Removing properties from small objects, and copying and listing the properties of objects:
//! the order of keys, attributes, and what getters and proxies can observe.

use acro_ecma::{Completion, Limits, Runtime};

fn text(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(Completion::String(text)) => text.to_string(),
        other => panic!("{source}: {other:?}"),
    }
}

#[test]
fn removal_keeps_the_others() {
    assert_eq!(
        text(
            r#"(() => {
            const out = [];
            const show = (o) => out.push(Reflect.ownKeys(o).map((k) => {
                const d = Object.getOwnPropertyDescriptor(o, k);
                return String(k) + (d.get ? "g" : "=" + d.value) + (d.enumerable ? "e" : "") + (d.writable ? "w" : "") + (d.configurable ? "c" : "");
            }).join());
            const read = (o) => o.a + "/" + o.b + "/" + o.c + "/" + o.d;
            const symbol = Symbol("s");
            for (const gone of ["a", "b", "c", "d", symbol, "none"]) {
                const o = { a: 1, b: 2, [symbol]: 3 };
                Object.defineProperty(o, "c", { value: 4, configurable: true });
                Object.defineProperty(o, "d", { get() { return this.a + 10; }, configurable: true, enumerable: true });
                read(o); delete o[gone]; out.push(read(o)); show(o);
                o.a = 5; o.e = 6; out.push(read(o)); show(o);
            }
            const fixed = Object.freeze({ a: 1, b: 2 });
            out.push(delete fixed.a, fixed.a, delete Object.preventExtensions({ x: 1, y: 2 }).x);
            return out.join(";");
        })()"#
        ),
        "undefined/2/4/NaN;b=2ewc,c=4c,dgec,Symbol(s)=3ewc;5/2/4/15;b=2ewc,c=4c,dgec,a=5ewc,e=6ewc,Symbol(s)=3ewc;\
         1/undefined/4/11;a=1ewc,c=4c,dgec,Symbol(s)=3ewc;5/undefined/4/15;a=5ewc,c=4c,dgec,e=6ewc,Symbol(s)=3ewc;\
         1/2/undefined/11;a=1ewc,b=2ewc,dgec,Symbol(s)=3ewc;5/2/undefined/15;a=5ewc,b=2ewc,dgec,e=6ewc,Symbol(s)=3ewc;\
         1/2/4/undefined;a=1ewc,b=2ewc,c=4c,Symbol(s)=3ewc;5/2/4/undefined;a=5ewc,b=2ewc,c=4c,e=6ewc,Symbol(s)=3ewc;\
         1/2/4/11;a=1ewc,b=2ewc,c=4c,dgec;5/2/4/15;a=5ewc,b=2ewc,c=4c,dgec,e=6ewc;\
         1/2/4/11;a=1ewc,b=2ewc,c=4c,dgec,Symbol(s)=3ewc;5/2/4/15;a=5ewc,b=2ewc,c=4c,dgec,e=6ewc,Symbol(s)=3ewc;\
         false;1;true"
    );
}

/// Objects that are used as tables, with ever new names, against a `Map`.
#[test]
fn removals_agree_with_a_map() {
    assert_eq!(
        text(
            r#"(() => {
            let seed = 7;
            const random = (n) => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
            for (const names of [6, 12, 5000]) {
                const o = {}, map = new Map();
                for (let i = 0; i < 6000; i++) {
                    const key = "n" + (names === 5000 && random(2) ? i - random(4) : random(names));
                    if (random(2)) { o[key] = i; map.set(key, i); }
                    else if ((delete o[key]) !== true) return "refused";
                    else map.delete(key);
                    if (o[key] !== map.get(key) || (key in o) !== map.has(key)) return "differs at " + i;
                    if (i % 50 === 0 && JSON.stringify(Object.entries(o)) !== JSON.stringify([...map]))
                        return "order at " + i;
                }
            }
            return "same";
        })()"#
        ),
        "same"
    );
}

#[test]
fn built_in_methods_survive_removals() {
    assert_eq!(
        text(
            r#"(() => {
            const out = [];
            delete JSON.parse; out.push(typeof JSON.parse, JSON.stringify([1]));
            delete Reflect.get; out.push(typeof Reflect.get, Reflect.has({ a: 1 }, "a"));
            const o = Object.assign({}, { m: Math.max, n: 1 }); delete o.n; out.push(o.m(1, 2));
            return out.join();
        })()"#
        ),
        "undefined,[1],undefined,true,2"
    );
}

#[test]
fn copies_see_what_script_does_meanwhile() {
    assert_eq!(
        text(
            r#"(() => {
            const out = [];
            const source = () => {
                const s = { a: 1, get b() { delete s.c; s.d = "new"; s.e = 5; return 2; }, c: 3, d: 4 };
                Object.defineProperty(s, "hidden", { value: 1 });
                return s;
            };
            const list = (o) => Object.entries(o).map(([k, v]) => k + v).join("");
            out.push(list({ ...source() }), list(Object.assign({}, source())), list(source()));
            out.push(Object.values(source()).join(""), Object.keys(source()).join(""));
            const seen = [];
            const target = { set a(v) { seen.push("a" + v); from.b = 9; }, b: 0 };
            const from = { a: 1, b: 2 };
            Object.assign(target, from, null, "xy", { "1": "z", [Symbol.iterator]: 1 });
            out.push(seen.join(), target.b, target[0], target[1], target[Symbol.iterator]);
            const symbols = { [Symbol.for("q")]: 1, z: 2 };
            out.push(Reflect.ownKeys({ ...symbols }).map(String).join("+"));
            const { z, ...rest } = { z: 1, y: 2, x: 3 }; out.push(list(rest));
            for (const change of [
                () => Object.assign(Object.freeze({ a: 1 }), { a: 2 }),
                () => Object.assign(Object.preventExtensions({}), { a: 2 }),
                () => Object.assign(Object.create({ get a() { return 1; } }), { a: 2 }),
            ]) try { change(); out.push("no error"); } catch (e) { out.push(e.name); }
            const typed = Object.assign(new Int8Array(2), { "0": 7, "1.5": 8, NaN: 9, k: 1 });
            out.push(typed[0], Object.keys(typed).join());
            const proto = { __proto__: { x: 1 }, y: 2 }; out.push(list({ ...proto }));
            const given = JSON.parse('{"__proto__": 5, "k": 1}');
            out.push(list({ ...given }), Object.getPrototypeOf({ ...given }) === Object.prototype);
            out.push(list(Object.assign({}, given)));
            const log = []; const proxy = new Proxy({ a: 1 }, {
                ownKeys: () => (log.push("keys"), ["a"]),
                getOwnPropertyDescriptor: (t, k) => (log.push("own " + k), Reflect.getOwnPropertyDescriptor(t, k)),
                get: (t, k) => (log.push("get " + k), t[k]),
            });
            Object.assign({}, proxy); ({ ...proxy }); out.push(log.join());
            return out.join(";");
        })()"#
        ),
        "a1b2dnew;a1b2dnew;a1b2dnew;12new;abcd;a1;9;x;z;1;z+Symbol(q);y2x3;TypeError;TypeError;TypeError;\
         7;0,1,k;y2;__proto__5k1;true;k1;keys,own a,get a,keys,own a,get a"
    );
}
