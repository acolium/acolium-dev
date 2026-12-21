//! Durations relative to a date: Internal Duration Records, the difference of two ISO
//! date-times, and the rounding and totals that depend on where a duration starts
//! (RoundRelativeDuration and TotalRelativeDuration).

use super::calendar::Calendar;
use super::calendar_math;
use super::iso::{self, AddError, DateDuration, IsoDate, IsoDateTime, Time};
use super::time_zone::Zone;
use super::zoned_date_time::{self, Disambiguation, ZonedDateTime};
use super::{
    NS_PER_DAY, RoundingMode, Unit, UnsignedRounding, round_to_increment, unsigned_rounding,
};
use crate::vm::{ErrorKind, Vm, VmResult};
use core::cmp::Ordering;

/// maxTimeDuration + 1: a time duration stays below 2^53 seconds.
pub(crate) const TIME_LIMIT: i128 = (1i128 << 53) * 1_000_000_000;

/// An Internal Duration Record: a date duration and a time duration in nanoseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct InternalDuration {
    pub(crate) date: DateDuration,
    pub(crate) time: i128,
}

impl InternalDuration {
    /// InternalDurationSign.
    pub(crate) fn sign(&self) -> i64 {
        match self.date.sign() {
            0 => self.time.signum() as i64,
            sign => sign,
        }
    }
}

/// CalendarDateAdd with "constrain", as a RangeError when the result is out of range.
pub(crate) fn add_date(
    vm: &mut Vm,
    calendar: Calendar,
    date: IsoDate,
    duration: DateDuration,
    reject: bool,
) -> VmResult<IsoDate> {
    let added = if calendar == Calendar::Iso8601 {
        iso::add_date(date, duration, reject)
    } else {
        calendar_math::add_date(calendar, date, duration, reject)
    };
    match added {
        Ok(date) => Ok(date),
        Err(AddError::Invalid) => Err(vm.throw_error(
            ErrorKind::Range,
            "the day does not exist in the resulting month",
        )),
        Err(AddError::OutOfRange) => {
            Err(vm.throw_error(ErrorKind::Range, "the resulting date is out of range"))
        }
    }
}

/// CalendarDateUntil, with `largest` a date unit.
pub(crate) fn date_until(
    calendar: Calendar,
    one: IsoDate,
    two: IsoDate,
    largest: Unit,
) -> DateDuration {
    if calendar == Calendar::Iso8601 {
        iso::date_until(one, two, largest)
    } else {
        calendar_math::date_until(calendar, one, two, largest)
    }
}

/// DifferenceISODateTime.
pub(crate) fn difference_date_time(
    one: IsoDateTime,
    two: IsoDateTime,
    calendar: Calendar,
    largest: Unit,
) -> InternalDuration {
    let mut time = two.time.nanoseconds() - one.time.nanoseconds();
    let time_sign = time.signum() as i64;
    let date_sign = match two.date.cmp(&one.date) {
        Ordering::Greater => 1,
        Ordering::Less => -1,
        Ordering::Equal => 0,
    };
    let mut adjusted = two.date;
    if time_sign == -date_sign {
        adjusted = adjusted.add_days(time_sign);
        time -= i128::from(time_sign) * NS_PER_DAY;
    }
    let date_largest = largest.min(Unit::Day);
    let mut date = date_until(calendar, one.date, adjusted, date_largest);
    if largest != date_largest {
        time += i128::from(date.days) * NS_PER_DAY;
        date.days = 0;
    }
    InternalDuration { date, time }
}

/// The time zone a duration starts in, and the instant it starts at.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Zoned {
    pub(crate) zone: Zone,
    pub(crate) start_ns: i128,
}

/// The nanoseconds of a date and time on the axis that durations are measured on: instants in a
/// time zone (GetEpochNanosecondsFor with "compatible"), otherwise UTC.
fn epoch_ns(vm: &mut Vm, date: IsoDate, time: Time, zoned: Option<Zoned>) -> VmResult<i128> {
    let date_time = IsoDateTime { date, time };
    match zoned {
        Some(zoned) => {
            zoned_date_time::epoch_for(vm, zoned.zone, date_time, Disambiguation::Compatible)
        }
        None => Ok(iso::utc_epoch_nanoseconds(date_time)),
    }
}

