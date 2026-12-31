//! Intl.Segmenter with the default boundaries of Unicode Standard Annex #29.
#![cfg(feature = "intl")]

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

/// A runtime that may do `ticks` ticks of work in each evaluation, with `segments` of the text.
fn segments_with_budget(ticks: u64, granularity: &str, text: &str) -> Runtime {
    let limits = Limits {
        tick_budget: ticks,
        ..Limits::default()
    };
    let mut runtime = Runtime::new(limits).expect("runtime starts");
    runtime.define_intl("Intl").expect("Intl is defined");
    let source = format!(
        "var text = {text}; var segments =
             new Intl.Segmenter('en', {{ granularity: '{granularity}' }}).segment(text);"
    );
    runtime.eval(&source).expect("no exception");
    runtime
}

#[test]
fn a_long_search_is_interrupted() {
    for (granularity, text, call) in [
        // Forward from the start, within one segment, and back to a line feed.
        (
            "grapheme",
            "'a'.repeat(200000)",
            "segments.containing(199999)",
        ),
        ("word", "'a'.repeat(200000)", "segments.containing(0)"),
        ("sentence", "'a'.repeat(200000)", "segments.containing(0)"),
        (
            "grapheme",
            "'\\u0301'.repeat(200000)",
            "segments.containing(0)",
        ),
        // The lookaheads of WB6 and SB8.
        (
            "word",
            "'a.' + '\\u0301'.repeat(200000)",
            "segments.containing(0)",
        ),
        (
            "sentence",
            "'a. ' + '1'.repeat(200000)",
            "segments.containing(0)",
        ),
        (
            "word",
            "'a'.repeat(200000)",
            "segments[Symbol.iterator]().next()",
        ),
    ] {
        let mut runtime = segments_with_budget(20_000, granularity, text);
        let error = runtime.eval(call).expect_err(call);
        assert!(
            matches!(error, acro_ecma::EvalError::Interrupted(_)),
            "{granularity} {call}: {error}"
        );
        // The text is still there.
        let length = runtime.eval("text.length + text.charCodeAt(1)");
        assert!(length.is_ok_and(|length| length.to_js_string().starts_with("200")));
    }
}

#[test]
fn searches_in_ascending_order_continue_from_the_last() {
    // Searching each time from the start would take a hundred times as many ticks.
    let mut runtime = segments_with_budget(400_000, "grapheme", "'ab'.repeat(2000)");
    let source = "let sum = 0;
        for (let index = 0; index < text.length; index++) sum += segments.containing(index).index;
        // Then backward, and in the middle.
        [sum, segments.containing(5).index, segments.containing(3000).segment].join()";
    let value = runtime.eval(source).expect("within the budget");
    assert_eq!(value.to_js_string(), "7998000,5,a");
}

#[test]
fn searches_within_one_long_segment_do_not_repeat_the_scan() {
    for (granularity, text) in [
        ("word", "'a'.repeat(20000)"),
        ("sentence", "'a'.repeat(20000)"),
        ("grapheme", "'a' + '\\u0301'.repeat(19999)"),
    ] {
        // Scanning the segment for each index would take 400,000,000 steps.
        let mut runtime = segments_with_budget(1_500_000, granularity, text);
        let source = "let sum = 0;
            for (let index = 0; index < text.length; index += 5) {
                sum += segments.containing(text.length - 1 - index).index;
            }
            sum + ' ' + (segments.containing(7).segment === text)";
        let value = runtime.eval(source).expect("within the budget");
        assert_eq!(value.to_js_string(), "0 true", "{granularity}");
    }
}

/// The segment found last is reused, so an index in any order, a collection in between and a
/// change to an earlier result must all leave the answers those of a plain iteration.
#[test]
fn searches_in_any_order_agree_with_iteration() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_intl("Intl").expect("Intl");
    runtime
        .eval(
            "var text = 'Hi there, e\\u0301\\u0302a. 3.5 is\\r\\nnext! \\ud83d\\udc68\\u200d\\ud83d\\udc69 can\\'t';
            var kinds = ['grapheme', 'word', 'sentence'].map((granularity) => {
                var segments = new Intl.Segmenter('en', { granularity }).segment(text);
                return { segments, all: [...segments] };
            });
            var seed = 1, wrong = [], previous;
            function search() {
                for (var { segments, all } of kinds) {
                    seed = (seed * 48271) % 2147483647;
                    var index = seed % text.length;
                    var found = segments.containing(index);
                    var expected = all.findLast((data) => data.index <= index);
                    if (JSON.stringify(found) !== JSON.stringify(expected)) wrong.push(index);
                    if (found === previous || segments.containing(index) === found) wrong.push('same');
                    previous = found;
                    found.segment = 'changed';
                    found.index = -1;
                }
            }",
        )
        .expect("setup");
    for _ in 0..60 {
        runtime
            .eval("for (let i = 0; i < 5; i++) search();")
            .expect("search");
        runtime.collect_garbage();
    }
    let wrong = runtime.eval("wrong.join()").expect("result");
    assert_eq!(wrong.to_js_string(), "");
}

/// Going back through a long line reads each part of it only a few times.
#[test]
fn searches_in_descending_order_do_not_start_again() {
    for (granularity, text) in [
        ("grapheme", "'ab'.repeat(10000)"),
        ("word", "'ab '.repeat(6667)"),
        ("sentence", "'Ab. '.repeat(5000)"),
    ] {
        // Starting again from the start of the line would take 200,000,000 steps.
        let mut runtime = segments_with_budget(12_000_000, granularity, text);
        let source = "let seen = 0, last = text.length;
            for (let index = text.length - 1; index >= 0; index = last - 1) {
                last = segments.containing(index).index;
                seen++;
            }
            seen === [...segments].length";
        let value = runtime.eval(source).expect("within the budget");
        assert_eq!(value.to_js_string(), "true", "{granularity}");
    }
}

#[test]
fn searches_in_a_long_text_agree_with_iteration() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_intl("Intl").expect("Intl");
    let source = "var wrong = [], seed = 1;
        var text = ('One two. \\ud83d\\udc68\\u200d\\ud83d\\udc69 ' + 'x'.repeat(700) + '! e\\u0301 3.5\\n').repeat(4);
        for (var granularity of ['grapheme', 'word', 'sentence']) {
            var segments = new Intl.Segmenter('en', { granularity }).segment(text);
            var starts = [];
            for (var { index, segment } of segments) for (var i = 0; i < segment.length; i++) starts.push(index);
            for (var i = 0; i < 600; i++) {
                seed = (seed * 48271) % 2147483647;
                // Steps back, with jumps between them.
                var at = i % 7 ? Math.max(0, at - seed % 300) : seed % text.length;
                if (segments.containing(at).index !== starts[at]) wrong.push(granularity + at);
            }
        }
        wrong.join()";
    let value = runtime.eval(source).expect("result");
    assert_eq!(value.to_js_string(), "");
}
