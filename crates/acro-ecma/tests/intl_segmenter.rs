//! Intl.Segmenter with the default boundaries of Unicode Standard Annex #29.

use acro_ecma::{Limits, Runtime};

fn segments(locale: &str, granularity: &str, text: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_intl("Intl").expect("Intl is defined");
    let source = format!(
        "[...new Intl.Segmenter('{locale}', {{ granularity: '{granularity}' }}).segment('{text}')]
            .map(({{ segment, isWordLike }}) => segment + (isWordLike ? '*' : '')).join('|')"
    );
    match runtime.eval(&source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn graphemes() {
    let split = |text: &str| segments("en", "grapheme", text);
    assert_eq!(split("e\u{301}a\\r\\nb"), "e\u{301}|a|\r\n|b");
    assert_eq!(split("🇩🇪🇫🇷🇪"), "🇩🇪|🇫🇷|🇪");
    assert_eq!(split("👩\u{200d}👨a👩🏽"), "👩\u{200d}👨|a|👩🏽");
    // Hangul jamo and syllables, and a Devanagari conjunct.
    assert_eq!(
        split("\u{1100}\u{1161}\u{11a8}가\u{11a8}각"),
        "\u{1100}\u{1161}\u{11a8}|가\u{11a8}|각"
    );
    assert_eq!(split("क\u{94d}षक"), "क\u{94d}ष|क");
}

#[test]
fn words() {
    let split = |text: &str| segments("en", "word", text);
    assert_eq!(
        split("Can\\'t stop, 3.14 a_b."),
        "Can't*| |stop*|,| |3.14*| |a_b*|."
    );
    assert_eq!(split("a\\'"), "a*|'");
    assert_eq!(split("x  y\\r\\nz"), "x*|  |y*|\r\n|z*");
    assert_eq!(split("東京 カタカナ ไทย"), "東*|京*| |カタカナ*| |ไทย*");
}

#[test]
fn sentences() {
    let split = |locale: &str, text: &str| segments(locale, "sentence", text);
    assert_eq!(
        split("en", "It cost 3.50. Or (approx.) so. Yes? no."),
        "It cost 3.50. |Or (approx.) so. |Yes? |no."
    );
    assert_eq!(split("en", "Τι; Ναι"), "Τι; Ναι");
    assert_eq!(split("el", "Τι; Ναι"), "Τι; |Ναι");
}

#[test]
fn a_segment_is_found_by_any_index_in_it() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_intl("Intl").expect("Intl is defined");
    let source = "
        const segments = new Intl.Segmenter('en', { granularity: 'word' }).segment('one\\ntwo three');
        [0, 2, 3, 6, 9.9, -1, 13].map((index) => {
            const found = segments.containing(index);
            return found ? found.index + found.segment : 'none';
        }).join('|')";
    let value = runtime.eval(source).expect("no exception").to_js_string();
    assert_eq!(value, "0one|0one|3\n|4two|8three|none|none");
}
