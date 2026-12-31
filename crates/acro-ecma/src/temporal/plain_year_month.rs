//! Temporal.PlainYearMonth: a month of a calendar year. Its slots are the ISO year, month
//! and reference day (always 1 in the iso8601 calendar), and the calendar.

use super::calendar::{self, Calendar, FieldSet, Fields};
use super::duration::{self, Duration};
use super::iso::{self, DateDuration, IsoDate, IsoDateTime, Time};
use super::parse;
use super::plain_date::{self, DateGetter, date_getter, difference_settings};
use super::relative::{self, InternalDuration};
use super::{
    Op, PLAIN_YEAR_MONTH, Unit, UnitGroup, alloc, incompatible, options_object, overflow_option,
    show_calendar_option, slots, string_value, to_integer_with_truncation,
};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// A Temporal.PlainYearMonth's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlainYearMonth {
    pub(crate) date: IsoDate,
    pub(crate) calendar: Calendar,
}

/// ISOYearMonthWithinLimits: from April -271821 to September 275760.
fn within_limits(date: IsoDate) -> bool {
    let key = (date.year, date.month);
    ((-271_821, 4)..=(275_760, 9)).contains(&key)
}

/// CreateTemporalYearMonth with the realm's prototype; a RangeError outside the limits.
pub(crate) fn create(vm: &mut Vm, date: IsoDate, calendar: Calendar) -> VmResult<Value> {
    if !within_limits(date) {
        return Err(vm.throw_error(ErrorKind::Range, "the year and month are out of range"));
    }
    alloc(
        vm,
        PLAIN_YEAR_MONTH,
        &[
            date.year as f64,
            f64::from(date.month),
            f64::from(date.day),
            calendar.slot(),
        ],
    )
}

/// The slots of a Temporal.PlainYearMonth, or `None` for any other value.
pub(crate) fn read(vm: &Vm, value: Value) -> VmResult<Option<PlainYearMonth>> {
    Ok(
        slots::<4>(vm, value, PLAIN_YEAR_MONTH)?.map(|slots| PlainYearMonth {
            date: IsoDate {
                year: slots[0] as i64,
                month: slots[1] as u8,
                day: slots[2] as u8,
            },
            calendar: Calendar::from_slot(slots[3]),
        }),
    )
}

fn this_year_month(vm: &mut Vm, this: Value, method: &str) -> VmResult<PlainYearMonth> {
    match read(vm, this)? {
        Some(year_month) => Ok(year_month),
        None => Err(incompatible(vm, "PlainYearMonth", method)),
    }
}

const YEAR_MONTH_FIELDS: FieldSet = FieldSet::YEAR
    .with(FieldSet::MONTH)
    .with(FieldSet::MONTH_CODE);

/// CalendarYearMonthFromFields: the first of the month the fields name.
fn from_fields(
    vm: &mut Vm,
    calendar: Calendar,
    fields: &Fields,
    reject: bool,
) -> VmResult<IsoDate> {
    if calendar != Calendar::Iso8601 {
        let date = calendar::first_of_month_from_fields(vm, calendar, fields, reject)?;
        if !within_limits(date) {
            return Err(vm.throw_error(ErrorKind::Range, "the year and month are out of range"));
        }
        return Ok(date);
    }
    let Some(year) = fields.year else {
        return Err(vm.throw_error(ErrorKind::Type, "year is required"));
    };
    let month = calendar::resolve_month(vm, fields)?;
    if reject && !(1.0..=12.0).contains(&month) {
        return Err(vm.throw_error(ErrorKind::Range, "the month does not exist"));
    }
    if year.abs() > 1e9 {
        return Err(vm.throw_error(ErrorKind::Range, "the year is out of range"));
    }
    let date = IsoDate {
        year: year as i64,
        month: month.clamp(1.0, 12.0) as u8,
        day: 1,
    };
    if !within_limits(date) {
        return Err(vm.throw_error(ErrorKind::Range, "the year and month are out of range"));
    }
    Ok(date)
}

/// The first day of the month of `year_month`, which must be a representable date (as
/// CalendarDateFromFields requires).
fn first_day(vm: &mut Vm, year_month: PlainYearMonth) -> VmResult<IsoDate> {
    let fields = Fields {
        day: Some(1.0),
        ..fields_of(year_month.calendar, year_month.date)
    };
    calendar::date_from_fields(vm, year_month.calendar, &fields, false)
}

/// The year-month fields of an ISO date.
fn fields_of(calendar: Calendar, date: IsoDate) -> Fields {
    Fields {
        day: None,
        ..calendar::date_fields(calendar, date)
    }
}

/// The Temporal.PlainYearMonth of the month of a date.
pub(crate) fn from_date(vm: &mut Vm, date: IsoDate, calendar: Calendar) -> VmResult<Value> {
    let first = from_fields(vm, calendar, &fields_of(calendar, date), false)?;
    create(vm, first, calendar)
}

