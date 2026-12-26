//! The arithmetic of the calendars other than iso8601: where each calendar year starts, how
//! long its months are, and the date addition and difference that follow from that.
//!
//! Most calendars here are defined by a rule. The Chinese, Korean and Umm al-Qura ones follow
//! the observed moon and are tabulated for the years in which that is well known; outside them
//! they fall back to a rule for the mean moon, or to the tabular Islamic calendar.
//!
//! A calendar describes itself with one [`Year`] record per year; everything else is derived
//! from those. Years are
//! arithmetic years (ECMA-402 Temporal annex, "calendar date records"): they count on through
//! zero, and eras are a naming of them.
//!
//! Epoch days count from 1970-01-01.

use super::Unit;
use super::calendar::Calendar;
use super::iso::{self, AddError, DateDuration, IsoDate};
use super::lunar_calendar_data::{CHINESE, DANGI, LUNISOLAR_FIRST, UMALQURA, UMALQURA_FIRST};
use core::cmp::Ordering;

/// A month code: its number, and whether it names a leap month.
pub(crate) type MonthCode = (u8, bool);

/// A date in a calendar: the arithmetic year, the ordinal month and the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CalendarDate {
    pub(crate) year: i64,
    pub(crate) month: u8,
    pub(crate) day: u8,
}

/// The shape of one calendar year.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Year {
    /// The epoch day of its first day.
    start: i64,
    /// The length of each month; only the first `months` count.
    lengths: [u8; 13],
    pub(crate) months: u8,
    /// The ordinal of the leap month, or 0 when there is none.
    leap_month: u8,
    /// Whether the year has a leap month, or a leap day in calendars without leap months.
    pub(crate) is_leap: bool,
}

impl Year {
    pub(crate) fn days_in_month(&self, month: u8) -> u8 {
        self.lengths[usize::from(month) - 1]
    }

    pub(crate) fn days(&self) -> u16 {
        self.lengths[..usize::from(self.months)]
            .iter()
            .map(|&length| u16::from(length))
            .sum()
    }

    fn epoch_days(&self, month: u8, day: u8) -> i64 {
        let before: i64 = self.lengths[..usize::from(month) - 1]
            .iter()
            .map(|&length| i64::from(length))
            .sum();
        self.start + before + i64::from(day) - 1
    }

    pub(crate) fn month_code(&self, month: u8) -> MonthCode {
        if self.leap_month == 0 || month < self.leap_month {
            (month, false)
        } else {
            (month - 1, month == self.leap_month)
        }
    }

    /// The ordinal of the month `code` names, or `None` when this year lacks it.
    pub(crate) fn month_of_code(&self, code: MonthCode) -> Option<u8> {
        (1..=self.months).find(|&month| self.month_code(month) == code)
    }
}

/// Days from 0001-01-01 (day 1 in the usual "fixed date" count) to 1970-01-01.
const FIXED_TO_EPOCH: i64 = 719_163;

const TWELVE_OF_30: [u8; 13] = [30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 0];

/// The days before the Hebrew year `year` counted from the calendar's epoch, by the molad and
/// the first two postponements.
fn hebrew_elapsed_days(year: i64) -> i64 {
    let months = (235 * year - 234).div_euclid(19);
    let parts = 12_084 + 13_753 * months;
    let days = 29 * months + parts.div_euclid(25_920);
    if (3 * (days + 1)).rem_euclid(7) < 3 {
        days + 1
    } else {
        days
    }
}

/// The epoch day of the first of Tishri. The last two postponements are the ones that keep
/// every year's length legal.
fn hebrew_new_year(year: i64) -> i64 {
    let previous = hebrew_elapsed_days(year - 1);
    let this = hebrew_elapsed_days(year);
    let next = hebrew_elapsed_days(year + 1);
    let correction = if next - this == 356 {
        2
    } else if this - previous == 382 {
        1
    } else {
        0
    };
    this + correction - 1_373_427 - FIXED_TO_EPOCH
}

