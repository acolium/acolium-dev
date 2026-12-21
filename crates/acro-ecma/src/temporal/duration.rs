//! Temporal.Duration: ten signed integer fields from years to nanoseconds. Durations whose
//! largest unit is a calendar unit (years, months, weeks) need a relative date for any
//! arithmetic; the rest is exact time arithmetic in nanoseconds with 24-hour days.

use super::calendar::{self, FieldSet};
use super::iso::{DateDuration, IsoDateTime, Time};
use super::parse::{self, Offset};
use super::plain_date::{self, PlainDate};
use super::relative::{self, InternalDuration, TIME_LIMIT};
use super::zoned_date_time::{self, OffsetBehaviour, OffsetOption, Zone, ZonedDateTime};
use super::{
    DURATION, NS_PER_DAY, Op, RoundingMode, Unit, UnitGroup, UnitOption, alloc,
    fractional_second_digits_option, get, incompatible, options_object, options_with,
    rational_to_f64, round_to_increment, rounding_increment_option, rounding_mode_option, slots,
    string_value, to_integer_if_integral, unit_option, validate_increment, validate_unit,
};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// The field names, in field order from years to nanoseconds.
const FIELD_NAMES: [&str; 10] = [
    "years",
    "months",
    "weeks",
    "days",
    "hours",
    "minutes",
    "seconds",
    "milliseconds",
    "microseconds",
    "nanoseconds",
];

/// The field indexes in alphabetical order of their names, the order in which a property bag
/// is read.
const ALPHABETICAL: [usize; 10] = [3, 4, 8, 7, 5, 1, 9, 6, 2, 0];

/// The nanoseconds in one of each time field from hours to nanoseconds.
const TIME_UNIT_NS: [i128; 6] = [
    3_600_000_000_000,
    60_000_000_000,
    1_000_000_000,
    1_000_000,
    1_000,
    1,
];

/// A Duration Record: the fields as the Numbers a Temporal.Duration holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Duration {
    pub(crate) fields: [f64; 10],
}

/// An exact integer from an integral Number, or `None` when it is too large to matter: any
/// such field already makes a duration invalid.
fn exact(value: f64) -> Option<i128> {
    (value.abs() < 1e38).then_some(value as i128)
}

impl Duration {
    /// DurationSign.
    pub(crate) fn sign(&self) -> i32 {
        for &field in &self.fields {
            if field > 0.0 {
                return 1;
            }
            if field < 0.0 {
                return -1;
            }
        }
        0
    }

    /// IsValidDuration.
    pub(crate) fn is_valid(&self) -> bool {
        let positive = self.fields.iter().any(|&field| field > 0.0);
        let negative = self.fields.iter().any(|&field| field < 0.0);
        if positive && negative {
            return false;
        }
        if self.fields.iter().any(|field| !field.is_finite()) {
            return false;
        }
        if self.fields[..3]
            .iter()
            .any(|field| field.abs() >= 4_294_967_296.0)
        {
            return false;
        }
        self.checked_total_ns()
            .is_some_and(|total| total.abs() < TIME_LIMIT)
    }

    /// Days and time fields as exact nanoseconds with 24-hour days, or `None` on overflow.
    fn checked_total_ns(&self) -> Option<i128> {
        let mut total = exact(self.fields[3])?.checked_mul(NS_PER_DAY)?;
        for (index, unit) in TIME_UNIT_NS.iter().enumerate() {
            let part = exact(self.fields[4 + index])?.checked_mul(*unit)?;
            total = total.checked_add(part)?;
        }
        Some(total)
    }

    /// TimeDurationFromComponents of the hours through nanoseconds of a valid duration.
    fn time_ns(&self) -> i128 {
        TIME_UNIT_NS
            .iter()
            .enumerate()
            .map(|(index, unit)| self.fields[4 + index] as i128 * unit)
            .sum()
    }

    /// The time part of ToInternalDurationRecordWith24HourDays.
    fn time_with_days(&self) -> i128 {
        self.time_ns() + self.fields[3] as i128 * NS_PER_DAY
    }

    /// DefaultTemporalLargestUnit.
    pub(crate) fn largest_unit(&self) -> Unit {
        let index = self.fields.iter().position(|&field| field != 0.0);
        index.map_or(Unit::Nanosecond, |index| Unit::ALL[index])
    }

    /// ToInternalDurationRecord.
    pub(crate) fn internal(&self) -> InternalDuration {
        InternalDuration {
            date: DateDuration {
                years: self.fields[0] as i64,
                months: self.fields[1] as i64,
                weeks: self.fields[2] as i64,
                days: self.fields[3] as i64,
            },
            time: self.time_ns(),
        }
    }