/// ToTemporalYearMonth.
fn to_year_month(vm: &mut Vm, item: Value, options: Value) -> VmResult<PlainYearMonth> {
    if item.as_object().is_some() {
        if let Some(year_month) = read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(year_month);
        }
        let calendar = calendar::calendar_with_iso_default(vm, item)?;
        let fields = calendar::prepare_fields(vm, calendar, item, YEAR_MONTH_FIELDS, false)?;
        let options = options_object(vm, options)?;
        let reject = overflow_option(vm, options)?;
        let date = from_fields(vm, calendar, &fields, reject)?;
        return Ok(PlainYearMonth { date, calendar });
    }
    if item.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal.PlainYearMonth, year-month string or property bag is required",
        ));
    }
    let text = vm.coerce_js_string(item)?.to_rust_string();
    let Some((parsed, short)) = parse::parse_year_month(&text) else {
        let message = format!("{text:?} is not a valid year-month string");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    let calendar = calendar::parsed_calendar(vm, &parsed)?;
    if short && calendar != Calendar::Iso8601 {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "a year-month string without a day must use the iso8601 calendar",
        ));
    }
    let options = options_object(vm, options)?;
    overflow_option(vm, options)?;
    let parsed_date = parsed
        .date
        .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal("parsed date")))?;
    if !within_limits(parsed_date) {
        return Err(vm.throw_error(ErrorKind::Range, "the year and month are out of range"));
    }
    let date = from_fields(vm, calendar, &fields_of(calendar, parsed_date), false)?;
    Ok(PlainYearMonth { date, calendar })
}

/// TemporalYearMonthToString.
fn to_string(year_month: PlainYearMonth, show: super::ShowCalendar) -> String {
    let date = year_month.date;
    let mut text = format!("{}-{:02}", iso::pad_year(date.year), date.month);
    let always = matches!(
        show,
        super::ShowCalendar::Always | super::ShowCalendar::Critical
    );
    if always || year_month.calendar != Calendar::Iso8601 {
        text.push_str(&format!("-{:02}", date.day));
    }
    text.push_str(&calendar::annotation(year_month.calendar, show));
    text
}

/// AddDurationToYearMonth.
fn add(
    vm: &mut Vm,
    subtract: bool,
    year_month: PlainYearMonth,
    item: Value,
    options: Value,
) -> VmResult<Value> {
    let mut duration = duration::to_duration(vm, item)?;
    if subtract {
        duration = duration.negated();
    }
    let options = options_object(vm, options)?;
    let reject = overflow_option(vm, options)?;
    let first = first_day(vm, year_month)?;
    if duration.fields[2..].iter().any(|&field| field != 0.0) {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "only years and months can be added to a PlainYearMonth",
        ));
    }
    let date_duration = duration.date_duration_without_time();
    let added = relative::add_date(vm, year_month.calendar, first, date_duration, reject)?;
    let date = from_fields(
        vm,
        year_month.calendar,
        &fields_of(year_month.calendar, added),
        reject,
    )?;
    create(vm, date, year_month.calendar)
}

/// DifferenceTemporalPlainYearMonth.
fn difference(
    vm: &mut Vm,
    since: bool,
    year_month: PlainYearMonth,
    other: Value,
    options: Value,
) -> VmResult<Value> {
    let other = to_year_month(vm, other, Value::UNDEFINED)?;
    if other.calendar != year_month.calendar {
        return Err(vm.throw_error(ErrorKind::Range, "the months have different calendars"));
    }
    let options = options_object(vm, options)?;
    let (largest, smallest, increment, mode) = difference_settings(
        vm,
        since,
        options,
        UnitGroup::Date,
        &[Unit::Week, Unit::Day],
        Unit::Month,
        Unit::Year,
    )?;
    if year_month.date == other.date {
        return duration::create(vm, Duration::default());
    }
    let this_date = first_day(vm, year_month)?;
    let other_date = first_day(vm, other)?;
    let until = relative::date_until(year_month.calendar, this_date, other_date, largest);
    let mut result = InternalDuration {
        date: DateDuration {
            years: until.years,
            months: until.months,
            ..DateDuration::default()
        },
        time: 0,
    };
    if !(smallest == Unit::Month && increment == 1) {
        let start = IsoDateTime {
            date: this_date,
            time: Time::default(),
        };
        let end = IsoDateTime {
            date: other_date,
            time: Time::default(),
        };
        result = relative::round_relative(
            vm,
            result,
            iso::utc_epoch_nanoseconds(end),
            start,
            year_month.calendar,
            largest,
            increment,
            smallest,
            mode,
            None,
        )?;
    }
    let mut duration = duration::from_internal_record(result, Unit::Day);
    if since {
        duration = duration.negated();
    }
    duration::create(vm, duration)
}

