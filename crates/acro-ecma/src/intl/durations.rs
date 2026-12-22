//! Intl.DurationFormat (ECMA-402 section 13).

use super::cldr::Locale;
use super::decimal::{Decimal, Numeric};
use super::lists::{self, ListKind};
use super::numbers::{
    Grouping, NumberOptions, Part, SignDisplay, Style, Width, default_numbering, named_options,
    numbering_index, numbering_name, part, text_of, time_separator,
};
use super::service::{
    keyword_option, named_option, number_option, numeric_of, read_locale_matcher, resolve_locale,
    unit_parts_array,
};
use super::{DURATION_FORMAT, Op, arg, canonicalize_locale_list, incompatible, index_at};
use crate::temporal::duration::{Duration, to_duration};
use crate::temporal::{RoundingMode, options_object, string_option, string_value};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

named_options! {
    BaseStyle { Short = "short", Narrow = "narrow", Long = "long", Digital = "digital" }
    /// The style of one unit. The first three are those of [`Width`]. A fractional unit is part
    /// of the unit before it.
    UnitStyle {
        Short = "short",
        Narrow = "narrow",
        Long = "long",
        Numeric = "numeric",
        TwoDigit = "2-digit",
        Fractional = "fractional",
    }
}

impl UnitStyle {
    fn is_numeric(self) -> bool {
        matches!(self, UnitStyle::Numeric | UnitStyle::TwoDigit)
    }
}

/// The units with the names of their options.
const UNITS: [(&str, &str, &str); 10] = [
    ("year", "years", "yearsDisplay"),
    ("month", "months", "monthsDisplay"),
    ("week", "weeks", "weeksDisplay"),
    ("day", "days", "daysDisplay"),
    ("hour", "hours", "hoursDisplay"),
    ("minute", "minutes", "minutesDisplay"),
    ("second", "seconds", "secondsDisplay"),
    ("millisecond", "milliseconds", "millisecondsDisplay"),
    ("microsecond", "microseconds", "microsecondsDisplay"),
    ("nanosecond", "nanoseconds", "nanosecondsDisplay"),
];
const HOURS: usize = 4;
const MINUTES: usize = 5;
const SECONDS: usize = 6;
const MILLISECONDS: usize = 7;

const DISPLAYS: [&str; 2] = ["auto", "always"];

// The internal slots: the tag, the locale, the numbering system, the style, the fraction digits
// (-1 for none), and then the style and display of each unit.
const FRACTION: usize = 4;
const FIRST_UNIT: usize = 5;

