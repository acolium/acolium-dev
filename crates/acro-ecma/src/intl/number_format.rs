//! Intl.NumberFormat (ECMA-402 section 16).

use super::cldr::{CURRENCY_DIGITS, Locale};
use super::decimal::Numeric;
use super::numbers::{
    CompactDisplay, CurrencyDisplay, CurrencySign, Grouping, Notation, NumberOptions, SignDisplay,
    Style, Width, default_numbering, numbering_index, numbering_name, text_of,
};
use super::service::{
    chain, digit_options, keyword_option, named_option, parts_array, precision_entries,
    precision_from, precision_slots, read_locale_matcher, resolve_locale, sourced_parts_array,
    to_numeric, unwrap,
};
use super::{NUMBER_FORMAT, Op, arg, canonicalize_locale_list, coerce_options, incompatible};
use crate::temporal::{get, string_value};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

// The internal slots. The digits options are the last ones.
const TAG: u32 = 0;
const CURRENCY: u32 = 1;
const UNIT: u32 = 2;
const BOUND_FORMAT: u32 = 3;
const FIRST_NUMBER: usize = 4;
const NUMBERS: usize = 10;

/// IsWellFormedUnitIdentifier.
fn is_unit(unit: &str) -> bool {
    let simple = |unit: &str| super::UNITS.binary_search(&unit).is_ok();
    simple(unit)
        || unit
            .split_once("-per-")
            .is_some_and(|(above, below)| simple(above) && simple(below))
}

/// CurrencyDigits.
fn currency_digits(currency: &str) -> u8 {
    CURRENCY_DIGITS
        .binary_search_by(|(code, _)| (*code).cmp(currency))
        .ok()
        .and_then(|index| CURRENCY_DIGITS.get(index))
        .map_or(2, |entry| entry.1)
}

/// GetOption for a string that `is_valid` must accept.
fn valid_string(
    vm: &mut Vm,
    options: Value,
    key: &str,
    is_valid: impl Fn(&str) -> bool,
) -> VmResult<Option<String>> {
    let value = get(vm, options, key)?;
    if value.is_undefined() {
        return Ok(None);
    }
    let text = vm.coerce_js_string(value)?.to_rust_string();
    if is_valid(&text) {
        return Ok(Some(text));
    }
    let message = format!("{text:?} is not a valid {key}");
    Err(vm.throw_error(ErrorKind::Range, &message))
}

/// The `useGrouping` option: a boolean or a string.
fn grouping_option(vm: &mut Vm, options: Value, default: Grouping) -> VmResult<Grouping> {
    let value = get(vm, options, "useGrouping")?;
    if value.is_undefined() {
        return Ok(default);
    }
    if value == Value::TRUE {
        return Ok(Grouping::Always);
    }
    if !vm.to_boolean(value)? {
        return Ok(Grouping::Never);
    }
    let text = vm.coerce_js_string(value)?.to_rust_string();
    match text.as_str() {
        "true" | "false" => Ok(default),
        _ => match Grouping::NAMES.iter().position(|&name| name == text) {
            Some(index) => Ok(Grouping::from_index(index)),
            None => {
                let message = format!("{text:?} is not a valid value for useGrouping");
                Err(vm.throw_error(ErrorKind::Range, &message))
            }
        },
    }
}