fn hebrew_is_leap(year: i64) -> bool {
    (7 * year + 1).rem_euclid(19) < 7
}

/// The epoch day of 1 Farvardin by the 33-year cycle, which agrees with the Iranian calendar
/// authority's published years (1206 to 1498).
fn persian_new_year(year: i64) -> i64 {
    226_895 - FIXED_TO_EPOCH + 365 * (year - 1) + (8 * year + 21).div_euclid(33)
}

/// The epoch day of 1 Muharram in the 30-year tabular cycle whose leap years are 2, 5, 7, 10,
/// 13, 16, 18, 21, 24, 26 and 29. `epoch` is the fixed date of 1 Muharram 1.
fn tabular_islamic_new_year(year: i64, epoch: i64) -> i64 {
    epoch - FIXED_TO_EPOCH + 354 * (year - 1) + (11 * year + 3).div_euclid(30)
}

/// The epoch day of the first day of a year of the Coptic family.
fn coptic_new_year(year: i64, epoch: i64) -> i64 {
    epoch - FIXED_TO_EPOCH + 365 * (year - 1) + year.div_euclid(4)
}

/// The packed Umm al-Qura year `year`, when it is tabulated.
fn umalqura_entry(year: i64) -> Option<u16> {
    let index = usize::try_from(year - UMALQURA_FIRST).ok()?;
    UMALQURA.get(index).copied()
}

/// The epoch day of 1 Muharram: from the table, or as in the civil calendar outside it.
fn umalqura_new_year(year: i64) -> i64 {
    let shift = umalqura_entry(year).map_or(0, |entry| i64::from(entry >> 12) - 8);
    tabular_islamic_new_year(year, ISLAMIC_CIVIL_EPOCH) + shift
}

/// The packed year of a lunisolar calendar, when it is tabulated.
fn lunisolar_entry(calendar: Calendar, year: i64) -> Option<u32> {
    let table = if calendar == Calendar::Dangi {
        &DANGI
    } else {
        &CHINESE
    };
    let index = usize::try_from(year - LUNISOLAR_FIRST).ok()?;
    table.get(index).copied()
}

/// The mean lunisolar year, in millionths of a day since the epoch in Beijing: a new moon, the
/// sun reaching longitude 330 degrees in 2000 (which marks month 1), and the mean lengths of a
/// month and a year.
const NEW_MOON: i64 = 10_962_920_000;
const FIRST_TERM_OF_2000: i64 = 11_006_690_000;
const MONTH: i64 = 29_530_589;
const TROPICAL_YEAR: i64 = 365_242_190;
const DAY: i64 = 1_000_000;

/// When the sun marks month 1 of the mean year `year`.
fn first_term(year: i64) -> i64 {
    FIRST_TERM_OF_2000 + (year - 2000) * TROPICAL_YEAR
}

/// The number of the mean month that month 1 of `year` is.
fn mean_lunation(year: i64) -> i64 {
    (first_term(year) - NEW_MOON).div_euclid(MONTH)
}

/// The epoch day of the first day of a lunisolar year.
fn lunisolar_new_year(calendar: Calendar, year: i64) -> i64 {
    if let Some(entry) = lunisolar_entry(calendar, year) {
        return iso::epoch_days(year, 1, 1) + i64::from(entry >> 17);
    }
    if let Some(entry) = lunisolar_entry(calendar, year - 1) {
        // The year after the table starts where the last tabulated one ends.
        let months = if (entry >> 13) & 15 == 0 { 12 } else { 13 };
        let long = i64::from((entry & 0x1FFF).count_ones());
        return lunisolar_new_year(calendar, year - 1) + 29 * months + long;
    }
    (NEW_MOON + mean_lunation(year) * MONTH).div_euclid(DAY)
}

