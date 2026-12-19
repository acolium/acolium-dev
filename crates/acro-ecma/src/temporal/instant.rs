//! Temporal.Instant: an exact time, counted in nanoseconds from the epoch, and
//! Date.prototype.toTemporalInstant.

use super::duration;
use super::iso::{self, IsoDateTime, Time};
use super::parse;
use super::plain_date::difference_settings;
use super::plain_time::{self, Precision};
use super::{
    INSTANT, NS_PER_DAY, Op, RoundingMode, Unit, UnitGroup, alloc, get, incompatible,
    options_object, round_to_increment, slots, string_value,
};
use crate::bigint::BigNum;
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// The largest magnitude of a valid epoch nanoseconds value: 10^8 days.
pub(crate) const LIMIT: i128 = 8_640_000_000_000_000_000_000;

const NS_PER_SECOND: i128 = 1_000_000_000;

/// IsValidEpochNanoseconds.
pub(crate) fn is_valid(nanoseconds: i128) -> bool {
    (-LIMIT..=LIMIT).contains(&nanoseconds)
}

/// CreateTemporalInstant with the realm's prototype. The epoch nanoseconds are stored as whole
/// seconds and the nanoseconds within the second, both exact as Numbers.
pub(crate) fn create(vm: &mut Vm, nanoseconds: i128) -> VmResult<Value> {
    debug_assert!(is_valid(nanoseconds));
    alloc(
        vm,
        INSTANT,
        &[
            nanoseconds.div_euclid(NS_PER_SECOND) as f64,
            nanoseconds.rem_euclid(NS_PER_SECOND) as f64,
        ],
    )
}

/// The epoch nanoseconds of a Temporal.Instant, or `None` for any other value.
pub(crate) fn read(vm: &Vm, value: Value) -> VmResult<Option<i128>> {
    Ok(slots::<2>(vm, value, INSTANT)?
        .map(|slots| slots[0] as i128 * NS_PER_SECOND + slots[1] as i128))
}

fn this_instant(vm: &mut Vm, this: Value, method: &str) -> VmResult<i128> {
    match read(vm, this)? {
        Some(nanoseconds) => Ok(nanoseconds),
        None => Err(incompatible(vm, "Instant", method)),
    }
}

/// The value of a BigInt that fits in an i128, or `None`.
fn bignum_to_i128(number: &BigNum) -> Option<i128> {
    if number.limbs.len() > 3 {
        return None;
    }
    let magnitude = number
        .limbs
        .iter()
        .rev()
        .fold(0i128, |total, &limb| (total << 32) | i128::from(limb));
    Some(if number.negative {
        -magnitude
    } else {
        magnitude
    })
}

fn i128_to_bignum(value: i128) -> BigNum {
    let mut magnitude = value.unsigned_abs();
    let mut limbs = Vec::new();
    while magnitude != 0 {
        limbs.push(magnitude as u32);
        magnitude >>= 32;
    }
    BigNum {
        negative: value < 0 && !limbs.is_empty(),
        limbs,
    }
}

/// A BigInt value of epoch nanoseconds.
pub(crate) fn bigint(vm: &mut Vm, nanoseconds: i128) -> VmResult<Value> {
    vm.bigint_value(&i128_to_bignum(nanoseconds))
}

/// The epoch nanoseconds a BigInt gives, or a RangeError when they are out of range.
pub(crate) fn valid_nanoseconds(vm: &mut Vm, number: &BigNum) -> VmResult<i128> {
    match bignum_to_i128(number).filter(|&nanoseconds| is_valid(nanoseconds)) {
        Some(nanoseconds) => Ok(nanoseconds),
        None => Err(vm.throw_error(ErrorKind::Range, "epoch nanoseconds are out of range")),
    }
}

/// The epoch nanoseconds of `milliseconds` (NumberToBigInt, then times 10^6), a RangeError when
/// it is not an integer or the result is out of range.
pub(crate) fn from_epoch_milliseconds(vm: &mut Vm, milliseconds: f64) -> VmResult<i128> {
    if !milliseconds.is_finite() || milliseconds.trunc() != milliseconds {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "epoch milliseconds must be an integer Number",
        ));
    }
    // A valid value is far below 2^63 milliseconds, so anything larger is out of range.
    let nanoseconds = if milliseconds.abs() < 9.2e18 {
        milliseconds as i128 * 1_000_000
    } else {
        i128::MAX
    };
    if !is_valid(nanoseconds) {
        return Err(vm.throw_error(ErrorKind::Range, "epoch milliseconds are out of range"));
    }
    Ok(nanoseconds)
}