/// The options of a new number format, with its resolved locale tag.
pub(super) fn resolve(
    vm: &mut Vm,
    locales: Value,
    options: Value,
) -> VmResult<(NumberOptions, String)> {
    let requested = canonicalize_locale_list(vm, locales)?;
    let options = coerce_options(vm, options)?;
    read_locale_matcher(vm, options)?;
    let numbering = keyword_option(vm, options, "numberingSystem")?;
    let resolved = resolve_locale(&requested, &[("nu", numbering)], |_, _, value| {
        numbering_index(value).is_some()
    })?;
    let numbering = resolved.values.first().cloned().flatten();
    let numbering = numbering
        .and_then(|name| numbering_index(&name))
        .unwrap_or_else(|| default_numbering(resolved.locale));
    let mut format = NumberOptions::new(resolved.locale, numbering);

    // SetNumberFormatUnitOptions.
    let style = named_option(vm, options, "style", Style::NAMES, 0)?;
    format.style = Style::from_index(style);
    let currency = valid_string(vm, options, "currency", |code| {
        code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_alphabetic())
    })?;
    if format.style == Style::Currency && currency.is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "the currency style needs a currency"));
    }
    let display = CurrencyDisplay::Symbol as usize;
    let display = named_option(
        vm,
        options,
        "currencyDisplay",
        CurrencyDisplay::NAMES,
        display,
    )?;
    let sign = named_option(vm, options, "currencySign", CurrencySign::NAMES, 0)?;
    let unit = valid_string(vm, options, "unit", is_unit)?;
    if format.style == Style::Unit && unit.is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "the unit style needs a unit"));
    }
    let width = named_option(vm, options, "unitDisplay", Width::NAMES, 0)?;
    if format.style == Style::Currency {
        format.currency = currency.unwrap_or_default().to_ascii_uppercase();
        format.currency_display = CurrencyDisplay::from_index(display);
        format.currency_sign = CurrencySign::from_index(sign);
    }
    if format.style == Style::Unit {
        format.unit = unit.unwrap_or_default();
        format.unit_display = Width::from_index(width);
    }

    let notation = named_option(vm, options, "notation", Notation::NAMES, 0)?;
    format.notation = Notation::from_index(notation);
    let fraction = match (format.style, format.notation) {
        (Style::Currency, Notation::Standard) => {
            let digits = currency_digits(&format.currency);
            (digits, digits)
        }
        (Style::Percent, _) => (0, 0),
        _ => (0, 3),
    };
    format.precision = digit_options(vm, options, fraction, format.notation)?;
    let compact = named_option(vm, options, "compactDisplay", CompactDisplay::NAMES, 0)?;
    format.compact_display = CompactDisplay::from_index(compact);
    let default = if format.notation == Notation::Compact {
        Grouping::Min2
    } else {
        Grouping::Auto
    };
    format.grouping = grouping_option(vm, options, default)?;
    let sign = named_option(vm, options, "signDisplay", SignDisplay::NAMES, 0)?;
    format.sign_display = SignDisplay::from_index(sign);
    Ok((format, resolved.tag))
}

fn construct(vm: &mut Vm, this: Value, args: &[Value], construct: bool) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(NUMBER_FORMAT)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let (format, tag) = resolve(vm, arg(args, 0), arg(args, 1))?;
    let numbers: [usize; NUMBERS] = [
        format.locale.index(),
        format.numbering,
        format.style as usize,
        format.currency_display as usize,
        format.currency_sign as usize,
        format.unit_display as usize,
        format.notation as usize,
        format.compact_display as usize,
        format.grouping as usize,
        format.sign_display as usize,
    ];
    let mut slots = vec![
        string_value(vm, &tag)?,
        string_value(vm, &format.currency)?,
        string_value(vm, &format.unit)?,
        Value::UNDEFINED,
    ];
    slots.extend(numbers.map(|number| Value::number(number as f64)));
    slots.extend(precision_slots(&format.precision));
    let formatter = super::alloc(vm, NUMBER_FORMAT, proto, &slots)?;
    chain(vm, formatter, NUMBER_FORMAT, this, construct)
}

/// The options that the constructor stored in a NumberFormat object.
fn stored(vm: &mut Vm, slots: &[Value]) -> VmResult<NumberOptions> {
    let number = |index: usize| super::index_at(slots, FIRST_NUMBER + index);
    let mut format = NumberOptions::new(Locale::at(number(0)), number(1));
    format.style = Style::from_index(number(2));
    format.currency_display = CurrencyDisplay::from_index(number(3));
    format.currency_sign = CurrencySign::from_index(number(4));
    format.unit_display = Width::from_index(number(5));
    format.notation = Notation::from_index(number(6));
    format.compact_display = CompactDisplay::from_index(number(7));
    format.grouping = Grouping::from_index(number(8));
    format.sign_display = SignDisplay::from_index(number(9));
    format.precision = precision_from(slots.get(FIRST_NUMBER + NUMBERS..).unwrap_or_default());
    match format.style {
        Style::Currency => format.currency = super::text_at(vm, slots, CURRENCY)?,
        Style::Unit => format.unit = super::text_at(vm, slots, UNIT)?,
        _ => {}
    }
    Ok(format)
}

