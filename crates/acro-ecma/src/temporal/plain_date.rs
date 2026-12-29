//! Temporal.PlainDate: a calendar date without a time or time zone. Its slots are the ISO
//! year, month and day, and the calendar.

use super::calendar::{self, Calendar, FieldSet};
use super::calendar_math;
use super::duration::{self, Duration};
use super::iso::{self, DateDuration, IsoDate, IsoDateTime, Time};
use super::parse::{self, Offset};
use super::relative::{self, InternalDuration};
use super::{
    Op, PLAIN_DATE, RoundingMode, Unit, UnitGroup, UnitOption, alloc, incompatible, options_object,
    overflow_option, rounding_increment_option, rounding_mode_option, show_calendar_option, slots,
    string_value, to_integer_with_truncation, unit_option, validate_increment, validate_unit,
};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};
use core::cmp::Ordering;

/// A Temporal.PlainDate's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlainDate {
    pub(crate) date: IsoDate,
    pub(crate) calendar: Calendar,
}

/// CreateTemporalDate with the realm's prototype; a RangeError outside the limits.
pub(crate) fn create(vm: &mut Vm, date: IsoDate, calendar: Calendar) -> VmResult<Value> {
    if !date.within_limits() {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    alloc(
        vm,
        PLAIN_DATE,
        &[
            date.year as f64,
            f64::from(date.month),
            f64::from(date.day),
            calendar.slot(),
        ],
    )
}

/// The slots of a Temporal.PlainDate, or `None` for any other value.
pub(crate) fn read(vm: &Vm, value: Value) -> VmResult<Option<PlainDate>> {
    Ok(slots::<4>(vm, value, PLAIN_DATE)?.map(|slots| PlainDate {
        date: IsoDate {
            year: slots[0] as i64,
            month: slots[1] as u8,
            day: slots[2] as u8,
        },
        calendar: Calendar::from_slot(slots[3]),
    }))
}

fn this_date(vm: &mut Vm, this: Value, method: &str) -> VmResult<PlainDate> {
    match read(vm, this)? {
        Some(date) => Ok(date),
        None => Err(incompatible(vm, "PlainDate", method)),
    }
}

/// ToTemporalDate: a PlainDate from a Temporal object, a property bag or a string, reading
/// `options` (its overflow) where the algorithm does.
pub(crate) fn to_date(vm: &mut Vm, item: Value, options: Value) -> VmResult<PlainDate> {
    if item.as_object().is_some() {
        if let Some(date) = read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(date);
        }
        if let Some(date_time) = super::plain_date_time::read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(PlainDate {
                date: date_time.date_time.date,
                calendar: date_time.calendar,
            });
        }
        if let Some(zoned) = super::zoned_date_time::read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(PlainDate {
                date: zoned.wall().date,
                calendar: zoned.calendar,
            });
        }
        let calendar = calendar::calendar_with_iso_default(vm, item)?;
        let fields = calendar::prepare_fields(vm, calendar, item, FieldSet::DATE, false)?;
        let options = options_object(vm, options)?;
        let reject = overflow_option(vm, options)?;
        let date = calendar::date_from_fields(vm, calendar, &fields, reject)?;
        return Ok(PlainDate { date, calendar });
    }
    if item.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal.PlainDate, date string or property bag is required",
        ));
    }
    let text = vm.coerce_js_string(item)?.to_rust_string();
    let parsed = match parse::parse_date_time(&text) {
        Some(parsed) if parsed.offset != Some(Offset::Z) => parsed,
        _ => {
            let message = format!("{text:?} is not a valid date string");
            return Err(vm.throw_error(ErrorKind::Range, &message));
        }
    };
    let calendar = calendar::parsed_calendar(vm, &parsed)?;
    let options = options_object(vm, options)?;
    overflow_option(vm, options)?;
    let date = parsed
        .date
        .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal("parsed date")))?;
    if !date.within_limits() {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    Ok(PlainDate { date, calendar })
}

