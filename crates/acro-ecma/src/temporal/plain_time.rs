//! Temporal.PlainTime: a wall-clock time without a date or time zone, and the time helpers
//! PlainDateTime shares (time records from property bags, rounding a time of day, and the
//! precision of time strings).

use super::calendar;
use super::duration;
use super::iso::Time;
use super::parse;
use super::plain_date::difference_settings;
use super::{
    NS_PER_DAY, Op, PLAIN_TIME, RoundingMode, Unit, UnitGroup, UnitOption, alloc,
    fractional_second_digits_option, get, incompatible, options_object, options_with,
    overflow_option, round_to_increment, rounding_increment_option, rounding_mode_option, slots,
    string_value, to_integer_with_truncation, unit_option, validate_increment, validate_unit,
};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// The time fields in the order a property bag is read: alphabetical, mapped to their index
/// in hour-to-nanosecond order.
const TIME_FIELDS: [(&str, usize); 6] = [
    ("hour", 0),
    ("microsecond", 4),
    ("millisecond", 3),
    ("minute", 1),
    ("nanosecond", 5),
    ("second", 2),
];

/// CreateTemporalTime with the realm's prototype.
pub(crate) fn create(vm: &mut Vm, time: Time) -> VmResult<Value> {
    alloc(
        vm,
        PLAIN_TIME,
        &[
            f64::from(time.hour),
            f64::from(time.minute),
            f64::from(time.second),
            f64::from(time.millisecond),
            f64::from(time.microsecond),
            f64::from(time.nanosecond),
        ],
    )
}

/// The time of a Temporal.PlainTime, or `None` for any other value.
pub(crate) fn read(vm: &Vm, value: Value) -> VmResult<Option<Time>> {
    Ok(slots::<6>(vm, value, PLAIN_TIME)?.map(|slots| Time {
        hour: slots[0] as u8,
        minute: slots[1] as u8,
        second: slots[2] as u8,
        millisecond: slots[3] as u16,
        microsecond: slots[4] as u16,
        nanosecond: slots[5] as u16,
    }))
}

fn this_time(vm: &mut Vm, this: Value, method: &str) -> VmResult<Time> {
    match read(vm, this)? {
        Some(time) => Ok(time),
        None => Err(incompatible(vm, "PlainTime", method)),
    }
}

/// ToTemporalTimeRecord: the time fields a property bag gives, as (hour, minute, second,
/// millisecond, microsecond, nanosecond); a TypeError when it gives none.
pub(crate) fn time_record(vm: &mut Vm, item: Value) -> VmResult<[Option<f64>; 6]> {
    let mut fields = [None; 6];
    for (name, index) in TIME_FIELDS {
        let value = get(vm, item, name)?;
        if !value.is_undefined() {
            fields[index] = Some(to_integer_with_truncation(vm, value)?);
        }
    }
    if fields.iter().all(Option::is_none) {
        return Err(vm.throw_error(ErrorKind::Type, "a time-like object needs a time field"));
    }
    Ok(fields)
}

/// RegulateTime on (hour, minute, second, millisecond, microsecond, nanosecond).
pub(crate) fn regulate(vm: &mut Vm, fields: [f64; 6], reject: bool) -> VmResult<Time> {
    let bag = calendar::Fields {
        hour: Some(fields[0]),
        minute: Some(fields[1]),
        second: Some(fields[2]),
        millisecond: Some(fields[3]),
        microsecond: Some(fields[4]),
        nanosecond: Some(fields[5]),
        ..calendar::Fields::default()
    };
    calendar::regulate_time(vm, &bag, reject)
}

/// The fields of a time, in hour-to-nanosecond order.
pub(crate) fn time_fields(time: Time) -> [f64; 6] {
    [
        f64::from(time.hour),
        f64::from(time.minute),
        f64::from(time.second),
        f64::from(time.millisecond),
        f64::from(time.microsecond),
        f64::from(time.nanosecond),
    ]
}

