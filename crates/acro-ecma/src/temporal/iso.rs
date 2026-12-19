//! ISO 8601 calendar arithmetic: proleptic Gregorian dates as epoch days, the Temporal limits
//! on dates and date-times, and the iso8601 calendar's date addition and difference.
//!
//! Years are `i64` in intermediate results, which stay far inside its range: a valid duration
//! moves a date by fewer than 2^32 years or months and 2^37 days.

use super::{NS_PER_DAY, Unit};
use core::cmp::Ordering;

/// An ISO Date Record whose month and day are valid for its year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct IsoDate {
    pub(crate) year: i64,
    pub(crate) month: u8,
    pub(crate) day: u8,
}

/// A Time Record: a wall-clock time from 00:00 to 23:59:59.999999999.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Time {
    pub(crate) hour: u8,
    pub(crate) minute: u8,
    pub(crate) second: u8,
    pub(crate) millisecond: u16,
    pub(crate) microsecond: u16,
    pub(crate) nanosecond: u16,
}

impl Time {
    /// The nanoseconds since midnight.
    pub(crate) fn nanoseconds(self) -> i128 {
        ((i128::from(self.hour) * 60 + i128::from(self.minute)) * 60 + i128::from(self.second))
            * 1_000_000_000
            + i128::from(self.millisecond) * 1_000_000
            + i128::from(self.microsecond) * 1_000
            + i128::from(self.nanosecond)
    }

    /// The time `nanoseconds` after midnight, for `0 <= nanoseconds < NS_PER_DAY`.
    pub(crate) fn from_nanoseconds(nanoseconds: i128) -> Time {
        debug_assert!((0..NS_PER_DAY).contains(&nanoseconds));
        let seconds = nanoseconds / 1_000_000_000;
        let fraction = nanoseconds % 1_000_000_000;
        Time {
            hour: (seconds / 3600) as u8,
            minute: (seconds / 60 % 60) as u8,
            second: (seconds % 60) as u8,
            millisecond: (fraction / 1_000_000) as u16,
            microsecond: (fraction / 1_000 % 1_000) as u16,
            nanosecond: (fraction % 1_000) as u16,
        }
    }
}

/// An ISO Date-Time Record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct IsoDateTime {
    pub(crate) date: IsoDate,
    pub(crate) time: Time,
}

/// A Date Duration Record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DateDuration {
    pub(crate) years: i64,
    pub(crate) months: i64,
    pub(crate) weeks: i64,
    pub(crate) days: i64,
}

impl DateDuration {
    /// DateDurationSign.
    pub(crate) fn sign(&self) -> i64 {
        [self.years, self.months, self.weeks, self.days]
            .into_iter()
            .find(|&field| field != 0)
            .map_or(0, i64::signum)
    }
}

/// The number of days from 1970-01-01 to 2^53 seconds, past which no instant lies.
const MAX_EPOCH_DAYS: i64 = 100_000_000;