/// The number of the mean month nearest to the first month of a lunisolar year.
fn lunisolar_lunation(calendar: Calendar, year: i64) -> i64 {
    let noon = lunisolar_new_year(calendar, year) * DAY + DAY / 2;
    (noon - NEW_MOON + MONTH / 2).div_euclid(MONTH)
}

/// The record of a lunisolar year that is not tabulated: its months are as even as they can be,
/// and the leap month is the first one without a major solar term.
fn mean_lunisolar_year(calendar: Calendar, year: i64) -> Year {
    let start = lunisolar_new_year(calendar, year);
    let days = lunisolar_new_year(calendar, year + 1) - start;
    let first = lunisolar_lunation(calendar, year);
    let months = lunisolar_lunation(calendar, year + 1) - first;
    let long = days - 29 * months;
    let mut lengths = [0; 13];
    for month in 1..=months {
        let extra = month * long / months - (month - 1) * long / months;
        lengths[month as usize - 1] = 29 + extra as u8;
    }
    let mut leap_month = 0;
    if months == 13 {
        let without_term = |&month: &i64| {
            let end = NEW_MOON + (first + month) * MONTH;
            end <= first_term(year) + (month - 1) * TROPICAL_YEAR / 12
        };
        leap_month = (2..13).find(without_term).unwrap_or(13) as u8;
    }
    Year {
        start,
        lengths,
        months: months as u8,
        leap_month,
        is_leap: leap_month != 0,
    }
}

/// The record of a year of the Chinese or Korean calendar.
fn lunisolar_year(calendar: Calendar, year: i64) -> Year {
    let Some(entry) = lunisolar_entry(calendar, year) else {
        return mean_lunisolar_year(calendar, year);
    };
    let leap_month = (entry >> 13 & 15) as u8;
    let months = if leap_month == 0 { 12 } else { 13 };
    let mut lengths = [0; 13];
    for (index, length) in lengths[..usize::from(months)].iter_mut().enumerate() {
        *length = 29 + (entry >> index & 1) as u8;
    }
    Year {
        start: lunisolar_new_year(calendar, year),
        lengths,
        months,
        leap_month,
        is_leap: leap_month != 0,
    }
}

/// How far the years of a calendar with Gregorian months are ahead of ISO years, or `None` for
/// other calendars.
fn gregorian_offset(calendar: Calendar) -> Option<i64> {
    match calendar {
        Calendar::Iso8601 | Calendar::Gregory | Calendar::Japanese => Some(0),
        Calendar::Buddhist => Some(543),
        Calendar::Roc => Some(-1911),
        _ => None,
    }
}

const COPTIC_EPOCH: i64 = 103_605;
const ETHIOPIC_EPOCH: i64 = 2_796;
/// How far Amete Alem years are ahead of Amete Mihret years.
const AMETE_ALEM: i64 = 5_500;
const ISLAMIC_CIVIL_EPOCH: i64 = 227_015;
const ISLAMIC_TBLA_EPOCH: i64 = 227_014;

fn new_year(calendar: Calendar, year: i64) -> i64 {
    if let Some(offset) = gregorian_offset(calendar) {
        return iso::epoch_days(year - offset, 1, 1);
    }
    match calendar {
        Calendar::Coptic => coptic_new_year(year, COPTIC_EPOCH),
        Calendar::Ethioaa => coptic_new_year(year - AMETE_ALEM, ETHIOPIC_EPOCH),
        Calendar::Ethiopic => coptic_new_year(year, ETHIOPIC_EPOCH),
        Calendar::Hebrew => hebrew_new_year(year),
        Calendar::Indian => {
            let gregorian = year + 78;
            iso::epoch_days(gregorian, 3, 22) - i64::from(iso::is_leap_year(gregorian))
        }
        Calendar::IslamicCivil => tabular_islamic_new_year(year, ISLAMIC_CIVIL_EPOCH),
        Calendar::IslamicTbla => tabular_islamic_new_year(year, ISLAMIC_TBLA_EPOCH),
        Calendar::IslamicUmalqura => umalqura_new_year(year),
        Calendar::Chinese | Calendar::Dangi => lunisolar_new_year(calendar, year),
        _ => persian_new_year(year),
    }
}