/// TemporalDateToString.
fn to_string(date: PlainDate, show: super::ShowCalendar) -> String {
    let mut text = iso::format_date(date.date);
    text.push_str(&calendar::annotation(date.calendar, show));
    text
}

/// The Duration Record of a date duration (no time part).
fn from_date_duration(duration: DateDuration) -> Duration {
    Duration {
        fields: [
            duration.years as f64,
            duration.months as f64,
            duration.weeks as f64,
            duration.days as f64,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
    }
}

/// GetDifferenceSettings: (largest, smallest, increment, rounding mode).
pub(crate) fn difference_settings(
    vm: &mut Vm,
    since: bool,
    options: Value,
    group: UnitGroup,
    disallowed: &[Unit],
    fallback_smallest: Unit,
    default_largest: Unit,
) -> VmResult<(Unit, Unit, i64, RoundingMode)> {
    let largest = unit_option(vm, options, "largestUnit")?;
    let increment = rounding_increment_option(vm, options)?;
    let mut mode = rounding_mode_option(vm, options, RoundingMode::Trunc)?;
    let smallest = unit_option(vm, options, "smallestUnit")?;
    validate_unit(vm, largest, group, true)?;
    let refused =
        |unit: UnitOption| matches!(unit, UnitOption::Unit(unit) if disallowed.contains(&unit));
    if refused(largest) {
        return Err(vm.throw_error(ErrorKind::Range, "largestUnit is not allowed here"));
    }
    validate_unit(vm, smallest, group, false)?;
    if refused(smallest) {
        return Err(vm.throw_error(ErrorKind::Range, "smallestUnit is not allowed here"));
    }
    let smallest = match smallest {
        UnitOption::Unit(unit) => unit,
        _ => fallback_smallest,
    };
    let largest = match largest {
        UnitOption::Unit(unit) => unit,
        _ => default_largest.min(smallest),
    };
    if largest > smallest {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "largestUnit must not be smaller than smallestUnit",
        ));
    }
    if let Some(maximum) = smallest.maximum_increment() {
        validate_increment(vm, increment, maximum)?;
    }
    if since {
        mode = mode.negate();
    }
    Ok((largest, smallest, increment as i64, mode))
}

/// DifferenceTemporalPlainDate.
fn difference(
    vm: &mut Vm,
    since: bool,
    date: PlainDate,
    other: Value,
    options: Value,
) -> VmResult<Value> {
    let other = to_date(vm, other, Value::UNDEFINED)?;
    if other.calendar != date.calendar {
        return Err(vm.throw_error(ErrorKind::Range, "the dates have different calendars"));
    }
    let options = options_object(vm, options)?;
    let (largest, smallest, increment, mode) = difference_settings(
        vm,
        since,
        options,
        UnitGroup::Date,
        &[],
        Unit::Day,
        Unit::Day,
    )?;
    if date.date == other.date {
        return duration::create(vm, Duration::default());
    }
    let mut result = InternalDuration {
        date: relative::date_until(date.calendar, date.date, other.date, largest),
        time: 0,
    };
    if !(smallest == Unit::Day && increment == 1) {
        let start = IsoDateTime {
            date: date.date,
            time: Time::default(),
        };
        let end = IsoDateTime {
            date: other.date,
            time: Time::default(),
        };
        let dest_ns = iso::utc_epoch_nanoseconds(end);
        result = relative::round_relative(
            vm,
            result,
            dest_ns,
            start,
            date.calendar,
            largest,
            increment,
            smallest,
            mode,
            None,
        )?;
    }
    let mut duration = from_date_duration(result.date);
    if since {
        duration = duration.negated();
    }
    duration::create(vm, duration)
}

/// AddDurationToDate.
fn add(
    vm: &mut Vm,
    subtract: bool,
    date: PlainDate,
    item: Value,
    options: Value,
) -> VmResult<Value> {
    let mut duration = duration::to_duration(vm, item)?;
    if subtract {
        duration = duration.negated();
    }
    let options = options_object(vm, options)?;
    let reject = overflow_option(vm, options)?;
    let date_duration = duration.date_duration_without_time();
    let result = relative::add_date(vm, date.calendar, date.date, date_duration, reject)?;
    create(vm, result, date.calendar)
}