pub(crate) fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// ISODaysInMonth.
pub(crate) fn days_in_month(year: i64, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub(crate) fn days_in_year(year: i64) -> u16 {
    if is_leap_year(year) { 366 } else { 365 }
}

/// IsValidISODate on mathematical values.
pub(crate) fn is_valid_date(year: f64, month: f64, day: f64) -> bool {
    if !(1.0..=12.0).contains(&month) || day < 1.0 || year.abs() > 1e15 {
        return false;
    }
    day <= f64::from(days_in_month(year as i64, month as u8))
}

/// The days from 1970-01-01 to the given date; `month` is from 1 to 12, and `day` may lie
/// outside its month.
pub(crate) fn epoch_days(year: i64, month: u8, day: i64) -> i64 {
    // Count years from March, so the leap day ends a year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468 + day - 1
}

/// The date `days` after 1970-01-01.
pub(crate) fn date_from_epoch_days(days: i64) -> IsoDate {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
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
    IsoDate {
        year,
        month: month as u8,
        day: day as u8,
    }
}

impl IsoDate {
    /// ISODateToEpochDays.
    pub(crate) fn epoch_days(self) -> i64 {
        epoch_days(self.year, self.month, i64::from(self.day))
    }

    /// ISODateWithinLimits: whether noon of the date is within the date-time limits.
    pub(crate) fn within_limits(self) -> bool {
        (-MAX_EPOCH_DAYS - 1..=MAX_EPOCH_DAYS).contains(&self.epoch_days())
    }

    /// ISODayOfWeek: 1 for Monday to 7 for Sunday.
    pub(crate) fn day_of_week(self) -> u8 {
        // 1970-01-01 was a Thursday.
        ((self.epoch_days() + 3).rem_euclid(7) + 1) as u8
    }

    /// ISODayOfYear.
    pub(crate) fn day_of_year(self) -> u16 {
        (self.epoch_days() - epoch_days(self.year, 1, 1) + 1) as u16
    }

    /// ISOWeekOfYear: the ISO week number and the year it belongs to.
    pub(crate) fn week_of_year(self) -> (u8, i64) {
        let weeks_in_year = |year: i64| {
            let january_first = IsoDate {
                year,
                month: 1,
                day: 1,
            }
            .day_of_week();
            if january_first == 4 || (january_first == 3 && is_leap_year(year)) {
                53
            } else {
                52
            }
        };
        let week = (i64::from(self.day_of_year()) - i64::from(self.day_of_week()) + 10) / 7;
        if week < 1 {
            return (weeks_in_year(self.year - 1), self.year - 1);
        }
        if week > i64::from(weeks_in_year(self.year)) {
            return (1, self.year + 1);
        }
        (week as u8, self.year)
    }

    /// AddDaysToISODate.
    pub(crate) fn add_days(self, days: i64) -> IsoDate {
        date_from_epoch_days(self.epoch_days() + days)
    }
}

/// BalanceISOYearMonth.
pub(crate) fn balance_year_month(year: i64, month: i64) -> (i64, u8) {
    (
        year + (month - 1).div_euclid(12),
        ((month - 1).rem_euclid(12) + 1) as u8,
    )
}

/// RegulateISODate with "constrain": the month and day clamped into range.
pub(crate) fn constrain_date(year: i64, month: i64, day: i64) -> IsoDate {
    let month = month.clamp(1, 12) as u8;
    let day = day.clamp(1, i64::from(days_in_month(year, month))) as u8;
    IsoDate { year, month, day }
}

/// ISODateTimeWithinLimits.
pub(crate) fn date_time_within_limits(date_time: IsoDateTime) -> bool {
    let days = date_time.date.epoch_days();
    if days.abs() > MAX_EPOCH_DAYS + 1 {
        return false;
    }
    let limit = i128::from(MAX_EPOCH_DAYS + 1) * NS_PER_DAY;
    let nanoseconds = utc_epoch_nanoseconds(date_time);
    -limit < nanoseconds && nanoseconds < limit
}

/// GetUTCEpochNanoseconds.
pub(crate) fn utc_epoch_nanoseconds(date_time: IsoDateTime) -> i128 {
    i128::from(date_time.date.epoch_days()) * NS_PER_DAY + date_time.time.nanoseconds()
}

/// CompareISODate as an ordering.
pub(crate) fn compare_dates(one: IsoDate, two: IsoDate) -> Ordering {
    one.cmp(&two)
}

/// CalendarDateAdd for the iso8601 calendar, with the "reject" overflow when `reject` is true
/// and "constrain" otherwise.
pub(crate) fn add_date(
    date: IsoDate,
    duration: DateDuration,
    reject: bool,
) -> Result<IsoDate, AddError> {
    let (year, month) = balance_year_month(
        date.year + duration.years,
        i64::from(date.month) + duration.months,
    );
    if reject && date.day > days_in_month(year, month) {
        return Err(AddError::Invalid);
    }
    let intermediate = constrain_date(year, i64::from(month), i64::from(date.day));
    let days = duration.weeks * 7 + duration.days;
    let result = intermediate.add_days(days);
    if !result.within_limits() {
        return Err(AddError::OutOfRange);
    }
    Ok(result)
}

/// Why `add_date` failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AddError {
    /// "reject" met a day that does not exist in the intermediate month.
    Invalid,
    /// The result is outside the supported dates.
    OutOfRange,
}

/// Whether moving `base` by `years` and `months` (with its day unconstrained) passes `target`
/// in the direction `sign`: ISODateSurpasses on a lexicographic comparison.
fn surpasses(sign: i64, base: IsoDate, years: i64, months: i64, target: IsoDate) -> bool {
    let (year, month) = balance_year_month(base.year + years, i64::from(base.month) + months);
    let candidate = (year, i64::from(month), i64::from(base.day));
    let target = (target.year, i64::from(target.month), i64::from(target.day));
    match candidate.cmp(&target) {
        Ordering::Greater => sign > 0,
        Ordering::Less => sign < 0,
        Ordering::Equal => false,
    }
}

