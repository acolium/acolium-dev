//! The methods of other objects that take a locale, with and without Intl.

use acro_ecma::{Limits, Runtime};

fn eval(source: &str, with_intl: bool) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    if with_intl {
        runtime.define_intl("Intl").expect("Intl is defined");
    }
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn numbers() {
    let source = "[(1234.5).toLocaleString('de'), 1234n.toLocaleString('en'),
        [1.5, null, 2000].toLocaleString('fr'), new Int16Array([5000]).toLocaleString('en')]
        .join('|')";
    assert_eq!(eval(source, true), "1.234,5|1,234|1,5,,2\u{202f}000|5,000");
    assert_eq!(eval(source, false), "1234.5|1234|1.5,,2000|5000");
}

#[test]
fn elements_get_the_arguments_only_with_intl() {
    let source = "[{ toLocaleString() { return arguments.length } }].toLocaleString('en')";
    assert_eq!(eval(source, true), "2");
    assert_eq!(eval(source, false), "0");
}

#[test]
fn case_of_languages() {
    let source = "['I'.toLocaleLowerCase('tr'), 'i'.toLocaleUpperCase('az-Latn'),
        'Ì'.toLocaleLowerCase('lt'), 'I'.toLocaleLowerCase(), 'I'.toLowerCase('tr')].join('|')";
    assert_eq!(eval(source, true), "ı|İ|i\u{307}\u{300}|i|i");
    assert_eq!(eval(source, false), "i|I|ì|i|i");
    let source = "'a'.toLocaleLowerCase(['en', 'not a tag'])";
    assert!(eval(source, true).contains("RangeError"));
    assert_eq!(eval(source, false), "a");
}
