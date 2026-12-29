//! Temporal.PlainDateTime: a calendar date and a wall-clock time without a time zone. Its
//! slots are the ISO year, month and day, the six time fields, and the calendar.

use super::calendar::{self, Calendar, FieldSet};
use super::duration::{self, Duration};
use super::iso::{self, IsoDate, IsoDateTime, Time};
use super::parse::{self, Offset};
use super::plain_date::{self, DateGetter, date_getter, difference_settings, time_or_midnight};
use super::plain_time::{self, Precision, format_time, round_time, string_precision};
use super::relative;
use super::{
    NS_PER_DAY, Op, PLAIN_DATE_TIME, Unit, UnitGroup, alloc, incompatible, options_object,
    overflow_option, show_calendar_option, slots, string_value, to_integer_with_truncation,
};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// A Temporal.PlainDateTime's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlainDateTime {
    pub(crate) date_time: IsoDateTime,
    pub(crate) calendar: Calendar,
}

/// CreateTemporalDateTime with the realm's prototype; a RangeError outside the limits.
pub(crate) fn create(vm: &mut Vm, date_time: IsoDateTime, calendar: Calendar) -> VmResult<Value> {
    if !iso::date_time_within_limits(date_time) {
        return Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"));
    }
    let date = date_time.date;
    let time = plain_time::time_fields(date_time.time);
    alloc(
        vm,
        PLAIN_DATE_TIME,
        &[
            date.year as f64,
            f64::from(date.month),
            f64::from(date.day),
            time[0],
            time[1],
            time[2],
            time[3],
            time[4],
            time[5],
            calendar.slot(),
        ],
    )
}

/// The slots of a Temporal.PlainDateTime, or `None` for any other value.
pub(crate) fn read(vm: &Vm, value: Value) -> VmResult<Option<PlainDateTime>> {
    Ok(
        slots::<10>(vm, value, PLAIN_DATE_TIME)?.map(|slots| PlainDateTime {
            date_time: IsoDateTime {
                date: IsoDate {
                    year: slots[0] as i64,
                    month: slots[1] as u8,
                    day: slots[2] as u8,
                },
                time: Time {
                    hour: slots[3] as u8,
                    minute: slots[4] as u8,
                    second: slots[5] as u8,
                    millisecond: slots[6] as u16,
                    microsecond: slots[7] as u16,
                    nanosecond: slots[8] as u16,
                },
            },
            calendar: Calendar::from_slot(slots[9]),
        }),
    )
}

fn this_date_time(vm: &mut Vm, this: Value, method: &str) -> VmResult<PlainDateTime> {
    match read(vm, this)? {
        Some(date_time) => Ok(date_time),
        None => Err(incompatible(vm, "PlainDateTime", method)),
    }
}

/// InterpretTemporalDateTimeFields.
fn from_fields(
    vm: &mut Vm,
    calendar: Calendar,
    fields: &calendar::Fields,
    reject: bool,
) -> VmResult<IsoDateTime> {
    let date = calendar::date_from_fields(vm, calendar, fields, reject)?;
    let time = calendar::regulate_time(vm, fields, reject)?;
    Ok(IsoDateTime { date, time })
}

