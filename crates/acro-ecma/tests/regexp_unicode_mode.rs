//! RegExp features of the `u` and `v` flags: buffer boundaries, case variants of classes and a
//! `lastIndex` inside a surrogate pair.

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn buffer_boundaries_ignore_the_multiline_flag() {
    for (source, expected) in [
        (r"'x\nx'.replace(/\Ax/gmu, 'y')", "y\nx"),
        (r"/x\z/mu.test('x\n')", "false"),
        (r"/x\z/v.test('yx')", "true"),
        (
            r"['', '\n', '\r\n', '\u2028', '\n\n', '\ny'].map((end) => /x\Z/mu.test('x' + end)).join()",
            "true,true,true,true,false,false",
        ),
        (r"/\Z/u.exec('x\r\n').index", "1"),
        // Without a unicode flag these are the letters.
        (r"/\A\z\Z/.test('AzZ')", "true"),
        (r"/[\q{A}]/v.test('A')", "true"),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
    assert!(eval(r"new RegExp('\\A*', 'u')").contains("SyntaxError"));
    assert!(eval(r"new RegExp('[\\z]', 'u')").contains("SyntaxError"));
}

#[test]
fn a_class_matches_every_case_variant() {
    for (source, expected) in [
        // U+212A KELVIN SIGN folds to k, and no single case mapping of k gives it.
        (r"/[\u2129-\u212B]/iu.test('k')", "true"),
        (r"/[\u2129-\u212B]/i.test('k')", "false"),
        // U+03D0 has the upper case of U+03B2.
        (r"/[\u03CF-\u03D1]/i.test('\u03B2')", "true"),
        (r"/[^\u03CF-\u03D1]/i.test('\u0392')", "false"),
        // The complement of folded characters, with the v flag only.
        (r"/\P{ASCII}/iv.test('\u017F')", "false"),
        (r"/\P{ASCII}/iu.test('\u017F')", "true"),
        (r"/[^\P{Lowercase}]/iv.test('A')", "true"),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn class_strings_fold_before_set_operations() {
    for (source, expected) in [
        (r"/^[\q{sk}--\q{\u017F\u212A}]$/iv.test('sk')", "false"),
        (r"/^[\q{sk}--\q{\u017F\u212A}]$/v.test('sk')", "true"),
        (r"/^(?i:[\q{SK}&&\q{\u017F\u212A}])$/v.test('sk')", "true"),
        (r"/^(?-i:[\q{sk}--\q{SK}])$/iv.test('sk')", "true"),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn a_match_from_inside_a_surrogate_pair_starts_at_the_pair() {
    for flags in ["gu", "yu", "gv"] {
        let source = format!(
            "const re = /(.)/{flags}; re.lastIndex = 3;
             const found = re.exec('\\u{{1F600}}\\u{{1F601}}');
             [found.index, found[1].length, re.lastIndex].join()"
        );
        assert_eq!(eval(&source), "2,2,4", "{flags}");
    }
    assert_eq!(
        eval(r"const re = /./g; re.lastIndex = 1; re.exec('\u{1F600}').index"),
        "1"
    );
}
