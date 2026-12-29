//! Temporal.PlainMonthDay: a day of a month in no particular year. Its slots are the ISO
//! reference year (1972, a leap year, in the iso8601 calendar), month and day, and the
//! calendar.

use super::calendar::{self, Calendar, FieldSet, Fields};
use super::iso::{self, IsoDate};
use super::parse;
use super::plain_date::{self, DateGetter, date_getter};
use super::{
    Op, PLAIN_MONTH_DAY, alloc, incompatible, options_object, overflow_option,
    show_calendar_option, slots, string_value, to_integer_with_truncation,
};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// The reference year of an iso8601 month-day.
const REFERENCE_YEAR: i64 = 1972;

/// A Temporal.PlainMonthDay's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlainMonthDay {
    pub(crate) date: IsoDate,
    pub(crate) calendar: Calendar,
}

/// CreateTemporalMonthDay with the realm's prototype; a RangeError outside the limits.
pub(crate) fn create(vm: &mut Vm, date: IsoDate, calendar: Calendar) -> VmResult<Value> {
    if !date.within_limits() {
        return Err(vm.throw_error(ErrorKind::Range, "the reference date is out of range"));
    }
    alloc(
        vm,
        PLAIN_MONTH_DAY,
        &[
            date.year as f64,
            f64::from(date.month),
            f64::from(date.day),
            calendar.slot(),
        ],
    )
}

/// The slots of a Temporal.PlainMonthDay, or `None` for any other value.
pub(crate) fn read(vm: &Vm, value: Value) -> VmResult<Option<PlainMonthDay>> {
    Ok(
        slots::<4>(vm, value, PLAIN_MONTH_DAY)?.map(|slots| PlainMonthDay {
            date: IsoDate {
                year: slots[0] as i64,
                month: slots[1] as u8,
                day: slots[2] as u8,
            },
            calendar: Calendar::from_slot(slots[3]),
        }),
    )
}

fn this_month_day(vm: &mut Vm, this: Value, method: &str) -> VmResult<PlainMonthDay> {
    match read(vm, this)? {
        Some(month_day) => Ok(month_day),
        None => Err(incompatible(vm, "PlainMonthDay", method)),
    }
}

/// CalendarMonthDayFromFields: the month and day the fields name, regulated in the given year
/// (or, for iso8601, the reference year), in their reference year.
fn from_fields(
    vm: &mut Vm,
    calendar: Calendar,
    fields: &Fields,
    reject: bool,
) -> VmResult<IsoDate> {
    if calendar != Calendar::Iso8601 {
        return calendar::month_day_from_fields(vm, calendar, fields, reject);
    }
    let Some(day) = fields.day else {
        return Err(vm.throw_error(ErrorKind::Type, "day is required"));
    };
    let month = calendar::resolve_month(vm, fields)?;
    // The year only decides whether February 29 exists, and may be out of range. Leap years repeat
    // every 400 years.
    let year = fields
        .year
        .map_or(REFERENCE_YEAR, |year| 2000 + (year % 400.0) as i64);
    if reject && !iso::is_valid_date(year as f64, month, day) {
        return Err(vm.throw_error(ErrorKind::Range, "the date does not exist"));
    }
    let regulated = iso::constrain_date(year, month.min(13.0) as i64, day.min(32.0) as i64);
    Ok(IsoDate {
        year: REFERENCE_YEAR,
        ..regulated
    })
}

/// The month-day fields of an ISO date.
fn fields_of(calendar: Calendar, date: IsoDate) -> Fields {
    Fields {
        year: None,
        ..calendar::date_fields(calendar, date)
    }
}

/// The Temporal.PlainMonthDay of the month and day of a date.
pub(crate) fn from_date(vm: &mut Vm, date: IsoDate, calendar: Calendar) -> VmResult<Value> {
    let reference = from_fields(vm, calendar, &fields_of(calendar, date), false)?;
    create(vm, reference, calendar)
}

/// ToTemporalMonthDay.
fn to_month_day(vm: &mut Vm, item: Value, options: Value) -> VmResult<PlainMonthDay> {
    if item.as_object().is_some() {
        if let Some(month_day) = read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(month_day);
        }
        let calendar = calendar::calendar_with_iso_default(vm, item)?;
        let fields = calendar::prepare_fields(vm, calendar, item, FieldSet::DATE, false)?;
        let options = options_object(vm, options)?;
        let reject = overflow_option(vm, options)?;
        let date = from_fields(vm, calendar, &fields, reject)?;
        return Ok(PlainMonthDay { date, calendar });
    }
    if item.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal.PlainMonthDay, month-day string or property bag is required",
        ));
    }
    let text = vm.coerce_js_string(item)?.to_rust_string();
    let Some((parsed, short)) = parse::parse_month_day(&text) else {
        let message = format!("{text:?} is not a valid month-day string");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    let calendar = calendar::parsed_calendar(vm, &parsed)?;
    if short && calendar != Calendar::Iso8601 {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "a month-day string without a year must use the iso8601 calendar",
        ));
    }
    let options = options_object(vm, options)?;
    overflow_option(vm, options)?;
    let parsed_date = parsed
        .date
        .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal("parsed date")))?;
    if calendar != Calendar::Iso8601 && !parsed_date.within_limits() {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    let date = from_fields(vm, calendar, &fields_of(calendar, parsed_date), false)?;
    Ok(PlainMonthDay { date, calendar })
}

