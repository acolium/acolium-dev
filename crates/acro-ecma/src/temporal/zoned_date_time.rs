//! Temporal.ZonedDateTime: an exact time in a time zone and calendar, and the methods of the
//! other classes that produce one (Instant.prototype.toZonedDateTimeISO,
//! PlainDate.prototype.toZonedDateTime and PlainDateTime.prototype.toZonedDateTime).
//!
//! Its slots are the epoch seconds, the nanoseconds within the second, the time zone and the
//! calendar. A wall-clock time can name no instant or two where the zone's offset changes; the
//! operations here choose one as the disambiguation and offset options say.

use super::calendar::{self, Calendar, FieldSet};
use super::duration::{self, Duration};
use super::instant;
use super::iso::{self, IsoDate, IsoDateTime, Time};
use super::parse::{self, Offset};
use super::plain_date::{self, DateGetter, date_getter, difference_settings};
use super::plain_date_time;
use super::plain_time::{self, Precision};
use super::relative;
use super::time_zone::{PossibleInstants, Zone};
use super::{
    Op, RoundingMode, ShowCalendar, Unit, UnitGroup, ZONED_DATE_TIME, alloc,
    fractional_second_digits_option, get, incompatible, options_object, options_with,
    overflow_option, round_to_increment, rounding_mode_option, show_calendar_option, slots,
    string_option, string_value, unit_option,
};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// A Temporal.ZonedDateTime's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ZonedDateTime {
    pub(crate) nanoseconds: i128,
    pub(crate) zone: Zone,
    pub(crate) calendar: Calendar,
}

impl ZonedDateTime {
    /// The time zone's offset from UTC at this instant, in nanoseconds.
    pub(crate) fn offset(self) -> i128 {
        self.zone.offset_at(self.nanoseconds)
    }

    /// GetISODateTimeFor: the wall-clock date and time.
    pub(crate) fn wall(self) -> IsoDateTime {
        instant::date_time_at(self.nanoseconds, self.offset())
    }
}

/// CreateTemporalZonedDateTime with the realm's prototype.
pub(crate) fn create(vm: &mut Vm, zoned: ZonedDateTime) -> VmResult<Value> {
    debug_assert!(instant::is_valid(zoned.nanoseconds));
    alloc(
        vm,
        ZONED_DATE_TIME,
        &[
            zoned.nanoseconds.div_euclid(1_000_000_000) as f64,
            zoned.nanoseconds.rem_euclid(1_000_000_000) as f64,
            zoned.zone.slot(),
            zoned.calendar.slot(),
        ],
    )
}

/// The slots of a Temporal.ZonedDateTime, or `None` for any other value.
pub(crate) fn read(vm: &Vm, value: Value) -> VmResult<Option<ZonedDateTime>> {
    Ok(
        slots::<4>(vm, value, ZONED_DATE_TIME)?.map(|slots| ZonedDateTime {
            nanoseconds: slots[0] as i128 * 1_000_000_000 + slots[1] as i128,
            zone: Zone::from_slot(slots[2]),
            calendar: Calendar::from_slot(slots[3]),
        }),
    )
}

fn this_zoned(vm: &mut Vm, this: Value, method: &str) -> VmResult<ZonedDateTime> {
    match read(vm, this)? {
        Some(zoned) => Ok(zoned),
        None => Err(incompatible(vm, "ZonedDateTime", method)),
    }
}

/// The values of the disambiguation option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Disambiguation {
    Compatible,
    Earlier,
    Later,
    Reject,
}

/// GetPossibleEpochNanoseconds: a RangeError when one of the instants is out of range.
fn possible_instants(
    vm: &mut Vm,
    zone: Zone,
    date_time: IsoDateTime,
) -> VmResult<PossibleInstants> {
    let possible = zone.possible_instants(iso::utc_epoch_nanoseconds(date_time));
    let (instants, count) = &possible;
    if instants[..*count]
        .iter()
        .any(|&instant| !instant::is_valid(instant))
    {
        return Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"));
    }
    Ok(possible)
}

/// GetEpochNanosecondsFor: the instant of a wall-clock time, a RangeError when it is out of
/// range or the disambiguation rejects it.
pub(crate) fn epoch_for(
    vm: &mut Vm,
    zone: Zone,
    date_time: IsoDateTime,
    disambiguation: Disambiguation,
) -> VmResult<i128> {
    let possible = possible_instants(vm, zone, date_time)?;
    disambiguate(vm, zone, date_time, possible, disambiguation)
}