/// Runs the Temporal.PlainYearMonth function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let getter = match op {
        Op::PlainYearMonthCalendarId => Some(DateGetter::CalendarId),
        Op::PlainYearMonthEra => Some(DateGetter::Era),
        Op::PlainYearMonthEraYear => Some(DateGetter::EraYear),
        Op::PlainYearMonthYear => Some(DateGetter::Year),
        Op::PlainYearMonthMonth => Some(DateGetter::Month),
        Op::PlainYearMonthMonthCode => Some(DateGetter::MonthCode),
        Op::PlainYearMonthDaysInYear => Some(DateGetter::DaysInYear),
        Op::PlainYearMonthDaysInMonth => Some(DateGetter::DaysInMonth),
        Op::PlainYearMonthMonthsInYear => Some(DateGetter::MonthsInYear),
        Op::PlainYearMonthInLeapYear => Some(DateGetter::InLeapYear),
        _ => None,
    };
    if let Some(getter) = getter {
        let year_month = this_year_month(vm, this, getter.name())?;
        return date_getter(vm, getter, year_month.date, year_month.calendar);
    }
    match op {
        Op::PlainYearMonthCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.PlainYearMonth requires 'new'",
                ));
            }
            let year = to_integer_with_truncation(vm, arg(args, 0))?;
            let month = to_integer_with_truncation(vm, arg(args, 1))?;
            let calendar = match arg(args, 2) {
                value if value.is_undefined() => Calendar::Iso8601,
                value if value.as_string().is_some() => {
                    let id = vm.coerce_js_string(value)?.to_rust_string();
                    calendar::canonicalize(vm, &id)?
                }
                _ => return Err(vm.throw_error(ErrorKind::Type, "calendar must be a string")),
            };
            let day = match arg(args, 3) {
                value if value.is_undefined() => 1.0,
                value => to_integer_with_truncation(vm, value)?,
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
        Op::PlainYearMonthFrom => {
            let year_month = to_year_month(vm, arg(args, 0), arg(args, 1))?;
            create(vm, year_month.date, year_month.calendar)
        }
        Op::PlainYearMonthCompare => {
            let one = to_year_month(vm, arg(args, 0), Value::UNDEFINED)?;
            let two = to_year_month(vm, arg(args, 1), Value::UNDEFINED)?;
            Ok(Value::number(f64::from(one.date.cmp(&two.date) as i8)))
        }
        Op::PlainYearMonthWith => {
            let year_month = this_year_month(vm, this, "with")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "with requires a property bag"));
            }
            calendar::reject_temporal_like(vm, item)?;
            let partial =
                calendar::prepare_fields(vm, year_month.calendar, item, YEAR_MONTH_FIELDS, true)?;
            let fields = calendar::merge_fields(
                year_month.calendar,
                fields_of(year_month.calendar, year_month.date),
                partial,
            );
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let date = from_fields(vm, year_month.calendar, &fields, reject)?;
            create(vm, date, year_month.calendar)
        }
        Op::PlainYearMonthAdd | Op::PlainYearMonthSubtract => {
            let subtract = op == Op::PlainYearMonthSubtract;
            let year_month = this_year_month(vm, this, if subtract { "subtract" } else { "add" })?;
            add(vm, subtract, year_month, arg(args, 0), arg(args, 1))
        }
        Op::PlainYearMonthUntil | Op::PlainYearMonthSince => {
            let since = op == Op::PlainYearMonthSince;
            let year_month = this_year_month(vm, this, if since { "since" } else { "until" })?;
            difference(vm, since, year_month, arg(args, 0), arg(args, 1))
        }
        Op::PlainYearMonthEquals => {
            let year_month = this_year_month(vm, this, "equals")?;
            let other = to_year_month(vm, arg(args, 0), Value::UNDEFINED)?;
            Ok(Value::bool(year_month == other))
        }
        Op::PlainYearMonthToString => {
            let year_month = this_year_month(vm, this, "toString")?;
            let options = options_object(vm, arg(args, 0))?;
            let show = show_calendar_option(vm, options)?;
            string_value(vm, &to_string(year_month, show))
        }
        Op::PlainYearMonthToJson | Op::PlainYearMonthToLocaleString => {
            let method = if op == Op::PlainYearMonthToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let year_month = this_year_month(vm, this, method)?;
            string_value(vm, &to_string(year_month, super::ShowCalendar::Auto))
        }
        Op::PlainYearMonthValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.PlainYearMonth has no primitive value; use Temporal.PlainYearMonth.compare",
        )),
        Op::PlainYearMonthToPlainDate => {
            let year_month = this_year_month(vm, this, "toPlainDate")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "toPlainDate requires an object"));
            }
            let input =
                calendar::prepare_fields(vm, year_month.calendar, item, FieldSet::DAY, false)?;
            let fields = calendar::merge_fields(
                year_month.calendar,
                fields_of(year_month.calendar, year_month.date),
                input,
            );
            let date = calendar::date_from_fields(vm, year_month.calendar, &fields, false)?;
            plain_date::create(vm, date, year_month.calendar)
        }
        _ => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
            "not a Temporal.PlainYearMonth function",
        ))),
    }
}
