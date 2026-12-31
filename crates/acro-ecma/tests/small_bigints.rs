//! A BigInt of 48 bits is held in the value, and a larger one in the heap. Script sees no edge.

use acro_ecma::{Limits, Runtime};

fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let text = match runtime.eval(source) {
            Ok(value) => value.to_js_string(),
            Err(error) => format!("threw {error}"),
        };
        assert_eq!(text, *expected, "{source}");
    }
}

#[test]
fn results_cross_the_edge_both_ways() {
    check(&[
        (
            "const e = 2n ** 47n; [e - 1n, e, -e, -e - 1n, -(-e), ~e, ~(-e), e - 1n + 1n].join()",
            "140737488355327,140737488355328,-140737488355328,-140737488355329,140737488355328,-140737488355329,140737488355327,140737488355328",
        ),
        (
            "const e = 2n ** 47n; [e - 1n === 140737488355327n, e + 1n - 2n === 140737488355327n, e === 140737488355328n, -e === -140737488355328n, e - e === 0n, e - e === -0n, e > e - 1n, -e - 1n < -e, e == 140737488355328, e - 1n == '140737488355327'].join()",
            "true,true,true,true,true,true,true,true,true,true",
        ),
        (
            "let x = 140737488355326n; const out = []; for (let i = 0; i < 4; i++) out.push(x++); for (let i = 0; i < 4; i++) out.push(--x); out.join()",
            "140737488355326,140737488355327,140737488355328,140737488355329,140737488355329,140737488355328,140737488355327,140737488355326",
        ),
        (
            "[0n ? 1 : 2, 1n - 1n ? 1 : 2, -1n ? 1 : 2, 2n ** 90n - 2n ** 90n ? 1 : 2, !!(2n ** 90n)].join()",
            "2,2,1,2,true",
        ),
        (
            "[2n ** 200n % 97n, 2n ** 200n / 2n ** 199n, (2n ** 200n) >> 190n, -(2n ** 200n) >> 300n, 5n << 100n >> 100n, 7n >> -3n, 7n << -1n, 0n << 5000n].join()",
            "62,2,1024,-1,5,56,3,0",
        ),
        (
            "[-7n / 2n, -7n % 2n, 7n % -2n, (-(2n ** 63n)) / -1n, (-(2n ** 63n)) % -1n].join()",
            "-3,-1,1,9223372036854775808,0",
        ),
        (
            "['1n / 0n', '1n % 0n', '1n >>> 0n', '2n ** -1n', '1n + 1', '+1n', 'Math.max(1n)', 'BigInt(1.5)', '1n << 2n ** 64n'].map(s => { try { return eval(s); } catch (e) { return e.constructor.name; } }).join()",
            "RangeError,RangeError,TypeError,RangeError,TypeError,TypeError,TypeError,RangeError,RangeError",
        ),
    ]);
}

#[test]
fn literals() {
    check(&[
        (
            "[0xffn, 0b101n, 0o17n, 1_000_000n, 0n, 0x7fff_ffff_ffffn, 0x8000_0000_0000n, 123456789012345678901234567890n].join()",
            "255,5,15,1000000,0,140737488355327,140737488355328,123456789012345678901234567890",
        ),
        (
            "({ 1n: 'a', 0xffn: 'b' })[255] + { 140737488355328n: 'c' }[2 ** 47]",
            "bc",
        ),
        (
            "switch (3n) { case 3: 'number'; break; case 3n: 'bigint' }",
            "bigint",
        ),
        (
            "typeof 1n + typeof Object(1n) + (Object(5n) + 1n) + Object(5n).toString(2) + (255n).toString(16) + (5n).toLocaleString()",
            "bigintobject6101ff5",
        ),
    ]);
    // More constants than a short operand can number, with every kind of BigInt after them.
    let list: String = (0..70_000).map(|i| format!("{i}.5,")).collect();
    check(&[(
        &format!("const a = [{list}7n,8n,140737488355328n,7n]; a.length + ':' + a.slice(-5)"),
        "70004:69999.5,7,8,140737488355328,7",
    )]);
}

