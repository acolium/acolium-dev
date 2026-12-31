//! Reads that take a short way: methods of primitives, keys of `for-in`, and typed arrays.

use acro_ecma::{Limits, Runtime};

fn eval(code: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    match runtime.eval(code) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("{error:?}"),
    }
}

#[test]
fn a_cached_method_of_a_primitive_follows_its_prototype() {
    let code = r#"
        const out = [];
        for (let i = 0; i < 4; i++) {
            if (i === 2) String.prototype.at = () => "mine";
            out.push("xyz".at(1));
        }
        for (const value of ["ab", 12, { at() { return "own"; } }, [7]]) {
            try { out.push(value.at(0)); } catch (error) { out.push(error.name); }
        }
        Object.defineProperty(String.prototype, "kind", { get() { "use strict"; return typeof this; } });
        for (let i = 0; i < 2; i++) out.push("s".kind, "s".absent);
        out.join()
    "#;
    assert_eq!(
        eval(code),
        "y,y,mine,mine,mine,TypeError,own,7,string,,string,"
    );
}

#[test]
fn for_in_skips_what_was_deleted_and_lists_what_is_inherited() {
    let code = r#"
        const out = [];
        const list = (object, visit) => {
            const keys = [];
            for (const key in object) { keys.push(typeof key === "string" ? key : typeof key); if (visit) visit(object, key); }
            out.push(keys.join(""));
        };
        list({ b: 1, a: 2, 3: 1, 1: 1 });
        list({ a: 1, b: 2, c: 3, 5: 1, 7: 1 }, (o) => { delete o[7]; delete o.b; o.z = 1; });
        list({ a: 1, b: 2 }, (o, key) => { if (key === "a") { delete o.b; Object.setPrototypeOf(o, { b: 9 }); } });
        list([1, 2, 3], (a) => a.pop());
        list(Object.create({ p: 1, q: 2 }, { p: { value: 1 }, r: { value: 1, enumerable: true } }));
        Object.prototype.z = 1; list({ y: 1 }); delete Object.prototype.z; list({ y: 1 });
        const many = {}; for (let i = 0; i < 100; i++) many["k" + i] = i;
        let sum = 0; for (const key in many) { sum += many[key]; delete many["k" + (many[key] + 1)]; }
        out.push(sum);
        out.join()
    "#;
    assert_eq!(eval(code), "13ba,5ac,ab,01,rq,yz,y,2450");
}

#[test]
fn a_typed_array_reads_and_writes_only_its_window() {
    let code = r#"
        const buffer = new ArrayBuffer(16, { maxByteLength: 32 });
        const fixed = new Uint16Array(buffer, 4, 4), tracking = new Uint16Array(buffer, 4);
        tracking[5] = 7; fixed[3] = 9; fixed[4] = 1; fixed[-1] = 1;
        const out = [fixed[3], tracking[5], fixed[4], fixed[-1]];
        buffer.resize(10); fixed[0] = 5;
        out.push(fixed[0], tracking[2]);
        buffer.resize(32); out.push(fixed[0], fixed[3], tracking[13]);
        buffer.transfer(); fixed[0] = 1; out.push(fixed[0]);
        const clamped = new Uint8ClampedArray(1), bytes = new Int8Array(1), floats = new Float32Array(1);
        for (const value of [2.5, 300, -1e10, NaN, "7"]) { clamped[0] = value; bytes[0] = value; floats[0] = value; out.push(clamped[0], bytes[0], floats[0]); }
        const big = new BigInt64Array(1); big[0] = -5n;
        try { big[0] = 1; } catch (error) { out.push(error.name); }
        out.push(big[0]); out.join()
    "#;
    assert_eq!(
        eval(code),
        "9,7,,,,0,0,0,0,,2,2,2.5,255,44,300,0,0,-10000000000,0,0,NaN,7,7,7,TypeError,-5"
    );
}

