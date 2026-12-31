//! Script that native code has called can collect its garbage, whichever built-in or operation
//! called it, and everything the native code still uses stays valid when a collection moves it.

use acro_ecma::{Limits, Runtime};

/// Runs `code` in a heap that holds a small part of the garbage it makes.
fn text(code: &str) -> Result<String, String> {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 3 << 20,
        ..Limits::default()
    })
    .expect("runtime");
    // Each call leaves garbage in front of what is made after it, so a collection moves that.
    let prelude = "const junk = n => { let s = 0; for (let i = 0; i < n; i++) \
         { const o = { a: i, b: [i], c: 'x' + i }; s += o.b[0] } return s };\n\
         const all = () => junk(30000), bit = () => junk(100);\n\
         const list = Array.from({ length: 300 }, (_, i) => ({ i }));\n\
         function* gen(f) { for (let i = 0; i < 300; i++) { bit(); yield f(i) } }\n";
    match runtime.eval(&format!("{prelude}{code}")) {
        Ok(value) => Ok(value.to_js_string()),
        Err(error) => Err(format!("{error:?}")),
    }
}

fn check(cases: &[(&str, &str)]) {
    for (code, expected) in cases {
        assert_eq!(text(code).as_deref(), Ok(*expected), "{code}");
    }
}

#[test]
fn one_long_call_collects() {
    check(&[
        ("all.call(null)", "449985000"),
        ("all.apply(null, [])", "449985000"),
        ("Reflect.apply(all, null, [])", "449985000"),
        ("junk.bind(null, 30000)()", "449985000"),
        ("[...(function* () { yield all() })()][0]", "449985000"),
        ("({ get a() { return all() } }).a", "449985000"),
        ("+{ valueOf: all }", "449985000"),
        ("`${{ toString: () => 'r' + all() }}`", "r449985000"),
        (
            "new (class extends (class { constructor() { this.x = all() } }) {})().x",
            "449985000",
        ),
        ("new (class { x = all() })().x", "449985000"),
        (
            "Reflect.construct(class { constructor() { this.x = all() } }, []).x",
            "449985000",
        ),
        (
            "new Proxy({}, { get: () => all() }).a + new Proxy(all, {})()",
            "899970000",
        ),
        ("(0, eval)('all()')", "449985000"),
        ("'q'.replace('q', () => all())", "449985000"),
    ]);
}

#[test]
fn array_callbacks_collect_and_keep_their_values() {
    check(&[
        (
            "let s = 0; list.forEach((o, i, a) => { bit(); s += o.i + a[i].i }); s",
            "89700",
        ),
        (
            "list.map(o => (bit(), { v: o.i * 2 })).reduce((s, o) => (bit(), s + o.v), 0)",
            "89700",
        ),
        (
            "list.reduceRight((s, o) => (bit(), { v: [s.v, o.i].length + s.v }), { v: 1 }).v",
            "601",
        ),
        (
            "list.filter(o => (bit(), o.i % 7 == 0)).map(o => o.i).length",
            "43",
        ),
        (
            "list.some(o => (bit(), o.i == 299)) + ',' + list.every(o => (bit(), o.i < 299))",
            "true,false",
        ),
        (
            "list.find(o => (bit(), o.i == 298)).i + list.findLast(o => (bit(), o.i == 1)).i",
            "299",
        ),
        (
            "list.flatMap(o => (bit(), [{ v: o.i }, [o]])).map(o => o.v ?? o[0].i).at(-1)",
            "299",
        ),
        (
            "const r = list.sort((a, b) => (bit(), b.i - a.i)); r === list && r.map(o => o.i).slice(0, 3).join()",
            "299,298,297",
        ),
        (
            "list.toSorted((a, b) => (bit(), b.i - a.i)).map(o => o.i).slice(-3).join()",
            "2,1,0",
        ),
        (
            "class A extends Array {} const r = A.from(list).map(o => (bit(), { v: o.i })); \
             (r instanceof A) + ',' + r[299].v",
            "true,299",
        ),
        (
            "Array.from(gen(i => ({ i })), o => (bit(), o.i)).at(-1)",
            "299",
        ),
        (
            "Array.from({ length: 300 }, (_, i) => (bit(), { i }))[299].i",
            "299",
        ),
        (
            "Array.from('a'.repeat(300), (c, i) => (bit(), { v: c + i }))[299].v",
            "a299",
        ),
        (
            "Array(300).fill({ toString() { return bit() + '' } }).join().length",
            "1499",
        ),
    ]);
}

