//! Temporal.PlainDate: a calendar date without a time or time zone. Its slots are the ISO
//! year, month and day, and the calendar.

use super::calendar::{self, Calendar, FieldSet};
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
        let calendar = calendar::calendar_with_iso_default(vm, item)?;
        let fields = calendar::prepare_fields(vm, item, FieldSet::DATE, false)?;
        let options = options_object(vm, options)?;
        let reject = overflow_option(vm, options)?;
        let date = calendar::date_from_fields(vm, &fields, reject)?;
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
    let date = parsed.date.ok_or(crate::vm::Exn::Internal("parsed date"))?;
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
    fallback_smallest: Unit,
    default_largest: Unit,
) -> VmResult<(Unit, Unit, i64, RoundingMode)> {
    let largest = unit_option(vm, options, "largestUnit")?;
    let increment = rounding_increment_option(vm, options)?;
    let mut mode = rounding_mode_option(vm, options, RoundingMode::Trunc)?;
    let smallest = unit_option(vm, options, "smallestUnit")?;
    validate_unit(vm, largest, group, true)?;
    validate_unit(vm, smallest, group, false)?;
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
    let (largest, smallest, increment, mode) =
        difference_settings(vm, since, options, UnitGroup::Date, Unit::Day, Unit::Day)?;
    if date.date == other.date {
        return duration::create(vm, Duration::default());
    }
    let mut result = InternalDuration {
        date: iso::date_until(date.date, other.date, largest),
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
        Op::PlainDateCalendarId => {
            let date = this_date(vm, this, "calendarId")?;
            string_value(vm, date.calendar.id())
        }
        Op::PlainDateEra | Op::PlainDateEraYear => {
            let method = if op == Op::PlainDateEra {
                "era"
            } else {
                "eraYear"
            };
            this_date(vm, this, method)?;
            Ok(Value::UNDEFINED)
        }
        Op::PlainDateYear => {
            let date = this_date(vm, this, "year")?;
            Ok(Value::number(date.date.year as f64))
        }
        Op::PlainDateMonth => {
            let date = this_date(vm, this, "month")?;
            Ok(Value::number(f64::from(date.date.month)))
        }
        Op::PlainDateMonthCode => {
            let date = this_date(vm, this, "monthCode")?;
            string_value(vm, &format!("M{:02}", date.date.month))
        }
        Op::PlainDateDay => {
            let date = this_date(vm, this, "day")?;
            Ok(Value::number(f64::from(date.date.day)))
        }
        Op::PlainDateDayOfWeek => {
            let date = this_date(vm, this, "dayOfWeek")?;
            Ok(Value::number(f64::from(date.date.day_of_week())))
        }
        Op::PlainDateDayOfYear => {
            let date = this_date(vm, this, "dayOfYear")?;
            Ok(Value::number(f64::from(date.date.day_of_year())))
        }
        Op::PlainDateWeekOfYear => {
            let date = this_date(vm, this, "weekOfYear")?;
            Ok(Value::number(f64::from(date.date.week_of_year().0)))
        }
        Op::PlainDateYearOfWeek => {
            let date = this_date(vm, this, "yearOfWeek")?;
            Ok(Value::number(date.date.week_of_year().1 as f64))
        }
        Op::PlainDateDaysInWeek => {
            this_date(vm, this, "daysInWeek")?;
            Ok(Value::number(7.0))
        }
        Op::PlainDateDaysInMonth => {
            let date = this_date(vm, this, "daysInMonth")?;
            let days = iso::days_in_month(date.date.year, date.date.month);
            Ok(Value::number(f64::from(days)))
        }
        Op::PlainDateDaysInYear => {
            let date = this_date(vm, this, "daysInYear")?;
            Ok(Value::number(f64::from(iso::days_in_year(date.date.year))))
        }
        Op::PlainDateMonthsInYear => {
            this_date(vm, this, "monthsInYear")?;
            Ok(Value::number(12.0))
        }
        Op::PlainDateInLeapYear => {
            let date = this_date(vm, this, "inLeapYear")?;
            Ok(Value::bool(iso::is_leap_year(date.date.year)))
        }
        Op::PlainDateWith => {
            let date = this_date(vm, this, "with")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "with requires a property bag"));
            }
            calendar::reject_temporal_like(vm, item)?;
            let fields = calendar::date_fields(date.date);
            let partial = calendar::prepare_fields(vm, item, FieldSet::DATE, true)?;
            let fields = calendar::merge_fields(fields, partial);
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let result = calendar::date_from_fields(vm, &fields, reject)?;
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
        _ => Err(crate::vm::Exn::Internal(
            "not a Temporal.PlainDate function",
        )),
    }
}