    /// ToDateDurationRecordWithoutTime: the date fields, with the time part as whole days.
    pub(crate) fn date_duration_without_time(&self) -> DateDuration {
        DateDuration {
            years: self.fields[0] as i64,
            months: self.fields[1] as i64,
            weeks: self.fields[2] as i64,
            days: (self.time_with_days() / NS_PER_DAY) as i64,
        }
    }

    pub(crate) fn negated(&self) -> Duration {
        Duration {
            fields: self.fields.map(|field| -field + 0.0),
        }
    }
}

/// TemporalDurationFromInternal on an Internal Duration Record.
pub(crate) fn from_internal_record(internal: InternalDuration, largest: Unit) -> Duration {
    let date = internal.date;
    let fields = [
        date.years as f64,
        date.months as f64,
        date.weeks as f64,
        date.days as f64,
    ];
    from_internal(fields, internal.time, largest)
}

/// TemporalDurationFromInternal: the date fields, plus `time` balanced up to `largest`.
pub(crate) fn from_internal(date: [f64; 4], time: i128, largest: Unit) -> Duration {
    let sign = time.signum();
    let mut parts = [0i128; 7];
    let mut rest = time.abs();
    // From nanoseconds up: the modulus that carries into the next larger field.
    let carries: [(Unit, i128); 6] = [
        (Unit::Microsecond, 1000),
        (Unit::Millisecond, 1000),
        (Unit::Second, 1000),
        (Unit::Minute, 60),
        (Unit::Hour, 60),
        (Unit::Day, 24),
    ];
    let mut slot = 6;
    for (unit, modulus) in carries {
        if largest > unit {
            break;
        }
        parts[slot] = rest % modulus;
        rest /= modulus;
        slot -= 1;
    }
    parts[slot] = rest;
    let signed = |part: i128| (part * sign) as f64 + 0.0;
    Duration {
        fields: [
            date[0],
            date[1],
            date[2],
            date[3] + signed(parts[0]),
            signed(parts[1]),
            signed(parts[2]),
            signed(parts[3]),
            signed(parts[4]),
            signed(parts[5]),
            signed(parts[6]),
        ],
    }
}

/// CreateTemporalDuration with the realm's %Temporal.Duration.prototype%.
pub(crate) fn create(vm: &mut Vm, duration: Duration) -> VmResult<Value> {
    if !duration.is_valid() {
        return Err(vm.throw_error(ErrorKind::Range, "invalid duration"));
    }
    alloc(vm, DURATION, &duration.fields)
}

/// The fields of a Temporal.Duration object, or `None` for any other value.
fn read(vm: &Vm, value: Value) -> VmResult<Option<Duration>> {
    Ok(slots::<10>(vm, value, DURATION)?.map(|fields| Duration { fields }))
}

fn this_duration(vm: &mut Vm, this: Value, method: &str) -> VmResult<Duration> {
    match read(vm, this)? {
        Some(duration) => Ok(duration),
        None => Err(incompatible(vm, "Duration", method)),
    }
}

/// The value of a relativeTo option.
#[derive(Clone, Copy, Debug)]
enum RelativeTo {
    Plain(PlainDate),
    Zoned(ZonedDateTime),
}

impl RelativeTo {
    fn plain(self) -> Option<PlainDate> {
        match self {
            RelativeTo::Plain(date) => Some(date),
            RelativeTo::Zoned(_) => None,
        }
    }
}