#[test]
fn iteration_collects_and_keeps_its_values() {
    check(&[
        (
            "[{ i: -1 }, ...gen(i => ({ i })), { i: 7 }].map(o => o.i).slice(-2).join()",
            "299,7",
        ),
        (
            "const [a, ...r] = gen(i => ({ i })); a.i + r.length + r.at(-1).i",
            "598",
        ),
        (
            "const f = (...a) => a[299].i; f(...gen(i => ({ i })))",
            "299",
        ),
        (
            "const m = new Map(gen(i => [i, { i }])); m.size + m.get(299).i",
            "599",
        ),
        (
            "const s = new Set(gen(i => 'k' + i)); s.has('k0') && s.has('k299')",
            "true",
        ),
        (
            "let s = 0; new Map(list.map(o => [o, { v: o.i }])).forEach((v, k, m) => \
             { bit(); s += v.v + k.i - m.size }); s",
            "-300",
        ),
        (
            "let s = 0; new Set(list).forEach(o => { bit(); s += o.i }); s",
            "44850",
        ),
        (
            "Object.groupBy(list, o => (bit(), 'g' + o.i % 3)).g2.at(-1).i",
            "299",
        ),
        (
            "Map.groupBy(list, o => (bit(), o.i % 3)).get(2).at(-1).i",
            "299",
        ),
        (
            "Object.fromEntries(gen(i => ['k' + i, { i }])).k299.i",
            "299",
        ),
        (
            "gen(i => ({ i })).map(o => (bit(), { v: o.i })).toArray().at(-1).v",
            "299",
        ),
        (
            "gen(i => ({ i })).reduce((s, o) => (bit(), { v: s.v + o.i }), { v: 0 }).v",
            "44850",
        ),
        ("gen(i => ({ i })).find(o => (bit(), o.i == 299)).i", "299"),
        ("Math.sumPrecise(gen(i => i))", "44850"),
    ]);
}

#[test]
fn typed_array_callbacks_collect_and_keep_their_values() {
    check(&[
        (
            "const t = new BigInt64Array(300).map((_, i) => (bit(), BigInt(i) << 40n)); \
             t.reduce((s, v) => (bit(), s + v), 0n) >> 40n",
            "44850",
        ),
        (
            "const t = Float64Array.from(list, o => (bit(), -o.i)); \
             (t.sort((a, b) => (bit(), a - b)) === t) + ',' + t[0]",
            "true,-299",
        ),
        (
            "BigInt64Array.from(gen(i => BigInt(i) << 40n)).filter(v => (bit(), v > 9n)).length",
            "299",
        ),
        (
            "new BigInt64Array(300).fill(1n << 50n).findLast(v => (bit(), v > 1n)) >> 50n",
            "1",
        ),
        ("new Float64Array(gen(i => i))[299]", "299"),
    ]);
}

#[test]
fn text_callbacks_collect_and_keep_their_values() {
    check(&[
        (
            "'ab'.repeat(300).replace(/a(b)/g, (m, b, i, s) => (bit(), b + (i == s.length - 2))) \
             .slice(-10)",
            "bfalsebtrue".get(1..).expect("text"),
        ),
        (
            "'a'.repeat(300).replaceAll('a', (m, i, s) => (bit(), s[i] + i)).slice(-4)",
            "a299",
        ),
        (
            "const r = JSON.parse(JSON.stringify(list.map(o => ({ v: 'n' + o.i, w: [o.i] }))), \
             function (k, v, c) { bit(); return k == 'v' ? this.w.length + v + c.source : v }); \
             r[299].v + r[299].w",
            "1n299\"n299\"299",
        ),
        (
            "JSON.stringify(list, (k, v) => (bit(), k == 'i' ? { v: 'x' + v } : v), 1).replace(/\\s/g, '') \
             .slice(-19)",
            "{\"i\":{\"v\":\"x299\"}}]",
        ),
        (
            "JSON.stringify(list.map(o => ({ toJSON() { return [bit(), o.i] } }))).slice(-11)",
            "[4950,299]]",
        ),
        (
            "const o = {}; for (let i = 0; i < 300; i++) Object.defineProperty(o, 'k' + i, \
             { enumerable: true, configurable: true, get() { delete o['k' + (i + 1)]; bit(); return { i } } }); \
             const r = Object.assign({ z: 1 }, o, null, 'q'); r.k298.i + ',' + r.z + r[0]",
            "298,1q",
        ),
    ]);
}