/// A calendar getter shared by PlainDate and PlainDateTime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DateGetter {
    CalendarId,
    Era,
    EraYear,
    Year,
    Month,
    MonthCode,
    Day,
    DayOfWeek,
    DayOfYear,
    WeekOfYear,
    YearOfWeek,
    DaysInWeek,
    DaysInMonth,
    DaysInYear,
    MonthsInYear,
    InLeapYear,
}

impl DateGetter {
    pub(crate) fn name(self) -> &'static str {
        match self {
            DateGetter::CalendarId => "calendarId",
            DateGetter::Era => "era",
            DateGetter::EraYear => "eraYear",
            DateGetter::Year => "year",
            DateGetter::Month => "month",
            DateGetter::MonthCode => "monthCode",
            DateGetter::Day => "day",
            DateGetter::DayOfWeek => "dayOfWeek",
            DateGetter::DayOfYear => "dayOfYear",
            DateGetter::WeekOfYear => "weekOfYear",
            DateGetter::YearOfWeek => "yearOfWeek",
            DateGetter::DaysInWeek => "daysInWeek",
            DateGetter::DaysInMonth => "daysInMonth",
            DateGetter::DaysInYear => "daysInYear",
            DateGetter::MonthsInYear => "monthsInYear",
            DateGetter::InLeapYear => "inLeapYear",
        }
    }
}

/// A month code as a string.
pub(crate) fn month_code_text((number, leap): calendar_math::MonthCode) -> String {
    format!("M{number:02}{}", if leap { "L" } else { "" })
}

/// The value of a calendar getter for an ISO date.
pub(crate) fn date_getter(
    vm: &mut Vm,
    getter: DateGetter,
    date: IsoDate,
    calendar: Calendar,
) -> VmResult<Value> {
    let number = |value: f64| Ok(Value::number(value));
    match getter {
        DateGetter::CalendarId => return string_value(vm, calendar.id()),
        DateGetter::DayOfWeek => return number(f64::from(date.day_of_week())),
        DateGetter::DaysInWeek => return number(7.0),
        _ => {}
    }
    if calendar != Calendar::Iso8601 {
        return calendar_getter(vm, getter, date, calendar);
    }
    match getter {
        DateGetter::Year => number(date.year as f64),
        DateGetter::Month => number(f64::from(date.month)),
        DateGetter::MonthCode => string_value(vm, &month_code_text((date.month, false))),
        DateGetter::Day => number(f64::from(date.day)),
        DateGetter::DayOfYear => number(f64::from(date.day_of_year())),
        DateGetter::WeekOfYear => number(f64::from(date.week_of_year().0)),
        DateGetter::YearOfWeek => number(date.week_of_year().1 as f64),
        DateGetter::DaysInMonth => number(f64::from(iso::days_in_month(date.year, date.month))),
        DateGetter::DaysInYear => number(f64::from(iso::days_in_year(date.year))),
        DateGetter::MonthsInYear => number(12.0),
        DateGetter::InLeapYear => Ok(Value::bool(iso::is_leap_year(date.year))),
        _ => Ok(Value::UNDEFINED),
    }
}