/// CalendarDateUntil for the iso8601 calendar, with `largest` a date unit.
pub(crate) fn date_until(one: IsoDate, two: IsoDate, largest: Unit) -> DateDuration {
    let sign = match two.cmp(&one) {
        Ordering::Equal => return DateDuration::default(),
        Ordering::Greater => 1,
        Ordering::Less => -1,
    };
    let mut years = 0;
    let mut months = 0;
    if matches!(largest, Unit::Year | Unit::Month) {
        // The largest whole number of years that does not pass `two`: the year difference,
        // or one less when the day of the year passes it.
        let candidate = two.year - one.year;
        years = if surpasses(sign, one, candidate, 0, two) {
            candidate - sign
        } else {
            candidate
        };
        if years * sign < 0 {
            years = 0;
        }
        let (year, month) = balance_year_month(one.year + years, i64::from(one.month));
        let candidate = (two.year - year) * 12 + i64::from(two.month) - i64::from(month);
        months = if surpasses(sign, one, years, candidate, two) {
            candidate - sign
        } else {
            candidate
        };
        if months * sign < 0 {
            months = 0;
        }
        if largest == Unit::Month {
            months += years * 12;
            years = 0;
        }
    }
    let (year, month) = balance_year_month(one.year + years, i64::from(one.month) + months);
    let constrained = constrain_date(year, i64::from(month), i64::from(one.day));
    let mut days = two.epoch_days() - constrained.epoch_days();
    let mut weeks = 0;
    if largest == Unit::Week {
        weeks = days / 7;
        days %= 7;
    }
    DateDuration {
        years,
        months,
        weeks,
        days,
    }
}

/// PadISOYear: four digits from 0 to 9999, otherwise a sign and six digits.
pub(crate) fn pad_year(year: i64) -> String {
    if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else if year < 0 {
        format!("-{:06}", -year)
    } else {
        format!("+{year:06}")
    }
}

/// TemporalDateToString without its calendar annotation.
pub(crate) fn format_date(date: IsoDate) -> String {
    format!("{}-{:02}-{:02}", pad_year(date.year), date.month, date.day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i64, month: u8, day: u8) -> IsoDate {
        IsoDate { year, month, day }
    }

    #[test]
    fn epoch_days_round_trip() {
        for days in (-100_000_001..=100_000_000).step_by(9_973) {
            let date = date_from_epoch_days(days);
            assert_eq!(date.epoch_days(), days);
        }
        assert_eq!(date(1970, 1, 1).epoch_days(), 0);
        assert_eq!(date(2000, 3, 1).epoch_days(), 11_017);
        assert_eq!(date(-271_821, 4, 19).epoch_days(), -100_000_001);
        assert_eq!(date(275_760, 9, 13).epoch_days(), 100_000_000);
    }

    #[test]
    fn weeks_follow_iso_8601() {
        assert_eq!(date(2021, 1, 3).week_of_year(), (53, 2020));
        assert_eq!(date(2021, 1, 4).week_of_year(), (1, 2021));
        assert_eq!(date(2019, 12, 30).week_of_year(), (1, 2020));
        assert_eq!(date(2024, 12, 30).day_of_week(), 1);
    }

    #[test]
    fn until_counts_whole_months_without_passing_the_target() {
        let until = |a, b, unit| date_until(a, b, unit);
        assert_eq!(
            until(date(2020, 1, 31), date(2020, 2, 29), Unit::Month),
            DateDuration {
                months: 0,
                days: 29,
                ..Default::default()
            }
        );
        assert_eq!(
            until(date(2019, 1, 31), date(2020, 3, 1), Unit::Year),
            DateDuration {
                years: 1,
                months: 1,
                days: 1,
                ..Default::default()
            }
        );
        assert_eq!(
            until(date(2020, 3, 1), date(2019, 1, 31), Unit::Year),
            DateDuration {
                years: -1,
                months: -1,
                days: -1,
                ..Default::default()
            }
        );
        assert_eq!(
            until(date(2020, 1, 1), date(2020, 1, 20), Unit::Week),
            DateDuration {
                weeks: 2,
                days: 5,
                ..Default::default()
            }
        );
    }
}