/// The result of a nudge: the rounded duration, the exact total in the rounded unit, the
/// epoch nanoseconds it reaches, and whether rounding grew it into the next unit.
struct Nudge {
    duration: InternalDuration,
    /// The total as a fraction (numerator, positive denominator).
    total: (i128, i128),
    nudged_ns: i128,
    expanded: bool,
}

/// ApplyUnsignedRoundingMode between `r1` and `r2` (magnitudes) at the fraction
/// `numerator / denominator` of the way from `r1`; returns whether `r2` is chosen.
fn rounds_up(
    rounding: UnsignedRounding,
    numerator: i128,
    denominator: i128,
    r1_is_even: bool,
) -> bool {
    if numerator == 0 {
        return false;
    }
    let twice = numerator * 2;
    match rounding {
        UnsignedRounding::Zero => false,
        UnsignedRounding::Infinity => true,
        UnsignedRounding::HalfZero => twice > denominator,
        UnsignedRounding::HalfInfinity => twice >= denominator,
        UnsignedRounding::HalfEven => match twice.cmp(&denominator) {
            Ordering::Greater => true,
            Ordering::Less => false,
            Ordering::Equal => !r1_is_even,
        },
    }
}

/// A nudge window: the rounded unit at its start, the date durations at both ends, and
/// their epoch nanoseconds.
struct Window {
    r1: i64,
    start_duration: DateDuration,
    end_duration: DateDuration,
    start_ns: i128,
    end_ns: i128,
}

/// ComputeNudgeWindow: the whole multiples of `increment` units around
/// the duration, moved one increment further when `shift` is true.
#[allow(clippy::too_many_arguments)]
fn nudge_window(
    vm: &mut Vm,
    sign: i64,
    duration: InternalDuration,
    start: IsoDateTime,
    calendar: Calendar,
    increment: i64,
    unit: Unit,
    shift: bool,
    zoned: Option<Zoned>,
) -> VmResult<Window> {
    let date = duration.date;
    let first = |value: i64| {
        let truncated = round_to_increment(
            i128::from(value),
            i128::from(increment),
            RoundingMode::Trunc,
        ) as i64;
        if shift {
            truncated + increment * sign
        } else {
            truncated
        }
    };
    let (r1, base, set): (i64, DateDuration, fn(DateDuration, i64) -> DateDuration) = match unit {
        Unit::Year => (first(date.years), DateDuration::default(), |base, years| {
            DateDuration { years, ..base }
        }),
        Unit::Month => (
            first(date.months),
            DateDuration {
                years: date.years,
                ..DateDuration::default()
            },
            |base, months| DateDuration { months, ..base },
        ),
        Unit::Week => {
            let years_months = DateDuration {
                years: date.years,
                months: date.months,
                ..DateDuration::default()
            };
            let weeks_start = add_date(vm, calendar, start.date, years_months, false)?;
            let weeks_end = weeks_start.add_days(date.days);
            let until = iso::date_until(weeks_start, weeks_end, Unit::Week);
            (
                first(date.weeks + until.weeks),
                years_months,
                |base, weeks| DateDuration { weeks, ..base },
            )
        }
        _ => (first(date.days), date, |base, days| DateDuration {
            days,
            ..base
        }),
    };
    let start_duration = set(base, r1);
    let end_duration = set(base, r1 + increment * sign);
    let start_date = add_date(vm, calendar, start.date, start_duration, false)?;
    let end_date = add_date(vm, calendar, start.date, end_duration, false)?;
    let start_ns = match zoned {
        Some(zoned) if start_duration.sign() == 0 => zoned.start_ns,
        _ => epoch_ns(vm, start_date, start.time, zoned)?,
    };
    let end_ns = epoch_ns(vm, end_date, start.time, zoned)?;
    Ok(Window {
        r1,
        start_duration,
        end_duration,
        start_ns,
        end_ns,
    })
}