/// ToTemporalInstant: the epoch nanoseconds of a Temporal.Instant or an instant string.
pub(crate) fn to_instant(vm: &mut Vm, item: Value) -> VmResult<i128> {
    let mut item = item;
    if item.as_object().is_some() {
        if let Some(nanoseconds) = read(vm, item)? {
            return Ok(nanoseconds);
        }
        if let Some(zoned) = super::zoned_date_time::read(vm, item)? {
            return Ok(zoned.nanoseconds);
        }
        item = vm.convert_to_primitive(item, "string")?;
    }
    if item.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal.Instant or an instant string is required",
        ));
    }
    let text = vm.coerce_js_string(item)?.to_rust_string();
    let parsed = parse::parse_date_time(&text);
    let Some((date, time, offset)) =
        parsed.and_then(|parsed| Some((parsed.date?, parsed.time?, parsed.offset?)))
    else {
        let message = format!("{text:?} is not a valid instant string");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    let offset = match offset {
        parse::Offset::Z => 0,
        parse::Offset::Numeric { nanoseconds, .. } => i128::from(nanoseconds),
    };
    let date_time = IsoDateTime { date, time };
    if !iso::date_time_within_limits(date_time) {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    let nanoseconds = iso::utc_epoch_nanoseconds(date_time) - offset;
    if !is_valid(nanoseconds) {
        return Err(vm.throw_error(ErrorKind::Range, "the instant is out of range"));
    }
    Ok(nanoseconds)
}

/// RoundNumberToIncrementAsIfPositive on epoch nanoseconds.
pub(crate) fn round_as_if_positive(x: i128, increment: i128, mode: RoundingMode) -> i128 {
    // Shift by a multiple of the increment past zero, so rounding sees a positive number.
    let shift = (x.abs() / increment + 1) * increment;
    round_to_increment(x + shift, increment, mode) - shift
}

/// The offset in nanoseconds of a time zone identifier that `to_time_zone_identifier` gave:
/// "UTC" or a UTC offset in minutes.
pub(crate) fn offset_of(identifier: &str) -> i128 {
    parse::parse_minute_offset(identifier).map_or(0, i128::from)
}

/// The wall-clock date and time `offset` nanoseconds from UTC at an instant.
pub(crate) fn date_time_at(nanoseconds: i128, offset: i128) -> IsoDateTime {
    let local = nanoseconds + offset;
    IsoDateTime {
        date: iso::date_from_epoch_days(local.div_euclid(NS_PER_DAY) as i64),
        time: Time::from_nanoseconds(local.rem_euclid(NS_PER_DAY)),
    }
}

/// TemporalInstantToString: the instant as a date-time in `time_zone` (UTC when `None`),
/// followed by `Z` without a time zone or the zone's offset with one.
fn to_string(nanoseconds: i128, time_zone: Option<&str>, precision: Precision) -> String {
    let offset = time_zone.map_or(0, offset_of);
    let date_time = date_time_at(nanoseconds, offset);
    let mut text = iso::format_date(date_time.date);
    text.push('T');
    text.push_str(&plain_time::format_time(date_time.time, precision));
    match time_zone {
        None => text.push('Z'),
        Some(_) => text.push_str(&super::format_offset_minutes(offset as i64)),
    }
    text
}

/// AddDurationToInstant: the instant a duration after `nanoseconds`; a RangeError when the
/// duration has a date unit or the result is out of range.
fn add(vm: &mut Vm, nanoseconds: i128, duration: duration::Duration) -> VmResult<i128> {
    if duration.fields[..4].iter().any(|&field| field != 0.0) {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "an instant cannot add years, months, weeks or days",
        ));
    }
    let result = nanoseconds + duration.internal().time;
    if !is_valid(result) {
        return Err(vm.throw_error(ErrorKind::Range, "the instant is out of range"));
    }
    Ok(result)
}

