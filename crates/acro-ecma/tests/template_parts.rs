//! A template literal joins its parts at once.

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
fn every_kind_of_part() {
    check(&[
        ("`` === '' && typeof `${1}`", "string"),
        ("`a` + `${''}` + `${''}${''}`", "a"),
        (
            "`${-0}|${1.5}|${1e21}|${1/3}|${NaN}|${-1/0}|${2**31}`",
            "0|1.5|1e+21|0.3333333333333333|NaN|-Infinity|2147483648",
        ),
        (
            "`${null} ${undefined} ${true} ${12n} ${[1, 2]} ${{}}`",
            "null undefined true 12 1,2 [object Object]",
        ),
        ("`${'é'}ÿ${'日本'}${1}`", "éÿ日本1"),
        ("`${'\\ud83d'}${'\\ude00'}`", "😀"),
        (
            "const o = { toString: () => 's', valueOf: () => 'v' }; `${o}` + o",
            "sv",
        ),
        (
            "const o = { [Symbol.toPrimitive]: hint => hint }; `<${o}>`",
            "<string>",
        ),
        (
            "try { `${Symbol('x')}` } catch (e) { e.constructor.name }",
            "TypeError",
        ),
        (
            "function* g() { return `${yield 1}-${yield 2}` } const i = g(); i.next(); i.next('a'); i.next(5).value",
            "a-5",
        ),
        ("`a${`b${`c${1}`}`}d`", "abc1d"),
    ]);
}

/// Each substitution becomes a string before the next one is evaluated.
#[test]
fn order_of_conversion() {
    check(&[(
        "const log = []; const o = n => (log.push('get' + n), { toString() { log.push('to' + n); return n; } });
        let n = 1; const text = `${o(1)}${o(2)}` + `${n}${n = 7}${[n]}`; log.join() + text",
        "get1,to1,get2,to212177",
    )]);
}

#[test]
fn long_templates() {
    let parts: String = (0..100).map(|i| format!("p{i}=${{v + {i}}};")).collect();
    let expected: String = (0..100).map(|i| format!("p{i}={};", i + 3)).collect();
    check(&[(&format!("const v = 3; `{parts}`"), &expected)]);
    check(&[
        (
            "let s = ''; for (let i = 0; i < 3000; i++) s = `${s}<${i}>`; s.length + s.slice(-6)",
            "16890<2999>",
        ),
        (
            "const x = 'x'.repeat(250); [`${x}${x}${1}`.length, `${x}12345${6}`.length, `${x}é${'日'}`.length].join()",
            "501,256,252",
        ),
    ]);
}