/// GetTemporalRelativeToOption. A time zone is UTC or a fixed offset, the only zones without
/// time zone data.
fn relative_to_option(vm: &mut Vm, options: Value) -> VmResult<Option<RelativeTo>> {
    let value = get(vm, options, "relativeTo")?;
    if value.is_undefined() {
        return Ok(None);
    }
    let (date, time, zone, behaviour, offset, calendar);
    if value.as_object().is_some() {
        if let Some(zoned) = zoned_date_time::read(vm, value)? {
            return Ok(Some(RelativeTo::Zoned(zoned)));
        }
        if let Some(date) = plain_date::read(vm, value)? {
            return Ok(Some(RelativeTo::Plain(date)));
        }
        if let Some(date_time) = super::plain_date_time::read(vm, value)? {
            return Ok(Some(RelativeTo::Plain(PlainDate {
                date: date_time.date_time.date,
                calendar: date_time.calendar,
            })));
        }
        calendar = calendar::calendar_with_iso_default(vm, value)?;
        let set = FieldSet::DATE
            .with(FieldSet::TIME)
            .with(FieldSet::OFFSET)
            .with(FieldSet::TIME_ZONE);
        let fields = calendar::prepare_fields(vm, calendar, value, set, false)?;
        date = calendar::date_from_fields(vm, calendar, &fields, false)?;
        time = Some(calendar::regulate_time(vm, &fields, false)?);
        zone = fields.time_zone.as_deref().map(Zone::from_identifier);
        (behaviour, offset) = match fields.offset {
            Some(offset) => (OffsetBehaviour::Option, i128::from(offset)),
            None => (OffsetBehaviour::Wall, 0),
        };
    } else {
        if value.as_string().is_none() {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "relativeTo must be a Temporal object, property bag or string",
            ));
        }
        let text = vm.coerce_js_string(value)?.to_rust_string();
        let parsed = match parse::parse_date_time(&text) {
            Some(parsed) if parsed.time_zone.is_some() || parsed.offset != Some(Offset::Z) => {
                parsed
            }
            _ => {
                let message = format!("{text:?} is not a valid relativeTo string");
                return Err(vm.throw_error(ErrorKind::Range, &message));
            }
        };
        zone = match &parsed.time_zone {
            Some(annotation) => {
                let annotation = string_value(vm, annotation)?;
                Some(zoned_date_time::to_zone(vm, annotation)?)
            }
            None => None,
        };
        (behaviour, offset) = match parsed.offset {
            Some(Offset::Z) => (OffsetBehaviour::Exact, 0),
            Some(Offset::Numeric { nanoseconds, .. }) => {
                (OffsetBehaviour::Option, i128::from(nanoseconds))
            }
            None => (OffsetBehaviour::Wall, 0),
        };
        calendar = calendar::parsed_calendar(vm, &parsed)?;
        date = parsed.date.ok_or(crate::vm::Exn::Internal("parsed date"))?;
        time = parsed.time;
    }
    let Some(zone) = zone else {
        if !date.within_limits() {
            return Err(vm.throw_error(ErrorKind::Range, "relativeTo is out of range"));
        }
        return Ok(Some(RelativeTo::Plain(PlainDate { date, calendar })));
    };
    let nanoseconds = zoned_date_time::interpret(
        vm,
        date,
        time,
        behaviour,
        offset,
        zone,
        OffsetOption::Reject,
    )?;
    Ok(Some(RelativeTo::Zoned(ZonedDateTime {
        nanoseconds,
        zone,
        calendar,
    })))
}

/// AddZonedDateTime of a duration to a zoned relativeTo, with "constrain".
fn zoned_target(vm: &mut Vm, duration: &Duration, zoned: ZonedDateTime) -> VmResult<i128> {
    zoned_date_time::add(vm, zoned, duration, false)
}

/// The start and end of a duration relative to a PlainDate, at midnight and at the time the
/// duration reaches.
fn relative_span(
    vm: &mut Vm,
    duration: &Duration,
    relative_to: PlainDate,
) -> VmResult<(IsoDateTime, IsoDateTime)> {
    let internal = duration.internal();
    let days = internal.time.div_euclid(NS_PER_DAY);
    let time = Time::from_nanoseconds(internal.time.rem_euclid(NS_PER_DAY));
    let date_duration = DateDuration {
        days: internal.date.days + days as i64,
        ..internal.date
    };
    let target = relative::add_date(
        vm,
        relative_to.calendar,
        relative_to.date,
        date_duration,
        false,
    )?;
    let start = IsoDateTime {
        date: relative_to.date,
        time: Time::default(),
    };
    Ok((start, IsoDateTime { date: target, time }))
}

/// DateDurationDays.
fn date_duration_days(vm: &mut Vm, date: DateDuration, relative_to: PlainDate) -> VmResult<i64> {
    let years_months_weeks = DateDuration { days: 0, ..date };
    if years_months_weeks.sign() == 0 {
        return Ok(date.days);
    }
    let later = relative::add_date(
        vm,
        relative_to.calendar,
        relative_to.date,
        years_months_weeks,
        false,
    )?;
    Ok(date.days + later.epoch_days() - relative_to.date.epoch_days())
}

/// ToTemporalPartialDurationRecord: the fields a property bag gives, read in alphabetical
/// order; a TypeError when it is not an object or gives none.
fn partial(vm: &mut Vm, item: Value) -> VmResult<[Option<f64>; 10]> {
    if item.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "a duration-like object is required"));
    }
    let mut fields = [None; 10];
    for index in ALPHABETICAL {
        let value = get(vm, item, FIELD_NAMES[index])?;
        if !value.is_undefined() {
            fields[index] = Some(to_integer_if_integral(vm, value)?);
        }
    }
    if fields.iter().all(Option::is_none) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a duration-like object needs at least one duration field",
        ));
    }
    Ok(fields)
}