#[test]
fn conversions_and_wrappers() {
    check(&[
        (
            "[Number(5n), Number(-(2n ** 47n)), Number(2n ** 80n), parseInt(12n), BigInt(-5), BigInt('0x10'), BigInt(true), BigInt(2 ** 60)].join()",
            "5,-140737488355328,1.2089258196146292e+24,12,-5,16,1,1152921504606846976",
        ),
        (
            "[BigInt.asIntN(8, 255n), BigInt.asUintN(8, -1n), BigInt.asIntN(64, 2n ** 63n), BigInt.asUintN(64, -1n), BigInt.asUintN(0, 5n), BigInt.asIntN(1, 1n), BigInt.asUintN(65, -1n), BigInt.asIntN(48, 2n ** 47n), BigInt.asUintN(64, 2n ** 130n + 3n), BigInt.asIntN(8, '257')].join()",
            "-1,255,-9223372036854775808,18446744073709551615,0,-1,36893488147419103231,-140737488355328,3,1",
        ),
        (
            "const t = new BigInt64Array([1n, -1n, 2n ** 47n, 2n ** 63n]); const u = new BigUint64Array(t.buffer); [...t, ...u, t[1] === -1n, t[2] === 2n ** 47n].join()",
            "1,-1,140737488355328,-9223372036854775808,1,18446744073709551615,140737488355328,9223372036854775808,true,true",
        ),
        (
            "'use strict'; Object.defineProperty(BigInt.prototype, 'me', { get() { return typeof this; } }); [(1n).me, (2n ** 70n).me, Object.is(3n, 3n), [1n, 2n ** 70n].includes(2n ** 70n), [5n].indexOf(5n)].join()",
            "bigint,bigint,true,true,0",
        ),
        (
            "const o = { v: 9n, a: [2n ** 50n] }; let s = 0; for (let i = 0; i < 200000; i++) s = { i }; `${o.v}${o.a}`",
            "91125899906842624",
        ),
        (
            "try { JSON.stringify({ a: 1n }) } catch (e) { e.constructor.name }",
            "TypeError",
        ),
    ]);
}

#[test]
fn keys_of_maps_and_sets() {
    check(&[(
        "const m = new Map(), s = new Set(); const big = i => 2n ** 80n + BigInt(i);
        for (let i = 0; i < 20000; i++) { m.set(BigInt(i), i); m.set(big(i), -i); m.set(i, 'n'); s.add(-big(i % 100)); }
        [m.size, m.get(777n), m.get(big(777)), m.get(777), m.has(20000n), m.has(big(20000)), s.size, m.delete(5n), m.has(5n), m.has(5),
            new Set([0n, -0n, 0, 2n ** 47n, 2n ** 48n / 2n]).size].join()",
        "60000,777,-777,n,false,false,100,true,false,true,3",
    )]);
}

/// The value of a literal is made once, so it has to stay alive and move with collections.
#[test]
fn large_literals_keep_their_value() {
    let mut runtime = acro_ecma::Runtime::new(acro_ecma::Limits::default()).expect("runtime");
    let run = "function big(i) {
            const values = [123456789012345678901234567890n, -0xffffffffffffffffffffffffn, 123456789012345678901234567890n];
            return i % 2 ? values[0] + values[1] : values[2] - 1n;
        }
        const text = '\\0\\u1234';
        let kept = [], sum = 0n;
        for (let i = 0; i < 20000; i++) {
            if (i % 100 === 0) kept.push(big(i));
            sum += big(i) % 1000n;
        }
        [sum, kept.every((value) => value === 123456789012345678901234567889n), big(1)].join()";
    let expected = "14440000,true,44228626498081341307690617555";
    let result = runtime.eval(run).map(|value| value.to_js_string());
    assert_eq!(result.as_deref().ok(), Some(expected));
    let result = runtime
        .eval("String(big(0))")
        .map(|value| value.to_js_string());
    assert_eq!(
        result.as_deref().ok(),
        Some("123456789012345678901234567889")
    );
}