/// TemporalMonthDayToString.
fn to_string(month_day: PlainMonthDay, show: super::ShowCalendar) -> String {
    let date = month_day.date;
    let mut text = format!("{:02}-{:02}", date.month, date.day);
    let always = matches!(
        show,
        super::ShowCalendar::Always | super::ShowCalendar::Critical
    );
    if always || month_day.calendar != Calendar::Iso8601 {
        text = format!("{}-{text}", iso::pad_year(date.year));
    }
    text.push_str(&calendar::annotation(month_day.calendar, show));
    text
}

/// Runs the Temporal.PlainMonthDay function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    match op {
        Op::PlainMonthDayCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.PlainMonthDay requires 'new'",
                ));
            }
            let month = to_integer_with_truncation(vm, arg(args, 0))?;
            let day = to_integer_with_truncation(vm, arg(args, 1))?;
            let calendar = match arg(args, 2) {
                value if value.is_undefined() => Calendar::Iso8601,
                value if value.as_string().is_some() => {
                    let id = vm.coerce_js_string(value)?.to_rust_string();
                    calendar::canonicalize(vm, &id)?
                }
                _ => return Err(vm.throw_error(ErrorKind::Type, "calendar must be a string")),
            };
            let year = match arg(args, 3) {
                value if value.is_undefined() => REFERENCE_YEAR as f64,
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
        Op::PlainMonthDayFrom => {
            let month_day = to_month_day(vm, arg(args, 0), arg(args, 1))?;
            create(vm, month_day.date, month_day.calendar)
        }
        Op::PlainMonthDayCalendarId => {
            let month_day = this_month_day(vm, this, "calendarId")?;
            string_value(vm, month_day.calendar.id())
        }
        Op::PlainMonthDayMonthCode => {
            let month_day = this_month_day(vm, this, "monthCode")?;
            date_getter(
                vm,
                DateGetter::MonthCode,
                month_day.date,
                month_day.calendar,
            )
        }
        Op::PlainMonthDayDay => {
            let month_day = this_month_day(vm, this, "day")?;
            date_getter(vm, DateGetter::Day, month_day.date, month_day.calendar)
        }
        Op::PlainMonthDayWith => {
            let month_day = this_month_day(vm, this, "with")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "with requires a property bag"));
            }
            calendar::reject_temporal_like(vm, item)?;
            let partial =
                calendar::prepare_fields(vm, month_day.calendar, item, FieldSet::DATE, true)?;
            let fields = calendar::merge_fields(
                month_day.calendar,
                fields_of(month_day.calendar, month_day.date),
                partial,
            );
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let date = from_fields(vm, month_day.calendar, &fields, reject)?;
            create(vm, date, month_day.calendar)
        }
        Op::PlainMonthDayEquals => {
            let month_day = this_month_day(vm, this, "equals")?;
            let other = to_month_day(vm, arg(args, 0), Value::UNDEFINED)?;
            Ok(Value::bool(month_day == other))
        }
        Op::PlainMonthDayToString => {
            let month_day = this_month_day(vm, this, "toString")?;
            let options = options_object(vm, arg(args, 0))?;
            let show = show_calendar_option(vm, options)?;
            string_value(vm, &to_string(month_day, show))
        }
        Op::PlainMonthDayToJson | Op::PlainMonthDayToLocaleString => {
            let method = if op == Op::PlainMonthDayToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let month_day = this_month_day(vm, this, method)?;
            string_value(vm, &to_string(month_day, super::ShowCalendar::Auto))
        }
        Op::PlainMonthDayValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.PlainMonthDay has no primitive value; use equals",
        )),
        Op::PlainMonthDayToPlainDate => {
            let month_day = this_month_day(vm, this, "toPlainDate")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "toPlainDate requires an object"));
            }
            let input =
                calendar::prepare_fields(vm, month_day.calendar, item, FieldSet::YEAR, false)?;
            let fields = calendar::merge_fields(
                month_day.calendar,
                fields_of(month_day.calendar, month_day.date),
                input,
            );
            let date = calendar::date_from_fields(vm, month_day.calendar, &fields, false)?;
            plain_date::create(vm, date, month_day.calendar)
        }
        _ => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
            "not a Temporal.PlainMonthDay function",
        ))),
    }
}