/// ToTemporalDuration: a validated Duration Record of a Temporal.Duration, a duration string
/// or a property bag.
pub(crate) fn to_duration(vm: &mut Vm, item: Value) -> VmResult<Duration> {
    if let Some(duration) = read(vm, item)? {
        return Ok(duration);
    }
    let duration = if item.as_object().is_some() {
        let mut duration = Duration::default();
        for (field, given) in duration.fields.iter_mut().zip(partial(vm, item)?) {
            *field = given.unwrap_or(0.0);
        }
        duration
    } else {
        let Some(_) = item.as_string() else {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "a Temporal.Duration, duration string or property bag is required",
            ));
        };
        let text = vm.coerce_js_string(item)?.to_rust_string();
        match parse(&text) {
            Some(duration) => duration,
            None => {
                let message = format!("invalid duration string {text:?}");
                return Err(vm.throw_error(ErrorKind::Range, &message));
            }
        }
    };
    if !duration.is_valid() {
        return Err(vm.throw_error(ErrorKind::Range, "invalid duration"));
    }
    Ok(duration)
}

/// RoundTimeDuration with an increment in nanoseconds, and a RangeError past maxTimeDuration.
fn round_time(vm: &mut Vm, time: i128, increment: i128, mode: RoundingMode) -> VmResult<i128> {
    let rounded = round_to_increment(time, increment, mode);
    if rounded.abs() >= TIME_LIMIT {
        return Err(vm.throw_error(ErrorKind::Range, "rounded duration is out of range"));
    }
    Ok(rounded)
}

/// TemporalDurationToString with a digit count, or `None` for "auto".
fn to_string(duration: &Duration, precision: Option<u8>) -> String {
    let fields = &duration.fields;
    let magnitude = |value: f64| format!("{}", value.abs() as i128);
    let mut date = String::new();
    for (index, designator) in ["Y", "M", "W", "D"].iter().enumerate() {
        if fields[index] != 0.0 {
            date.push_str(&magnitude(fields[index]));
            date.push_str(designator);
        }
    }
    let mut time = String::new();
    for (index, designator) in [(4, "H"), (5, "M")] {
        if fields[index] != 0.0 {
            time.push_str(&magnitude(fields[index]));
            time.push_str(designator);
        }
    }
    let zero_minutes_and_higher = duration.largest_unit() >= Unit::Second;
    let seconds: i128 = (0..4)
        .map(|index| fields[6 + index] as i128 * TIME_UNIT_NS[2 + index])
        .sum::<i128>()
        .abs();
    if seconds != 0 || zero_minutes_and_higher || precision.is_some() {
        time.push_str(&(seconds / 1_000_000_000).to_string());
        time.push_str(&fractional_seconds(seconds % 1_000_000_000, precision));
        time.push('S');
    }
    let mut result = String::new();
    if duration.sign() < 0 {
        result.push('-');
    }
    result.push('P');
    result.push_str(&date);
    if !time.is_empty() {
        result.push('T');
        result.push_str(&time);
    }
    result
}

/// FormatFractionalSeconds.
fn fractional_seconds(nanoseconds: i128, precision: Option<u8>) -> String {
    let digits = format!("{nanoseconds:09}");
    match precision {
        None if nanoseconds == 0 => String::new(),
        None => format!(".{}", digits.trim_end_matches('0')),
        Some(0) => String::new(),
        Some(count) => format!(".{}", &digits[..usize::from(count)]),
    }
}