fn is_lunisolar(calendar: Calendar) -> bool {
    matches!(calendar, Calendar::Chinese | Calendar::Dangi)
}

/// The record of `year`.
pub(crate) fn year(calendar: Calendar, year: i64) -> Year {
    if is_lunisolar(calendar) {
        return lunisolar_year(calendar, year);
    }
    let start = new_year(calendar, year);
    let mut lengths = TWELVE_OF_30;
    let mut months = 12;
    let mut leap_month = 0;
    if let Some(offset) = gregorian_offset(calendar) {
        for month in 1..=12 {
            lengths[usize::from(month) - 1] = iso::days_in_month(year - offset, month);
        }
        return Year {
            start,
            lengths,
            months,
            leap_month,
            is_leap: lengths[1] == 29,
        };
    }
    let days = new_year(calendar, year + 1) - start;
    let mut is_leap = days == 366;
    match calendar {
        Calendar::Coptic | Calendar::Ethioaa | Calendar::Ethiopic => {
            months = 13;
            lengths[12] = (days - 360) as u8;
        }
        Calendar::Hebrew => {
            let heshvan = if days % 10 == 5 { 30 } else { 29 };
            let kislev = if days % 10 == 3 { 29 } else { 30 };
            is_leap = hebrew_is_leap(year);
            lengths = if is_leap {
                months = 13;
                leap_month = 6;
                [30, heshvan, kislev, 29, 30, 30, 29, 30, 29, 30, 29, 30, 29]
            } else {
                [30, heshvan, kislev, 29, 30, 29, 30, 29, 30, 29, 30, 29, 0]
            };
        }
        Calendar::Indian => {
            lengths[0] = (days - 335) as u8;
            lengths[1..6].fill(31);
        }
        Calendar::IslamicCivil | Calendar::IslamicTbla | Calendar::IslamicUmalqura => {
            is_leap = days == 355;
            if calendar == Calendar::IslamicUmalqura {
                if let Some(entry) = umalqura_entry(year) {
                    for (index, length) in lengths[..12].iter_mut().enumerate() {
                        *length = 29 + (entry >> index & 1) as u8;
                    }
                    return Year {
                        start,
                        lengths,
                        months,
                        leap_month,
                        is_leap,
                    };
                }
            }
            for month in [2, 4, 6, 8, 10] {
                lengths[month - 1] = 29;
            }
            lengths[11] = (days - 325) as u8;
        }
        _ => {
            lengths[..6].fill(31);
            lengths[11] = (days - 336) as u8;
        }
    }
    Year {
        start,
        lengths,
        months,
        leap_month,
        is_leap,
    }
}

/// The months of all years before `year`, counted from a fixed point of the calendar.
fn months_before(calendar: Calendar, year: i64) -> i64 {
    match calendar {
        Calendar::Coptic | Calendar::Ethioaa | Calendar::Ethiopic => 13 * year,
        Calendar::Hebrew => (235 * year - 234).div_euclid(19),
        Calendar::Chinese | Calendar::Dangi => lunisolar_lunation(calendar, year),
        _ => 12 * year,
    }
}

/// The year and ordinal month `month` months after the start of `year`'s month 0; `month` may
/// lie outside the year.
fn balance_month(calendar: Calendar, year: i64, month: i64) -> (i64, u8) {
    let index = months_before(calendar, year) + month - 1;
    let mut year = match calendar {
        Calendar::Coptic | Calendar::Ethioaa | Calendar::Ethiopic => index.div_euclid(13),
        Calendar::Hebrew => (19 * index).div_euclid(235),
        Calendar::Chinese | Calendar::Dangi => 2000 + index * MONTH / TROPICAL_YEAR,
        _ => index.div_euclid(12),
    };
    while months_before(calendar, year) > index {
        year -= 1;
    }
    while months_before(calendar, year + 1) <= index {
        year += 1;
    }
    (year, (index - months_before(calendar, year) + 1) as u8)
}

