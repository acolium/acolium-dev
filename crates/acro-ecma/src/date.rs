//! Time values and calendar arithmetic for the Date object, with local time equal to UTC.
//! Every function here works on plain numbers, so the object and builtin code stays in the
//! builtins module.

/// Milliseconds in one day.
pub const MS_PER_DAY: f64 = 86_400_000.0;

/// The largest magnitude of a time value, 100 million days in milliseconds.
const MAX_TIME: f64 = 8.64e15;

/// The calendar fields of a time value. `month` is zero-based.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fields {
    pub year: f64,
    pub month: f64,
    pub date: f64,
    pub weekday: f64,
    pub hours: f64,
    pub minutes: f64,
    pub seconds: f64,
    pub milliseconds: f64,
}

/// The day number (days since the epoch) of a civil date, with `month` one-based.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date of a day number: (year, one-based month, day).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// MakeDay: the day number of `year`, zero-based `month` (which may overflow into later years),
/// and `date`.
#[must_use]
pub fn make_day(year: f64, month: f64, date: f64) -> f64 {
    if !(year.is_finite() && month.is_finite() && date.is_finite()) {
        return f64::NAN;
    }
    let year = year.trunc();
    let month = month.trunc();
    let date = date.trunc();
    let year = year + (month / 12.0).floor();
    let month = month.rem_euclid(12.0);
    // Years far beyond the time value range cannot be represented; clamp to keep the cast exact.
    if year.abs() > 400_000.0 {
        return f64::NAN;
    }
    let days = days_from_civil(year as i64, month as i64 + 1, 1);
    days as f64 + date - 1.0
}

/// MakeTime: the milliseconds of a time of day.
#[must_use]
pub fn make_time(hours: f64, minutes: f64, seconds: f64, milliseconds: f64) -> f64 {
    if !(hours.is_finite()
        && minutes.is_finite()
        && seconds.is_finite()
        && milliseconds.is_finite())
    {
        return f64::NAN;
    }
    hours.trunc() * 3_600_000.0
        + minutes.trunc() * 60_000.0
        + seconds.trunc() * 1000.0
        + milliseconds.trunc()
}

/// MakeDate: a time value from a day number and a time of day.
#[must_use]
pub fn make_date(day: f64, time: f64) -> f64 {
    if !(day.is_finite() && time.is_finite()) {
        return f64::NAN;
    }
    day * MS_PER_DAY + time
}

/// TimeClip: a time value within range, with -0 as +0, or NaN.
#[must_use]
pub fn time_clip(time: f64) -> f64 {
    if !time.is_finite() || time.abs() > MAX_TIME {
        return f64::NAN;
    }
    time.trunc() + 0.0
}

/// The calendar fields of a finite time value.
#[must_use]
pub fn fields(time: f64) -> Fields {
    let days = (time / MS_PER_DAY).floor();
    let within = time - days * MS_PER_DAY;
    let (year, month, date) = civil_from_days(days as i64);
    Fields {
        year: year as f64,
        month: (month - 1) as f64,
        date: date as f64,
        weekday: (days + 4.0).rem_euclid(7.0),
        hours: (within / 3_600_000.0).floor(),
        minutes: ((within / 60_000.0).floor()).rem_euclid(60.0),
        seconds: ((within / 1000.0).floor()).rem_euclid(60.0),
        milliseconds: within.rem_euclid(1000.0),
    }
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The year as Date formats it: four digits, with a sign for a negative year.
fn year_text(year: f64) -> String {
    if year < 0.0 {
        format!("-{:04}", -year as i64)
    } else {
        format!("{:04}", year as i64)
    }
}

/// Date.prototype.toString for a finite time value: `Tue Jan 01 2020 00:00:00 GMT+0000 (...)`.
#[must_use]
pub fn to_date_string(time: f64) -> String {
    format!("{} {}", date_part(time), time_part(time))
}

/// The date part of Date.prototype.toString, such as `Tue Jan 01 2020`.
#[must_use]
pub fn date_part(time: f64) -> String {
    let f = fields(time);
    format!(
        "{} {} {:02} {}",
        WEEKDAYS[f.weekday as usize],
        MONTHS[f.month as usize],
        f.date as i64,
        year_text(f.year)
    )
}

/// The time part of Date.prototype.toString, such as `00:00:00 GMT+0000 (Coordinated Universal Time)`.
#[must_use]
pub fn time_part(time: f64) -> String {
    let f = fields(time);
    format!(
        "{:02}:{:02}:{:02} GMT+0000 (Coordinated Universal Time)",
        f.hours as i64, f.minutes as i64, f.seconds as i64
    )
}

/// Date.prototype.toUTCString, such as `Tue, 01 Jan 2020 00:00:00 GMT`.
#[must_use]
pub fn utc_string(time: f64) -> String {
    let f = fields(time);
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} GMT",
        WEEKDAYS[f.weekday as usize],
        f.date as i64,
        MONTHS[f.month as usize],
        year_text(f.year),
        f.hours as i64,
        f.minutes as i64,
        f.seconds as i64
    )
}