/// DisambiguatePossibleEpochNanoseconds.
fn disambiguate(
    vm: &mut Vm,
    zone: Zone,
    date_time: IsoDateTime,
    (instants, count): PossibleInstants,
    disambiguation: Disambiguation,
) -> VmResult<i128> {
    if count == 1 {
        return Ok(instants[0]);
    }
    if disambiguation == Disambiguation::Reject {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "the wall-clock time does not name one instant in the time zone",
        ));
    }
    if count == 2 {
        return Ok(instants[usize::from(disambiguation == Disambiguation::Later)]);
    }
    // In a gap, the time is read with the offset before or after the transition.
    let local = iso::utc_epoch_nanoseconds(date_time);
    let near = if disambiguation == Disambiguation::Earlier {
        local + super::NS_PER_DAY
    } else {
        local - super::NS_PER_DAY
    };
    let nanoseconds = local - zone.offset_at(near);
    if !instant::is_valid(nanoseconds) {
        return Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"));
    }
    Ok(nanoseconds)
}

/// GetStartOfDay: the first instant of `date`, which is after midnight when the zone skips it.
pub(crate) fn start_of_day(vm: &mut Vm, zone: Zone, date: IsoDate) -> VmResult<i128> {
    let midnight = IsoDateTime {
        date,
        time: Time::default(),
    };
    let (instants, count) = possible_instants(vm, zone, midnight)?;
    if count > 0 {
        return Ok(instants[0]);
    }
    let day_before = iso::utc_epoch_nanoseconds(midnight) - super::NS_PER_DAY;
    match zone.transition(day_before, true) {
        Some(transition) if instant::is_valid(transition) => Ok(transition),
        _ => Err(vm.throw_error(ErrorKind::Range, "the date is out of range")),
    }
}

/// How an offset in a string or property bag relates to the instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OffsetBehaviour {
    /// No offset: the wall-clock time decides.
    Wall,
    /// `Z`: the time is UTC.
    Exact,
    /// An offset in nanoseconds, which the offset option weighs against the time zone. One
    /// that was written in minutes also matches an offset that rounds to it.
    Option { offset: i128, minutes: bool },
}

impl OffsetBehaviour {
    /// The behaviour of a property bag's offset.
    pub(crate) fn of_field(offset: Option<i64>) -> OffsetBehaviour {
        offset.map_or(OffsetBehaviour::Wall, |offset| OffsetBehaviour::Option {
            offset: i128::from(offset),
            minutes: false,
        })
    }

    /// The behaviour of a string's offset.
    pub(crate) fn of_string(offset: Option<Offset>) -> OffsetBehaviour {
        match offset {
            None => OffsetBehaviour::Wall,
            Some(Offset::Z) => OffsetBehaviour::Exact,
            Some(Offset::Numeric {
                nanoseconds,
                sub_minute,
            }) => OffsetBehaviour::Option {
                offset: i128::from(nanoseconds),
                minutes: !sub_minute,
            },
        }
    }
}

/// The values of the offset option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OffsetOption {
    Prefer,
    Use,
    Ignore,
    Reject,
}

/// GetTemporalDisambiguationOption.
fn disambiguation_option(vm: &mut Vm, options: Value) -> VmResult<Disambiguation> {
    let names = ["compatible", "earlier", "later", "reject"];
    let chosen = string_option(vm, options, "disambiguation", &names, Some(0))?;
    Ok(match chosen {
        Some(1) => Disambiguation::Earlier,
        Some(2) => Disambiguation::Later,
        Some(3) => Disambiguation::Reject,
        _ => Disambiguation::Compatible,
    })
}

/// GetTemporalOffsetOption.
fn offset_option(vm: &mut Vm, options: Value, default: OffsetOption) -> VmResult<OffsetOption> {
    let names = ["prefer", "use", "ignore", "reject"];
    Ok(match string_option(vm, options, "offset", &names, None)? {
        Some(0) => OffsetOption::Prefer,
        Some(1) => OffsetOption::Use,
        Some(2) => OffsetOption::Ignore,
        Some(3) => OffsetOption::Reject,
        _ => default,
    })
}

