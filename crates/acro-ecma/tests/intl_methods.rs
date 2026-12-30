//! The methods of other objects that take a locale, with and without Intl.
#![cfg(feature = "intl")]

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

#[test]
fn defining_intl_again_names_the_same_object() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let mut check = |name: &str, source: &str, expected: &str| {
        runtime.define_intl(name).expect("Intl is defined");
        runtime.collect_garbage();
        let value = runtime.eval(source).expect("no exception");
        assert_eq!(value.to_js_string(), expected, "{source}");
    };
    let setup = "var first = Intl;
        var number = Intl.NumberFormat.call(Object.create(Intl.NumberFormat.prototype));
        var options = { timeZone: 'UTC' };
        var date = Object.create(Intl.DateTimeFormat.prototype);
        date = Intl.DateTimeFormat.call(date, 'en', options);
        Intl.extra = 1;";
    check("Intl", &format!("{setup} number.format(1.5)"), "1.5");
    let source = "[first === Intl, Intl.extra, number.format(1.5), date.format(0)].join()";
    check("Intl", source, "true,1,1.5,1/1/1970");
    check("Alias", "Alias === first && Intl === Alias", "true");
    check("Alias", source, "true,1,1.5,1/1/1970");
    let names = "Object.getOwnPropertyNames(globalThis).filter((name) => name === 'Intl').length";
    check("Intl", names, "1");
}
