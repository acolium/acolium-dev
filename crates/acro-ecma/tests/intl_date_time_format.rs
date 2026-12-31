//! Intl.DateTimeFormat and the methods of dates that use it. The expected texts are those of
//! CLDR 48.
#![cfg(feature = "intl")]

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_intl("Intl").expect("Intl is defined");
    runtime
        .define_temporal("Temporal")
        .expect("Temporal is defined");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

/// 5 February 2024, 15:04:05.067 UTC in a format.
fn formatted(locale: &str, options: &str) -> String {
    eval(&format!(
        "new Intl.DateTimeFormat('{locale}', {{ timeZone: 'UTC', {options} }})
            .format(1707145445067)"
    ))
}

#[test]
fn styles_and_fields_follow_the_locale() {
    for (locale, options, expected) in [
        ("en", "", "2/5/2024"),
        (
            "en",
            "dateStyle: 'full', timeStyle: 'short'",
            "Monday, February 5, 2024 at 3:04 PM",
        ),
        (
            "de",
            "dateStyle: 'long', timeStyle: 'medium'",
            "5. Februar 2024 um 15:04:05",
        ),
        ("fr", "dateStyle: 'medium'", "5 févr. 2024"),
        ("ja", "dateStyle: 'full'", "2024年2月5日月曜日"),
        ("ar-EG", "dateStyle: 'short'", "٥\u{200f}/٢\u{200f}/٢٠٢٤"),
        (
            "en-u-nu-arab",
            "second: 'numeric', fractionalSecondDigits: 2",
            "٥٫٠٦",
        ),
        ("es", "month: 'long', day: 'numeric'", "5 de febrero"),
        (
            "en",
            "hour: 'numeric', dayPeriod: 'long'",
            "3 in the afternoon",
        ),
        (
            "en",
            "hour: '2-digit', minute: '2-digit', hour12: false",
            "15:04",
        ),
        (
            "en",
            "minute: 'numeric', second: 'numeric', fractionalSecondDigits: 3",
            "04:05.067",
        ),
    ] {
        assert_eq!(formatted(locale, options), expected, "{locale} {options}");
    }
}

#[test]
fn calendars_have_their_own_fields() {
    for (locale, calendar, expected) in [
        ("en", "hebrew", "26 Shevat 5784"),
        ("en", "chinese", "Twelfth Month 26, 2023(gui-mao)"),
        ("en", "japanese", "February 5, 6 Reiwa"),
        ("en", "buddhist", "February 5, 2567 BE"),
        ("zh", "chinese", "2023癸卯年腊月廿六"),
        ("ja", "japanese", "令和6年2月5日"),
        ("fa", "persian", "۱۶ بهمن ۱۴۰۲"),
        ("he", "hebrew", "כ״ו בשבט תשפ״ד"),
    ] {
        let options = format!("calendar: '{calendar}', dateStyle: 'long'");
        assert_eq!(formatted(locale, &options), expected, "{locale} {calendar}");
    }
}

#[test]
fn time_zones_have_names() {
    for (locale, zone, name, expected) in [
        ("en", "America/New_York", "short", "EST"),
        ("en", "America/New_York", "longGeneric", "Eastern Time"),
        ("en", "Asia/Kolkata", "shortOffset", "GMT+5:30"),
        (
            "de",
            "Europe/Berlin",
            "long",
            "Mitteleuropäische Normalzeit",
        ),
        ("en", "Asia/Kolkata", "short", "GMT+5:30"),
        ("en", "-03:00", "longOffset", "GMT-03:00"),
        ("en", "UTC", "long", "Coordinated Universal Time"),
    ] {
        let source = format!(
            "new Intl.DateTimeFormat('{locale}', {{ timeZone: '{zone}', timeZoneName: '{name}' }})
                .formatToParts(1707145445067).find(part => part.type === 'timeZoneName').value"
        );
        assert_eq!(eval(&source), expected, "{locale} {zone} {name}");
    }
}

#[test]
fn ranges_say_what_is_common_once() {
    let range = |days: f64, options: &str| {
        eval(&format!(
            "const start = 1707145445067;
            new Intl.DateTimeFormat('en', {{ timeZone: 'UTC', {options} }})
                .formatRange(start, start + {days} * 864e5)"
        ))
    };
    let fields = "year: 'numeric', month: 'short', day: 'numeric'";
    assert_eq!(range(0.0, fields), "Feb 5, 2024");
    assert_eq!(range(3.0, fields), "Feb 5\u{2009}–\u{2009}8, 2024");
    assert_eq!(range(40.0, fields), "Feb 5\u{2009}–\u{2009}Mar 16, 2024");
    assert_eq!(
        range(400.0, fields),
        "Feb 5, 2024\u{2009}–\u{2009}Mar 11, 2025"
    );
    let sources = eval(
        "new Intl.DateTimeFormat('en', { timeZone: 'UTC', month: 'short', day: 'numeric' })
            .formatRangeToParts(0, 864e5).map(part => part.source).join()",
    );
    assert_eq!(sources, "shared,shared,startRange,shared,endRange");
}

#[test]
fn dates_and_temporal_values_use_the_formats() {
    for (source, expected) in [
        (
            "new Date(0).toLocaleDateString('de', { timeZone: 'UTC' })",
            "1.1.1970",
        ),
        (
            "new Date(0).toLocaleTimeString('en', { timeZone: 'Asia/Tokyo' })",
            "9:00:00 AM",
        ),
        ("new Date(NaN).toLocaleString('en')", "Invalid Date"),
        (
            "Temporal.PlainDate.from('2024-02-05').toLocaleString('en', { dateStyle: 'long' })",
            "February 5, 2024",
        ),
        (
            "Temporal.PlainTime.from('15:04').toLocaleString('en', { timeStyle: 'short' })",
            "3:04 PM",
        ),
        (
            "Temporal.ZonedDateTime.from('2024-07-05T15:04[America/New_York]')
                .toLocaleString('en', { timeStyle: 'full' })",
            "3:04:00 PM Eastern Daylight Time",
        ),
        (
            "try { Temporal.PlainTime.from('15:04').toLocaleString('en', { dateStyle: 'short' }) }
            catch (error) { error.name }",
            "TypeError",
        ),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
}
