//! Temporal (TC39 proposal): the shared machinery of the Temporal built-ins. Temporal functions
//! are natives with ids from [`BASE`] up, dispatched by [`dispatch`], so the main `Native`
//! table stays the ECMA-262 built-ins. Temporal objects are `Kind::Temporal` objects whose
//! `data` array holds their internal slots as Numbers.
//!
//! Time arithmetic is exact: time durations are `i128` nanoseconds, well inside its range for
//! every valid duration (|seconds| < 2^53), and a quotient becomes a Number through
//! [`rational_to_f64`], which rounds to nearest once.
//!
//! The `Temporal` global is not defined by default: a host opts in with
//! `Runtime::define_temporal` while the proposal is incompletely implemented.

mod duration;

use crate::heap::{ATTR_DEFAULT, Kind};
use crate::string::JsStr;
use crate::value::Value;
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// The native id of the first Temporal function.
pub(crate) const BASE: u16 = 0x4000;

/// A Temporal built-in function, numbered from [`BASE`].
// Every variant names its class first; the shared prefix stays while Duration is the only one.
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    DurationCtor,
    DurationFrom,
    DurationCompare,
    DurationYears,
    DurationMonths,
    DurationWeeks,
    DurationDays,
    DurationHours,
    DurationMinutes,
    DurationSeconds,
    DurationMilliseconds,
    DurationMicroseconds,
    DurationNanoseconds,
    DurationSign,
    DurationBlank,
    DurationWith,
    DurationNegated,
    DurationAbs,
    DurationAdd,
    DurationSubtract,
    DurationRound,
    DurationTotal,
    DurationToString,
    DurationToJson,
    DurationToLocaleString,
    DurationValueOf,
}

const OPS: [Op; 26] = [
    Op::DurationCtor,
    Op::DurationFrom,
    Op::DurationCompare,
    Op::DurationYears,
    Op::DurationMonths,
    Op::DurationWeeks,
    Op::DurationDays,
    Op::DurationHours,
    Op::DurationMinutes,
    Op::DurationSeconds,
    Op::DurationMilliseconds,
    Op::DurationMicroseconds,
    Op::DurationNanoseconds,
    Op::DurationSign,
    Op::DurationBlank,
    Op::DurationWith,
    Op::DurationNegated,
    Op::DurationAbs,
    Op::DurationAdd,
    Op::DurationSubtract,
    Op::DurationRound,
    Op::DurationTotal,
    Op::DurationToString,
    Op::DurationToJson,
    Op::DurationToLocaleString,
    Op::DurationValueOf,
];

const _: () = {
    let mut index = 0;
    while index < OPS.len() {
        assert!(OPS[index] as usize == index);
        index += 1;
    }
};

/// The native id of `op`.
pub(crate) const fn id(op: Op) -> u16 {
    BASE + op as u16
}

/// The `length` of `op`.
pub(crate) fn length(op: Op) -> u8 {
    match op {
        Op::DurationCompare => 2,
        Op::DurationFrom
        | Op::DurationWith
        | Op::DurationAdd
        | Op::DurationSubtract
        | Op::DurationRound
        | Op::DurationTotal => 1,
        _ => 0,
    }
}

/// The static functions, prototype methods and prototype getters of Temporal.Duration.
pub(crate) const DURATION_STATICS: &[(&str, Op)] =
    &[("from", Op::DurationFrom), ("compare", Op::DurationCompare)];
pub(crate) const DURATION_METHODS: &[(&str, Op)] = &[
    ("with", Op::DurationWith),
    ("negated", Op::DurationNegated),
    ("abs", Op::DurationAbs),
    ("add", Op::DurationAdd),
    ("subtract", Op::DurationSubtract),
    ("round", Op::DurationRound),
    ("total", Op::DurationTotal),
    ("toString", Op::DurationToString),
    ("toJSON", Op::DurationToJson),
    ("toLocaleString", Op::DurationToLocaleString),
    ("valueOf", Op::DurationValueOf),
];
pub(crate) const DURATION_GETTERS: &[(&str, Op)] = &[
    ("years", Op::DurationYears),
    ("months", Op::DurationMonths),
    ("weeks", Op::DurationWeeks),
    ("days", Op::DurationDays),
    ("hours", Op::DurationHours),
    ("minutes", Op::DurationMinutes),
    ("seconds", Op::DurationSeconds),
    ("milliseconds", Op::DurationMilliseconds),
    ("microseconds", Op::DurationMicroseconds),
    ("nanoseconds", Op::DurationNanoseconds),
    ("sign", Op::DurationSign),
    ("blank", Op::DurationBlank),
];

/// Whether the Temporal function with native id `id` has [[Construct]].
pub(crate) fn is_constructible_id(id: u16) -> bool {
    op_of(id) == Some(Op::DurationCtor)
}