/// InterpretISODateTimeOffset. `time` is `None` for the start of the day.
#[allow(clippy::too_many_arguments)]
pub(crate) fn interpret(
    vm: &mut Vm,
    date: IsoDate,
    time: Option<Time>,
    behaviour: OffsetBehaviour,
    zone: Zone,
    disambiguation: Disambiguation,
    option: OffsetOption,
) -> VmResult<i128> {
    let Some(time) = time else {
        return start_of_day(vm, zone, date);
    };
    let date_time = IsoDateTime { date, time };
    let local = iso::utc_epoch_nanoseconds(date_time);
    let (offset, minutes) = match (behaviour, option) {
        (OffsetBehaviour::Exact, _) => (0, false),
        (OffsetBehaviour::Option { offset, minutes }, option) if option != OffsetOption::Ignore => {
            (offset, minutes)
        }
        _ => return epoch_for(vm, zone, date_time, disambiguation),
    };
    if behaviour == OffsetBehaviour::Exact || option == OffsetOption::Use {
        let nanoseconds = local - offset;
        if !instant::is_valid(nanoseconds) {
            return Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"));
        }
        return Ok(nanoseconds);
    }
    // CheckISODaysRange, then the possible instant whose offset is the given one.
    if date.epoch_days().abs() > 100_000_000 {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    let possible = possible_instants(vm, zone, date_time)?;
    let (instants, count) = &possible;
    let minute = Unit::Minute.nanoseconds();
    for &candidate in &instants[..*count] {
        let candidate_offset = local - candidate;
        let rounded = round_to_increment(candidate_offset, minute, RoundingMode::HalfExpand);
        if candidate_offset == offset || (minutes && rounded == offset) {
            return Ok(candidate);
        }
    }
    if option == OffsetOption::Reject {
        let message = format!(
            "the offset {} is not valid in the time zone {}",
            super::format_offset(offset),
            zone.id()
        );
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    disambiguate(vm, zone, date_time, possible, disambiguation)
}

/// ToTemporalZonedDateTime: a ZonedDateTime from a Temporal.ZonedDateTime, a property bag or
/// a string, reading `options` where the algorithm does.
pub(crate) fn to_zoned(vm: &mut Vm, item: Value, options: Value) -> VmResult<ZonedDateTime> {
    if item.as_object().is_some() {
        if let Some(zoned) = read(vm, item)? {
            let options = options_object(vm, options)?;
            disambiguation_option(vm, options)?;
            offset_option(vm, options, OffsetOption::Reject)?;
            overflow_option(vm, options)?;
            return Ok(zoned);
        }
        let calendar = calendar::calendar_with_iso_default(vm, item)?;
        let set = FieldSet::DATE
            .with(FieldSet::TIME)
            .with(FieldSet::OFFSET)
            .with(FieldSet::TIME_ZONE);
        let fields = calendar::prepare_fields(vm, calendar, item, set, false)?;
        let Some(zone) = fields.time_zone else {
            return Err(vm.throw_error(ErrorKind::Type, "timeZone is required"));
        };
        let behaviour = OffsetBehaviour::of_field(fields.offset);
        let options = options_object(vm, options)?;
        let disambiguation = disambiguation_option(vm, options)?;
        let option = offset_option(vm, options, OffsetOption::Reject)?;
        let reject = overflow_option(vm, options)?;
        let date = calendar::date_from_fields(vm, calendar, &fields, reject)?;
        let time = calendar::regulate_time(vm, &fields, reject)?;
        let nanoseconds = interpret(
            vm,
            date,
            Some(time),
            behaviour,
            zone,
            disambiguation,
            option,
        )?;
        return Ok(ZonedDateTime {
            nanoseconds,
            zone,
            calendar,
        });
    }
    if item.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal.ZonedDateTime, zoned date-time string or property bag is required",
        ));
    }
    let text = vm.coerce_js_string(item)?.to_rust_string();
    let Some((parsed, annotation)) = parse::parse_date_time(&text)
        .and_then(|parsed| parsed.time_zone.clone().map(|zone| (parsed, zone)))
    else {
        let message = format!("{text:?} is not a valid zoned date-time string");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    let annotation = string_value(vm, &annotation)?;
    let zone = calendar::to_zone(vm, annotation)?;
    let behaviour = OffsetBehaviour::of_string(parsed.offset);
    let calendar = calendar::parsed_calendar(vm, &parsed)?;
    let options = options_object(vm, options)?;
    let disambiguation = disambiguation_option(vm, options)?;
    let option = offset_option(vm, options, OffsetOption::Reject)?;
    overflow_option(vm, options)?;
    let date = parsed
        .date
        .ok_or(crate::vm::Exn(&crate::vm::Failure::Internal("parsed date")))?;
    let nanoseconds = interpret(
        vm,
        date,
        parsed.time,
        behaviour,
        zone,
        disambiguation,
        option,
    )?;
    Ok(ZonedDateTime {
        nanoseconds,
        zone,
        calendar,
    })
}