/// NudgeToCalendarUnit.
#[allow(clippy::too_many_arguments)]
fn nudge_to_calendar_unit(
    vm: &mut Vm,
    sign: i64,
    duration: InternalDuration,
    dest_ns: i128,
    start: IsoDateTime,
    calendar: Calendar,
    increment: i64,
    unit: Unit,
    mode: RoundingMode,
    zoned: Option<Zoned>,
) -> VmResult<Nudge> {
    let inside = |window: &Window| {
        if sign > 0 {
            window.start_ns <= dest_ns && dest_ns <= window.end_ns
        } else {
            window.end_ns <= dest_ns && dest_ns <= window.start_ns
        }
    };
    let mut window = nudge_window(
        vm, sign, duration, start, calendar, increment, unit, false, zoned,
    )?;
    if !inside(&window) {
        window = nudge_window(
            vm, sign, duration, start, calendar, increment, unit, true, zoned,
        )?;
    }
    if !inside(&window) || window.start_ns == window.end_ns {
        return Err(vm.throw_error(ErrorKind::Range, "the duration cannot be rounded here"));
    }
    let Window {
        r1,
        start_duration,
        end_duration,
        start_ns,
        end_ns,
    } = window;
    let numerator = (dest_ns - start_ns).abs();
    let denominator = (end_ns - start_ns).abs();
    let total = (
        i128::from(r1) * denominator + i128::from(sign) * i128::from(increment) * numerator,
        denominator,
    );
    let rounding = unsigned_rounding(mode, sign < 0);
    let r1_is_even = (r1 / increment) % 2 == 0;
    let up = numerator == denominator || rounds_up(rounding, numerator, denominator, r1_is_even);
    let (result, nudged_ns) = if up {
        (end_duration, end_ns)
    } else {
        (start_duration, start_ns)
    };
    Ok(Nudge {
        duration: InternalDuration {
            date: result,
            time: 0,
        },
        total,
        nudged_ns,
        expanded: up,
    })
}

/// NudgeToZonedTime: the time part rounds within its day, which need not have 24 hours, and
/// carries a day when it rounds past the day's end.
#[allow(clippy::too_many_arguments)]
fn nudge_to_zoned_time(
    vm: &mut Vm,
    sign: i64,
    duration: InternalDuration,
    start: IsoDateTime,
    calendar: Calendar,
    increment: i64,
    unit: Unit,
    mode: RoundingMode,
    zoned: Zoned,
) -> VmResult<Nudge> {
    let start_date = add_date(vm, calendar, start.date, duration.date, false)?;
    let end_date = start_date.add_days(sign);
    let start_ns = epoch_ns(vm, start_date, start.time, Some(zoned))?;
    let end_ns = epoch_ns(vm, end_date, start.time, Some(zoned))?;
    let day_span = end_ns - start_ns;
    let increment = i128::from(increment) * unit.nanoseconds();
    let mut rounded = round_to_increment(duration.time, increment, mode);
    let beyond = rounded - day_span;
    let expanded = beyond.signum() != -i128::from(sign);
    let (days, nudged_ns) = if expanded {
        rounded = round_to_increment(beyond, increment, mode);
        (duration.date.days + sign, end_ns + rounded)
    } else {
        (duration.date.days, start_ns + rounded)
    };
    if rounded.abs() >= TIME_LIMIT {
        return Err(vm.throw_error(ErrorKind::Range, "the rounded duration is out of range"));
    }
    Ok(Nudge {
        duration: InternalDuration {
            date: DateDuration {
                days,
                ..duration.date
            },
            time: rounded,
        },
        total: (0, 1),
        nudged_ns,
        expanded,
    })
}

/// NudgeToDayOrTime.
fn nudge_to_day_or_time(
    vm: &mut Vm,
    duration: InternalDuration,
    dest_ns: i128,
    largest: Unit,
    increment: i64,
    smallest: Unit,
    mode: RoundingMode,
) -> VmResult<Nudge> {
    let time = duration.time + i128::from(duration.date.days) * NS_PER_DAY;
    let unit_length = smallest.nanoseconds();
    let rounded = round_to_increment(time, unit_length * i128::from(increment), mode);
    if rounded.abs() >= TIME_LIMIT {
        return Err(vm.throw_error(ErrorKind::Range, "rounded duration is out of range"));
    }
    let difference = rounded - time;
    let whole_days = time / NS_PER_DAY;
    let rounded_whole_days = rounded / NS_PER_DAY;
    let day_delta = rounded_whole_days - whole_days;
    let expanded = day_delta.signum() == time.signum();
    let nudged_ns = dest_ns + difference;
    let (days, remainder) = if largest <= Unit::Day {
        (
            rounded_whole_days as i64,
            rounded - rounded_whole_days * NS_PER_DAY,
        )
    } else {
        (0, rounded)
    };
    Ok(Nudge {
        duration: InternalDuration {
            date: DateDuration {
                days,
                ..duration.date
            },
            time: remainder,
        },
        total: (time, unit_length),
        nudged_ns,
        expanded,
    })
}

