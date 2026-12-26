//! When two shortest decimals are equally close to a number, its text is the one with the even last
//! digit (ECMA-262 6.1.6.1.20, note 2).

use acro_ecma::{Limits, Runtime};

fn text(code: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime.eval(code).expect("value").to_js_string()
}

#[test]
fn ties_take_the_even_digit() {
    for (number, expected) in [
        ("2 ** -25", "2.9802322387695312e-8"),
        ("-(2 ** -25)", "-2.9802322387695312e-8"),
        // No tie.
        ("2 ** -24", "5.960464477539063e-8"),
        ("0.5", "0.5"),
        ("1 / 3", "0.3333333333333333"),
        ("5e-324", "5e-324"),
        ("2 ** -1022", "2.2250738585072014e-308"),
        ("2 ** 70", "1.1805916207174113e+21"),
        ("1.7976931348623157e308", "1.7976931348623157e+308"),
    ] {
        assert_eq!(text(&format!("String({number})")), expected, "{number}");
    }
}

#[test]
fn text_reads_back() {
    // Fractions with a power of two below, where ties occur.
    let code = "let seed = 123456789; const bad = []; \
        for (let i = 0; i < 20000; i++) { \
          seed = Math.imul(seed, 1103515245) + 12345 | 0; \
          const x = (seed >>> 8) / 2 ** (20 + (seed & 31)); \
          const s = String(x); \
          if (Number(s) !== x) bad.push(s); \
        } bad.length + ':' + bad.slice(0, 3)";
    assert_eq!(text(code), "0:");
}