/// AddZonedDateTime with "constrain" or "reject" overflow.
pub(crate) fn add(
    vm: &mut Vm,
    zoned: ZonedDateTime,
    duration: &Duration,
    reject: bool,
) -> VmResult<i128> {
    let internal = duration.internal();
    let mut nanoseconds = zoned.nanoseconds;
    if internal.date.sign() != 0 {
        let wall = zoned.wall();
        let date = relative::add_date(vm, zoned.calendar, wall.date, internal.date, reject)?;
        let intermediate = IsoDateTime {
            date,
            time: wall.time,
        };
        if !iso::date_time_within_limits(intermediate) {
            return Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"));
        }
        nanoseconds = epoch_for(vm, zoned.zone, intermediate, Disambiguation::Compatible)?;
    }
    let result = nanoseconds + internal.time;
    if !instant::is_valid(result) {
        return Err(vm.throw_error(ErrorKind::Range, "the result is out of range"));
    }
    Ok(result)
}

/// TemporalZonedDateTimeToString.
fn to_string(
    zoned: ZonedDateTime,
    precision: Precision,
    show_calendar: ShowCalendar,
    show_zone: ShowZone,
    show_offset: bool,
) -> String {
    let wall = zoned.wall();
    let mut text = iso::format_date(wall.date);
    text.push('T');
    text.push_str(&plain_time::format_time(wall.time, precision));
    if show_offset {
        text.push_str(&super::format_offset_rounded(zoned.offset()));
    }
    match show_zone {
        ShowZone::Never => {}
        ShowZone::Auto => text.push_str(&format!("[{}]", zoned.zone.id())),
        ShowZone::Critical => text.push_str(&format!("[!{}]", zoned.zone.id())),
    }
    text.push_str(&calendar::annotation(zoned.calendar, show_calendar));
    text
}

/// The values of the timeZoneName option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShowZone {
    Auto,
    Never,
    Critical,
}

/// The date fields, time fields and offset of a zoned date-time, for `with`.
fn fields_of(zoned: ZonedDateTime) -> calendar::Fields {
    let wall = zoned.wall();
    let time = plain_time::time_fields(wall.time);
    calendar::Fields {
        hour: Some(time[0]),
        minute: Some(time[1]),
        second: Some(time[2]),
        millisecond: Some(time[3]),
        microsecond: Some(time[4]),
        nanosecond: Some(time[5]),
        offset: Some(zoned.offset() as i64),
        ..calendar::date_fields(zoned.calendar, wall.date)
    }
}

/// The value of a ZonedDateTime getter that reads a time field, or `None` for another op.
fn time_field(op: Op) -> Option<(&'static str, usize)> {
    Some(match op {
        Op::ZonedDateTimeHour => ("hour", 0),
        Op::ZonedDateTimeMinute => ("minute", 1),
        Op::ZonedDateTimeSecond => ("second", 2),
        Op::ZonedDateTimeMillisecond => ("millisecond", 3),
        Op::ZonedDateTimeMicrosecond => ("microsecond", 4),
        Op::ZonedDateTimeNanosecond => ("nanosecond", 5),
        _ => return None,
    })
}