/// The calendar date of an ISO date, with its year's record.
pub(crate) fn from_iso(calendar: Calendar, date: IsoDate) -> (CalendarDate, Year) {
    let days = date.epoch_days();
    // The mean year is within a day or two of the true one, so the estimate is off by at most
    // a year or so.
    let lunar = matches!(
        calendar,
        Calendar::IslamicCivil | Calendar::IslamicTbla | Calendar::IslamicUmalqura
    );
    let per_year = if lunar { 354_366_667 } else { 365_242_500 };
    let start = new_year(calendar, 1);
    let elapsed = i128::from(days - start) * 1_000_000;
    let mut number = 1 + elapsed.div_euclid(per_year) as i64;
    while new_year(calendar, number) > days {
        number -= 1;
    }
    while new_year(calendar, number + 1) <= days {
        number += 1;
    }
    let record = year(calendar, number);
    let mut rest = days - record.start;
    let mut month = 1;
    while month < record.months && rest >= i64::from(record.days_in_month(month)) {
        rest -= i64::from(record.days_in_month(month));
        month += 1;
    }
    let date = CalendarDate {
        year: number,
        month,
        day: rest as u8 + 1,
    };
    (date, record)
}

/// The ISO date of a calendar date whose month exists; `day` is at least 1.
pub(crate) fn to_iso(record: &Year, month: u8, day: u8) -> IsoDate {
    iso::date_from_epoch_days(record.epoch_days(month, day))
}

/// ConstrainMonthCode: the ordinal month of `code` in `record`'s year, or of the month that
/// stands for it when the year lacks it. `None` with `reject` when it is missing.
pub(crate) fn constrain_month_code(
    calendar: Calendar,
    record: &Year,
    code: MonthCode,
    reject: bool,
) -> Option<u8> {
    if let Some(month) = record.month_of_code(code) {
        return Some(month);
    }
    if reject || !code.1 {
        return None;
    }
    // A leap month is an extra copy of the month before it, except that Adar, the month after
    // Adar I, is the one celebrated in a common year.
    let number = code.0 + u8::from(calendar == Calendar::Hebrew);
    record.month_of_code((number, false))
}

/// Whether some year of the calendar has the month `code`.
pub(crate) fn has_month_code(calendar: Calendar, (number, leap): MonthCode) -> bool {
    match calendar {
        Calendar::Coptic | Calendar::Ethioaa | Calendar::Ethiopic => {
            !leap && (1..=13).contains(&number)
        }
        Calendar::Hebrew if leap => number == 5,
        Calendar::Chinese | Calendar::Dangi => (1..=12).contains(&number),
        _ => !leap && (1..=12).contains(&number),
    }
}

/// NonISODateAdd.
pub(crate) fn add_date(
    calendar: Calendar,
    date: IsoDate,
    duration: DateDuration,
    reject: bool,
) -> Result<IsoDate, AddError> {
    let (from, record) = from_iso(calendar, date);
    let mut month = from.month;
    if duration.years != 0 {
        let target = year(calendar, from.year + duration.years);
        month = constrain_month_code(calendar, &target, record.month_code(from.month), reject)
            .ok_or(AddError::Invalid)?;
    }
    let (to_year, month) = balance_month(
        calendar,
        from.year + duration.years,
        i64::from(month) + duration.months,
    );
    let target = year(calendar, to_year);
    let last = target.days_in_month(month);
    if reject && from.day > last {
        return Err(AddError::Invalid);
    }
    let days = target.epoch_days(month, from.day.min(last)) + duration.weeks * 7 + duration.days;
    let result = iso::date_from_epoch_days(days);
    if !result.within_limits() {
        return Err(AddError::OutOfRange);
    }
    Ok(result)
}