#[test]
fn a_literal_defines_its_properties_whatever_is_inherited() {
    let code = r#"
        Object.defineProperty(Object.prototype, "trap", { set() { throw 1; }, get() { return "inherited"; }, configurable: true });
        const make = (value) => ({ a: value, trap: value, 3: 2, "c d": 1, f: () => 1, ["h" + value]: 1, a: value * 2 });
        const accessors = (value) => ({ get x() { return 7; }, x: value, y: 1, get y() { return value; } });
        const out = [];
        for (let i = 1; i < 4; i++) {
            const object = make(i), other = accessors(i);
            out.push(object.trap, object.a, object.f.name, Object.keys(object).join(""), other.x, other.y);
        }
        out.push(JSON.stringify({ a: 1, ...{ b: 1, a: 2 }, b: 3 }), Object.keys({ __proto__: { z: 1 } }).length);
        out.join(" ")
    "#;
    assert_eq!(
        eval(code),
        "1 2 f 3atrapc dfh1 1 1 2 4 f 3atrapc dfh2 2 2 3 6 f 3atrapc dfh3 3 3 {\"a\":2,\"b\":3} 0"
    );
}

#[test]
fn the_next_element_asks_the_prototype_chain() {
    let code = r#"
        const out = [], seen = [];
        const fixed = [1]; Object.defineProperty(fixed, "length", { writable: false }); fixed[1] = 1;
        const closed = Object.preventExtensions([1]); closed[1] = 1;
        out.push(fixed.length, closed.length);
        Object.defineProperty(Array.prototype, "2", { set(value) { seen.push(value); }, configurable: true });
        const list = [1, 2]; list[2] = 9; list[3] = 8;
        delete Array.prototype[2]; list[4] = 7;
        out.push(seen[0], 2 in list, list.length, [0, 1, 2].map((x) => x + 1).join(""));
        const far = []; far[4294967294] = 1; far[0] = 2; far[1] = 3; out.push(far.length, Object.keys(far).join(":"));
        out.join()
    "#;
    assert_eq!(eval(code), "1,1,9,false,5,123,4294967295,0:1:4294967294");
}

#[test]
fn matches_in_one_string_keep_their_own_text() {
    let code = r#"
        const out = [];
        const text = "banana", global = /a/g;
        let count = 0;
        while (global.test(text)) { count++; "zz".replace(/z/g, ""); /q/.exec("other"); }
        const first = global.exec(text), other = /n/g.exec("nnn"), second = global.exec(text);
        out.push(count, first.index, other.index, second.index, second.input, Object.keys(first).join(":"));
        const reset = /b/g;
        const odd = reset.exec({ toString() { reset.lastIndex = 0; return "abc"; } });
        out.push(odd.input, odd.index);
        const nested = /a/g; nested.lastIndex = { valueOf() { /x/g.exec("xx"); return 1; } };
        out.push(nested.exec("aaa").index);
        out.push("\u{1F600}a".match(/x*/gu).length, "\u{1F600}a".match(/x*/g).length);
        out.push("caf\u00e9\u4e00 x".replace(/(\S)( )?/g, (all, a, b) => a + (b ? "_" : "")));
        const long = "ab ".repeat(2000), kept = [];
        for (let m; (m = /b/g, m.lastIndex = kept.length * 3, m = m.exec(long));) {
            kept.push(m);
            if (kept.length % 500 === 0) { const junk = []; for (let i = 0; i < 20000; i++) junk.push({ i }); }
        }
        out.push(kept.length, kept.every((m, i) => m[0] === "b" && m.input === long && m.index === i * 3 + 1));
        out.join()
    "#;
    assert_eq!(
        eval(code),
        "3,1,0,3,banana,0:index:input:groups,abc,1,1,3,4,caf\u{e9}\u{4e00}_x,2000,true"
    );
}