/// ToTemporalTime: a time from a Temporal object, a property bag or a string, reading
/// `options` (its overflow) where the algorithm does.
pub(crate) fn to_time(vm: &mut Vm, item: Value, options: Value) -> VmResult<Time> {
    if item.as_object().is_some() {
        if let Some(time) = read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(time);
        }
        if let Some(date_time) = super::plain_date_time::read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(date_time.date_time.time);
        }
        if let Some(zoned) = super::zoned_date_time::read(vm, item)? {
            let options = options_object(vm, options)?;
            overflow_option(vm, options)?;
            return Ok(zoned.wall().time);
        }
        let fields = time_record(vm, item)?;
        let options = options_object(vm, options)?;
        let reject = overflow_option(vm, options)?;
        return regulate(vm, fields.map(|field| field.unwrap_or(0.0)), reject);
    }
    if item.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal.PlainTime, time string or property bag is required",
        ));
    }
    let text = vm.coerce_js_string(item)?.to_rust_string();
    let Some(parsed) = parse::parse_time(&text) else {
        let message = format!("{text:?} is not a valid time string");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    // A time string's calendar annotation is syntax only: no calendar applies to a time.
    let options = options_object(vm, options)?;
    overflow_option(vm, options)?;
    parsed
        .time
        .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal("parsed time")))
}

/// RoundTime: the time of day rounded to `increment` nanoseconds, and the days it carries
/// into (0 or 1).
pub(crate) fn round_time(time: Time, increment: i128, mode: RoundingMode) -> (i64, Time) {
    let rounded = round_to_increment(time.nanoseconds(), increment, mode);
    (
        rounded.div_euclid(NS_PER_DAY) as i64,
        Time::from_nanoseconds(rounded.rem_euclid(NS_PER_DAY)),
    )
}

/// The precision of a time string: minutes only, or seconds with a digit count (`None` for
/// "auto").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Precision {
    Minute,
    Seconds(Option<u8>),
}

/// The options of a toString that prints a time: the precision, and the rounding to apply
/// as (increment in nanoseconds, mode) (ToSecondsStringPrecisionRecord).
pub(crate) fn string_precision(
    vm: &mut Vm,
    options: Value,
) -> VmResult<(Precision, i128, RoundingMode)> {
    let (digits, mode, smallest) = string_precision_options(vm, options)?;
    resolve_precision(vm, digits, mode, smallest)
}

/// Reads the precision options of a toString in alphabetical order: fractionalSecondDigits,
/// roundingMode and smallestUnit.
pub(crate) fn string_precision_options(
    vm: &mut Vm,
    options: Value,
) -> VmResult<(Option<u8>, RoundingMode, UnitOption)> {
    let digits = fractional_second_digits_option(vm, options)?;
    let mode = rounding_mode_option(vm, options, RoundingMode::Trunc)?;
    let smallest = unit_option(vm, options, "smallestUnit")?;
    Ok((digits, mode, smallest))
}

/// Validates the precision options a toString read, and gives the precision with its rounding
/// as (increment in nanoseconds, mode).
pub(crate) fn resolve_precision(
    vm: &mut Vm,
    digits: Option<u8>,
    mode: RoundingMode,
    smallest: UnitOption,
) -> VmResult<(Precision, i128, RoundingMode)> {
    validate_unit(vm, smallest, UnitGroup::Time, false)?;
    if smallest == UnitOption::Unit(Unit::Hour) {
        return Err(vm.throw_error(ErrorKind::Range, "smallestUnit cannot be hours"));
    }
    let (precision, increment) = match smallest {
        UnitOption::Unit(Unit::Minute) => (Precision::Minute, Unit::Minute.nanoseconds()),
        UnitOption::Unit(Unit::Second) => (Precision::Seconds(Some(0)), 1_000_000_000),
        UnitOption::Unit(Unit::Millisecond) => (Precision::Seconds(Some(3)), 1_000_000),
        UnitOption::Unit(Unit::Microsecond) => (Precision::Seconds(Some(6)), 1_000),
        UnitOption::Unit(_) => (Precision::Seconds(Some(9)), 1),
        UnitOption::Unset | UnitOption::Auto => match digits {
            None => (Precision::Seconds(None), 1),
            Some(count) => (
                Precision::Seconds(Some(count)),
                10i128.pow(9 - u32::from(count)),
            ),
        },
    };
    Ok((precision, increment, mode))
}