/// Runs the Temporal.Duration function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let getter_field = |op: Op| match op {
        Op::DurationYears => Some(0),
        Op::DurationMonths => Some(1),
        Op::DurationWeeks => Some(2),
        Op::DurationDays => Some(3),
        Op::DurationHours => Some(4),
        Op::DurationMinutes => Some(5),
        Op::DurationSeconds => Some(6),
        Op::DurationMilliseconds => Some(7),
        Op::DurationMicroseconds => Some(8),
        Op::DurationNanoseconds => Some(9),
        _ => None,
    };
    if let Some(index) = getter_field(op) {
        let duration = this_duration(vm, this, FIELD_NAMES[index])?;
        return Ok(Value::number(duration.fields[index]));
    }
    match op {
        Op::DurationCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.Duration requires 'new'",
                ));
            }
            let mut duration = Duration::default();
            for (index, field) in duration.fields.iter_mut().enumerate() {
                let value = arg(args, index);
                if !value.is_undefined() {
                    *field = to_integer_if_integral(vm, value)?;
                }
            }
            create(vm, duration)
        }
        Op::DurationFrom => {
            let duration = to_duration(vm, arg(args, 0))?;
            create(vm, duration)
        }
        Op::DurationCompare => compare(vm, args),
        Op::DurationSign => {
            let duration = this_duration(vm, this, "sign")?;
            Ok(Value::number(f64::from(duration.sign())))
        }
        Op::DurationBlank => {
            let duration = this_duration(vm, this, "blank")?;
            Ok(Value::bool(duration.sign() == 0))
        }
        Op::DurationWith => {
            let mut duration = this_duration(vm, this, "with")?;
            let given = partial(vm, arg(args, 0))?;
            for (field, given) in duration.fields.iter_mut().zip(given) {
                if let Some(value) = given {
                    *field = value;
                }
            }
            create(vm, duration)
        }
        Op::DurationNegated => {
            let duration = this_duration(vm, this, "negated")?;
            create(vm, duration.negated())
        }
        Op::DurationAbs => {
            let duration = this_duration(vm, this, "abs")?;
            let fields = duration.fields.map(f64::abs);
            create(vm, Duration { fields })
        }
        Op::DurationAdd | Op::DurationSubtract => {
            let method = if op == Op::DurationAdd {
                "add"
            } else {
                "subtract"
            };
            let duration = this_duration(vm, this, method)?;
            add(vm, duration, arg(args, 0), op == Op::DurationSubtract)
        }
        Op::DurationRound => {
            let duration = this_duration(vm, this, "round")?;
            round(vm, duration, arg(args, 0))
        }
        Op::DurationTotal => {
            let duration = this_duration(vm, this, "total")?;
            total(vm, duration, arg(args, 0))
        }
        Op::DurationToString => {
            let duration = this_duration(vm, this, "toString")?;
            let text = duration_to_string_with_options(vm, duration, arg(args, 0))?;
            string_value(vm, &text)
        }
        Op::DurationToJson | Op::DurationToLocaleString => {
            let method = if op == Op::DurationToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let duration = this_duration(vm, this, method)?;
            let text = to_string(&duration, None);
            string_value(vm, &text)
        }
        Op::DurationValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.Duration has no primitive value; use Temporal.Duration.compare",
        )),
        _ => Err(crate::vm::Exn::Internal("not a Temporal.Duration function")),
    }
}

/// Temporal.Duration.compare.
fn compare(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let one = to_duration(vm, arg(args, 0))?;
    let two = to_duration(vm, arg(args, 1))?;
    let options = options_object(vm, arg(args, 2))?;
    let relative_to = relative_to_option(vm, options)?;
    if one == two {
        return Ok(Value::number(0.0));
    }
    if let Some(RelativeTo::Zoned(zoned)) = relative_to {
        if one.largest_unit().is_date() || two.largest_unit().is_date() {
            let after_one = zoned_target(vm, &one, zoned)?;
            let after_two = zoned_target(vm, &two, zoned)?;
            return Ok(Value::number(f64::from(after_one.cmp(&after_two) as i8)));
        }
    }
    let (internal_one, internal_two) = (one.internal(), two.internal());
    let (days_one, days_two) =
        if one.largest_unit().is_calendar() || two.largest_unit().is_calendar() {
            let Some(relative_to) = relative_to.and_then(RelativeTo::plain) else {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "comparing durations with years, months or weeks needs relativeTo",
                ));
            };
            (
                date_duration_days(vm, internal_one.date, relative_to)?,
                date_duration_days(vm, internal_two.date, relative_to)?,
            )
        } else {
            (internal_one.date.days, internal_two.date.days)
        };
    let time_one = internal_one.time + i128::from(days_one) * NS_PER_DAY;
    let time_two = internal_two.time + i128::from(days_two) * NS_PER_DAY;
    if time_one.abs() >= TIME_LIMIT || time_two.abs() >= TIME_LIMIT {
        return Err(vm.throw_error(ErrorKind::Range, "duration is out of range"));
    }
    let order = time_one.cmp(&time_two);
    Ok(Value::number(f64::from(order as i8)))
}

/// AddDurations.
fn add(vm: &mut Vm, duration: Duration, other: Value, subtract: bool) -> VmResult<Value> {
    let mut other = to_duration(vm, other)?;
    if subtract {
        other = other.negated();
    }
    let largest = duration.largest_unit().min(other.largest_unit());
    if largest.is_calendar() {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "adding durations with years, months or weeks needs a relative date",
        ));
    }
    let time = duration.time_with_days() + other.time_with_days();
    if time.abs() >= TIME_LIMIT {
        return Err(vm.throw_error(ErrorKind::Range, "duration sum is out of range"));
    }
    create(vm, from_internal([0.0; 4], time, largest))
}