fn date_field(op: Op) -> Option<DateGetter> {
    Some(match op {
        Op::ZonedDateTimeCalendarId => DateGetter::CalendarId,
        Op::ZonedDateTimeEra => DateGetter::Era,
        Op::ZonedDateTimeEraYear => DateGetter::EraYear,
        Op::ZonedDateTimeYear => DateGetter::Year,
        Op::ZonedDateTimeMonth => DateGetter::Month,
        Op::ZonedDateTimeMonthCode => DateGetter::MonthCode,
        Op::ZonedDateTimeDay => DateGetter::Day,
        Op::ZonedDateTimeDayOfWeek => DateGetter::DayOfWeek,
        Op::ZonedDateTimeDayOfYear => DateGetter::DayOfYear,
        Op::ZonedDateTimeWeekOfYear => DateGetter::WeekOfYear,
        Op::ZonedDateTimeYearOfWeek => DateGetter::YearOfWeek,
        Op::ZonedDateTimeDaysInWeek => DateGetter::DaysInWeek,
        Op::ZonedDateTimeDaysInMonth => DateGetter::DaysInMonth,
        Op::ZonedDateTimeDaysInYear => DateGetter::DaysInYear,
        Op::ZonedDateTimeMonthsInYear => DateGetter::MonthsInYear,
        Op::ZonedDateTimeInLeapYear => DateGetter::InLeapYear,
        _ => return None,
    })
}