fn op_of(id: u16) -> Option<Op> {
    OPS.get(usize::from(id.checked_sub(BASE)?)).copied()
}

/// Runs the Temporal function with native id `id`.
#[cold]
#[inline(never)]
pub(crate) fn dispatch(
    vm: &mut Vm,
    id: u16,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let Some(op) = op_of(id) else {
        return Err(Exn::Internal("unknown native function"));
    };
    if construct && op != Op::DurationCtor {
        return Err(vm.throw_error(ErrorKind::Type, "value is not a constructor"));
    }
    duration::dispatch(vm, op, this, args, construct)
}

// ---------------------------------------------------------------------------------- units

/// A Temporal unit, from the largest to the smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Unit {
    Year,
    Month,
    Week,
    Day,
    Hour,
    Minute,
    Second,
    Millisecond,
    Microsecond,
    Nanosecond,
}

impl Unit {
    const ALL: [Unit; 10] = [
        Unit::Year,
        Unit::Month,
        Unit::Week,
        Unit::Day,
        Unit::Hour,
        Unit::Minute,
        Unit::Second,
        Unit::Millisecond,
        Unit::Microsecond,
        Unit::Nanosecond,
    ];

    fn names(self) -> (&'static str, &'static str) {
        match self {
            Unit::Year => ("year", "years"),
            Unit::Month => ("month", "months"),
            Unit::Week => ("week", "weeks"),
            Unit::Day => ("day", "days"),
            Unit::Hour => ("hour", "hours"),
            Unit::Minute => ("minute", "minutes"),
            Unit::Second => ("second", "seconds"),
            Unit::Millisecond => ("millisecond", "milliseconds"),
            Unit::Microsecond => ("microsecond", "microseconds"),
            Unit::Nanosecond => ("nanosecond", "nanoseconds"),
        }
    }

    /// IsCalendarUnit: years, months and weeks, whose length depends on a date.
    pub(crate) fn is_calendar(self) -> bool {
        self <= Unit::Week
    }

    /// The length of a time unit, or of a 24-hour day, in nanoseconds.
    pub(crate) fn nanoseconds(self) -> i128 {
        match self {
            Unit::Year | Unit::Month | Unit::Week | Unit::Day => NS_PER_DAY,
            Unit::Hour => 3_600_000_000_000,
            Unit::Minute => 60_000_000_000,
            Unit::Second => 1_000_000_000,
            Unit::Millisecond => 1_000_000,
            Unit::Microsecond => 1_000,
            Unit::Nanosecond => 1,
        }
    }

    /// MaximumTemporalDurationRoundingIncrement: `None` for date units.
    pub(crate) fn maximum_increment(self) -> Option<u64> {
        match self {
            Unit::Year | Unit::Month | Unit::Week | Unit::Day => None,
            Unit::Hour => Some(24),
            Unit::Minute | Unit::Second => Some(60),
            Unit::Millisecond | Unit::Microsecond | Unit::Nanosecond => Some(1000),
        }
    }
}

pub(crate) const NS_PER_DAY: i128 = 86_400_000_000_000;

/// The value of a unit-valued option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnitOption {
    Unset,
    Auto,
    Unit(Unit),
}

/// Which units ValidateTemporalUnitValue accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnitGroup {
    Time,
    DateTime,
}

// -------------------------------------------------------------------------------- options

/// GetOptionsObject: an empty object with a null prototype for undefined, the object itself,
/// or a TypeError.
pub(crate) fn options_object(vm: &mut Vm, options: Value) -> VmResult<Value> {
    if options.is_undefined() {
        let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
        return Ok(Value::object(object));
    }
    if options.as_object().is_some() {
        return Ok(options);
    }
    Err(vm.throw_error(ErrorKind::Type, "options must be an object"))
}

/// An options object with only `key` set to the string `value`, as `round` and `total` make
/// from a string argument.
pub(crate) fn options_with(vm: &mut Vm, key: &str, value: Value) -> VmResult<Value> {
    let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    let atom = vm.heap.intern_str(key)?;
    vm.heap
        .add_property_with(object, atom, value, ATTR_DEFAULT)?;
    Ok(Value::object(object))
}

pub(crate) fn get(vm: &mut Vm, object: Value, key: &str) -> VmResult<Value> {
    let atom = vm.heap.intern_str(key)?;
    vm.get_named_uncached(object, atom)
}