fn surpasses(sign: i64, ordering: Ordering) -> bool {
    ordering as i64 == sign
}

/// NonISODateUntil, with `largest` a date unit.
pub(crate) fn date_until(
    calendar: Calendar,
    one: IsoDate,
    two: IsoDate,
    largest: Unit,
) -> DateDuration {
    if !matches!(largest, Unit::Year | Unit::Month) {
        return iso::date_until(one, two, largest);
    }
    let sign = match two.cmp(&one) {
        Ordering::Equal => return DateDuration::default(),
        Ordering::Greater => 1,
        Ordering::Less => -1,
    };
    let (from, from_year) = from_iso(calendar, one);
    let (to, to_year) = from_iso(calendar, two);
    let mut years = 0;
    let mut month = from.month;
    if largest == Unit::Year {
        // A whole number of years keeps the month code, so codes decide whether it passes.
        years = to.year - from.year;
        let from_key = (from_year.month_code(from.month), from.day);
        let to_key = (to_year.month_code(to.month), to.day);
        if years != 0 && surpasses(sign, from_key.cmp(&to_key)) {
            years -= sign;
        }
        // The month that stands for a missing leap month can pass it as well.
        let code = from_year.month_code(from.month);
        let month_after = |years: i64| {
            let reached = year(calendar, from.year + years);
            constrain_month_code(calendar, &reached, code, false).unwrap_or(reached.months)
        };
        if years != 0 {
            month = month_after(years);
            let reached = (from.year + years, month, from.day);
            if surpasses(sign, reached.cmp(&(to.year, to.month, to.day))) {
                years -= sign;
                month = if years == 0 {
                    from.month
                } else {
                    month_after(years)
                };
            }
        }
    }
    let base_year = from.year + years;
    let mut months = months_before(calendar, to.year) + i64::from(to.month)
        - months_before(calendar, base_year)
        - i64::from(month);
    if months != 0 && surpasses(sign, from.day.cmp(&to.day)) {
        months -= sign;
    }
    let (reached, month) = balance_month(calendar, base_year, i64::from(month) + months);
    let reached = year(calendar, reached);
    let day = from.day.min(reached.days_in_month(month));
    DateDuration {
        years,
        months,
        weeks: 0,
        days: two.epoch_days() - reached.epoch_days(month, day),
    }
}

/// CalendarMonthDayToISOReferenceDate: the latest ISO date up to the end of 1972 on the given
/// month and day, or the first one after it. Without `reject`, the day is lowered to the latest
/// one the month ever has; a leap month too rare to have had the day gives way to the month it
/// repeats.
pub(crate) fn reference_date(
    calendar: Calendar,
    code: MonthCode,
    day: u8,
    reject: bool,
) -> Option<IsoDate> {
    if reject {
        return reference_date_of(calendar, code, day);
    }
    if is_lunisolar(calendar) {
        let day = day.min(30);
        return reference_date_of(calendar, code, day)
            .or_else(|| reference_date_of(calendar, (code.0, false), day));
    }
    (1..=day)
        .rev()
        .find_map(|day| reference_date_of(calendar, code, day))
}

fn reference_date_of(calendar: Calendar, code: MonthCode, day: u8) -> Option<IsoDate> {
    let limit = IsoDate {
        year: 1972,
        month: 12,
        day: 31,
    };
    let latest = from_iso(calendar, limit).0.year;
    let date_in = |number: i64| {
        let record = year(calendar, number);
        let month = record.month_of_code(code)?;
        (day <= record.days_in_month(month)).then(|| to_iso(&record, month, day))
    };
    // Enough years to meet every month and length: the longest cycle is 33 years. The lunisolar
    // calendars have none, and are searched where their months are known.
    let years = if is_lunisolar(calendar) { 72 } else { 40 };
    let before = (latest - years..=latest)
        .rev()
        .find_map(|number| date_in(number).filter(|&date| date <= limit));
    if before.is_some() || !is_lunisolar(calendar) {
        return before;
    }
    (latest..=2050).find_map(date_in)
}