/// BubbleRelativeDuration.
#[allow(clippy::too_many_arguments)]
fn bubble(
    vm: &mut Vm,
    sign: i64,
    mut duration: InternalDuration,
    nudged_ns: i128,
    start: IsoDateTime,
    calendar: Calendar,
    largest: Unit,
    smallest: Unit,
    zoned: Option<Zoned>,
) -> VmResult<InternalDuration> {
    if smallest == largest {
        return Ok(duration);
    }
    let mut unit_index = smallest as usize;
    while unit_index > largest as usize {
        unit_index -= 1;
        let unit = Unit::ALL[unit_index];
        if unit == Unit::Week && largest != Unit::Week {
            continue;
        }
        let date = duration.date;
        let end = match unit {
            Unit::Year => DateDuration {
                years: date.years + sign,
                ..DateDuration::default()
            },
            Unit::Month => DateDuration {
                years: date.years,
                months: date.months + sign,
                ..DateDuration::default()
            },
            Unit::Week => DateDuration {
                years: date.years,
                months: date.months,
                weeks: date.weeks + sign,
                days: 0,
            },
            _ => DateDuration {
                days: date.days + sign,
                ..date
            },
        };
        let end_date = add_date(vm, calendar, start.date, end, false)?;
        let end_ns = epoch_ns(vm, end_date, start.time, zoned)?;
        let beyond = (nudged_ns - end_ns).signum() as i64;
        if beyond == -sign {
            break;
        }
        duration = InternalDuration { date: end, time: 0 };
    }
    Ok(duration)
}

/// RoundRelativeDuration. `start` is a wall-clock time, and `dest_ns` is on the axis of
/// [`epoch_ns`]. In a time zone a day is an irregular unit, rounded as a calendar unit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn round_relative(
    vm: &mut Vm,
    duration: InternalDuration,
    dest_ns: i128,
    start: IsoDateTime,
    calendar: Calendar,
    largest: Unit,
    increment: i64,
    smallest: Unit,
    mode: RoundingMode,
    zoned: Option<Zoned>,
) -> VmResult<InternalDuration> {
    let sign = if duration.sign() < 0 { -1 } else { 1 };
    let nudge = if smallest.is_calendar() || (zoned.is_some() && smallest == Unit::Day) {
        nudge_to_calendar_unit(
            vm, sign, duration, dest_ns, start, calendar, increment, smallest, mode, zoned,
        )?
    } else if let Some(zoned) = zoned {
        nudge_to_zoned_time(
            vm, sign, duration, start, calendar, increment, smallest, mode, zoned,
        )?
    } else {
        nudge_to_day_or_time(vm, duration, dest_ns, largest, increment, smallest, mode)?
    };
    let mut result = nudge.duration;
    if nudge.expanded && smallest != Unit::Week {
        let start_unit = smallest.min(Unit::Day);
        result = bubble(
            vm,
            sign,
            result,
            nudge.nudged_ns,
            start,
            calendar,
            largest,
            start_unit,
            zoned,
        )?;
    }
    Ok(result)
}

/// TotalRelativeDuration, as a fraction (numerator, positive denominator), with the arguments
/// of [`round_relative`].
pub(crate) fn total_relative(
    vm: &mut Vm,
    duration: InternalDuration,
    dest_ns: i128,
    start: IsoDateTime,
    calendar: Calendar,
    unit: Unit,
    zoned: Option<Zoned>,
) -> VmResult<(i128, i128)> {
    if unit.is_calendar() || (zoned.is_some() && unit == Unit::Day) {
        let sign = if duration.sign() < 0 { -1 } else { 1 };
        let nudge = nudge_to_calendar_unit(
            vm,
            sign,
            duration,
            dest_ns,
            start,
            calendar,
            1,
            unit,
            RoundingMode::Trunc,
            zoned,
        )?;
        return Ok(nudge.total);
    }
    let time = duration.time + i128::from(duration.date.days) * NS_PER_DAY;
    Ok((time, unit.nanoseconds()))
}

/// DifferencePlainDateTimeWithRounding.
#[allow(clippy::too_many_arguments)]
pub(crate) fn difference_with_rounding(
    vm: &mut Vm,
    one: IsoDateTime,
    two: IsoDateTime,
    calendar: Calendar,
    largest: Unit,
    increment: i64,
    smallest: Unit,
    mode: RoundingMode,
) -> VmResult<InternalDuration> {
    if one == two {
        return Ok(InternalDuration::default());
    }
    check_limits(vm, one, two)?;
    let difference = difference_date_time(one, two, calendar, largest);
    if smallest == Unit::Nanosecond && increment == 1 {
        return Ok(difference);
    }
    let dest_ns = iso::utc_epoch_nanoseconds(two);
    round_relative(
        vm, difference, dest_ns, one, calendar, largest, increment, smallest, mode, None,
    )
}