/// ToTemporalDateTime.
pub(crate) fn to_date_time(vm: &mut Vm, item: Value, options: Value) -> VmResult<PlainDateTime> {
    if item.as_object().is_some() {
        if let Some(date_time) = read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(date_time);
        }
        if let Some(date) = plain_date::read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(PlainDateTime {
                date_time: IsoDateTime {
                    date: date.date,
                    time: Time::default(),
                },
                calendar: date.calendar,
            });
        }
        if let Some(zoned) = super::zoned_date_time::read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(PlainDateTime {
                date_time: zoned.wall(),
                calendar: zoned.calendar,
            });
        }
        let calendar = calendar::calendar_with_iso_default(vm, item)?;
        let fields = calendar::prepare_fields(
            vm,
            calendar,
            item,
            FieldSet::DATE.with(FieldSet::TIME),
            false,
        )?;
        let options = options_object(vm, options)?;
        let reject = overflow_option(vm, options)?;
        let date_time = from_fields(vm, calendar, &fields, reject)?;
        return Ok(PlainDateTime {
            date_time,
            calendar,
        });
    }
    if item.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal.PlainDateTime, date-time string or property bag is required",
        ));
    }
    let text = vm.coerce_js_string(item)?.to_rust_string();
    let parsed = match parse::parse_date_time(&text) {
        Some(parsed) if parsed.offset != Some(Offset::Z) => parsed,
        _ => {
            let message = format!("{text:?} is not a valid date-time string");
            return Err(vm.throw_error(ErrorKind::Range, &message));
        }
    };
    let calendar = calendar::parsed_calendar(vm, &parsed)?;
    let options = options_object(vm, options)?;
    overflow_option(vm, options)?;
    let date = parsed
        .date
        .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal("parsed date")))?;
    let date_time = IsoDateTime {
        date,
        time: parsed.time.unwrap_or_default(),
    };
    if !iso::date_time_within_limits(date_time) {
        return Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"));
    }
    Ok(PlainDateTime {
        date_time,
        calendar,
    })
}

/// RoundISODateTime.
fn round_date_time(
    date_time: IsoDateTime,
    increment: i128,
    mode: super::RoundingMode,
) -> IsoDateTime {
    let (days, time) = round_time(date_time.time, increment, mode);
    IsoDateTime {
        date: date_time.date.add_days(days),
        time,
    }
}

/// ISODateTimeToString.
fn to_string(date_time: PlainDateTime, precision: Precision, show: super::ShowCalendar) -> String {
    let mut text = iso::format_date(date_time.date_time.date);
    text.push('T');
    text.push_str(&format_time(date_time.date_time.time, precision));
    text.push_str(&calendar::annotation(date_time.calendar, show));
    text
}

/// The date fields and time fields of a date-time, for `with`.
fn fields_of(calendar: Calendar, date_time: IsoDateTime) -> calendar::Fields {
    let time = plain_time::time_fields(date_time.time);
    calendar::Fields {
        hour: Some(time[0]),
        minute: Some(time[1]),
        second: Some(time[2]),
        millisecond: Some(time[3]),
        microsecond: Some(time[4]),
        nanosecond: Some(time[5]),
        ..calendar::date_fields(calendar, date_time.date)
    }
}

