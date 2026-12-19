//! The ISO 8601 / RFC 9557 strings of Temporal (the grammar of the Temporal proposal's
//! "ISO 8601 grammar" section): dates, times, UTC offsets and bracketed annotations.
//!
//! Parsers return `None` for any string outside the grammar, or one that names an invalid date
//! or time, which callers report as a RangeError.

use super::iso::{IsoDate, Time, days_in_month};

/// A UTC offset in a date-time string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offset {
    /// The `Z` designator.
    Z,
    /// A numeric offset in nanoseconds, and whether it has seconds or a fraction.
    Numeric { nanoseconds: i64, sub_minute: bool },
}

/// The parts of a parsed Temporal string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Parsed {
    pub(crate) date: Option<IsoDate>,
    pub(crate) time: Option<Time>,
    pub(crate) offset: Option<Offset>,
    /// The identifier of the time zone annotation, unchecked beyond its syntax.
    pub(crate) time_zone: Option<String>,
    /// The value of the first calendar annotation.
    pub(crate) calendar: Option<String>,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(text: &'a str) -> Cursor<'a> {
        Cursor {
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.at + offset).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn eat_any(&mut self, choices: &[u8]) -> Option<u8> {
        let byte = self.peek().filter(|byte| choices.contains(byte))?;
        self.at += 1;
        Some(byte)
    }

    fn done(&self) -> bool {
        self.at == self.bytes.len()
    }

    /// Exactly `count` decimal digits as a number.
    fn digits(&mut self, count: usize) -> Option<u32> {
        let slice = self.bytes.get(self.at..self.at + count)?;
        if !slice.iter().all(u8::is_ascii_digit) {
            return None;
        }
        self.at += count;
        Some(
            slice
                .iter()
                .fold(0, |value, &digit| value * 10 + u32::from(digit - b'0')),
        )
    }

    fn starts_with_digits(&self, count: usize) -> bool {
        (0..count).all(|index| {
            self.peek_at(index)
                .is_some_and(|byte| byte.is_ascii_digit())
        })
    }

    /// A fraction after `.` or `,`: one to nine digits, as nanoseconds.
    fn fraction(&mut self) -> Option<Option<u32>> {
        if !matches!(self.peek(), Some(b'.' | b',')) {
            return Some(None);
        }
        self.at += 1;
        let start = self.at;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.at += 1;
        }
        let count = self.at - start;
        if count == 0 || count > 9 {
            return None;
        }
        let mut value = 0u32;
        for index in 0..9 {
            let digit = if index < count {
                u32::from(self.bytes[start + index] - b'0')
            } else {
                0
            };
            value = value * 10 + digit;
        }
        Some(Some(value))
    }

    /// DateYear: four digits, or a sign and six digits other than -000000.
    fn year(&mut self) -> Option<i64> {
        match self.eat_any(b"+-") {
            Some(sign) => {
                let value = i64::from(self.digits(6)?);
                if sign == b'-' && value == 0 {
                    return None;
                }
                Some(if sign == b'-' { -value } else { value })
            }
            None => Some(i64::from(self.digits(4)?)),
        }
    }

    fn month(&mut self) -> Option<u8> {
        let month = self.digits(2)?;
        (1..=12).contains(&month).then_some(month as u8)
    }

    fn day(&mut self) -> Option<u8> {
        let day = self.digits(2)?;
        (1..=31).contains(&day).then_some(day as u8)
    }

    /// Date: year, month and day, with both hyphens or neither.
    fn date(&mut self) -> Option<IsoDate> {
        let year = self.year()?;
        let extended = self.eat(b'-');
        let month = self.month()?;
        if extended && !self.eat(b'-') {
            return None;
        }
        let day = self.day()?;
        if day > days_in_month(year, month) {
            return None;
        }
        Some(IsoDate { year, month, day })
    }

    /// Time: an hour, then optionally minutes, seconds and a fraction of a second, with `:`
    /// between all of them or none. A leap second becomes 59.
    fn time(&mut self) -> Option<Time> {
        let hour = self.digits(2)?;
        if hour > 23 {
            return None;
        }
        let mut time = Time {
            hour: hour as u8,
            ..Time::default()
        };
        let extended = self.peek() == Some(b':');
        if !self.minute_follows(extended) {
            return Some(time);
        }
        self.eat(b':');
        let minute = self.digits(2)?;
        if minute > 59 {
            return None;
        }
        time.minute = minute as u8;
        if !self.minute_follows(extended) {
            return Some(time);
        }
        self.eat(b':');
        let second = self.digits(2)?;
        if second > 60 {
            return None;
        }
        time.second = second.min(59) as u8;
        if let Some(fraction) = self.fraction()? {
            time.millisecond = (fraction / 1_000_000) as u16;
            time.microsecond = (fraction / 1_000 % 1_000) as u16;
            time.nanosecond = (fraction % 1_000) as u16;
        }
        Some(time)
    }

    /// Whether a next two-digit component follows, after `:` when `extended`.
    fn minute_follows(&self, extended: bool) -> bool {
        if extended {
            self.peek() == Some(b':') && self.peek_at(1).is_some_and(|byte| byte.is_ascii_digit())
        } else {
            self.starts_with_digits(2)
        }
    }

    /// UTCOffset: a sign and hours, then optionally minutes (and with `sub_minute`, seconds and
    /// a fraction), with `:` between all of them or none.
    fn numeric_offset(&mut self, sub_minute: bool) -> Option<Offset> {
        let sign: i64 = if self.eat_any(b"+-")? == b'-' { -1 } else { 1 };
        let hour = self.digits(2)?;
        if hour > 23 {
            return None;
        }
        let mut nanoseconds = i64::from(hour) * 3_600_000_000_000;
        let mut has_seconds = false;
        let extended = self.peek() == Some(b':');
        if self.minute_follows(extended) {
            self.eat(b':');
            let minute = self.digits(2)?;
            if minute > 59 {
                return None;
            }
            nanoseconds += i64::from(minute) * 60_000_000_000;
            if sub_minute && self.minute_follows(extended) {
                self.eat(b':');
                let second = self.digits(2)?;
                if second > 59 {
                    return None;
                }
                nanoseconds += i64::from(second) * 1_000_000_000;
                has_seconds = true;
                if let Some(fraction) = self.fraction()? {
                    nanoseconds += i64::from(fraction);
                }
            }
        }
        Some(Offset::Numeric {
            nanoseconds: sign * nanoseconds,
            sub_minute: has_seconds,
        })
    }

    /// DateTimeUTCOffset: `Z` or a numeric offset with optional seconds.
    fn offset(&mut self) -> Option<Option<Offset>> {
        if self.eat_any(b"Zz").is_some() {
            return Some(Some(Offset::Z));
        }
        if matches!(self.peek(), Some(b'+' | b'-')) {
            return Some(Some(self.numeric_offset(true)?));
        }
        Some(None)
    }

    /// The annotations that end a string: an optional time zone annotation first, then
    /// key-value annotations, of which only `u-ca` (the calendar) is known.
    fn annotations(&mut self, parsed: &mut Parsed) -> Option<()> {
        let mut calendars = 0;
        let mut critical_calendar = false;
        let mut first = true;
        while self.eat(b'[') {
            let critical = self.eat(b'!');
            let start = self.at;
            while self.peek().is_some_and(|byte| byte != b']') {
                self.at += 1;
            }
            let content = core::str::from_utf8(&self.bytes[start..self.at]).ok()?;
            if !self.eat(b']') {
                return None;
            }
            match content.split_once('=') {
                Some((key, value)) => {
                    if !is_annotation_key(key) || !is_annotation_value(value) {
                        return None;
                    }
                    if key == "u-ca" {
                        calendars += 1;
                        critical_calendar |= critical;
                        if parsed.calendar.is_none() {
                            parsed.calendar = Some(value.to_owned());
                        }
                    } else if critical {
                        return None;
                    }
                }
                None => {
                    if !first || !is_time_zone_identifier(content) {
                        return None;
                    }
                    parsed.time_zone = Some(content.to_owned());
                }
            }
            first = false;
        }
        if calendars > 1 && critical_calendar {
            return None;
        }
        Some(())
    }
}