/// GetOption with the string type: the index of the value in `allowed`, `default` when the
/// property is undefined, or a RangeError for any other string.
fn string_option(
    vm: &mut Vm,
    options: Value,
    key: &str,
    allowed: &[&str],
    default: Option<usize>,
) -> VmResult<Option<usize>> {
    let value = get(vm, options, key)?;
    if value.is_undefined() {
        return Ok(default);
    }
    let text = vm.coerce_js_string(value)?.to_rust_string();
    match allowed.iter().position(|&name| name == text) {
        Some(index) => Ok(Some(index)),
        None => {
            let message = format!("{text} is not a valid value for {key}");
            Err(vm.throw_error(ErrorKind::Range, &message))
        }
    }
}

/// A rounding mode of Temporal and Intl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoundingMode {
    Ceil,
    Floor,
    Expand,
    Trunc,
    HalfCeil,
    HalfFloor,
    HalfExpand,
    HalfTrunc,
    HalfEven,
}

const ROUNDING_MODES: [(&str, RoundingMode); 9] = [
    ("ceil", RoundingMode::Ceil),
    ("floor", RoundingMode::Floor),
    ("expand", RoundingMode::Expand),
    ("trunc", RoundingMode::Trunc),
    ("halfCeil", RoundingMode::HalfCeil),
    ("halfFloor", RoundingMode::HalfFloor),
    ("halfExpand", RoundingMode::HalfExpand),
    ("halfTrunc", RoundingMode::HalfTrunc),
    ("halfEven", RoundingMode::HalfEven),
];

/// GetRoundingModeOption.
pub(crate) fn rounding_mode_option(
    vm: &mut Vm,
    options: Value,
    fallback: RoundingMode,
) -> VmResult<RoundingMode> {
    let names: Vec<&str> = ROUNDING_MODES.iter().map(|(name, _)| *name).collect();
    let index = string_option(vm, options, "roundingMode", &names, None)?;
    Ok(index.map_or(fallback, |index| ROUNDING_MODES[index].1))
}

/// GetRoundingIncrementOption: an integer from 1 to 10^9.
pub(crate) fn rounding_increment_option(vm: &mut Vm, options: Value) -> VmResult<u64> {
    let value = get(vm, options, "roundingIncrement")?;
    if value.is_undefined() {
        return Ok(1);
    }
    let number = vm.coerce_number(value)?;
    if !number.is_finite() {
        return Err(vm.throw_error(ErrorKind::Range, "roundingIncrement must be finite"));
    }
    let integer = number.trunc();
    if !(1.0..=1e9).contains(&integer) {
        return Err(vm.throw_error(ErrorKind::Range, "roundingIncrement is out of range"));
    }
    Ok(integer as u64)
}

/// ValidateTemporalRoundingIncrement with an exclusive maximum of `dividend`.
pub(crate) fn validate_increment(vm: &mut Vm, increment: u64, dividend: u64) -> VmResult<()> {
    if increment >= dividend || !dividend.is_multiple_of(increment) {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "roundingIncrement does not divide the next larger unit",
        ));
    }
    Ok(())
}

/// GetTemporalFractionalSecondDigitsOption: `None` for "auto", or a digit count up to 9.
pub(crate) fn fractional_second_digits_option(vm: &mut Vm, options: Value) -> VmResult<Option<u8>> {
    let value = get(vm, options, "fractionalSecondDigits")?;
    if value.is_undefined() {
        return Ok(None);
    }
    let Some(number) = value.as_number() else {
        let text = vm.coerce_js_string(value)?.to_rust_string();
        if text != "auto" {
            return Err(vm.throw_error(
                ErrorKind::Range,
                "fractionalSecondDigits must be \"auto\" or 0 to 9",
            ));
        }
        return Ok(None);
    };
    if !number.is_finite() {
        return Err(vm.throw_error(ErrorKind::Range, "fractionalSecondDigits must be finite"));
    }
    let digits = number.floor();
    if !(0.0..=9.0).contains(&digits) {
        return Err(vm.throw_error(ErrorKind::Range, "fractionalSecondDigits is out of range"));
    }
    Ok(Some(digits as u8))
}

/// GetTemporalUnitValuedOption: singular or plural unit names and "auto".
pub(crate) fn unit_option(vm: &mut Vm, options: Value, key: &str) -> VmResult<UnitOption> {
    let mut names: Vec<&str> = Vec::with_capacity(21);
    for unit in Unit::ALL {
        let (singular, plural) = unit.names();
        names.push(singular);
        names.push(plural);
    }
    names.push("auto");
    Ok(match string_option(vm, options, key, &names, None)? {
        None => UnitOption::Unset,
        Some(20) => UnitOption::Auto,
        Some(index) => UnitOption::Unit(Unit::ALL[index / 2]),
    })
}

