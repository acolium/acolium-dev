//! Strict mode begins at any unescaped directive in the initial directive prologue.
use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

fn syntax_error(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(script) {
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {}
        other => panic!("{script}\n=> expected SyntaxError, got {other:?}"),
    }
}

fn number(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn earlier_legacy_escape_is_forbidden_by_later_strict_directive() {
    for script in [
        r#"function f() { "\1"; "use strict"; }"#,
        r#"function f() { "\8"; 'use strict'; }"#,
        r#"function f() { "\9"; "use strict"; }"#,
        r#"function f() { "asterisk: \052"; "use strict"; }"#,
        r#"function f() { 'safe'; "\7"; "use strict"; }"#,
    ] {
        syntax_error(script);
    }
}

#[test]
fn preceding_plain_directives_allow_later_strict_directive() {
    syntax_error(r#"function f() { "other"; 'use strict'; 01; }"#);
    syntax_error(r#"'other'; "use strict"; 01;"#);
    syntax_error("function f() { 'other'\n'use strict'\n01; }");
    syntax_error("\"other\"\n\"use strict\"\n01;");
}

#[test]
fn escaped_or_continued_spellings_are_not_directives() {
    number(r#""use\x20strict"; 01"#, "1");
    number(r#""use strict" + ""; 01"#, "1");
    number(r#""use strict".length; 01"#, "1");
}

#[test]
fn sloppy_legacy_literals_remain_accepted_without_strict_directive() {
    number(r#"function f() { "\1"; return 01; } f()"#, "1");
    number(r#"function f() { "\8"; return 08; } f()"#, "8");
}