/// DifferencePlainDateTimeWithTotal, as a fraction.
pub(crate) fn difference_with_total(
    vm: &mut Vm,
    one: IsoDateTime,
    two: IsoDateTime,
    calendar: Calendar,
    unit: Unit,
) -> VmResult<(i128, i128)> {
    if one == two {
        return Ok((0, 1));
    }
    check_limits(vm, one, two)?;
    let difference = difference_date_time(one, two, calendar, unit);
    if unit == Unit::Nanosecond {
        return Ok((difference.time, 1));
    }
    let dest_ns = iso::utc_epoch_nanoseconds(two);
    total_relative(vm, difference, dest_ns, one, calendar, unit, None)
}

fn check_limits(vm: &mut Vm, one: IsoDateTime, two: IsoDateTime) -> VmResult<()> {
    if iso::date_time_within_limits(one) && iso::date_time_within_limits(two) {
        return Ok(());
    }
    Err(vm.throw_error(ErrorKind::Range, "the date-time is out of range"))
}

/// DifferenceZonedDateTime, from `start` to the instant `end_ns`, with `largest` a date unit.
fn difference_zoned(
    vm: &mut Vm,
    start: ZonedDateTime,
    end_ns: i128,
    largest: Unit,
) -> VmResult<InternalDuration> {
    let end = ZonedDateTime {
        nanoseconds: end_ns,
        ..start
    };
    let elapsed = end_ns - start.nanoseconds;
    let (start_wall, end_wall) = (start.wall(), end.wall());
    if start_wall.date == end_wall.date {
        return Ok(InternalDuration {
            date: DateDuration::default(),
            time: elapsed,
        });
    }
    let sign = if elapsed < 0 { -1 } else { 1 };
    // The end's date, moved back until the start's time on it does not pass the end. The offset
    // change on the way can cost one more day than the times of day do.
    let clock = end_wall.time.nanoseconds() - start_wall.time.nanoseconds();
    let first = i64::from(clock.signum() == -i128::from(sign));
    let last = if sign > 0 { 2 } else { 1 };
    for correction in first..=last {
        let date = end_wall.date.add_days(-correction * sign);
        let zoned = Zoned {
            zone: start.zone,
            start_ns: start.nanoseconds,
        };
        let intermediate = epoch_ns(vm, date, start_wall.time, Some(zoned))?;
        let time = end_ns - intermediate;
        if time.signum() != -i128::from(sign) {
            return Ok(InternalDuration {
                date: date_until(start.calendar, start_wall.date, date, largest),
                time,
            });
        }
    }
    Err(vm.throw_error(ErrorKind::Range, "the difference cannot be represented"))
}

/// DifferenceZonedDateTimeWithRounding, with `largest` a date unit.
pub(crate) fn difference_zoned_with_rounding(
    vm: &mut Vm,
    start: ZonedDateTime,
    end_ns: i128,
    largest: Unit,
    increment: i64,
    smallest: Unit,
    mode: RoundingMode,
) -> VmResult<InternalDuration> {
    let difference = difference_zoned(vm, start, end_ns, largest)?;
    if smallest == Unit::Nanosecond && increment == 1 {
        return Ok(difference);
    }
    let zoned = Zoned {
        zone: start.zone,
        start_ns: start.nanoseconds,
    };
    round_relative(
        vm,
        difference,
        end_ns,
        start.wall(),
        start.calendar,
        largest,
        increment,
        smallest,
        mode,
        Some(zoned),
    )
}

/// DifferenceZonedDateTimeWithTotal, as a fraction, with `unit` a date unit.
pub(crate) fn difference_zoned_with_total(
    vm: &mut Vm,
    start: ZonedDateTime,
    end_ns: i128,
    unit: Unit,
) -> VmResult<(i128, i128)> {
    let difference = difference_zoned(vm, start, end_ns, unit)?;
    let zoned = Zoned {
        zone: start.zone,
        start_ns: start.nanoseconds,
    };
    total_relative(
        vm,
        difference,
        end_ns,
        start.wall(),
        start.calendar,
        unit,
        Some(zoned),
    )
}