/// AKeyLeadingChar AKeyChar*: lowercase letters, digits, `_` and `-`, not starting with a
/// digit or `-`.
fn is_annotation_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte == b'_')
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        })
}

/// AnnotationValue: alphanumeric components joined by `-`.
pub(crate) fn is_annotation_value(value: &str) -> bool {
    value.split('-').all(|component| {
        !component.is_empty() && component.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

/// TimeZoneIdentifier: a UTC offset with minute precision, or a syntactically valid IANA
/// time zone name.
pub(crate) fn is_time_zone_identifier(text: &str) -> bool {
    if matches!(text.as_bytes().first(), Some(b'+' | b'-')) {
        return parse_minute_offset(text).is_some();
    }
    !text.is_empty()
        && text.split('/').all(|component| {
            let mut bytes = component.bytes();
            component != "."
                && component != ".."
                && bytes
                    .next()
                    .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'.' || byte == b'_')
                && bytes.all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'+')
                })
        })
}

/// UTCOffset[~SubMinutePrecision] on its own: the offset in nanoseconds.
pub(crate) fn parse_minute_offset(text: &str) -> Option<i64> {
    let mut cursor = Cursor::new(text);
    let Offset::Numeric { nanoseconds, .. } = cursor.numeric_offset(false)? else {
        return None;
    };
    cursor.done().then_some(nanoseconds)
}