/// Temporal.Duration.prototype.round.
fn round(vm: &mut Vm, duration: Duration, round_to: Value) -> VmResult<Value> {
    if round_to.is_undefined() {
        return Err(vm.throw_error(ErrorKind::Type, "round requires options"));
    }
    let options = if round_to.as_string().is_some() {
        options_with(vm, "smallestUnit", round_to)?
    } else {
        options_object(vm, round_to)?
    };
    let largest_option = unit_option(vm, options, "largestUnit")?;
    let relative_to = relative_to_option(vm, options)?;
    let increment = rounding_increment_option(vm, options)?;
    let mode = rounding_mode_option(vm, options, RoundingMode::HalfExpand)?;
    let smallest_option = unit_option(vm, options, "smallestUnit")?;
    validate_unit(vm, smallest_option, UnitGroup::DateTime, false)?;
    let smallest = match smallest_option {
        UnitOption::Unit(unit) => unit,
        _ => Unit::Nanosecond,
    };
    let existing = duration.largest_unit();
    let default_largest = existing.min(smallest);
    let largest = match largest_option {
        UnitOption::Unset | UnitOption::Auto => default_largest,
        UnitOption::Unit(unit) => unit,
    };
    if smallest_option == UnitOption::Unset && largest_option == UnitOption::Unset {
        return Err(vm.throw_error(ErrorKind::Range, "round needs smallestUnit or largestUnit"));
    }
    if largest > smallest {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "largestUnit must not be smaller than smallestUnit",
        ));
    }
    if let Some(maximum) = smallest.maximum_increment() {
        validate_increment(vm, increment, maximum)?;
    }
    if increment > 1 && largest != smallest && smallest <= Unit::Day {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "a date unit can be rounded to an increment only as the largest unit",
        ));
    }
    if let Some(RelativeTo::Zoned(zoned)) = relative_to {
        let target = zoned_target(vm, &duration, zoned)?;
        // DifferenceZonedDateTimeWithRounding.
        let internal = if largest.is_date() {
            let end = ZonedDateTime {
                nanoseconds: target,
                ..zoned
            };
            relative::difference_with_rounding(
                vm,
                zoned.wall(),
                end.wall(),
                zoned.calendar,
                largest,
                increment as i64,
                smallest,
                mode,
                Some(zoned.zone.offset()),
            )?
        } else {
            let time = round_time(
                vm,
                target - zoned.nanoseconds,
                i128::from(increment) * smallest.nanoseconds(),
                mode,
            )?;
            InternalDuration {
                date: DateDuration::default(),
                time,
            }
        };
        let largest = if largest.is_date() {
            Unit::Hour
        } else {
            largest
        };
        return create(vm, from_internal_record(internal, largest));
    }
    if let Some(RelativeTo::Plain(relative_to)) = relative_to {
        let (start, end) = relative_span(vm, &duration, relative_to)?;
        let internal = relative::difference_with_rounding(
            vm,
            start,
            end,
            relative_to.calendar,
            largest,
            increment as i64,
            smallest,
            mode,
            None,
        )?;
        return create(vm, from_internal_record(internal, largest));
    }
    if existing.is_calendar() || largest.is_calendar() {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "rounding durations with years, months or weeks needs relativeTo",
        ));
    }
    let time = duration.time_with_days();
    let increment = i128::from(increment);
    let (days, time) = if smallest == Unit::Day {
        let rounded = round_to_increment(time, increment * NS_PER_DAY, mode);
        let days = (rounded / NS_PER_DAY) as f64;
        let date_only = Duration {
            fields: [0.0, 0.0, 0.0, days, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        };
        if !date_only.is_valid() {
            return Err(vm.throw_error(ErrorKind::Range, "rounded duration is out of range"));
        }
        (days, 0)
    } else {
        (
            0.0,
            round_time(vm, time, increment * smallest.nanoseconds(), mode)?,
        )
    };
    create(vm, from_internal([0.0, 0.0, 0.0, days], time, largest))
}

