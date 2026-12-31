//! Invalid leading-zero BigInt literal early errors.
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn syntax_error(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("{source}\n=> expected a syntax error, got {other:?}"),
    }
}

#[test]
fn leading_zero_non_octal_bigints_are_syntax_errors() {
    for source in ["08n", "09n", "0008n", "012348n", "018n", "099n"] {
        syntax_error(source);
    }
}

#[test]
fn legacy_octal_like_bigints_are_syntax_errors() {
    for source in ["00n", "01n", "007n", "077n", "000n"] {
        syntax_error(source);
    }
}

#[test]
fn valid_bigint_forms_still_parse() {
    for source in ["0n", "8n", "10n", "0b11n", "0o7n", "0xfn"] {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        runtime
            .eval(source)
            .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    }
}

#[test]
fn legacy_decimal_without_bigint_suffix_remains_supported() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime.eval("08 + 09").expect("sloppy legacy decimal");
    assert_eq!(result.to_js_string(), "17");
}