/// GetDurationUnitOptions: the style of a unit and whether it is shown even when it is zero.
fn unit_options(
    vm: &mut Vm,
    options: Value,
    index: usize,
    base: BaseStyle,
    previous: Option<UnitStyle>,
) -> VmResult<(UnitStyle, bool)> {
    let (_, name, display_name) = UNITS[index];
    // Date units have no numeric style, and parts of a second no 2-digit style.
    let allowed = match index {
        0..HOURS => 3,
        HOURS..=SECONDS => 5,
        _ => 4,
    };
    let names = &UnitStyle::NAMES[..allowed];
    let given = string_option(vm, options, name, names, None)?;
    let continues =
        previous.is_some_and(|style| style.is_numeric() || style == UnitStyle::Fractional);
    let mut always = true;
    let mut style = match given {
        Some(style) => UnitStyle::from_index(style),
        None if base == BaseStyle::Digital => {
            always = (HOURS..=SECONDS).contains(&index);
            if index < HOURS {
                UnitStyle::Short
            } else {
                UnitStyle::Numeric
            }
        }
        None if continues => {
            always = index == MINUTES || index == SECONDS;
            UnitStyle::Numeric
        }
        None => {
            always = false;
            UnitStyle::from_index(base as usize)
        }
    };
    if style == UnitStyle::Numeric && index >= MILLISECONDS {
        style = UnitStyle::Fractional;
        always = false;
    }
    let always = named_option(vm, options, display_name, &DISPLAYS, usize::from(always))? == 1;
    let fits = match previous {
        Some(UnitStyle::Fractional) => style == UnitStyle::Fractional,
        Some(UnitStyle::Numeric | UnitStyle::TwoDigit) => {
            style.is_numeric() || style == UnitStyle::Fractional
        }
        _ => true,
    };
    if !fits || always && style == UnitStyle::Fractional {
        let message = format!("the style of {name} conflicts with other options");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    let after_numeric = previous.is_some_and(UnitStyle::is_numeric);
    if after_numeric && (index == MINUTES || index == SECONDS) {
        style = UnitStyle::TwoDigit;
    }
    Ok((style, always))
}

/// The slots of a new duration format.
fn resolve(vm: &mut Vm, args: &[Value]) -> VmResult<Vec<Value>> {
    let requested = canonicalize_locale_list(vm, arg(args, 0))?;
    let options = options_object(vm, arg(args, 1))?;
    read_locale_matcher(vm, options)?;
    let numbering = keyword_option(vm, options, "numberingSystem")?;
    let resolved = resolve_locale(&requested, &[("nu", numbering)], |_, _, value| {
        numbering_index(value).is_some()
    })?;
    let numbering = resolved.values.first().cloned().flatten();
    let numbering = numbering
        .and_then(|name| numbering_index(&name))
        .unwrap_or_else(|| default_numbering(resolved.locale));
    let base = BaseStyle::from_index(named_option(vm, options, "style", BaseStyle::NAMES, 0)?);
    let mut units = Vec::with_capacity(2 * UNITS.len());
    let mut previous = None;
    for index in 0..UNITS.len() {
        let (style, always) = unit_options(vm, options, index, base, previous)?;
        units.extend([style as usize as f64, f64::from(u8::from(always))]);
        if index >= HOURS {
            previous = Some(style);
        }
    }
    let fraction = number_option(vm, options, "fractionalDigits", 0, 9)?;
    let mut slots = vec![string_value(vm, &resolved.tag)?];
    let numbers = [
        resolved.locale.index() as f64,
        numbering as f64,
        base as usize as f64,
        fraction.map_or(-1.0, f64::from),
    ];
    slots.extend(numbers.into_iter().chain(units).map(Value::number));
    Ok(slots)
}

/// DurationToFractional: the value of a unit with the smaller units as its fraction. Every
/// field of a valid duration is far below the limit of the integers used.
fn with_fraction(duration: &Duration, index: usize) -> Numeric {
    let mut total = 0_i128;
    for &field in duration.fields.iter().skip(index) {
        total = total * 1000 + field as i128;
    }
    let power = 3 * (UNITS.len() - 1 - index) as i32;
    let number = Decimal::parse(&total.to_string()).unwrap_or_default();
    Numeric::Finite(number.scaled(-power))
}

/// A part with the unit whose number it belongs to.
type UnitPart = (Part, Option<&'static str>);

/// PartitionDurationFormatPattern.
fn partition(slots: &[Value], duration: &Duration) -> Vec<UnitPart> {
    let locale = Locale::at(index_at(slots, 1));
    let numbering = index_at(slots, 2);
    let base = BaseStyle::from_index(index_at(slots, 3));
    let fraction = slots.get(FRACTION).and_then(|slot| slot.as_number());
    let fraction = fraction
        .filter(|&digits| digits >= 0.0)
        .map(|digits| digits as u8);
    let style_of = |index: usize| UnitStyle::from_index(index_at(slots, FIRST_UNIT + 2 * index));
    let always = |index: usize| index_at(slots, FIRST_UNIT + 2 * index + 1) == 1;
    let negative = duration.sign() < 0;
    // The numbers and units of each element of the list.
    let mut elements: Vec<Vec<UnitPart>> = Vec::new();
    let mut signed = true;
    let mut joins = false;
    for (index, &(unit, _, _)) in UNITS.iter().enumerate() {
        let style = style_of(index);
        let mut number = numeric_of(duration.fields[index]);
        let mut zero = duration.fields[index] == 0.0;
        let mut format = NumberOptions::new(locale, numbering);
        let last = (SECONDS..UNITS.len() - 1).contains(&index)
            && style_of(index + 1) == UnitStyle::Fractional;
        if last {
            number = with_fraction(duration, index);
            zero = duration
                .fields
                .iter()
                .skip(index)
                .all(|&field| field == 0.0);
            format.precision.fraction = Some(fraction.map_or((0, 9), |digits| (digits, digits)));
            format.precision.mode = RoundingMode::Trunc;
        }
        // Minutes between hours and seconds are needed to read those.
        let seconds = duration
            .fields
            .iter()
            .skip(SECONDS)
            .any(|&field| field != 0.0);
        let between = index == MINUTES && joins && (always(SECONDS) || seconds);
        if !zero || always(index) || between {
            if signed {
                signed = false;
                if zero && negative {
                    number = numeric_of(-0.0);
                }
            } else {
                format.sign_display = SignDisplay::Never;
            }
            if style == UnitStyle::TwoDigit {
                format.precision.minimum_integer = 2;
            }
            if style.is_numeric() {
                format.grouping = Grouping::Never;
            } else {
                format.style = Style::Unit;
                format.unit = unit.to_owned();
                format.unit_display = Width::from_index(style as usize);
            }
            let parts = format.format(&number).into_iter();
            let parts = parts.map(|part| (part, Some(unit)));
            match elements.last_mut() {
                Some(element) if joins => {
                    element.push((part("literal", time_separator(&format)), None));
                    element.extend(parts);
                }
                _ => elements.push(parts.collect()),
            }
            joins = joins || style.is_numeric();
        }
        if last {
            break;
        }
    }
    let width = match base {
        BaseStyle::Digital => Width::Short,
        base => Width::from_index(base as usize),
    };
    // Join the texts, and put the parts of each in its place.
    let texts = elements.iter().map(|element| {
        let text: String = element
            .iter()
            .map(|(part, _)| part.value.as_str())
            .collect();
        vec![part("element", text)]
    });
    let joined = lists::join(locale, ListKind::Unit, width, texts.collect());
    let mut elements = elements.into_iter();
    let mut parts = Vec::new();
    for joint in joined {
        if joint.kind == "element" {
            parts.extend(elements.next().unwrap_or_default());
        } else {
            parts.push((joint, None));
        }
    }
    parts
}

fn resolved_options(vm: &mut Vm, slots: &[Value]) -> VmResult<Value> {
    let base = BaseStyle::from_index(index_at(slots, 3)).name();
    let numbering = numbering_name(index_at(slots, 2));
    let mut entries = vec![
        ("locale", slots[0]),
        ("numberingSystem", string_value(vm, numbering)?),
        ("style", string_value(vm, base)?),
    ];
    for (index, &(_, name, display_name)) in UNITS.iter().enumerate() {
        let style = UnitStyle::from_index(index_at(slots, FIRST_UNIT + 2 * index));
        let style = match style {
            UnitStyle::Fractional => UnitStyle::Numeric,
            style => style,
        };
        let display = DISPLAYS[index_at(slots, FIRST_UNIT + 2 * index + 1).min(1)];
        entries.push((name, string_value(vm, style.name())?));
        entries.push((display_name, string_value(vm, display)?));
    }
    let fraction = slots.get(FRACTION).copied().unwrap_or(Value::UNDEFINED);
    if fraction.as_number().is_some_and(|digits| digits >= 0.0) {
        entries.push(("fractionalDigits", fraction));
    }
    super::data_object(vm, &entries)
}

/// Runs the DurationFormat function `op`.
pub(super) fn dispatch(vm: &mut Vm, op: Op, this: Value, args: &[Value]) -> VmResult<Value> {
    if op == Op::DurationFormatCtor {
        let fallback = vm.realm.intl_protos[usize::from(DURATION_FORMAT)];
        let proto = prototype_from_new_target(vm, fallback)?;
        let slots = resolve(vm, args)?;
        return super::alloc(vm, DURATION_FORMAT, proto, &slots);
    }
    let Some(slots) = super::slots(vm, this, DURATION_FORMAT)? else {
        let method = match op {
            Op::DurationFormatFormat => "format",
            Op::DurationFormatToParts => "formatToParts",
            _ => "resolvedOptions",
        };
        return Err(incompatible(vm, DURATION_FORMAT, method));
    };
    if op == Op::DurationFormatResolvedOptions {
        return resolved_options(vm, &slots);
    }
    let duration = to_duration(vm, arg(args, 0))?;
    let parts = partition(&slots, &duration);
    if op == Op::DurationFormatToParts {
        return unit_parts_array(vm, &parts);
    }
    parts_text(vm, parts)
}

fn parts_text(vm: &mut Vm, parts: Vec<UnitPart>) -> VmResult<Value> {
    let parts: Vec<Part> = parts.into_iter().map(|(part, _)| part).collect();
    string_value(vm, &text_of(&parts))
}

/// Temporal.Duration.prototype.toLocaleString.
pub(crate) fn format_duration(vm: &mut Vm, duration: Value, args: &[Value]) -> VmResult<Value> {
    let slots = resolve(vm, args)?;
    let duration = to_duration(vm, duration)?;
    parts_text(vm, partition(&slots, &duration))
}