/// Temporal.Duration.prototype.total.
fn total(vm: &mut Vm, duration: Duration, total_of: Value) -> VmResult<Value> {
    if total_of.is_undefined() {
        return Err(vm.throw_error(ErrorKind::Type, "total requires options"));
    }
    let options = if total_of.as_string().is_some() {
        options_with(vm, "unit", total_of)?
    } else {
        options_object(vm, total_of)?
    };
    let relative_to = relative_to_option(vm, options)?;
    let unit = match unit_option(vm, options, "unit")? {
        UnitOption::Unit(unit) => unit,
        UnitOption::Unset => {
            return Err(vm.throw_error(ErrorKind::Range, "total requires a unit"));
        }
        UnitOption::Auto => {
            return Err(vm.throw_error(ErrorKind::Range, "\"auto\" is not a unit to total"));
        }
    };
    if let Some(RelativeTo::Zoned(zoned)) = relative_to {
        let target = zoned_target(vm, &duration, zoned)?;
        // DifferenceZonedDateTimeWithTotal.
        let (numerator, denominator) = if unit.is_date() {
            let end = ZonedDateTime {
                nanoseconds: target,
                ..zoned
            };
            relative::difference_with_total(
                vm,
                zoned.wall(),
                end.wall(),
                zoned.calendar,
                unit,
                Some(zoned.zone.offset()),
            )?
        } else {
            (target - zoned.nanoseconds, unit.nanoseconds())
        };
        return Ok(Value::number(rational_to_f64(numerator, denominator)));
    }
    if let Some(RelativeTo::Plain(relative_to)) = relative_to {
        let (start, end) = relative_span(vm, &duration, relative_to)?;
        let (numerator, denominator) =
            relative::difference_with_total(vm, start, end, relative_to.calendar, unit, None)?;
        return Ok(Value::number(rational_to_f64(numerator, denominator)));
    }
    if duration.largest_unit().is_calendar() || unit.is_calendar() {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "totaling durations with years, months or weeks needs relativeTo",
        ));
    }
    let total = rational_to_f64(duration.time_with_days(), unit.nanoseconds());
    Ok(Value::number(total))
}

/// Temporal.Duration.prototype.toString with its options.
fn duration_to_string_with_options(
    vm: &mut Vm,
    duration: Duration,
    options: Value,
) -> VmResult<String> {
    let options = options_object(vm, options)?;
    let digits = fractional_second_digits_option(vm, options)?;
    let mode = rounding_mode_option(vm, options, RoundingMode::Trunc)?;
    let smallest = unit_option(vm, options, "smallestUnit")?;
    validate_unit(vm, smallest, UnitGroup::Time, false)?;
    if matches!(smallest, UnitOption::Unit(Unit::Hour | Unit::Minute)) {
        return Err(vm.throw_error(ErrorKind::Range, "smallestUnit must be seconds or smaller"));
    }
    // ToSecondsStringPrecisionRecord.
    let (precision, unit, increment) = match smallest {
        UnitOption::Unit(Unit::Second) => (Some(0), Unit::Second, 1),
        UnitOption::Unit(Unit::Millisecond) => (Some(3), Unit::Millisecond, 1),
        UnitOption::Unit(Unit::Microsecond) => (Some(6), Unit::Microsecond, 1),
        UnitOption::Unit(_) => (Some(9), Unit::Nanosecond, 1),
        UnitOption::Unset | UnitOption::Auto => match digits {
            None => (None, Unit::Nanosecond, 1),
            Some(0) => (Some(0), Unit::Second, 1),
            Some(count @ 1..=3) => (
                Some(count),
                Unit::Millisecond,
                10i128.pow(3 - u32::from(count)),
            ),
            Some(count @ 4..=6) => (
                Some(count),
                Unit::Microsecond,
                10i128.pow(6 - u32::from(count)),
            ),
            Some(count) => (
                Some(count),
                Unit::Nanosecond,
                10i128.pow(9 - u32::from(count)),
            ),
        },
    };
    if unit == Unit::Nanosecond && increment == 1 {
        return Ok(to_string(&duration, precision));
    }
    let time = round_time(vm, duration.time_ns(), increment * unit.nanoseconds(), mode)?;
    let largest = duration.largest_unit().min(Unit::Second);
    let date = [
        duration.fields[0],
        duration.fields[1],
        duration.fields[2],
        duration.fields[3],
    ];
    let rounded = from_internal(date, time, largest);
    if !rounded.is_valid() {
        return Err(vm.throw_error(ErrorKind::Range, "rounded duration is out of range"));
    }
    Ok(to_string(&rounded, precision))
}

// ------------------------------------------------------------------------------- parsing