/// UTCOffset[+SubMinutePrecision] on its own: the offset in nanoseconds.
pub(crate) fn parse_offset(text: &str) -> Option<i64> {
    let mut cursor = Cursor::new(text);
    let Offset::Numeric { nanoseconds, .. } = cursor.numeric_offset(true)? else {
        return None;
    };
    cursor.done().then_some(nanoseconds)
}

/// AnnotatedDateTime: a date, optionally followed by a time and a UTC offset, then
/// annotations. Whether `Z` or a time zone annotation is allowed is the caller's check.
pub(crate) fn parse_date_time(text: &str) -> Option<Parsed> {
    let mut cursor = Cursor::new(text);
    let mut parsed = Parsed {
        date: Some(cursor.date()?),
        ..Parsed::default()
    };
    if cursor.eat_any(b"Tt ").is_some() {
        parsed.time = Some(cursor.time()?);
        parsed.offset = cursor.offset()?;
    }
    cursor.annotations(&mut parsed)?;
    cursor.done().then_some(parsed)
}

/// DateSpecYearMonth: a year and a month, with or without a hyphen between them.
fn year_month(cursor: &mut Cursor<'_>) -> Option<IsoDate> {
    let year = cursor.year()?;
    cursor.eat(b'-');
    let month = cursor.month()?;
    Some(IsoDate {
        year,
        month,
        day: 1,
    })
}

/// DateSpecMonthDay: an optional `--`, a month and a day valid in a leap year, with or
/// without a hyphen between them. The year is the reference year 1972.
fn month_day(cursor: &mut Cursor<'_>) -> Option<IsoDate> {
    if cursor.peek() == Some(b'-') {
        if cursor.peek_at(1) != Some(b'-') {
            return None;
        }
        cursor.at += 2;
    }
    let month = cursor.month()?;
    cursor.eat(b'-');
    let day = cursor.day()?;
    if day > days_in_month(1972, month) {
        return None;
    }
    Some(IsoDate {
        year: 1972,
        month,
        day,
    })
}

