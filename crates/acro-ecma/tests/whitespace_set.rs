//! Source text and StringToBigInt use ECMAScript's WhiteSpace and LineTerminator sets
//! (ECMA-262 12.2, 12.3, 7.1.14), not Unicode's White_Space property, which also contains
//! U+0085 NEXT LINE.
use acro_ecma::{Completion, Limits, Runtime};

const WHITESPACE: [char; 25] = [
    '\t', '\n', '\u{B}', '\u{C}', '\r', ' ', '\u{A0}', '\u{1680}', '\u{2000}', '\u{2001}',
    '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}',
    '\u{200A}', '\u{2028}', '\u{2029}', '\u{202F}', '\u{205F}', '\u{3000}', '\u{FEFF}',
];

#[test]
fn every_whitespace_character_separates_tokens_and_trims_bigints() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    for character in WHITESPACE {
        let code = u32::from(character);
        assert_eq!(
            runtime
                .eval(&format!("1{character}+{character}2"))
                .expect("evaluates"),
            Completion::Number(3.0),
            "U+{code:04X} in source"
        );
        assert_eq!(
            runtime
                .eval(&format!(
                    "String(BigInt('\\u{{{code:X}}}7\\u{{{code:X}}}'))"
                ))
                .expect("evaluates"),
            Completion::String("7".into()),
            "U+{code:04X} around a BigInt string"
        );
    }
}

#[test]
fn next_line_is_neither_whitespace_nor_trimmed() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let error = runtime
        .eval("1\u{85}+ 1")
        .expect_err("U+0085 is not whitespace");
    assert!(error.to_string().contains("SyntaxError"), "{error}");
    assert_eq!(
        runtime
            .eval("try { BigInt('\\u0085 1'); 'parsed' } catch (e) { e.name }")
            .expect("evaluates"),
        Completion::String("SyntaxError".into())
    );
}