#[test]
fn joins_and_stores_into_holes() {
    let code = r#"
        const out = [];
        out.push([1, "\u00e9", null, "\u4e00", [2, [3]]].join("\u00e9|"), ["\ud83d", "\ude00"].join("").length);
        const list = new Array(4); list[2] = 1;
        out.push(list.length, 1 in list, Object.keys(list).join(""));
        let hits = 0;
        Object.defineProperty(Array.prototype, "1", { set() { hits++; }, configurable: true });
        const gap = [1, , 3]; gap[1] = 5; gap.fill(6);
        out.push(Object.hasOwn(gap, 1), hits);
        delete Array.prototype[1];
        out.push([1, , 3].fill(6, 1).join(""), new Array(3).fill(0, 0, 2).length);
        const walked = [];
        const live = [1, , 3];
        for (const value of live) { walked.push(value); if (live.length < 5) live.push(9); }
        out.push(walked.join("."));
        const frozen = Object.freeze([1, , 2]);
        try { frozen.fill(1); } catch (error) { out.push(error.name); }
        out.join()
    "#;
    assert_eq!(
        eval(code),
        "1\u{e9}|\u{e9}\u{e9}|\u{e9}|\u{4e00}\u{e9}|2,3,2,4,false,2,false,2,166,3,1..3.9.9,TypeError"
    );
}

#[test]
fn a_long_array_of_holes_is_filled_in_any_order() {
    let code = r#"
        const out = [];
        const list = new Array(50000);
        for (let i = 0; i < 10; i++) list[i] = i;
        list[40000] = 1; list[10] = 10; list[12] = 12;
        out.push(list.length, 11 in list, list[40000], Object.keys(list).length);
        const fixed = new Array(50000); fixed[0] = 1;
        Object.defineProperty(fixed, "length", { writable: false });
        fixed[1] = 2; fixed[50000] = 3;
        out.push(fixed.length, fixed[1], fixed[50000]);
        const whole = new Array(30000).fill(1); whole.push(2);
        out.push(whole.length, whole.reduce((a, b) => a + b), Object.keys(whole).length);
        const mapped = whole.map((x) => x + 1); mapped[30001] = 5;
        out.push(mapped.length, mapped[30000], mapped.pop(), mapped.length);
        out.join()
    "#;
    assert_eq!(
        eval(code),
        "50000,false,1,13,50000,2,,30001,30002,30001,30002,3,5,30001"
    );
}

#[test]
fn a_sloppy_function_that_needs_this_gets_an_object() {
    let code = r#"
        const out = [], global = globalThis;
        const kind = (value) => value === global ? "global" : typeof value;
        function plain() { return kind(this); }
        function arrow() { return (() => kind(this))(); }
        function byDefault(value = this) { return kind(value); }
        function byEval() { return kind(eval("this")); }
        function byArrowEval() { return (() => kind(eval("this")))(); }
        function none(x) { return x === undefined ? "none" : none(); }
        function nested() { function inner() { return kind(this); } return inner() + inner.call(1); }
        function* steps() { yield kind(this); }
        function inWith() { with ({}) { return kind(this); } }
        function computed() { return { [kind(this)]: 1, m() { return kind(this); } }; }
        function shown() { this.seen = 1; return kind(this); }
        for (const f of [plain, arrow, byDefault, byEval, byArrowEval, none, nested, inWith]) {
            out.push(f(), f.call(null), f.call(5), f.call({}), [0].map(f)[0]);
        }
        out.push(steps().next().value, steps.call("s").next().value);
        out.push(Object.keys(computed()).join(), Object.keys(computed.call(true)).join());
        out.push(shown(), global.seen, new shown().seen);
        out.push((function () { "use strict"; return kind(this); })());
        out.join(" ")
    "#;
    let each = "global global object object";
    let expected = [
        format!("{each} global"),
        format!("{each} global"),
        format!("{each} number"),
        format!("{each} global"),
        format!("{each} global"),
        "none none none none none".to_owned(),
        ["globalobject"; 5].join(" "),
        format!("{each} global"),
        "global object global,m object,m global 1 1 undefined".to_owned(),
    ];
    assert_eq!(eval(code), expected.join(" "));
}