fn resolved_options(vm: &mut Vm, slots: &[Value]) -> VmResult<Value> {
    let format = stored(vm, slots)?;
    let mut entries = vec![("locale", slots[TAG as usize])];
    let mut names = vec![
        ("numberingSystem", numbering_name(format.numbering)),
        ("style", format.style.name()),
    ];
    match format.style {
        Style::Currency => names.extend([
            ("currency", format.currency.as_str()),
            ("currencyDisplay", format.currency_display.name()),
            ("currencySign", format.currency_sign.name()),
        ]),
        Style::Unit => names.extend([
            ("unit", format.unit.as_str()),
            ("unitDisplay", format.unit_display.name()),
        ]),
        _ => {}
    }
    for (key, name) in names {
        entries.push((key, string_value(vm, name)?));
    }
    let [digits, rounding] = precision_entries(vm, &format.precision)?;
    entries.extend(digits);
    entries.push(match format.grouping {
        Grouping::Never => ("useGrouping", Value::FALSE),
        grouping => ("useGrouping", string_value(vm, grouping.name())?),
    });
    entries.push(("notation", string_value(vm, format.notation.name())?));
    if format.notation == Notation::Compact {
        let display = format.compact_display.name();
        entries.push(("compactDisplay", string_value(vm, display)?));
    }
    entries.push(("signDisplay", string_value(vm, format.sign_display.name())?));
    entries.extend(rounding);
    super::data_object(vm, &entries)
}

/// The arguments of `formatRange` and `formatRangeToParts`.
pub(super) fn range_arguments(vm: &mut Vm, args: &[Value]) -> VmResult<(Numeric, Numeric)> {
    let (start, end) = (arg(args, 0), arg(args, 1));
    if start.is_undefined() || end.is_undefined() {
        return Err(vm.throw_error(ErrorKind::Type, "a range needs a start and an end"));
    }
    let start = to_numeric(vm, start)?;
    let end = to_numeric(vm, end)?;
    if start == Numeric::NaN || end == Numeric::NaN {
        return Err(vm.throw_error(ErrorKind::Range, "a range cannot start or end with NaN"));
    }
    Ok((start, end))
}

/// The slots of a NumberFormat receiver.
fn receiver(vm: &mut Vm, this: Value, method: &str) -> VmResult<Vec<Value>> {
    match super::slots(vm, this, NUMBER_FORMAT)? {
        Some(slots) => Ok(slots),
        None => Err(incompatible(vm, NUMBER_FORMAT, method)),
    }
}

/// The `toLocaleString` of Number and BigInt: a number in a new format.
pub(crate) fn format_number(vm: &mut Vm, number: Value, args: &[Value]) -> VmResult<Value> {
    let (format, _) = resolve(vm, arg(args, 0), arg(args, 1))?;
    let number = to_numeric(vm, number)?;
    string_value(vm, &text_of(&format.format(&number)))
}

/// Runs the NumberFormat function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    is_construct: bool,
) -> VmResult<Value> {
    match op {
        Op::NumberFormatCtor => construct(vm, this, args, is_construct),
        Op::NumberFormatFormat => {
            let this = unwrap(vm, this, NUMBER_FORMAT)?;
            let slots = receiver(vm, this, "format")?;
            let bound = slots[BOUND_FORMAT as usize];
            if !bound.is_undefined() {
                return Ok(bound);
            }
            let bound = vm.bound_function(super::id(Op::NumberFormatBound), 1, this)?;
            super::set_slot(vm, this, BOUND_FORMAT, bound)?;
            Ok(bound)
        }
        Op::NumberFormatBound => {
            let slots = receiver(vm, this, "format")?;
            let number = to_numeric(vm, arg(args, 0))?;
            let text = text_of(&stored(vm, &slots)?.format(&number));
            string_value(vm, &text)
        }
        Op::NumberFormatToParts => {
            let slots = receiver(vm, this, "formatToParts")?;
            let number = to_numeric(vm, arg(args, 0))?;
            let parts = stored(vm, &slots)?.format(&number);
            parts_array(vm, &parts)
        }
        Op::NumberFormatRange => {
            let slots = receiver(vm, this, "formatRange")?;
            let (start, end) = range_arguments(vm, args)?;
            let parts = stored(vm, &slots)?.format_range(&start, &end);
            let text: String = parts.into_iter().map(|(part, _)| part.value).collect();
            string_value(vm, &text)
        }
        Op::NumberFormatRangeToParts => {
            let slots = receiver(vm, this, "formatRangeToParts")?;
            let (start, end) = range_arguments(vm, args)?;
            let parts = stored(vm, &slots)?.format_range(&start, &end);
            sourced_parts_array(vm, &parts)
        }
        _ => {
            let this = unwrap(vm, this, NUMBER_FORMAT)?;
            let slots = receiver(vm, this, "resolvedOptions")?;
            resolved_options(vm, &slots)
        }
    }
}
