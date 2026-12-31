//! Intl.NumberFormat and Intl.PluralRules. The expected texts are those of CLDR 48.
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

fn formatted(locale: &str, options: &str, number: &str) -> String {
    eval(&format!(
        "new Intl.NumberFormat('{locale}', {options}).format({number})"
    ))
}

#[test]
fn styles_follow_the_locale() {
    for (locale, options, number, expected) in [
        ("en-US", "{}", "-1234567.891", "-1,234,567.891"),
        ("de", "{}", "1234567.891", "1.234.567,891"),
        ("pl", "{}", "1234", "1234"),
        ("en-IN", "{}", "1234567", "12,34,567"),
        ("ar-EG", "{}", "1234.5", "١٬٢٣٤٫٥"),
        ("en-u-nu-thai", "{}", "10", "๑๐"),
        ("en", "{ style: 'percent' }", "0.256", "26%"),
        (
            "de",
            "{ style: 'currency', currency: 'eur' }",
            "1234.5",
            "1.234,50\u{a0}€",
        ),
        (
            "ja",
            "{ style: 'currency', currency: 'JPY' }",
            "1234.5",
            "￥1,235",
        ),
        (
            "en",
            "{ style: 'currency', currency: 'USD', currencySign: 'accounting' }",
            "-5",
            "($5.00)",
        ),
        (
            "en",
            "{ style: 'currency', currency: 'USD', currencyDisplay: 'name' }",
            "1",
            "1.00 US dollars",
        ),
        (
            "ru",
            "{ style: 'unit', unit: 'kilometer', unitDisplay: 'long' }",
            "22",
            "22 километра",
        ),
        (
            "en",
            "{ style: 'unit', unit: 'kilogram-per-second', unitDisplay: 'long' }",
            "2",
            "2 kilograms per second",
        ),
        ("en", "{ notation: 'compact' }", "999999", "1M"),
        (
            "de",
            "{ notation: 'compact', compactDisplay: 'long' }",
            "1e6",
            "1 Million",
        ),
        (
            "fr",
            "{ notation: 'compact', compactDisplay: 'long' }",
            "1000",
            "mille",
        ),
        (
            "de",
            "{ notation: 'compact', style: 'currency', currency: 'EUR' }",
            "5e6",
            "5\u{a0}Mio.\u{a0}€",
        ),
        ("en", "{ notation: 'engineering' }", "-0.00012", "-120E-6"),
    ] {
        assert_eq!(
            formatted(locale, options, number),
            expected,
            "{locale} {options}"
        );
    }
}

#[test]
fn exact_values_and_ranges() {
    assert_eq!(
        formatted("en", "{}", "'123456789012345678901234567890.123'"),
        "123,456,789,012,345,678,901,234,567,890.123"
    );
    assert_eq!(
        formatted("en", "{}", "2n ** 70n"),
        "1,180,591,620,717,411,303,424"
    );
    assert_eq!(formatted("en", "{}", "'1e999999999'"), "∞");
    let range = |locale: &str, options: &str, values: &str| {
        eval(&format!(
            "new Intl.NumberFormat('{locale}', {options}).formatRange({values})"
        ))
    };
    let dollars = "{ style: 'currency', currency: 'USD', maximumFractionDigits: 0 }";
    assert_eq!(range("en", dollars, "3, 5"), "$3 – $5");
    assert_eq!(range("en", dollars, "2.9, 3.1"), "~$3");
    assert_eq!(range("de", dollars, "3, 5"), "3–5\u{a0}$");
    assert_eq!(
        range(
            "en",
            "{ style: 'unit', unit: 'day', unitDisplay: 'long' }",
            "1, 3"
        ),
        "1–3 days"
    );
    assert!(range("en", "{}", "NaN, 1").contains("RangeError"));
}

#[test]
fn a_call_without_new_wraps_an_existing_object() {
    assert_eq!(
        eval(
            "const object = Object.create(Intl.NumberFormat.prototype);
             const same = Intl.NumberFormat.call(object, 'de') === object;
             [same, object.format(1.5), object.format === object.format,
              Object.getOwnPropertySymbols(object)[0].description].join()"
        ),
        "true,1,5,true,IntlLegacyConstructedSymbol"
    );
}

#[test]
fn plural_categories() {
    assert_eq!(
        eval(
            "const ordinal = new Intl.PluralRules('en', { type: 'ordinal' });
             const polish = new Intl.PluralRules('pl');
             const french = new Intl.PluralRules('fr', { notation: 'compact' });
             [ordinal.select(1), ordinal.select(12), ordinal.select(23),
              polish.select(3), polish.select(5), polish.select(1.5), french.select(1.5e6),
              polish.selectRange(1, 3), polish.resolvedOptions().pluralCategories].join()"
        ),
        "one,other,few,few,many,other,many,few,one,few,many,other"
    );
}
