//! `source` escapes what a literal could not hold: line terminators, also after a backslash, and
//! a `/` outside a character class (ECMA-262 22.2.6.13.1 EscapeRegExpPattern).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn source_reads_back_as_the_same_pattern() {
    for (pattern, source) in [
        (r"'\\\n'", r"\n"),
        (r"'\n'", r"\n"),
        (r"'\\\r'", r"\r"),
        (r"'\\\u2028'", r"\u2028"),
        (r"'\u2029'", r"\u2029"),
        (r"'\\\\\n'", r"\\\n"),
        (r"'/'", r"\/"),
        (r"'\\/'", r"\/"),
        (r"'\\\\/'", r"\\\/"),
        (r"'[/]'", "[/]"),
        (r"'[\\]/]/'", r"[\]/]\/"),
        (r"'\\[/\\]'", r"\[\/\]"),
    ] {
        evaluates_to(&format!("RegExp({pattern}).source"), source);
        evaluates_to(
            &format!("eval('/' + RegExp({pattern}).source + '/').source"),
            source,
        );
    }
}