/// Runs the Temporal.Instant function `op`, or Date.prototype.toTemporalInstant.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    match op {
        Op::InstantCtor => {
            if !construct {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Constructor Temporal.Instant requires 'new'",
                ));
            }
            let number = crate::bigint_builtins::to_bigint(vm, arg(args, 0))?;
            let nanoseconds = valid_nanoseconds(vm, &number)?;
            create(vm, nanoseconds)
        }
        Op::InstantFrom => {
            let nanoseconds = to_instant(vm, arg(args, 0))?;
            create(vm, nanoseconds)
        }
        Op::InstantFromEpochMilliseconds => {
            let milliseconds = vm.coerce_number(arg(args, 0))?;
            let nanoseconds = from_epoch_milliseconds(vm, milliseconds)?;
            create(vm, nanoseconds)
        }
        Op::InstantFromEpochNanoseconds => {
            let number = crate::bigint_builtins::to_bigint(vm, arg(args, 0))?;
            let nanoseconds = valid_nanoseconds(vm, &number)?;
            create(vm, nanoseconds)
        }
        Op::InstantCompare => {
            let one = to_instant(vm, arg(args, 0))?;
            let two = to_instant(vm, arg(args, 1))?;
            Ok(Value::number(f64::from(one.cmp(&two) as i8)))
        }
        Op::InstantEpochMilliseconds => {
            let nanoseconds = this_instant(vm, this, "epochMilliseconds")?;
            Ok(Value::number(nanoseconds.div_euclid(1_000_000) as f64))
        }
        Op::InstantEpochNanoseconds => {
            let nanoseconds = this_instant(vm, this, "epochNanoseconds")?;
            bigint(vm, nanoseconds)
        }
        Op::InstantAdd | Op::InstantSubtract => {
            let subtract = op == Op::InstantSubtract;
            let nanoseconds = this_instant(vm, this, if subtract { "subtract" } else { "add" })?;
            let mut duration = duration::to_duration(vm, arg(args, 0))?;
            if subtract {
                duration = duration.negated();
            }
            let result = add(vm, nanoseconds, duration)?;
            create(vm, result)
        }
        Op::InstantUntil | Op::InstantSince => {
            let since = op == Op::InstantSince;
            let nanoseconds = this_instant(vm, this, if since { "since" } else { "until" })?;
            let other = to_instant(vm, arg(args, 0))?;
            let options = options_object(vm, arg(args, 1))?;
            let (largest, smallest, increment, mode) = difference_settings(
                vm,
                since,
                options,
                UnitGroup::Time,
                &[],
                Unit::Nanosecond,
                Unit::Second,
            )?;
            let rounded = round_to_increment(
                other - nanoseconds,
                smallest.nanoseconds() * i128::from(increment),
                mode,
            );
            let mut result = duration::from_internal([0.0; 4], rounded, largest);
            if since {
                result = result.negated();
            }
            duration::create(vm, result)
        }
        Op::InstantRound => {
            let nanoseconds = this_instant(vm, this, "round")?;
            let (increment, mode, smallest) =
                plain_time::round_options_for(vm, arg(args, 0), plain_time::RoundLimit::Day)?;
            let increment = i128::from(increment) * smallest.nanoseconds();
            let result = round_as_if_positive(nanoseconds, increment, mode);
            create(vm, result)
        }
        Op::InstantEquals => {
            let nanoseconds = this_instant(vm, this, "equals")?;
            let other = to_instant(vm, arg(args, 0))?;
            Ok(Value::bool(nanoseconds == other))
        }
        Op::InstantToString => {
            let nanoseconds = this_instant(vm, this, "toString")?;
            let options = options_object(vm, arg(args, 0))?;
            let (digits, mode, smallest) = plain_time::string_precision_options(vm, options)?;
            let time_zone = get(vm, options, "timeZone")?;
            let (precision, increment, mode) =
                plain_time::resolve_precision(vm, digits, mode, smallest)?;
            let time_zone = if time_zone.is_undefined() {
                None
            } else {
                Some(super::calendar::to_time_zone_identifier(vm, time_zone)?)
            };
            let rounded = round_as_if_positive(nanoseconds, increment, mode);
            string_value(vm, &to_string(rounded, time_zone.as_deref(), precision))
        }
        Op::InstantToJson | Op::InstantToLocaleString => {
            let method = if op == Op::InstantToJson {
                "toJSON"
            } else {
                "toLocaleString"
            };
            let nanoseconds = this_instant(vm, this, method)?;
            string_value(vm, &to_string(nanoseconds, None, Precision::Seconds(None)))
        }
        Op::InstantValueOf => Err(vm.throw_error(
            ErrorKind::Type,
            "Temporal.Instant has no primitive value; use Temporal.Instant.compare",
        )),
        Op::DateToTemporalInstant => {
            let time = crate::date_builtins::this_time(vm, this)?;
            if time.is_nan() {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid Date"));
            }
            create(vm, time as i128 * 1_000_000)
        }
        _ => Err(crate::vm::Exn::Internal("not a Temporal.Instant function")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bigint_round_trip() {
        for value in [0, 1, -1, LIMIT, -LIMIT, 1 << 40, -(1 << 70) + 3] {
            assert_eq!(bignum_to_i128(&i128_to_bignum(value)), Some(value));
        }
        assert_eq!(i128_to_bignum(0), BigNum::zero());
    }

    #[test]
    fn rounding_as_if_positive() {
        // Truncation rounds a negative instant toward the past, not toward the epoch.
        assert_eq!(
            round_as_if_positive(-1_500, 1_000, RoundingMode::Trunc),
            -2_000
        );
        assert_eq!(
            round_as_if_positive(-1_500, 1_000, RoundingMode::Ceil),
            -1_000
        );
        assert_eq!(
            round_as_if_positive(-1_500, 1_000, RoundingMode::HalfTrunc),
            -2_000
        );
        assert_eq!(
            round_as_if_positive(-1_500, 1_000, RoundingMode::HalfExpand),
            -1_000
        );
        assert_eq!(
            round_as_if_positive(1_500, 1_000, RoundingMode::Trunc),
            1_000
        );
        assert_eq!(
            round_as_if_positive(-2_000, 1_000, RoundingMode::Expand),
            -2_000
        );
    }

    #[test]
    fn strings() {
        assert_eq!(
            to_string(-1, None, Precision::Seconds(None)),
            "1969-12-31T23:59:59.999999999Z"
        );
        assert_eq!(
            to_string(0, Some("+05:30"), Precision::Minute),
            "1970-01-01T05:30+05:30"
        );
        assert_eq!(
            to_string(LIMIT, None, Precision::Seconds(Some(0))),
            "+275760-09-13T00:00:00Z"
        );
    }
}
