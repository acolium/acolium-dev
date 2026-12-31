//! Intl.ListFormat, RelativeTimeFormat, DurationFormat and DisplayNames. The expected texts are
//! those of CLDR 48.
#![cfg(feature = "intl")]

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_intl("Intl").expect("Intl is defined");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn lists() {
    let list = |locale: &str, options: &str, items: &str| {
        eval(&format!(
            "new Intl.ListFormat('{locale}', {options}).format({items})"
        ))
    };
    assert_eq!(list("en", "{}", "[]"), "");
    assert_eq!(list("en", "{}", "['a', 'b', 'c']"), "a, b, and c");
    assert_eq!(list("en", "{ style: 'short' }", "['a', 'b']"), "a & b");
    assert_eq!(
        list("de", "{ type: 'disjunction' }", "'abc'"),
        "a, b oder c"
    );
    assert_eq!(
        list("es", "{}", "['Francia', 'Italia']"),
        "Francia e Italia"
    );
    assert_eq!(list("es", "{ type: 'disjunction' }", "['7', '8']"), "7 u 8");
    assert!(list("en", "{}", "[1]").contains("TypeError"));
}

#[test]
fn relative_times() {
    let relative = |locale: &str, options: &str, values: &str| {
        eval(&format!(
            "new Intl.RelativeTimeFormat('{locale}', {options}).format({values})"
        ))
    };
    assert_eq!(relative("en", "{}", "-1, 'day'"), "1 day ago");
    assert_eq!(relative("en", "{}", "-0, 'days'"), "0 days ago");
    assert_eq!(
        relative("en", "{ numeric: 'auto' }", "-1, 'day'"),
        "yesterday"
    );
    assert_eq!(
        relative("de", "{ numeric: 'auto' }", "2, 'day'"),
        "übermorgen"
    );
    assert_eq!(relative("ru", "{}", "3, 'month'"), "через 3 месяца");
    assert!(relative("en", "{}", "1, 'century'").contains("RangeError"));
    assert!(relative("en", "{}", "Infinity, 'day'").contains("RangeError"));
}

#[test]
fn durations() {
    let duration = |options: &str, value: &str| {
        eval(&format!(
            "new Intl.DurationFormat('en', {options}).format({value})"
        ))
    };
    assert_eq!(
        duration("{}", "{ years: 1, months: 2, hours: 3 }"),
        "1 yr, 2 mths, 3 hr"
    );
    assert_eq!(
        duration("{ style: 'long' }", "'-PT1H0M30S'"),
        "-1 hour, 30 seconds"
    );
    assert_eq!(
        duration(
            "{ style: 'digital' }",
            "{ hours: 1, seconds: 5, nanoseconds: 1 }"
        ),
        "1:00:05.000000001"
    );
    assert_eq!(
        duration(
            "{ style: 'digital', fractionalDigits: 2 }",
            "{ seconds: 9007199254740991, milliseconds: 999 }"
        ),
        "0:00:9007199254740991.99"
    );
    assert!(duration("{ hours: 'numeric', minutes: 'long' }", "{}").contains("RangeError"));
}

#[test]
fn display_names() {
    let name = |locale: &str, options: &str, code: &str| {
        eval(&format!(
            "String(new Intl.DisplayNames('{locale}', {options}).of('{code}'))"
        ))
    };
    let language = "{ type: 'language' }";
    assert_eq!(name("en", language, "en-us"), "American English");
    assert_eq!(name("en", language, "fr-Latn-CA"), "French (Latin, Canada)");
    assert_eq!(name("en", language, "en-MM"), "English (Myanmar [Burma])");
    assert_eq!(
        name(
            "en",
            "{ type: 'language', languageDisplay: 'standard' }",
            "en-US"
        ),
        "English (United States)"
    );
    assert_eq!(name("de", "{ type: 'region' }", "us"), "Vereinigte Staaten");
    assert_eq!(
        name("de", "{ type: 'region', style: 'short' }", "US"),
        "USA"
    );
    assert_eq!(name("fr", "{ type: 'script' }", "cyrl"), "cyrillique");
    assert_eq!(name("ja", "{ type: 'currency' }", "usd"), "米ドル");
    assert_eq!(name("en", "{ type: 'region' }", "qq"), "QQ");
    assert_eq!(
        name("en", "{ type: 'region', fallback: 'none' }", "QQ"),
        "undefined"
    );
    assert!(name("en", language, "en-u-nu-latn").contains("RangeError"));
    assert!(name("en", "{}", "en").contains("TypeError"));
}

#[test]
fn list_elements_keep_their_code_units() {
    let units = "const units = (text) => Array.from({ length: text.length }, (_, index) =>
        text.charCodeAt(index).toString(16)).join(' '); ";
    for (list, expected) in [
        ("['\\ud800']", "d800"),
        ("['\\udc00', 'b']", "dc00 20 61 6e 64 20 62"),
        ("['\\ud83d\\ude00']", "d83d de00"),
        (
            "['a', '\\ud83d', '\\ude00']",
            "61 2c 20 d83d 2c 20 61 6e 64 20 de00",
        ),
    ] {
        let format = format!("{units} const list = new Intl.ListFormat('en');");
        assert_eq!(
            eval(&format!("{format} units(list.format({list}))")),
            expected
        );
        let parts = "list.formatToParts(LIST).map((part) => part.value).join('')";
        let parts = parts.replace("LIST", list);
        assert_eq!(eval(&format!("{format} units({parts})")), expected);
    }
}

#[test]
fn plural_rules_read_the_exact_value() {
    let select = |options: &str, value: &str| {
        let format = format!("new Intl.PluralRules('en', {options})");
        let source = format!("try {{ {format}.select({value}) }} catch (error) {{ error.name }}");
        eval(&source)
    };
    assert_eq!(select("{}", "1n"), "one");
    assert_eq!(select("{ type: 'ordinal' }", "9007199254740993n"), "few");
    assert_eq!(select("{ type: 'ordinal' }", "'9007199254740993'"), "few");
    assert_eq!(select("{ type: 'ordinal' }", "Object(22n)"), "two");
    assert_eq!(select("{ type: 'ordinal' }", "{ valueOf: () => 3 }"), "few");
    assert_eq!(select("{}", "Symbol()"), "TypeError");
    assert_eq!(select("{}", "'x'"), "other");
}
