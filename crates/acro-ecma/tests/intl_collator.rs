//! Intl.Collator: the root order, tailorings and options. The expected orders are those of CLDR.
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

fn sort(locale: &str, options: &str, words: &str) -> String {
    eval(&format!(
        "'{words}'.split(' ').sort(new Intl.Collator('{locale}', {options}).compare).join(' ')"
    ))
}

#[test]
fn orders_of_locales() {
    let sorted = |locale: &str, words: &str| sort(locale, "{}", words);
    assert_eq!(sorted("en", "z Z a A ä b _ 1 é e"), "_ 1 a A ä b e é z Z");
    assert_eq!(sorted("sv", "ö z å ä a"), "a z å ä ö");
    assert_eq!(sorted("da", "Å a A Z æ ø aa"), "A a Z æ ø Å aa");
    assert_eq!(sorted("de", "Ärger Arzt Az"), "Ärger Arzt Az");
    assert_eq!(sorted("de-u-co-phonebk", "Az Ärger Af"), "Ärger Af Az");
    assert_eq!(sorted("es-u-co-trad", "d cz ch lz ll m"), "cz ch d lz ll m");
    assert_eq!(
        sorted("fr-CA", "coté côte cote côté"),
        "cote côte coté côté"
    );
    assert_eq!(sorted("fr", "coté côte cote côté"), "cote coté côte côté");
    assert_eq!(sorted("ru", "a я ё е ж"), "е ё ж я a");
    assert_eq!(sorted("zh", "中 国 人 啊"), "啊 国 人 中");
    assert_eq!(sorted("zh-TW", "國 人 一"), "一 人 國");
    assert_eq!(sorted("ko", "나 a 가"), "가 나 a");
}

#[test]
fn options() {
    let compare = |options: &str, left: &str, right: &str| {
        let source = format!("new Intl.Collator('en', {options}).compare('{left}', '{right}')");
        eval(&source)
    };
    assert_eq!(compare("{ sensitivity: 'base' }", "a", "Á"), "0");
    assert_eq!(compare("{ sensitivity: 'accent' }", "a", "A"), "0");
    assert_eq!(compare("{ sensitivity: 'accent' }", "a", "á"), "-1");
    assert_eq!(compare("{ sensitivity: 'case' }", "a", "á"), "0");
    assert_eq!(compare("{ sensitivity: 'case' }", "a", "A"), "-1");
    assert_eq!(compare("{ caseFirst: 'upper' }", "a", "A"), "1");
    assert_eq!(compare("{ ignorePunctuation: true }", "a-b", "ab"), "0");
    assert_eq!(compare("{}", "a-b", "ab"), "-1");
    assert_eq!(compare("{}", "a10", "a9"), "-1");
    assert_eq!(compare("{ numeric: true }", "a10", "a9"), "1");
    assert_eq!(compare("{ numeric: true }", "a010", "a10"), "0");
    let long = "9".repeat(40);
    let longer = format!("1{}", "0".repeat(40));
    assert_eq!(compare("{ numeric: true }", &long, &longer), "-1");
    // Canonically equivalent text, with marks in another order.
    assert_eq!(compare("{}", "a\u{323}\u{302}", "a\u{302}\u{323}"), "0");
}

#[test]
fn methods_of_strings_and_locales() {
    assert_eq!(
        eval("['a', 'B', 'c'].map(x => x.localeCompare('b')).join()"),
        "-1,1,1"
    );
    assert_eq!(eval("'ä'.localeCompare('z', 'sv')"), "1");
    assert_eq!(
        eval("'a'.localeCompare('A', 'en', { sensitivity: 'base' })"),
        "0"
    );
    let collations = "new Intl.Locale('de').getCollations().join()";
    assert_eq!(eval(collations), "emoji,eor,phonebk");
    let numbering = "new Intl.Locale('fa').getNumberingSystems().join()";
    assert_eq!(eval(numbering), "arabext");
}

#[test]
fn many_combining_marks_take_linear_time() {
    // Marks that block each other, after a letter which has contractions.
    let source = "const text = '\\u0418' + '\\u0327\\u0301'.repeat(200000);
        new Intl.Collator('ru').compare(text, text + 'a')";
    assert_eq!(eval(source), "-1");
}

#[test]
fn ascii_text_has_the_order_of_all_text() {
    // Without digits, a numeric collator gives the same order in another way.
    assert_eq!(
        eval(
            "const characters = Array.from({ length: 128 }, (_, i) => String.fromCharCode(i))
               .filter(c => c < '0' || c > '9');
             const words = characters.flatMap(c => [c, 'a' + c, c + 'B']).concat('', 'ab', 'aB', 'Ab');
             for (const sensitivity of ['variant', 'base', 'accent', 'case']) {
               const fast = new Intl.Collator('en', { sensitivity }).compare;
               const slow = new Intl.Collator('en', { sensitivity, numeric: true }).compare;
               for (const x of words) for (const y of words)
                 if (fast(x, y) !== slow(x, y)) throw new Error(JSON.stringify([sensitivity, x, y]));
             }
             'done'"
        ),
        "done"
    );
}

#[test]
fn a_locale_tag_keeps_its_meaning_between_others() {
    assert_eq!(
        eval(
            "['sv', 'de', 'sv', 'de', undefined, 'sv'].map(l => 'ä'.localeCompare('z', l)).join()"
        ),
        "1,-1,1,-1,-1,1"
    );
    assert_eq!(
        eval(
            "'a'.localeCompare('b', 'en'); let r;
             try { 'a'.localeCompare('b', 'e'); } catch (e) { r = e.name; } r"
        ),
        "RangeError"
    );
}