/// Runs the Temporal.PlainDateTime function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let date_getter_of = match op {
        Op::PlainDateTimeCalendarId => Some(DateGetter::CalendarId),
        Op::PlainDateTimeEra => Some(DateGetter::Era),
        Op::PlainDateTimeEraYear => Some(DateGetter::EraYear),
        Op::PlainDateTimeYear => Some(DateGetter::Year),
        Op::PlainDateTimeMonth => Some(DateGetter::Month),
        Op::PlainDateTimeMonthCode => Some(DateGetter::MonthCode),
        Op::PlainDateTimeDay => Some(DateGetter::Day),
        Op::PlainDateTimeDayOfWeek => Some(DateGetter::DayOfWeek),
        Op::PlainDateTimeDayOfYear => Some(DateGetter::DayOfYear),
        Op::PlainDateTimeWeekOfYear => Some(DateGetter::WeekOfYear),
        Op::PlainDateTimeYearOfWeek => Some(DateGetter::YearOfWeek),
        Op::PlainDateTimeDaysInWeek => Some(DateGetter::DaysInWeek),
        Op::PlainDateTimeDaysInMonth => Some(DateGetter::DaysInMonth),
        Op::PlainDateTimeDaysInYear => Some(DateGetter::DaysInYear),
        Op::PlainDateTimeMonthsInYear => Some(DateGetter::MonthsInYear),
        Op::PlainDateTimeInLeapYear => Some(DateGetter::InLeapYear),
        _ => None,
    };
    if let Some(getter) = date_getter_of {
        let date_time = this_date_time(vm, this, getter.name())?;
        return date_getter(vm, getter, date_time.date_time.date, date_time.calendar);
    }
    let time_getter = match op {
        Op::PlainDateTimeHour => Some(("hour", 0)),
        Op::PlainDateTimeMinute => Some(("minute", 1)),
        Op::PlainDateTimeSecond => Some(("second", 2)),
        Op::PlainDateTimeMillisecond => Some(("millisecond", 3)),
        Op::PlainDateTimeMicrosecond => Some(("microsecond", 4)),
        Op::PlainDateTimeNanosecond => Some(("nanosecond", 5)),
        _ => None,
    };
    if let Some((name, index)) = time_getter {
        let date_time = this_date_time(vm, this, name)?;
        return Ok(Value::number(
            plain_time::time_fields(date_time.date_time.time)[index],
        ));
    }
    match op {
        Op::PlainDateTimeCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.PlainDateTime requires 'new'",
                ));
            }
            let year = to_integer_with_truncation(vm, arg(args, 0))?;
            let month = to_integer_with_truncation(vm, arg(args, 1))?;
            let day = to_integer_with_truncation(vm, arg(args, 2))?;
            let mut time = [0.0; 6];
            for (index, field) in time.iter_mut().enumerate() {
                let value = arg(args, 3 + index);
                if !value.is_undefined() {
                    *field = to_integer_with_truncation(vm, value)?;
                }
            }
            let calendar = match arg(args, 9) {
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
            let time = plain_time::regulate(vm, time, true)?;
            let date = IsoDate {
                year: year as i64,
                month: month as u8,
                day: day as u8,
            };
            create(vm, IsoDateTime { date, time }, calendar)
        }
        Op::PlainDateTimeFrom => {
            let date_time = to_date_time(vm, arg(args, 0), arg(args, 1))?;
            create(vm, date_time.date_time, date_time.calendar)
        }
        Op::PlainDateTimeCompare => {
            let one = to_date_time(vm, arg(args, 0), Value::UNDEFINED)?;
            let two = to_date_time(vm, arg(args, 1), Value::UNDEFINED)?;
            let order = one.date_time.cmp(&two.date_time);
            Ok(Value::number(f64::from(order as i8)))
        }
        Op::PlainDateTimeWith => {
            let date_time = this_date_time(vm, this, "with")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "with requires a property bag"));
            }
            calendar::reject_temporal_like(vm, item)?;
            let fields = fields_of(date_time.calendar, date_time.date_time);
            let partial = calendar::prepare_fields(
                vm,
                date_time.calendar,
                item,
                FieldSet::DATE.with(FieldSet::TIME),
                true,
            )?;
            let fields = calendar::merge_fields(date_time.calendar, fields, partial);
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let result = from_fields(vm, date_time.calendar, &fields, reject)?;
            create(vm, result, date_time.calendar)
        }
        Op::PlainDateTimeWithPlainTime => {
            let date_time = this_date_time(vm, this, "withPlainTime")?;
            let time = time_or_midnight(vm, arg(args, 0))?;
            let result = IsoDateTime {
                date: date_time.date_time.date,
                time,
            };
            create(vm, result, date_time.calendar)
        }
        Op::PlainDateTimeWithCalendar => {
            let date_time = this_date_time(vm, this, "withCalendar")?;
            let calendar_like = arg(args, 0);
            if calendar_like.is_undefined() {
                return Err(vm.throw_error(ErrorKind::Type, "withCalendar requires a calendar"));
            }
            let calendar = calendar::to_calendar_identifier(vm, calendar_like)?;
            create(vm, date_time.date_time, calendar)
        }
        Op::PlainDateTimeAdd | Op::PlainDateTimeSubtract => {
            let subtract = op == Op::PlainDateTimeSubtract;
            let date_time = this_date_time(vm, this, if subtract { "subtract" } else { "add" })?;
            let mut duration = duration::to_duration(vm, arg(args, 0))?;
            if subtract {
                duration = duration.negated();
            }
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let internal = duration.internal();
            let time_with_days = internal.time + i128::from(internal.date.days) * NS_PER_DAY;
            let (days, time) = plain_time::add_time(date_time.date_time.time, time_with_days);
            let date_duration = iso::DateDuration {
                days,
                ..internal.date
            };
            let date = relative::add_date(
                vm,
                date_time.calendar,
                date_time.date_time.date,
                date_duration,
                reject,
            )?;
            create(vm, IsoDateTime { date, time }, date_time.calendar)
        }
        Op::PlainDateTimeUntil | Op::PlainDateTimeSince => {
            let since = op == Op::PlainDateTimeSince;
            let date_time = this_date_time(vm, this, if since { "since" } else { "until" })?;
            let other = to_date_time(vm, arg(args, 0), Value::UNDEFINED)?;
            if other.calendar != date_time.calendar {
                return Err(
                    vm.throw_error(ErrorKind::Range, "the date-times have different calendars")
                );
            }
            let options = options_object(vm, arg(args, 1))?;
            let (largest, smallest, increment, mode) = difference_settings(
                vm,
                since,
                options,
                UnitGroup::DateTime,
                &[],
                Unit::Nanosecond,
                Unit::Day,
            )?;
            if date_time.date_time == other.date_time {
                return duration::create(vm, Duration::default());
            }
            let internal = relative::difference_with_rounding(
                vm,
                date_time.date_time,
                other.date_time,
                date_time.calendar,
                largest,
                increment,
                smallest,
                mode,
            )?;
            let mut result = duration::from_internal_record(internal, largest);
            if since {
                result = result.negated();
            }
            duration::create(vm, result)
        }
        Op::PlainDateTimeRound => {
            let date_time = this_date_time(vm, this, "round")?;
            let (increment, mode, smallest) = plain_time::round_options(vm, arg(args, 0), true)?;
            let increment = i128::from(increment) * smallest.nanoseconds();
            let result = round_date_time(date_time.date_time, increment, mode);
            create(vm, result, date_time.calendar)
        }
        Op::PlainDateTimeEquals => {
            let date_time = this_date_time(vm, this, "equals")?;
            let other = to_date_time(vm, arg(args, 0), Value::UNDEFINED)?;
            Ok(Value::bool(date_time == other))
        }
        Op::PlainDateTimeToString => {
            let date_time = this_date_time(vm, this, "toString")?;
            let options = options_object(vm, arg(args, 0))?;
            let show = show_calendar_option(vm, options)?;
            let (precision, increment, mode) = string_precision(vm, options)?;
            let rounded = round_date_time(date_time.date_time, increment, mode);
            if !iso::date_time_within_limits(rounded) {
                return Err(
                    vm.throw_error(ErrorKind::Range, "the rounded date-time is out of range")
                );
            }
            let rounded = PlainDateTime {
                date_time: rounded,
                ..date_time
            };
            string_value(vm, &to_string(rounded, precision, show))
        }
        Op::PlainDateTimeToJson | Op::PlainDateTimeToLocaleString => {
            let method = if op == Op::PlainDateTimeToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let date_time = this_date_time(vm, this, method)?;
            let text = to_string(
                date_time,
                Precision::Seconds(None),
                super::ShowCalendar::Auto,
            );
            string_value(vm, &text)
        }
        Op::PlainDateTimeValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.PlainDateTime has no primitive value; use Temporal.PlainDateTime.compare",
        )),
        Op::PlainDateTimeToPlainDate => {
            let date_time = this_date_time(vm, this, "toPlainDate")?;
            plain_date::create(vm, date_time.date_time.date, date_time.calendar)
        }
        Op::PlainDateTimeToPlainTime => {
            let date_time = this_date_time(vm, this, "toPlainTime")?;
            plain_time::create(vm, date_time.date_time.time)
        }
        _ => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
            "not a Temporal.PlainDateTime function",
        ))),
    }
}