/// TimeRecordToString.
pub(crate) fn format_time(time: Time, precision: Precision) -> String {
    let mut text = format!("{:02}:{:02}", time.hour, time.minute);
    let Precision::Seconds(digits) = precision else {
        return text;
    };
    text.push_str(&format!(":{:02}", time.second));
    let fraction = time.nanoseconds() % 1_000_000_000;
    let all = format!("{fraction:09}");
    match digits {
        None if fraction == 0 => {}
        None => {
            text.push('.');
            text.push_str(all.trim_end_matches('0'));
        }
        Some(0) => {}
        Some(count) => {
            text.push('.');
            text.push_str(&all[..usize::from(count)]);
        }
    }
    text
}

/// Which units a round accepts, and how its increment is limited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoundLimit {
    /// Time units; the increment divides the next larger unit (PlainTime).
    Time,
    /// Time units or a day; a day's increment is 1 (PlainDateTime).
    TimeOrDay,
    /// Time units; the increment divides a day, inclusive (Instant).
    Day,
}

/// The options of a round: (increment, mode, smallest unit), where the smallest unit is
/// required and limited to the time units (and a day for PlainDateTime).
pub(crate) fn round_options(
    vm: &mut Vm,
    round_to: Value,
    allow_day: bool,
) -> VmResult<(u64, RoundingMode, Unit)> {
    let limit = if allow_day {
        RoundLimit::TimeOrDay
    } else {
        RoundLimit::Time
    };
    round_options_for(vm, round_to, limit)
}

/// The options of a round, with the units and increments `limit` allows.
pub(crate) fn round_options_for(
    vm: &mut Vm,
    round_to: Value,
    limit: RoundLimit,
) -> VmResult<(u64, RoundingMode, Unit)> {
    if round_to.is_undefined() {
        return Err(vm.throw_error(ErrorKind::Type, "round requires options"));
    }
    let options = if round_to.as_string().is_some() {
        options_with(vm, "smallestUnit", round_to)?
    } else {
        options_object(vm, round_to)?
    };
    let increment = rounding_increment_option(vm, options)?;
    let mode = rounding_mode_option(vm, options, RoundingMode::HalfExpand)?;
    let smallest = unit_option(vm, options, "smallestUnit")?;
    if !(limit == RoundLimit::TimeOrDay && smallest == UnitOption::Unit(Unit::Day)) {
        validate_unit(vm, smallest, UnitGroup::Time, false)?;
    }
    let UnitOption::Unit(smallest) = smallest else {
        return Err(vm.throw_error(ErrorKind::Range, "smallestUnit is required"));
    };
    if limit == RoundLimit::Day {
        // ValidateTemporalRoundingIncrement with the inclusive maximum of a day in the unit.
        let maximum = (NS_PER_DAY / smallest.nanoseconds()) as u64;
        if increment > maximum || !maximum.is_multiple_of(increment) {
            return Err(vm.throw_error(ErrorKind::Range, "roundingIncrement does not divide a day"));
        }
        return Ok((increment, mode, smallest));
    }
    // A day can only be rounded to an increment of 1 (ValidateTemporalRoundingIncrement with
    // the inclusive maximum of 1).
    match smallest.maximum_increment() {
        Some(maximum) => validate_increment(vm, increment, maximum)?,
        None if increment > 1 => {
            return Err(vm.throw_error(ErrorKind::Range, "roundingIncrement must be 1 for days"));
        }
        None => {}
    }
    Ok((increment, mode, smallest))
}

/// AddTime: the time `nanoseconds` after `time`, wrapping around midnight, and the days it
/// carries.
pub(crate) fn add_time(time: Time, nanoseconds: i128) -> (i64, Time) {
    let total = time.nanoseconds() + nanoseconds;
    (
        total.div_euclid(NS_PER_DAY) as i64,
        Time::from_nanoseconds(total.rem_euclid(NS_PER_DAY)),
    )
}