/// Date.prototype.toISOString, such as `2020-01-01T00:00:00.000Z`.
#[must_use]
pub fn iso_string(time: f64) -> String {
    let f = fields(time);
    let mut text = String::with_capacity("+275760-09-13T00:00:00.000Z".len());
    let year_digits = if (0.0..=9999.0).contains(&f.year) {
        4
    } else {
        text.push(if f.year < 0.0 { '-' } else { '+' });
        6
    };
    push_digits(&mut text, f.year.abs(), year_digits, '-');
    push_digits(&mut text, f.month + 1.0, 2, '-');
    push_digits(&mut text, f.date, 2, 'T');
    push_digits(&mut text, f.hours, 2, ':');
    push_digits(&mut text, f.minutes, 2, ':');
    push_digits(&mut text, f.seconds, 2, '.');
    push_digits(&mut text, f.milliseconds, 3, 'Z');
    text
}

/// Adds the last `count` digits of a whole number, and `end` after them.
fn push_digits(text: &mut String, number: f64, count: u32, end: char) {
    let number = number as u32;
    for place in (0..count).rev() {
        let digit = number / 10_u32.pow(place) % 10;
        text.push(char::from(b'0' + digit as u8));
    }
    text.push(end);
}

/// Date.parse: the ISO format, or the strings Date.prototype.toString and toUTCString produce.
/// Anything else is NaN. A date-time without an offset is local time, which is UTC here.
#[must_use]
pub fn parse(text: &str) -> f64 {
    parse_numeric(text, false)
        .or_else(|| parse_numeric(text, true))
        .or_else(|| parse_legacy(text))
        .map_or(f64::NAN, time_clip)
}

/// The date-time string format of ECMA-262 21.4.1.32 or, when `loose`, the form that browsers
/// also accept: a space before the time, one-digit fields after the year, and an offset with no
/// colon or minutes, as in `1997-3-8 1:05-07`. A `T` keeps the strict format.
fn parse_numeric(text: &str, loose: bool) -> Option<f64> {
    let field = if loose { 1 } else { 2 };
    let bytes = text.as_bytes();
    let mut pos = 0;
    let year = if matches!(bytes.first(), Some(b'+' | b'-')) {
        let negative = bytes[0] == b'-';
        pos = 1;
        let digits = take_digits(bytes, &mut pos, 6, 6)?;
        if negative && digits == 0 {
            return None;
        }
        let value = digits as f64;
        if negative { -value } else { value }
    } else {
        take_digits(bytes, &mut pos, 4, 4)? as f64
    };
    let mut month = 1.0;
    let mut day = 1.0;
    if eat(bytes, &mut pos, b'-') {
        month = take_digits(bytes, &mut pos, field, 2)? as f64;
        if eat(bytes, &mut pos, b'-') {
            day = take_digits(bytes, &mut pos, field, 2)? as f64;
        }
    }
    let (mut hours, mut minutes, mut seconds, mut millis) = (0.0, 0.0, 0.0, 0.0);
    let mut offset = 0.0;
    if pos < bytes.len() {
        if !((!loose && eat(bytes, &mut pos, b'T')) || eat(bytes, &mut pos, b' ')) {
            return None;
        }
        hours = take_digits(bytes, &mut pos, field, 2)? as f64;
        if !eat(bytes, &mut pos, b':') {
            return None;
        }
        minutes = take_digits(bytes, &mut pos, field, 2)? as f64;
        if eat(bytes, &mut pos, b':') {
            seconds = take_digits(bytes, &mut pos, field, 2)? as f64;
            if eat(bytes, &mut pos, b'.') {
                // Only the first three digits count; a shorter fraction is padded on the right.
                let start = pos;
                let raw = take_digits(bytes, &mut pos, 1, 9)? as f64;
                let count = (pos - start) as i32;
                millis = if count >= 3 {
                    (raw / 10f64.powi(count - 3)).trunc()
                } else {
                    raw * 10f64.powi(3 - count)
                };
            }
        }
        if !eat(bytes, &mut pos, b'Z') && matches!(bytes.get(pos), Some(b'+' | b'-')) {
            let sign = if bytes[pos] == b'-' { -1.0 } else { 1.0 };
            pos += 1;
            let oh = take_digits(bytes, &mut pos, 2, 2)? as f64;
            let om = if eat(bytes, &mut pos, b':') || (loose && pos < bytes.len()) {
                take_digits(bytes, &mut pos, 2, 2)? as f64
            } else if loose {
                0.0
            } else {
                return None;
            };
            offset = sign * (oh * 60.0 + om);
        }
        if pos != bytes.len() {
            return None;
        }
    }
    if !(1.0..=12.0).contains(&month) || !(1.0..=31.0).contains(&day) || hours > 24.0 {
        return None;
    }
    if minutes > 59.0
        || seconds > 59.0
        || (hours == 24.0 && (minutes > 0.0 || seconds > 0.0 || millis > 0.0))
    {
        return None;
    }
    let days = make_day(year, month - 1.0, day);
    let time = make_time(hours, minutes, seconds, millis);
    Some(make_date(days, time) - offset * 60_000.0)
}