/// [`date_getter`] for the calendars other than iso8601, which have no week numbers.
fn calendar_getter(
    vm: &mut Vm,
    getter: DateGetter,
    iso: IsoDate,
    calendar: Calendar,
) -> VmResult<Value> {
    let (date, year) = calendar_math::from_iso(calendar, iso);
    let number = match getter {
        DateGetter::Era | DateGetter::EraYear if !calendar.has_eras() => {
            return Ok(Value::UNDEFINED);
        }
        DateGetter::Era => {
            let (era, _) = calendar_math::era_of(calendar, iso, date.year);
            return string_value(vm, era);
        }
        DateGetter::MonthCode => {
            return string_value(vm, &month_code_text(year.month_code(date.month)));
        }
        DateGetter::InLeapYear => return Ok(Value::bool(year.is_leap)),
        DateGetter::EraYear => calendar_math::era_of(calendar, iso, date.year).1 as f64,
        DateGetter::Year => date.year as f64,
        DateGetter::Month => f64::from(date.month),
        DateGetter::Day => f64::from(date.day),
        DateGetter::DayOfYear => {
            let before: u16 = (1..date.month)
                .map(|month| u16::from(year.days_in_month(month)))
                .sum();
            f64::from(before + u16::from(date.day))
        }
        DateGetter::DaysInMonth => f64::from(year.days_in_month(date.month)),
        DateGetter::DaysInYear => f64::from(year.days()),
        DateGetter::MonthsInYear => f64::from(year.months),
        _ => return Ok(Value::UNDEFINED),
    };
    Ok(Value::number(number))
}

/// ToTimeRecordOrMidnight.
pub(crate) fn time_or_midnight(vm: &mut Vm, item: Value) -> VmResult<Time> {
    if item.is_undefined() {
        return Ok(Time::default());
    }
    super::plain_time::to_time(vm, item, Value::UNDEFINED)
}