// ----------------------------------------------------------------------------------- eras

/// The Japanese eras that start within a year, latest first: name, first day and the
/// arithmetic year before era year 1. Meiji is used from 1873, when Japan adopted the
/// Gregorian calendar.
const JAPANESE_ERAS: [(&str, (i64, u8, u8), i64); 5] = [
    ("reiwa", (2019, 5, 1), 2018),
    ("heisei", (1989, 1, 8), 1988),
    ("showa", (1926, 12, 25), 1925),
    ("taisho", (1912, 7, 30), 1911),
    ("meiji", (1873, 1, 1), 1867),
];

/// The eras of a calendar that count forward from year 1 and backward before it.
fn paired_eras(calendar: Calendar) -> Option<(&'static str, &'static str)> {
    match calendar {
        Calendar::Gregory | Calendar::Japanese => Some(("ce", "bce")),
        Calendar::IslamicCivil | Calendar::IslamicTbla | Calendar::IslamicUmalqura => {
            Some(("ah", "bh"))
        }
        Calendar::Roc => Some(("roc", "broc")),
        _ => None,
    }
}

/// The only era of a calendar that has one.
fn single_era(calendar: Calendar) -> &'static str {
    match calendar {
        Calendar::Buddhist => "be",
        Calendar::Ethioaa => "aa",
        Calendar::Indian => "shaka",
        Calendar::Persian => "ap",
        _ => "am",
    }
}

/// The era and era year of a date in a calendar that has eras, whose arithmetic year is `year`.
pub(crate) fn era_of(calendar: Calendar, date: IsoDate, year: i64) -> (&'static str, i64) {
    if calendar == Calendar::Japanese {
        let key = (date.year, date.month, date.day);
        if let Some(&(name, _, before)) = JAPANESE_ERAS.iter().find(|era| key >= era.1) {
            return (name, year - before);
        }
    }
    if let Some((forward, backward)) = paired_eras(calendar) {
        return if year > 0 {
            (forward, year)
        } else {
            (backward, 1 - year)
        };
    }
    if calendar == Calendar::Ethiopic && year <= 0 {
        return ("aa", year + AMETE_ALEM);
    }
    (single_era(calendar), year)
}