/// ValidateTemporalUnitValue with `auto` allowed when `allow_auto` is true.
pub(crate) fn validate_unit(
    vm: &mut Vm,
    value: UnitOption,
    group: UnitGroup,
    allow_auto: bool,
) -> VmResult<()> {
    let valid = match value {
        UnitOption::Unset => true,
        UnitOption::Auto => allow_auto,
        UnitOption::Unit(unit) => match group {
            UnitGroup::Time => unit >= Unit::Hour,
            UnitGroup::DateTime => true,
        },
    };
    if valid {
        return Ok(());
    }
    Err(vm.throw_error(ErrorKind::Range, "invalid unit for this operation"))
}

/// The `relativeTo` option. Relative durations need Temporal.PlainDate and
/// Temporal.ZonedDateTime, which are not implemented yet, so any value but undefined is
/// refused.
pub(crate) fn relative_to_option(vm: &mut Vm, options: Value) -> VmResult<()> {
    let value = get(vm, options, "relativeTo")?;
    if value.is_undefined() {
        return Ok(());
    }
    Err(vm.throw_error(
        ErrorKind::Type,
        "relativeTo is not supported until Temporal.PlainDate is implemented",
    ))
}

/// ToIntegerIfIntegral: a RangeError unless the value converts to an integral Number.
pub(crate) fn to_integer_if_integral(vm: &mut Vm, value: Value) -> VmResult<f64> {
    let number = vm.coerce_number(value)?;
    if !number.is_finite() || number.trunc() != number {
        return Err(vm.throw_error(ErrorKind::Range, "value must be an integer"));
    }
    // ℝ of -0 is 0.
    Ok(number + 0.0)
}

pub(crate) fn string_value(vm: &mut Vm, text: &str) -> VmResult<Value> {
    vm.alloc_string_value(JsStr::from_str_lossless(text))
}

// ------------------------------------------------------------------------------- rounding

/// The rounding of a magnitude between two integers, after the sign is taken out.
#[derive(Clone, Copy)]
enum UnsignedRounding {
    Zero,
    Infinity,
    HalfZero,
    HalfInfinity,
    HalfEven,
}

fn unsigned_rounding(mode: RoundingMode, negative: bool) -> UnsignedRounding {
    use RoundingMode as M;
    use UnsignedRounding as U;
    match (mode, negative) {
        (M::Ceil, false) | (M::Floor, true) | (M::Expand, _) => U::Infinity,
        (M::Ceil, true) | (M::Floor, false) | (M::Trunc, _) => U::Zero,
        (M::HalfCeil, false) | (M::HalfFloor, true) | (M::HalfExpand, _) => U::HalfInfinity,
        (M::HalfCeil, true) | (M::HalfFloor, false) | (M::HalfTrunc, _) => U::HalfZero,
        (M::HalfEven, _) => U::HalfEven,
    }
}

/// RoundNumberToIncrement on an exact integer: `x` rounded to a multiple of `increment`.
pub(crate) fn round_to_increment(x: i128, increment: i128, mode: RoundingMode) -> i128 {
    let quotient = x / increment;
    let remainder = x % increment;
    if remainder == 0 {
        return x;
    }
    let negative = x < 0;
    let lower = quotient.abs();
    let upper = lower + 1;
    let twice = remainder.abs() * 2;
    let chosen = match unsigned_rounding(mode, negative) {
        UnsignedRounding::Zero => lower,
        UnsignedRounding::Infinity => upper,
        UnsignedRounding::HalfZero => {
            if twice > increment {
                upper
            } else {
                lower
            }
        }
        UnsignedRounding::HalfInfinity => {
            if twice >= increment {
                upper
            } else {
                lower
            }
        }
        UnsignedRounding::HalfEven => match twice.cmp(&increment) {
            core::cmp::Ordering::Greater => upper,
            core::cmp::Ordering::Less => lower,
            core::cmp::Ordering::Equal if lower % 2 == 0 => lower,
            core::cmp::Ordering::Equal => upper,
        },
    };
    let magnitude = chosen * increment;
    if negative { -magnitude } else { magnitude }
}

/// The Number nearest to `numerator / denominator`, rounded once (half to even).
pub(crate) fn rational_to_f64(numerator: i128, denominator: i128) -> f64 {
    debug_assert!(denominator > 0);
    if numerator % denominator == 0 {
        return (numerator / denominator) as f64;
    }
    let negative = numerator < 0;
    let magnitude = numerator.unsigned_abs();
    let denominator = denominator.unsigned_abs();
    // Scale the dividend to 120 bits, so the quotient keeps far more than 53 significant
    // bits; the lowest bit then records whether any remainder was dropped.
    let shift = 120u32.saturating_sub(128 - magnitude.leading_zeros());
    let scaled = magnitude << shift;
    let mut quotient = scaled / denominator;
    if !scaled.is_multiple_of(denominator) {
        quotient |= 1;
    }
    let value = quotient as f64 * f64::from_bits(u64::from(1023 - shift) << 52);
    if negative { -value } else { value }
}