/// Runs the Temporal.PlainDate function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    match op {
        Op::PlainDateCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.PlainDate requires 'new'",
                ));
            }
            let year = to_integer_with_truncation(vm, arg(args, 0))?;
            let month = to_integer_with_truncation(vm, arg(args, 1))?;
            let day = to_integer_with_truncation(vm, arg(args, 2))?;
            let calendar = match arg(args, 3) {
                value if value.is_undefined() => Calendar::Iso8601,
                value if value.as_string().is_some() => {
                    let id = vm.coerce_js_string(value)?.to_rust_string();
                    calendar::canonicalize(vm, &id)?
                }
                _ => return Err(vm.throw_error(ErrorKind::Type, "calendar must be a string")),
            };
            if !iso::is_valid_date(year, month, day) {
                return Err(vm.throw_error(ErrorKind::Range, "the date does not exist"));
            }
            let date = IsoDate {
                year: year as i64,
                month: month as u8,
                day: day as u8,
            };
            create(vm, date, calendar)
        }
        Op::PlainDateFrom => {
            let date = to_date(vm, arg(args, 0), arg(args, 1))?;
            create(vm, date.date, date.calendar)
        }
        Op::PlainDateCompare => {
            let one = to_date(vm, arg(args, 0), Value::UNDEFINED)?;
            let two = to_date(vm, arg(args, 1), Value::UNDEFINED)?;
            let order = iso::compare_dates(one.date, two.date);
            Ok(Value::number(f64::from(order as i8)))
        }
        Op::PlainDateCalendarId
        | Op::PlainDateEra
        | Op::PlainDateEraYear
        | Op::PlainDateYear
        | Op::PlainDateMonth
        | Op::PlainDateMonthCode
        | Op::PlainDateDay
        | Op::PlainDateDayOfWeek
        | Op::PlainDateDayOfYear
        | Op::PlainDateWeekOfYear
        | Op::PlainDateYearOfWeek
        | Op::PlainDateDaysInWeek
        | Op::PlainDateDaysInMonth
        | Op::PlainDateDaysInYear
        | Op::PlainDateMonthsInYear
        | Op::PlainDateInLeapYear => {
            let getter = match op {
                Op::PlainDateCalendarId => DateGetter::CalendarId,
                Op::PlainDateEra => DateGetter::Era,
                Op::PlainDateEraYear => DateGetter::EraYear,
                Op::PlainDateYear => DateGetter::Year,
                Op::PlainDateMonth => DateGetter::Month,
                Op::PlainDateMonthCode => DateGetter::MonthCode,
                Op::PlainDateDay => DateGetter::Day,
                Op::PlainDateDayOfWeek => DateGetter::DayOfWeek,
                Op::PlainDateDayOfYear => DateGetter::DayOfYear,
                Op::PlainDateWeekOfYear => DateGetter::WeekOfYear,
                Op::PlainDateYearOfWeek => DateGetter::YearOfWeek,
                Op::PlainDateDaysInWeek => DateGetter::DaysInWeek,
                Op::PlainDateDaysInMonth => DateGetter::DaysInMonth,
                Op::PlainDateDaysInYear => DateGetter::DaysInYear,
                Op::PlainDateMonthsInYear => DateGetter::MonthsInYear,
                _ => DateGetter::InLeapYear,
            };
            let date = this_date(vm, this, getter.name())?;
            date_getter(vm, getter, date.date, date.calendar)
        }
        Op::PlainDateToPlainYearMonth => {
            let date = this_date(vm, this, "toPlainYearMonth")?;
            super::plain_year_month::from_date(vm, date.date, date.calendar)
        }
        Op::PlainDateToPlainMonthDay => {
            let date = this_date(vm, this, "toPlainMonthDay")?;
            super::plain_month_day::from_date(vm, date.date, date.calendar)
        }
        Op::PlainDateToPlainDateTime => {
            let date = this_date(vm, this, "toPlainDateTime")?;
            let time = time_or_midnight(vm, arg(args, 0))?;
            let date_time = IsoDateTime {
                date: date.date,
                time,
            };
            super::plain_date_time::create(vm, date_time, date.calendar)
        }
        Op::PlainDateWith => {
            let date = this_date(vm, this, "with")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "with requires a property bag"));
            }
            calendar::reject_temporal_like(vm, item)?;
            let fields = calendar::date_fields(date.calendar, date.date);
            let partial = calendar::prepare_fields(vm, date.calendar, item, FieldSet::DATE, true)?;
            let fields = calendar::merge_fields(date.calendar, fields, partial);
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let result = calendar::date_from_fields(vm, date.calendar, &fields, reject)?;
            create(vm, result, date.calendar)
        }
        Op::PlainDateWithCalendar => {
            let date = this_date(vm, this, "withCalendar")?;
            let calendar_like = arg(args, 0);
            if calendar_like.is_undefined() {
                return Err(vm.throw_error(ErrorKind::Type, "withCalendar requires a calendar"));
            }
            let calendar = calendar::to_calendar_identifier(vm, calendar_like)?;
            create(vm, date.date, calendar)
        }
        Op::PlainDateAdd | Op::PlainDateSubtract => {
            let subtract = op == Op::PlainDateSubtract;
            let date = this_date(vm, this, if subtract { "subtract" } else { "add" })?;
            add(vm, subtract, date, arg(args, 0), arg(args, 1))
        }
        Op::PlainDateUntil | Op::PlainDateSince => {
            let since = op == Op::PlainDateSince;
            let date = this_date(vm, this, if since { "since" } else { "until" })?;
            difference(vm, since, date, arg(args, 0), arg(args, 1))
        }
        Op::PlainDateEquals => {
            let date = this_date(vm, this, "equals")?;
            let other = to_date(vm, arg(args, 0), Value::UNDEFINED)?;
            Ok(Value::bool(
                date.date.cmp(&other.date) == Ordering::Equal && date.calendar == other.calendar,
            ))
        }
        Op::PlainDateToString => {
            let date = this_date(vm, this, "toString")?;
            let options = options_object(vm, arg(args, 0))?;
            let show = show_calendar_option(vm, options)?;
            string_value(vm, &to_string(date, show))
        }
        Op::PlainDateToJson | Op::PlainDateToLocaleString => {
            let method = if op == Op::PlainDateToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let date = this_date(vm, this, method)?;
            string_value(vm, &to_string(date, super::ShowCalendar::Auto))
        }
        Op::PlainDateValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.PlainDate has no primitive value; use Temporal.PlainDate.compare",
        )),
        _ => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
            "not a Temporal.PlainDate function",
        ))),
    }
}