/// A whole string of the form `prefix` then annotations.
fn annotated(text: &str, prefix: fn(&mut Cursor<'_>) -> Option<IsoDate>) -> Option<Parsed> {
    let mut cursor = Cursor::new(text);
    let mut parsed = Parsed {
        date: Some(prefix(&mut cursor)?),
        ..Parsed::default()
    };
    cursor.annotations(&mut parsed)?;
    cursor.done().then_some(parsed)
}

/// TemporalYearMonthString: an AnnotatedYearMonth (the `bool` is true) or an
/// AnnotatedDateTime without `Z`.
pub(crate) fn parse_year_month(text: &str) -> Option<(Parsed, bool)> {
    if let Some(parsed) = annotated(text, year_month) {
        return Some((parsed, true));
    }
    parse_date_time(text)
        .filter(|parsed| parsed.offset != Some(Offset::Z))
        .map(|parsed| (parsed, false))
}

/// TemporalMonthDayString: an AnnotatedMonthDay (the `bool` is true) or an
/// AnnotatedDateTime without `Z`.
pub(crate) fn parse_month_day(text: &str) -> Option<(Parsed, bool)> {
    if let Some(parsed) = annotated(text, month_day) {
        return Some((parsed, true));
    }
    parse_date_time(text)
        .filter(|parsed| parsed.offset != Some(Offset::Z))
        .map(|parsed| (parsed, false))
}

/// Whether `text` is entirely a DateSpecYearMonth or DateSpecMonthDay.
fn is_date_spec(text: &str) -> bool {
    [
        year_month as fn(&mut Cursor<'_>) -> Option<IsoDate>,
        month_day,
    ]
    .iter()
    .any(|spec| {
        let mut cursor = Cursor::new(text);
        spec(&mut cursor).is_some() && cursor.done()
    })
}

/// TemporalTimeString: an AnnotatedTime (a time, with a `T` first when the time and offset
/// alone would read as a year-month or month-day), or an AnnotatedDateTime with a time. `Z`
/// is not allowed in either.
pub(crate) fn parse_time(text: &str) -> Option<Parsed> {
    if let Some(parsed) = parse_date_time(text) {
        if parsed.time.is_some() && parsed.offset != Some(Offset::Z) {
            return Some(parsed);
        }
        return None;
    }
    let mut cursor = Cursor::new(text);
    let designated = cursor.eat_any(b"Tt").is_some();
    let mut parsed = Parsed {
        time: Some(cursor.time()?),
        ..Parsed::default()
    };
    parsed.offset = cursor.offset()?;
    if parsed.offset == Some(Offset::Z) {
        return None;
    }
    let end_of_time = cursor.at;
    cursor.annotations(&mut parsed)?;
    if !cursor.done() || (!designated && is_date_spec(&text[..end_of_time])) {
        return None;
    }
    Some(parsed)
}

/// Any of the ISO strings ParseTemporalCalendarString accepts.
pub(crate) fn parse_any(text: &str) -> Option<Parsed> {
    parse_date_time(text)
        .or_else(|| parse_time(text))
        .or_else(|| annotated(text, month_day))
        .or_else(|| annotated(text, year_month))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_times() {
        let parsed = parse_date_time("+002020-02-29T23:59:60.5Z[!Europe/Paris][u-ca=iso8601]")
            .expect("valid");
        assert_eq!(
            parsed.date,
            Some(IsoDate {
                year: 2020,
                month: 2,
                day: 29
            })
        );
        let time = parsed.time.expect("time");
        assert_eq!((time.second, time.millisecond), (59, 500));
        assert_eq!(parsed.offset, Some(Offset::Z));
        assert_eq!(parsed.time_zone.as_deref(), Some("Europe/Paris"));
        assert_eq!(parsed.calendar.as_deref(), Some("iso8601"));
        assert!(parse_date_time("20200101T1230").is_some());
        assert!(parse_date_time("2020-01-01 12:30:00+01:00").is_some());
    }

    #[test]
    fn rejections() {
        for text in [
            "2021-02-29",
            "-000000-01-01",
            "2020-0101",
            "2020-01-01T24:00",
            "2020-01-01T12:3000",
            "2020-01-01T12:30.5",
            "2020-01-01[u-ca=iso8601][!u-ca=iso8601]",
            "2020-01-01[!foo=bar]",
            "2020-01-01[FOO=bar]",
            "2020-01-01[u-ca=iso8601][UTC]",
            "2020-01-01[+01:00:01]",
            "2020-01-01+01:00",
            "2020-01-01T00:00\u{2212}01:00",
        ] {
            assert_eq!(parse_date_time(text), None, "{text}");
        }
        assert!(parse_date_time("2020-01-01[u-ca=iso8601][u-ca=gregory]").is_some());
        assert!(parse_date_time("2020-01-01[foo=bar]").is_some());
    }

    #[test]
    fn short_forms() {
        assert!(annotated("2020-01[u-ca=iso8601]", year_month).is_some());
        assert!(annotated("--02-29", month_day).is_some());
        assert!(annotated("0229", month_day).is_some());
        assert!(annotated("02-30", month_day).is_none());
        assert!(parse_time("15:23").is_some());
        assert!(parse_time("T1214").is_some());
        // Ambiguous with a month-day or a year-month without the designator.
        assert!(parse_time("1214").is_none());
        assert!(parse_time("2021-12").is_none());
        assert!(parse_time("12:00Z").is_none());
        assert!(parse_time("2020-01-01").is_none());
        assert!(parse_time("2020-01-01T12:00").is_some());
    }
}