/// The formats toString and toUTCString write: `Tue Jan 01 2020 00:00:00 GMT+0000`, or
/// `Tue, 01 Jan 2020 00:00:00 GMT`.
fn parse_legacy(text: &str) -> Option<f64> {
    let cleaned = text.replace(',', " ");
    let mut parts = cleaned.split_whitespace();
    let weekday = parts.next()?;
    if !WEEKDAYS.contains(&weekday) {
        return None;
    }
    let month_name = parts.next()?;
    let (day, month_name, year_name) = match month_name.parse::<f64>() {
        Ok(day) => {
            // The `DD Mmm YYYY` order of toUTCString.
            (day, parts.next()?, parts.next()?)
        }
        Err(_) => (
            parts.next()?.parse::<f64>().ok()?,
            month_name,
            parts.next()?,
        ),
    };
    let month = MONTHS.iter().position(|&name| name == month_name)? as f64;
    let year = year_name.parse::<f64>().ok()?;
    let clock = parts.next()?;
    let mut clock_parts = clock.split(':');
    let hours: f64 = clock_parts.next()?.parse().ok()?;
    let minutes: f64 = clock_parts.next()?.parse().ok()?;
    let seconds: f64 = clock_parts.next()?.parse().ok()?;
    let mut offset = 0.0;
    if let Some(zone) = parts.next() {
        let rest = zone.strip_prefix("GMT")?;
        if !rest.is_empty() {
            let sign = if rest.starts_with('-') { -1.0 } else { 1.0 };
            let digits = rest.get(1..)?;
            if digits.len() != 4 {
                return None;
            }
            let value: f64 = digits.parse().ok()?;
            offset = sign * ((value / 100.0).trunc() * 60.0 + value % 100.0);
        }
    }
    let days = make_day(year, month, day);
    let time = make_time(hours, minutes, seconds, 0.0);
    Some(make_date(days, time) - offset * 60_000.0)
}

fn eat(bytes: &[u8], pos: &mut usize, expected: u8) -> bool {
    if bytes.get(*pos) == Some(&expected) {
        *pos += 1;
        true
    } else {
        false
    }
}

/// Reads between `min` and `max` ASCII digits, advancing `pos`.
fn take_digits(bytes: &[u8], pos: &mut usize, min: usize, max: usize) -> Option<u64> {
    let start = *pos;
    let mut value: u64 = 0;
    while *pos - start < max {
        match bytes.get(*pos) {
            Some(digit @ b'0'..=b'9') => {
                value = value * 10 + u64::from(digit - b'0');
                *pos += 1;
            }
            _ => break,
        }
    }
    (*pos - start >= min).then_some(value)
}