/// CanonicalizeEraInCalendar and CalendarDateArithmeticYear: the arithmetic year of a year of
/// the era `era`, or `None` when the calendar has no such era. The era year may lie outside
/// the era.
pub(crate) fn year_of_era(calendar: Calendar, era: &str, era_year: f64) -> Option<f64> {
    if calendar == Calendar::Japanese {
        if let Some(&(_, _, before)) = JAPANESE_ERAS.iter().find(|&&(name, ..)| name == era) {
            return Some(era_year + before as f64);
        }
    }
    if let Some((forward, backward)) = paired_eras(calendar) {
        let era = match (forward, era) {
            ("ce", "ad") => "ce",
            ("ce", "bc") => "bce",
            (_, era) => era,
        };
        return if era == forward {
            Some(era_year)
        } else {
            (era == backward).then_some(1.0 - era_year)
        };
    }
    if calendar == Calendar::Ethiopic && era == "aa" {
        return Some(era_year - AMETE_ALEM as f64);
    }
    (era == single_era(calendar)).then_some(era_year)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALENDARS: [Calendar; 15] = [
        Calendar::Buddhist,
        Calendar::Coptic,
        Calendar::Ethioaa,
        Calendar::Ethiopic,
        Calendar::Gregory,
        Calendar::Hebrew,
        Calendar::Indian,
        Calendar::IslamicCivil,
        Calendar::IslamicTbla,
        Calendar::Japanese,
        Calendar::Persian,
        Calendar::Roc,
        Calendar::Chinese,
        Calendar::Dangi,
        Calendar::IslamicUmalqura,
    ];

    fn iso(year: i64, month: u8, day: u8) -> IsoDate {
        IsoDate { year, month, day }
    }

    /// The year, month and day of an ISO date in `calendar`.
    fn parts(calendar: Calendar, date: IsoDate) -> (i64, u8, u8) {
        let (date, _) = from_iso(calendar, date);
        (date.year, date.month, date.day)
    }

    #[test]
    fn every_date_round_trips() {
        for calendar in CALENDARS {
            for days in (-100_000_001..=100_000_000).step_by(99_971) {
                let date = iso::date_from_epoch_days(days);
                let (there, record) = from_iso(calendar, date);
                assert_eq!(
                    to_iso(&record, there.month, there.day),
                    date,
                    "{calendar:?}"
                );
            }
        }
    }

    #[test]
    fn years_follow_each_other_without_gaps() {
        for calendar in CALENDARS {
            for number in -400..6_000 {
                let record = year(calendar, number);
                let next = new_year(calendar, number + 1);
                assert_eq!(
                    record.start + i64::from(record.days()),
                    next,
                    "{calendar:?}"
                );
                let months = months_before(calendar, number + 1) - months_before(calendar, number);
                assert_eq!(i64::from(record.months), months, "{calendar:?} {number}");
                let lengths = &record.lengths[..usize::from(record.months)];
                assert!(
                    lengths[..11]
                        .iter()
                        .all(|length| (28..=31).contains(length)),
                    "{calendar:?} {number}"
                );
            }
        }
    }

    #[test]
    fn known_dates() {
        let date = iso(2024, 3, 20);
        assert_eq!(parts(Calendar::Persian, date), (1403, 1, 1));
        assert_eq!(parts(Calendar::Hebrew, iso(2024, 10, 3)), (5785, 1, 1));
        assert_eq!(parts(Calendar::Coptic, iso(2023, 9, 12)), (1740, 1, 1));
        assert_eq!(parts(Calendar::Ethiopic, iso(2023, 9, 12)), (2016, 1, 1));
        assert_eq!(parts(Calendar::Indian, iso(2024, 3, 21)), (1946, 1, 1));
        assert_eq!(parts(Calendar::IslamicCivil, iso(622, 7, 19)), (1, 1, 1));
        assert_eq!(parts(Calendar::IslamicTbla, iso(622, 7, 18)), (1, 1, 1));
        // The first of leap month 2, the first of leap month 5, and the last day of a year.
        assert_eq!(parts(Calendar::Chinese, iso(2023, 3, 22)), (2023, 3, 1));
        assert_eq!(parts(Calendar::Dangi, iso(2017, 6, 24)), (2017, 6, 1));
        assert_eq!(parts(Calendar::Chinese, iso(2101, 1, 28)), (2100, 12, 29));
        assert_eq!(
            parts(Calendar::IslamicUmalqura, iso(2023, 4, 1)),
            (1444, 9, 10)
        );
    }

    #[test]
    fn a_year_from_adar_one_lands_in_adar() {
        // 1 Adar I 5784.
        let one = iso(2024, 2, 10);
        let duration = DateDuration {
            years: 1,
            ..DateDuration::default()
        };
        let added = add_date(Calendar::Hebrew, one, duration, false);
        assert_eq!(added, Ok(iso(2025, 3, 1)));
        assert_eq!(
            add_date(Calendar::Hebrew, one, duration, true),
            Err(AddError::Invalid)
        );
        assert_eq!(
            date_until(Calendar::Hebrew, one, iso(2025, 3, 1), Unit::Year),
            duration
        );
    }
}