/// Runs the Temporal.PlainTime function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let getter = match op {
        Op::PlainTimeHour => Some(("hour", 0)),
        Op::PlainTimeMinute => Some(("minute", 1)),
        Op::PlainTimeSecond => Some(("second", 2)),
        Op::PlainTimeMillisecond => Some(("millisecond", 3)),
        Op::PlainTimeMicrosecond => Some(("microsecond", 4)),
        Op::PlainTimeNanosecond => Some(("nanosecond", 5)),
        _ => None,
    };
    if let Some((name, index)) = getter {
        let time = this_time(vm, this, name)?;
        return Ok(Value::number(time_fields(time)[index]));
    }
    match op {
        Op::PlainTimeCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.PlainTime requires 'new'",
                ));
            }
            let mut fields = [0.0; 6];
            for (index, field) in fields.iter_mut().enumerate() {
                let value = arg(args, index);
                if !value.is_undefined() {
                    *field = to_integer_with_truncation(vm, value)?;
                }
            }
            let time = regulate(vm, fields, true)?;
            create(vm, time)
        }
        Op::PlainTimeFrom => {
            let time = to_time(vm, arg(args, 0), arg(args, 1))?;
            create(vm, time)
        }
        Op::PlainTimeCompare => {
            let one = to_time(vm, arg(args, 0), Value::UNDEFINED)?;
            let two = to_time(vm, arg(args, 1), Value::UNDEFINED)?;
            Ok(Value::number(f64::from(one.cmp(&two) as i8)))
        }
        Op::PlainTimeWith => {
            let time = this_time(vm, this, "with")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "with requires a property bag"));
            }
            calendar::reject_temporal_like(vm, item)?;
            let partial = time_record(vm, item)?;
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let current = time_fields(time);
            let mut fields = [0.0; 6];
            for index in 0..6 {
                fields[index] = partial[index].unwrap_or(current[index]);
            }
            let result = regulate(vm, fields, reject)?;
            create(vm, result)
        }
        Op::PlainTimeAdd | Op::PlainTimeSubtract => {
            let subtract = op == Op::PlainTimeSubtract;
            let time = this_time(vm, this, if subtract { "subtract" } else { "add" })?;
            let mut duration = duration::to_duration(vm, arg(args, 0))?;
            if subtract {
                duration = duration.negated();
            }
            let (_, result) = add_time(time, duration.internal().time);
            create(vm, result)
        }
        Op::PlainTimeUntil | Op::PlainTimeSince => {
            let since = op == Op::PlainTimeSince;
            let time = this_time(vm, this, if since { "since" } else { "until" })?;
            let other = to_time(vm, arg(args, 0), Value::UNDEFINED)?;
            let options = options_object(vm, arg(args, 1))?;
            let (largest, smallest, increment, mode) = difference_settings(
                vm,
                since,
                options,
                UnitGroup::Time,
                &[],
                Unit::Nanosecond,
                Unit::Hour,
            )?;
            let difference = other.nanoseconds() - time.nanoseconds();
            let rounded = round_to_increment(
                difference,
                smallest.nanoseconds() * i128::from(increment),
                mode,
            );
            let mut result = duration::from_internal([0.0; 4], rounded, largest);
            if since {
                result = result.negated();
            }
            duration::create(vm, result)
        }
        Op::PlainTimeRound => {
            let time = this_time(vm, this, "round")?;
            let (increment, mode, smallest) = round_options(vm, arg(args, 0), false)?;
            let increment = i128::from(increment) * smallest.nanoseconds();
            let (_, result) = round_time(time, increment, mode);
            create(vm, result)
        }
        Op::PlainTimeEquals => {
            let time = this_time(vm, this, "equals")?;
            let other = to_time(vm, arg(args, 0), Value::UNDEFINED)?;
            Ok(Value::bool(time == other))
        }
        Op::PlainTimeToString => {
            let time = this_time(vm, this, "toString")?;
            let options = options_object(vm, arg(args, 0))?;
            let (precision, increment, mode) = string_precision(vm, options)?;
            let (_, rounded) = round_time(time, increment, mode);
            string_value(vm, &format_time(rounded, precision))
        }
        Op::PlainTimeToJson | Op::PlainTimeToLocaleString => {
            let method = if op == Op::PlainTimeToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let time = this_time(vm, this, method)?;
            string_value(vm, &format_time(time, Precision::Seconds(None)))
        }
        Op::PlainTimeValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.PlainTime has no primitive value; use Temporal.PlainTime.compare",
        )),
        _ => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
            "not a Temporal.PlainTime function",
        ))),
    }
}