/// ParseTemporalDurationString: the Duration Record of an ISO 8601 duration string, or
/// `None` when the string is not one. The record is not validated.
fn parse(text: &str) -> Option<Duration> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let negative = match bytes.first() {
        Some(b'-') => {
            at += 1;
            true
        }
        Some(b'+') => {
            at += 1;
            false
        }
        _ => false,
    };
    if !matches!(bytes.get(at), Some(b'P' | b'p')) {
        return None;
    }
    at += 1;
    let digits = |at: &mut usize| -> Option<&str> {
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        (*at > start).then(|| &text[start..*at])
    };
    // A fraction of one to nine digits after `.` or `,`, as (digits value, digit count).
    let fraction = |at: &mut usize| -> Option<Option<(i128, u32)>> {
        if !matches!(bytes.get(*at), Some(b'.' | b',')) {
            return Some(None);
        }
        *at += 1;
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        let count = *at - start;
        if count == 0 || count > 9 {
            return None;
        }
        Some(Some((text[start..*at].parse().ok()?, count as u32)))
    };
    let number = |text: &str| text.parse::<f64>().ok();

    let mut fields = [0.0f64; 10];
    let mut any = false;
    // Date part: Y, M, W and D, each optional, in that order.
    let mut next_date = 0;
    while at < bytes.len() && !matches!(bytes[at], b'T' | b't') {
        let value = number(digits(&mut at)?)?;
        let slot = match bytes.get(at)?.to_ascii_uppercase() {
            b'Y' => 0,
            b'M' => 1,
            b'W' => 2,
            b'D' => 3,
            _ => return None,
        };
        if slot < next_date {
            return None;
        }
        at += 1;
        fields[slot] = value;
        next_date = slot + 1;
        any = true;
    }
    // Time part: H, M and S, each optional but at least one, in that order; a fraction may
    // only end the string.
    let mut fraction_ns = None;
    if at < bytes.len() {
        at += 1;
        let mut next_time = 0;
        let mut any_time = false;
        while at < bytes.len() {
            if fraction_ns.is_some() {
                return None;
            }
            let value = number(digits(&mut at)?)?;
            let fractional = fraction(&mut at)?;
            let slot = match bytes.get(at)?.to_ascii_uppercase() {
                b'H' => 0,
                b'M' => 1,
                b'S' => 2,
                _ => return None,
            };
            if slot < next_time {
                return None;
            }
            at += 1;
            fields[4 + slot] = value;
            if let Some((value, count)) = fractional {
                // The fraction in nanoseconds of the unit it follows.
                let unit_seconds = [3600, 60, 1][slot];
                let ns = value * 10i128.pow(9 - count) * unit_seconds;
                fraction_ns = Some((slot, ns));
            }
            next_time = slot + 1;
            any_time = true;
        }
        if !any_time {
            return None;
        }
        any = true;
    }
    if !any {
        return None;
    }
    if let Some((slot, ns)) = fraction_ns {
        // The fraction fills the fields below the unit it follows.
        let mut rest = ns;
        let below = [
            (5usize, 60_000_000_000i128),
            (6, 1_000_000_000),
            (7, 1_000_000),
            (8, 1_000),
        ];
        for (field, unit) in below {
            if field > 4 + slot {
                fields[field] = (rest / unit) as f64;
                rest %= unit;
            }
        }
        fields[9] = rest as f64;
    }
    if negative {
        fields = fields.map(|field| -field);
    }
    Some(Duration {
        fields: fields.map(|field| field + 0.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(text: &str) -> Option<[f64; 10]> {
        parse(text).map(|duration| duration.fields)
    }

    #[test]
    fn parses_iso_durations() {
        assert_eq!(
            fields("P1Y2M3W4DT5H6M7.008009010S"),
            Some([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0])
        );
        assert_eq!(
            fields("-pt1.5h"),
            Some([0.0, 0.0, 0.0, 0.0, -1.0, -30.0, 0.0, 0.0, 0.0, 0.0])
        );
        assert_eq!(
            fields("PT0,000000001M"),
            Some([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 60.0])
        );
        for bad in [
            "P",
            "PT",
            "P1D1Y",
            "PT1.5H2M",
            "P1.5D",
            "PT1.0000000001S",
            "1D",
            "P1DT",
        ] {
            assert_eq!(fields(bad), None, "{bad}");
        }
    }

    #[test]
    fn strings_round_trip_with_precision() {
        let duration = Duration {
            fields: [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 5.0, 120.0, 0.0, 0.0],
        };
        assert_eq!(to_string(&duration, None), "P1DT5.12S");
        assert_eq!(to_string(&duration, Some(0)), "P1DT5S");
        assert_eq!(to_string(&Duration::default(), None), "PT0S");
        assert_eq!(
            from_internal([0.0; 4], -90_061_000_000_001, Unit::Day).fields,
            [0.0, 0.0, 0.0, -1.0, -1.0, -1.0, -1.0, 0.0, 0.0, -1.0]
        );
    }
}