/// Runs the Temporal.ZonedDateTime function `op`, or a toZonedDateTime method of another
/// class.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    if let Some(getter) = date_field(op) {
        let zoned = this_zoned(vm, this, getter.name())?;
        return date_getter(vm, getter, zoned.wall().date, zoned.calendar);
    }
    if let Some((name, index)) = time_field(op) {
        let zoned = this_zoned(vm, this, name)?;
        return Ok(Value::number(
            plain_time::time_fields(zoned.wall().time)[index],
        ));
    }
    match op {
        Op::ZonedDateTimeCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.ZonedDateTime requires 'new'",
                ));
            }
            let number = crate::bigint_builtins::to_bigint(vm, arg(args, 0))?;
            let nanoseconds = instant::valid_nanoseconds(vm, &number)?;
            let zone = arg(args, 1);
            if zone.as_string().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "timeZone must be a string"));
            }
            let identifier = vm.coerce_js_string(zone)?.to_rust_string();
            let zone = calendar::named_zone(vm, &identifier)?;
            let calendar = match arg(args, 2) {
                value if value.is_undefined() => Calendar::Iso8601,
                value if value.as_string().is_some() => {
                    let id = vm.coerce_js_string(value)?.to_rust_string();
                    calendar::canonicalize(vm, &id)?
                }
                _ => return Err(vm.throw_error(ErrorKind::Type, "calendar must be a string")),
            };
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    zone,
                    calendar,
                },
            )
        }
        Op::ZonedDateTimeFrom => {
            let zoned = to_zoned(vm, arg(args, 0), arg(args, 1))?;
            create(vm, zoned)
        }
        Op::ZonedDateTimeCompare => {
            let one = to_zoned(vm, arg(args, 0), Value::UNDEFINED)?;
            let two = to_zoned(vm, arg(args, 1), Value::UNDEFINED)?;
            let order = one.nanoseconds.cmp(&two.nanoseconds);
            Ok(Value::number(f64::from(order as i8)))
        }
        Op::ZonedDateTimeTimeZoneId => {
            let zoned = this_zoned(vm, this, "timeZoneId")?;
            string_value(vm, &zoned.zone.id())
        }
        Op::ZonedDateTimeEpochMilliseconds => {
            let zoned = this_zoned(vm, this, "epochMilliseconds")?;
            Ok(Value::number(zoned.nanoseconds.div_euclid(1_000_000) as f64))
        }
        Op::ZonedDateTimeEpochNanoseconds => {
            let zoned = this_zoned(vm, this, "epochNanoseconds")?;
            instant::bigint(vm, zoned.nanoseconds)
        }
        Op::ZonedDateTimeHoursInDay => {
            let zoned = this_zoned(vm, this, "hoursInDay")?;
            let date = zoned.wall().date;
            let today = start_of_day(vm, zoned.zone, date)?;
            let tomorrow = start_of_day(vm, zoned.zone, date.add_days(1))?;
            Ok(Value::number(super::rational_to_f64(
                tomorrow - today,
                Unit::Hour.nanoseconds(),
            )))
        }
        Op::ZonedDateTimeOffsetNanoseconds => {
            let zoned = this_zoned(vm, this, "offsetNanoseconds")?;
            Ok(Value::number(zoned.offset() as f64))
        }
        Op::ZonedDateTimeOffset => {
            let zoned = this_zoned(vm, this, "offset")?;
            string_value(vm, &super::format_offset(zoned.offset()))
        }
        Op::ZonedDateTimeWith => {
            let zoned = this_zoned(vm, this, "with")?;
            let item = arg(args, 0);
            if item.as_object().is_none() {
                return Err(vm.throw_error(ErrorKind::Type, "with requires a property bag"));
            }
            calendar::reject_temporal_like(vm, item)?;
            let set = FieldSet::DATE.with(FieldSet::TIME).with(FieldSet::OFFSET);
            let partial = calendar::prepare_fields(vm, zoned.calendar, item, set, true)?;
            let fields = calendar::merge_fields(zoned.calendar, fields_of(zoned), partial);
            let options = options_object(vm, arg(args, 1))?;
            let disambiguation = disambiguation_option(vm, options)?;
            let option = offset_option(vm, options, OffsetOption::Prefer)?;
            let reject = overflow_option(vm, options)?;
            let date = calendar::date_from_fields(vm, zoned.calendar, &fields, reject)?;
            let time = calendar::regulate_time(vm, &fields, reject)?;
            let nanoseconds = interpret(
                vm,
                date,
                Some(time),
                OffsetBehaviour::of_field(fields.offset),
                zoned.zone,
                disambiguation,
                option,
            )?;
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    ..zoned
                },
            )
        }
        Op::ZonedDateTimeWithPlainTime => {
            let zoned = this_zoned(vm, this, "withPlainTime")?;
            let date = zoned.wall().date;
            let time_like = arg(args, 0);
            let nanoseconds = if time_like.is_undefined() {
                start_of_day(vm, zoned.zone, date)?
            } else {
                let time = plain_time::to_time(vm, time_like, Value::UNDEFINED)?;
                epoch_for(
                    vm,
                    zoned.zone,
                    IsoDateTime { date, time },
                    Disambiguation::Compatible,
                )?
            };
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    ..zoned
                },
            )
        }
        Op::ZonedDateTimeWithTimeZone => {
            let zoned = this_zoned(vm, this, "withTimeZone")?;
            let zone = calendar::to_zone(vm, arg(args, 0))?;
            create(vm, ZonedDateTime { zone, ..zoned })
        }
        Op::ZonedDateTimeWithCalendar => {
            let zoned = this_zoned(vm, this, "withCalendar")?;
            let calendar_like = arg(args, 0);
            if calendar_like.is_undefined() {
                return Err(vm.throw_error(ErrorKind::Type, "withCalendar requires a calendar"));
            }
            let calendar = calendar::to_calendar_identifier(vm, calendar_like)?;
            create(vm, ZonedDateTime { calendar, ..zoned })
        }
        Op::ZonedDateTimeAdd | Op::ZonedDateTimeSubtract => {
            let subtract = op == Op::ZonedDateTimeSubtract;
            let zoned = this_zoned(vm, this, if subtract { "subtract" } else { "add" })?;
            let mut duration = duration::to_duration(vm, arg(args, 0))?;
            if subtract {
                duration = duration.negated();
            }
            let options = options_object(vm, arg(args, 1))?;
            let reject = overflow_option(vm, options)?;
            let nanoseconds = add(vm, zoned, &duration, reject)?;
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    ..zoned
                },
            )
        }
        Op::ZonedDateTimeUntil | Op::ZonedDateTimeSince => {
            let since = op == Op::ZonedDateTimeSince;
            let zoned = this_zoned(vm, this, if since { "since" } else { "until" })?;
            let other = to_zoned(vm, arg(args, 0), Value::UNDEFINED)?;
            if other.calendar != zoned.calendar {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "the zoned date-times have different calendars",
                ));
            }
            let options = options_object(vm, arg(args, 1))?;
            let (largest, smallest, increment, mode) = difference_settings(
                vm,
                since,
                options,
                UnitGroup::DateTime,
                &[],
                Unit::Nanosecond,
                Unit::Hour,
            )?;
            let mut result = if !largest.is_date() {
                let rounded = round_to_increment(
                    other.nanoseconds - zoned.nanoseconds,
                    smallest.nanoseconds() * i128::from(increment),
                    mode,
                );
                duration::from_internal([0.0; 4], rounded, largest)
            } else {
                if !other.zone.is_same(zoned.zone) {
                    return Err(vm.throw_error(
                        ErrorKind::Range,
                        "the zoned date-times have different time zones",
                    ));
                }
                if other.nanoseconds == zoned.nanoseconds {
                    return duration::create(vm, Duration::default());
                }
                let internal = relative::difference_zoned_with_rounding(
                    vm,
                    zoned,
                    other.nanoseconds,
                    largest,
                    increment,
                    smallest,
                    mode,
                )?;
                duration::from_internal_record(internal, Unit::Hour)
            };
            if since {
                result = result.negated();
            }
            duration::create(vm, result)
        }
        Op::ZonedDateTimeRound => {
            let zoned = this_zoned(vm, this, "round")?;
            let (increment, mode, smallest) = plain_time::round_options(vm, arg(args, 0), true)?;
            if smallest == Unit::Nanosecond && increment == 1 {
                return create(vm, zoned);
            }
            let wall = zoned.wall();
            let nanoseconds = if smallest == Unit::Day {
                let start = start_of_day(vm, zoned.zone, wall.date)?;
                let end = start_of_day(vm, zoned.zone, wall.date.add_days(1))?;
                // A date that starts again after a shift past midnight has times beyond its end.
                let progress = (zoned.nanoseconds - start).min(end - start - 1);
                start + round_to_increment(progress, end - start, mode)
            } else {
                let increment = i128::from(increment) * smallest.nanoseconds();
                let (days, time) = plain_time::round_time(wall.time, increment, mode);
                let date = wall.date.add_days(days);
                interpret(
                    vm,
                    date,
                    Some(time),
                    OffsetBehaviour::Option {
                        offset: zoned.offset(),
                        minutes: false,
                    },
                    zoned.zone,
                    Disambiguation::Compatible,
                    OffsetOption::Prefer,
                )?
            };
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    ..zoned
                },
            )
        }
        Op::ZonedDateTimeEquals => {
            let zoned = this_zoned(vm, this, "equals")?;
            let other = to_zoned(vm, arg(args, 0), Value::UNDEFINED)?;
            Ok(Value::bool(
                zoned.nanoseconds == other.nanoseconds
                    && zoned.calendar == other.calendar
                    && zoned.zone.is_same(other.zone),
            ))
        }
        Op::ZonedDateTimeToString => {
            let zoned = this_zoned(vm, this, "toString")?;
            let options = options_object(vm, arg(args, 0))?;
            let show_calendar = show_calendar_option(vm, options)?;
            let digits = fractional_second_digits_option(vm, options)?;
            let show_offset =
                string_option(vm, options, "offset", &["auto", "never"], Some(0))? == Some(0);
            let mode = rounding_mode_option(vm, options, RoundingMode::Trunc)?;
            let smallest = unit_option(vm, options, "smallestUnit")?;
            let show_zone = match string_option(
                vm,
                options,
                "timeZoneName",
                &["auto", "never", "critical"],
                Some(0),
            )? {
                Some(1) => ShowZone::Never,
                Some(2) => ShowZone::Critical,
                _ => ShowZone::Auto,
            };
            let (precision, increment, mode) =
                plain_time::resolve_precision(vm, digits, mode, smallest)?;
            let nanoseconds = instant::round_as_if_positive(zoned.nanoseconds, increment, mode);
            if !instant::is_valid(nanoseconds) {
                return Err(vm.throw_error(ErrorKind::Range, "the rounded time is out of range"));
            }
            let rounded = ZonedDateTime {
                nanoseconds,
                ..zoned
            };
            let text = to_string(rounded, precision, show_calendar, show_zone, show_offset);
            string_value(vm, &text)
        }
        Op::ZonedDateTimeToJson | Op::ZonedDateTimeToLocaleString => {
            let method = if op == Op::ZonedDateTimeToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let zoned = this_zoned(vm, this, method)?;
            let text = to_string(
                zoned,
                Precision::Seconds(None),
                ShowCalendar::Auto,
                ShowZone::Auto,
                true,
            );
            string_value(vm, &text)
        }
        Op::ZonedDateTimeValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.ZonedDateTime has no primitive value; use Temporal.ZonedDateTime.compare",
        )),
        Op::ZonedDateTimeStartOfDay => {
            let zoned = this_zoned(vm, this, "startOfDay")?;
            let nanoseconds = start_of_day(vm, zoned.zone, zoned.wall().date)?;
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    ..zoned
                },
            )
        }
        Op::ZonedDateTimeGetTimeZoneTransition => {
            let zoned = this_zoned(vm, this, "getTimeZoneTransition")?;
            let direction = arg(args, 0);
            if direction.is_undefined() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "getTimeZoneTransition requires a direction",
                ));
            }
            let options = if direction.as_string().is_some() {
                options_with(vm, "direction", direction)?
            } else {
                options_object(vm, direction)?
            };
            let direction = string_option(vm, options, "direction", &["next", "previous"], None)?;
            let Some(direction) = direction else {
                return Err(vm.throw_error(ErrorKind::Range, "direction is required"));
            };
            match zoned.zone.transition(zoned.nanoseconds, direction == 0) {
                Some(nanoseconds) if instant::is_valid(nanoseconds) => create(
                    vm,
                    ZonedDateTime {
                        nanoseconds,
                        ..zoned
                    },
                ),
                _ => Ok(Value::NULL),
            }
        }
        Op::ZonedDateTimeToInstant => {
            let zoned = this_zoned(vm, this, "toInstant")?;
            instant::create(vm, zoned.nanoseconds)
        }
        Op::ZonedDateTimeToPlainDate => {
            let zoned = this_zoned(vm, this, "toPlainDate")?;
            plain_date::create(vm, zoned.wall().date, zoned.calendar)
        }
        Op::ZonedDateTimeToPlainTime => {
            let zoned = this_zoned(vm, this, "toPlainTime")?;
            plain_time::create(vm, zoned.wall().time)
        }
        Op::ZonedDateTimeToPlainDateTime => {
            let zoned = this_zoned(vm, this, "toPlainDateTime")?;
            plain_date_time::create(vm, zoned.wall(), zoned.calendar)
        }
        Op::InstantToZonedDateTimeIso => {
            let Some(nanoseconds) = instant::read(vm, this)? else {
                return Err(incompatible(vm, "Instant", "toZonedDateTimeISO"));
            };
            let zone = calendar::to_zone(vm, arg(args, 0))?;
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    zone,
                    calendar: Calendar::Iso8601,
                },
            )
        }
        Op::PlainDateToZonedDateTime => {
            let Some(date) = plain_date::read(vm, this)? else {
                return Err(incompatible(vm, "PlainDate", "toZonedDateTime"));
            };
            let item = arg(args, 0);
            let (zone, time_like) = if item.as_object().is_some() {
                let zone_like = get(vm, item, "timeZone")?;
                if zone_like.is_undefined() {
                    (calendar::to_zone(vm, item)?, Value::UNDEFINED)
                } else {
                    let zone = calendar::to_zone(vm, zone_like)?;
                    (zone, get(vm, item, "plainTime")?)
                }
            } else {
                (calendar::to_zone(vm, item)?, Value::UNDEFINED)
            };
            let nanoseconds = if time_like.is_undefined() {
                start_of_day(vm, zone, date.date)?
            } else {
                let time = plain_time::to_time(vm, time_like, Value::UNDEFINED)?;
                let date_time = IsoDateTime {
                    date: date.date,
                    time,
                };
                if !iso::date_time_within_limits(date_time) {
                    return Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"));
                }
                epoch_for(vm, zone, date_time, Disambiguation::Compatible)?
            };
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    zone,
                    calendar: date.calendar,
                },
            )
        }
        Op::PlainDateTimeToZonedDateTime => {
            let Some(date_time) = plain_date_time::read(vm, this)? else {
                return Err(incompatible(vm, "PlainDateTime", "toZonedDateTime"));
            };
            let zone = calendar::to_zone(vm, arg(args, 0))?;
            let options = options_object(vm, arg(args, 1))?;
            let disambiguation = disambiguation_option(vm, options)?;
            let nanoseconds = epoch_for(vm, zone, date_time.date_time, disambiguation)?;
            create(
                vm,
                ZonedDateTime {
                    nanoseconds,
                    zone,
                    calendar: date_time.calendar,
                },
            )
        }
        _ => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
            "not a Temporal.ZonedDateTime function",
        ))),
    }
}
