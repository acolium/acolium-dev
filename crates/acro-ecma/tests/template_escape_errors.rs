//! Templates have no legacy octal escapes and no \8 or \9: an untagged template with one is a
//! SyntaxError, and a tagged template's cooked string is undefined (ECMA-262 12.9.6, 13.2.8.3).
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn syntax_error(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(script) {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("{script}\n=> expected SyntaxError, got {other:?}"),
    }
}

#[test]
fn untagged_templates_reject_octal_and_decimal_escapes() {
    for escape in ["\\1", "\\01", "\\00", "\\07", "\\8", "\\9", "\\08"] {
        syntax_error(&format!("`{escape}`;"));
        syntax_error(&format!("`${{1}}{escape}`;"));
    }
    evaluates_to("`\\0`.charCodeAt(0)", "0");
    evaluates_to("`\\0a`.length", "2");
}

#[test]
fn tagged_templates_cook_them_as_undefined() {
    for escape in ["\\1", "\\01", "\\8", "\\9"] {
        evaluates_to(
            &format!("(s => String(s[0]) + ' ' + s.raw[0])`{escape}`"),
            &format!("undefined {escape}"),
        );
    }
    evaluates_to("(s => s[0].length)`\\0`", "1");
}
