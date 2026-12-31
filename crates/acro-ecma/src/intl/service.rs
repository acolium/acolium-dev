//! What the constructors of the Intl services share: locale resolution, options, and the
//! legacy way of calling a constructor on an existing object.

use super::cldr::Locale;
use super::decimal::{Decimal, Numeric, Precision};
use super::locale_tag::LocaleTag;
use super::numbers::{Notation, Part};
use super::{arg, canonicalize_locale_list, coerce_options, data_object, string_array};
use crate::builtins::array_of_values;
use crate::heap::{ATTR_DEFAULT, Atom};
use crate::ops::PropertyDescriptor;
use crate::temporal::{RoundingMode, get, string_option, string_value};
use crate::unicode_case::SpecialCasing;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

/// The locale of a runtime without a host preference.
pub(super) const DEFAULT_LOCALE: &str = "en-US";

const LOCALE_MATCHERS: [&str; 2] = ["lookup", "best fit"];

/// Reads the `localeMatcher` option, whose values have the same effect here.
pub(super) fn read_locale_matcher(vm: &mut Vm, options: Value) -> VmResult<()> {
    string_option(vm, options, "localeMatcher", &LOCALE_MATCHERS, None).map(drop)
}

/// The case mappings for the first of `locales`, as TransformCase finds them. `None` is for those
/// that do not depend on the language.
pub(crate) fn special_casing(vm: &mut Vm, locales: Value) -> VmResult<Option<SpecialCasing>> {
    let requested = canonicalize_locale_list(vm, locales)?;
    let language = requested.first().map(|tag| tag.id.language.as_str());
    Ok(match language {
        Some("tr" | "az") => Some(SpecialCasing::Turkic),
        Some("lt") => Some(SpecialCasing::Lithuanian),
        _ => None,
    })
}

/// SupportedLocales, as the static function of every service.
pub(super) fn supported_locales_of(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let requested = canonicalize_locale_list(vm, arg(args, 0))?;
    let options = coerce_options(vm, arg(args, 1))?;
    read_locale_matcher(vm, options)?;
    let supported: Vec<String> = requested
        .iter()
        .filter(|tag| Locale::matching(tag).is_some())
        .map(LocaleTag::to_string)
        .collect();
    string_array(vm, &supported)
}

/// The result of ResolveLocale.
pub(super) struct Resolved {
    pub(super) locale: Locale,
    /// The resolved tag, with the extension keywords that were used.
    pub(super) tag: String,
    /// The value of each key, or `None` for the default of the locale.
    pub(super) values: Vec<Option<String>>,
}

/// ResolveLocale. `keys` are the relevant extension keys in order, each with the value of its
/// option, and `accepts` says whether a locale has a value for a key.
pub(super) fn resolve_locale(
    requested: &[LocaleTag],
    keys: &[(&str, Option<String>)],
    accepts: impl Fn(Locale, &str, &str) -> bool,
) -> VmResult<Resolved> {
    let found = requested
        .iter()
        .find_map(|tag| Locale::matching(tag).map(|locale| (locale, Some(tag))));
    let default = || Locale::named(DEFAULT_LOCALE).map(|locale| (locale, None));
    let (locale, tag) = found
        .or_else(default)
        .ok_or(Exn(&Failure::Internal("the default locale has no data")))?;
    let mut extension = String::new();
    let mut values = Vec::with_capacity(keys.len());
    for (key, option) in keys {
        let mut value = None;
        if let Some(asked) = tag.and_then(|tag| tag.keyword(key)) {
            let asked = if asked.is_empty() { "true" } else { asked };
            if accepts(locale, key, asked) {
                value = Some(asked.to_owned());
            }
        }
        let mut from_tag = value.is_some();
        if let Some(option) = option {
            let option = canonical_value(key, option);
            if value.as_ref() != Some(&option) && accepts(locale, key, &option) {
                value = Some(option);
                from_tag = false;
            }
        }
        if let (true, Some(value)) = (from_tag, &value) {
            extension.push('-');
            extension.push_str(key);
            if value != "true" {
                extension.push('-');
                extension.push_str(value);
            }
        }
        values.push(value);
    }
    let mut tag = locale.name().to_owned();
    if !extension.is_empty() {
        tag.push_str("-u");
        tag.push_str(&extension);
    }
    Ok(Resolved {
        locale,
        tag,
        values,
    })
}

/// The canonical form of an option's value for an extension key.
fn canonical_value(key: &str, value: &str) -> String {
    let mut tag = LocaleTag::default();
    tag.set_keyword(key, &value.to_ascii_lowercase());
    tag.canonicalize();
    match tag.keyword(key) {
        Some("") | None => "true".to_owned(),
        Some(value) => value.to_owned(),
    }
}

/// The value of an option for an extension key: a string of the `type` syntax.
pub(super) fn keyword_option(vm: &mut Vm, options: Value, name: &str) -> VmResult<Option<String>> {
    super::locale::checked_option(vm, options, name, super::locale_tag::is_value)
}

/// GetOption for a string of names with a default.
pub(super) fn named_option(
    vm: &mut Vm,
    options: Value,
    key: &str,
    names: &[&str],
    default: usize,
) -> VmResult<usize> {
    let index = string_option(vm, options, key, names, Some(default))?;
    Ok(index.unwrap_or(default))
}

/// GetOption for an optional boolean.
pub(super) fn boolean_option(vm: &mut Vm, options: Value, key: &str) -> VmResult<Option<bool>> {
    let value = get(vm, options, key)?;
    if value.is_undefined() {
        return Ok(None);
    }
    vm.to_boolean(value).map(Some)
}

/// DefaultNumberOption.
fn number_in_range(
    vm: &mut Vm,
    value: Value,
    key: &str,
    minimum: u16,
    maximum: u16,
) -> VmResult<Option<u16>> {
    if value.is_undefined() {
        return Ok(None);
    }
    let number = vm.coerce_number(value)?;
    if number >= f64::from(minimum) && number <= f64::from(maximum) {
        return Ok(Some(number as u16));
    }
    let message = format!("{key} must be from {minimum} to {maximum}");
    Err(vm.throw_error(ErrorKind::Range, &message))
}

/// GetNumberOption.
pub(super) fn number_option(
    vm: &mut Vm,
    options: Value,
    key: &str,
    minimum: u16,
    maximum: u16,
) -> VmResult<Option<u16>> {
    let value = get(vm, options, key)?;
    number_in_range(vm, value, key, minimum, maximum)
}

const ROUNDING_INCREMENTS: [u16; 15] = [
    1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000,
];

/// SetNumberFormatDigitOptions.
pub(super) fn digit_options(
    vm: &mut Vm,
    options: Value,
    default_fraction: (u8, u8),
    notation: Notation,
) -> VmResult<Precision> {
    let minimum_integer = number_option(vm, options, "minimumIntegerDigits", 1, 21)?.unwrap_or(1);
    let minimum_fraction = get(vm, options, "minimumFractionDigits")?;
    let maximum_fraction = get(vm, options, "maximumFractionDigits")?;
    let minimum_significant = get(vm, options, "minimumSignificantDigits")?;
    let maximum_significant = get(vm, options, "maximumSignificantDigits")?;
    let increment = number_option(vm, options, "roundingIncrement", 1, 5000)?.unwrap_or(1);
    if !ROUNDING_INCREMENTS.contains(&increment) {
        let message = format!("{increment} is not a valid rounding increment");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    let mode = crate::temporal::rounding_mode_option(vm, options, RoundingMode::HalfExpand)?;
    let priorities = ["auto", "morePrecision", "lessPrecision"];
    let priority = named_option(vm, options, "roundingPriority", &priorities, 0)?;
    let trailing = ["auto", "stripIfInteger"];
    let strip_if_integer = named_option(vm, options, "trailingZeroDisplay", &trailing, 0)? == 1;
    let default_fraction = if increment == 1 {
        default_fraction
    } else {
        (default_fraction.0, default_fraction.0)
    };
    let has_significant =
        !minimum_significant.is_undefined() || !maximum_significant.is_undefined();
    let has_fraction = !minimum_fraction.is_undefined() || !maximum_fraction.is_undefined();
    let auto = priority == 0;
    let need_significant = !auto || has_significant;
    let need_fraction =
        !auto || !(has_significant || !has_fraction && notation == Notation::Compact);
    let mut significant = None;
    if need_significant {
        let (low, high) = (minimum_significant, maximum_significant);
        let low = number_in_range(vm, low, "minimumSignificantDigits", 1, 21)?.unwrap_or(1);
        let high = number_in_range(vm, high, "maximumSignificantDigits", low, 21)?.unwrap_or(21);
        significant = Some((low as u8, high as u8));
    }
    let mut fraction = None;
    if need_fraction {
        let (low, high) = (minimum_fraction, maximum_fraction);
        let low = number_in_range(vm, low, "minimumFractionDigits", 0, 100)?;
        let high = number_in_range(vm, high, "maximumFractionDigits", 0, 100)?;
        let (low, high) = (low.map(|low| low as u8), high.map(|high| high as u8));
        fraction = Some(match (low, high) {
            (None, None) => default_fraction,
            (None, Some(high)) => (default_fraction.0.min(high), high),
            (Some(low), None) => (low, default_fraction.1.max(low)),
            (Some(low), Some(high)) if low <= high => (low, high),
            _ => {
                let message = "minimumFractionDigits is greater than maximumFractionDigits";
                return Err(vm.throw_error(ErrorKind::Range, message));
            }
        });
    }
    let mut more_precision = priority == 1;
    if significant.is_none() && fraction.is_none() {
        // Compact notation: at least two significant digits.
        fraction = Some((0, 0));
        significant = Some((1, 2));
        more_precision = true;
    }
    if increment != 1 {
        if significant.is_some() {
            let message = "roundingIncrement needs only fraction digits";
            return Err(vm.throw_error(ErrorKind::Type, message));
        }
        if fraction.is_some_and(|(low, high)| low != high) {
            let message = "roundingIncrement needs equal minimum and maximum fraction digits";
            return Err(vm.throw_error(ErrorKind::Range, message));
        }
    }
    Ok(Precision {
        minimum_integer: minimum_integer as u8,
        fraction,
        significant,
        more_precision,
        increment,
        mode,
        strip_if_integer,
    })
}

/// The number of slots [`precision_slots`] fills.
pub(super) const PRECISION_SLOTS: usize = 9;

/// A precision as internal slots.
pub(super) fn precision_slots(precision: &Precision) -> [Value; PRECISION_SLOTS] {
    let pair = |range: Option<(u8, u8)>| {
        range.map_or((-1.0, -1.0), |(low, high)| {
            (f64::from(low), f64::from(high))
        })
    };
    let (fraction, significant) = (pair(precision.fraction), pair(precision.significant));
    [
        f64::from(precision.minimum_integer),
        fraction.0,
        fraction.1,
        significant.0,
        significant.1,
        f64::from(u8::from(precision.more_precision)),
        f64::from(precision.increment),
        crate::temporal::rounding_mode_index(precision.mode) as f64,
        f64::from(u8::from(precision.strip_if_integer)),
    ]
    .map(Value::number)
}

/// The precision that [`precision_slots`] stored.
pub(super) fn precision_from(slots: &[Value]) -> Precision {
    let number = |index: usize| {
        slots
            .get(index)
            .and_then(|slot| slot.as_number())
            .unwrap_or(0.0)
    };
    let pair = |index: usize| {
        let (low, high) = (number(index), number(index + 1));
        (low >= 0.0).then_some((low as u8, high as u8))
    };
    Precision {
        minimum_integer: number(0) as u8,
        fraction: pair(1),
        significant: pair(3),
        more_precision: number(5) != 0.0,
        increment: number(6) as u16,
        mode: crate::temporal::rounding_mode_at(number(7) as usize),
        strip_if_integer: number(8) != 0.0,
    }
}

/// The entries of `resolvedOptions` for the digits, and those for the rounding.
pub(super) fn precision_entries(
    vm: &mut Vm,
    precision: &Precision,
) -> VmResult<[Vec<(&'static str, Value)>; 2]> {
    let number = |number: u8| Value::number(f64::from(number));
    let mut digits = vec![("minimumIntegerDigits", number(precision.minimum_integer))];
    if let Some((low, high)) = precision.fraction {
        digits.push(("minimumFractionDigits", number(low)));
        digits.push(("maximumFractionDigits", number(high)));
    }
    if let Some((low, high)) = precision.significant {
        digits.push(("minimumSignificantDigits", number(low)));
        digits.push(("maximumSignificantDigits", number(high)));
    }
    let both = precision.fraction.is_some() && precision.significant.is_some();
    let priority = match (both, precision.more_precision) {
        (false, _) => "auto",
        (true, true) => "morePrecision",
        (true, false) => "lessPrecision",
    };
    let trailing = if precision.strip_if_integer {
        "stripIfInteger"
    } else {
        "auto"
    };
    let increment = Value::number(f64::from(precision.increment));
    let mode = crate::temporal::rounding_mode_name(precision.mode);
    let rounding = vec![
        ("roundingIncrement", increment),
        ("roundingMode", string_value(vm, mode)?),
        ("roundingPriority", string_value(vm, priority)?),
        ("trailingZeroDisplay", string_value(vm, trailing)?),
    ];
    Ok([digits, rounding])
}

// -------------------------------------------------------------------------------- values

/// The Intl mathematical value of a Number: its shortest decimal, which is what the program
/// wrote, rather than the exact binary value.
pub(super) fn numeric_of(number: f64) -> Numeric {
    if number.is_nan() {
        return Numeric::NaN;
    }
    if number.is_infinite() {
        return Numeric::Infinity(number < 0.0);
    }
    Decimal::parse(&format!("{number:e}")).map_or(Numeric::NaN, Numeric::Finite)
}

/// ToIntlMathematicalValue.
pub(super) fn to_numeric(vm: &mut Vm, value: Value) -> VmResult<Numeric> {
    let primitive = vm.convert_to_primitive(value, "number")?;
    if primitive.is_bigint() {
        let text = vm
            .read_bigint(primitive)?
            .to_string_radix(10, &mut vm.meter())?;
        return Ok(Decimal::parse(&text).map_or(Numeric::NaN, Numeric::Finite));
    }
    let number = vm.coerce_number(primitive)?;
    if primitive.as_string().is_some() && number.is_finite() && number != 0.0 {
        // A string keeps the digits that a Number would lose, unless it is out of range.
        let text = vm.coerce_js_string(primitive)?;
        let trimmed = text.to_rust_string();
        let trimmed = trimmed.trim_matches(|c: char| {
            u16::try_from(u32::from(c)).is_ok_and(crate::string::is_js_whitespace)
        });
        let mut exact = Decimal::parse(trimmed);
        if exact.is_none() {
            let integer = crate::bigint::parse_bigint_text(&text, &mut vm.meter())?;
            if let Some(integer) = integer {
                exact = Decimal::parse(&integer.to_string_radix(10, &mut vm.meter())?);
            }
        }
        if let Some(exact) = exact {
            return Ok(Numeric::Finite(exact));
        }
    }
    Ok(numeric_of(number))
}

// -------------------------------------------------------------------------------- results

/// An array of `{ type, value }` objects.
pub(super) fn parts_array(vm: &mut Vm, parts: &[Part]) -> VmResult<Value> {
    let mut objects = Vec::with_capacity(parts.len());
    for part in parts {
        let kind = string_value(vm, part.kind)?;
        let value = string_value(vm, &part.value)?;
        objects.push(data_object(vm, &[("type", kind), ("value", value)])?);
    }
    array_of_values(vm, &objects)
}

/// An array of `{ type, value }` objects, some with a `unit`.
pub(super) fn unit_parts_array(vm: &mut Vm, parts: &[(Part, Option<&str>)]) -> VmResult<Value> {
    let mut objects = Vec::with_capacity(parts.len());
    for (part, unit) in parts {
        let kind = string_value(vm, part.kind)?;
        let mut entries = vec![("type", kind), ("value", string_value(vm, &part.value)?)];
        if let Some(unit) = unit {
            entries.push(("unit", string_value(vm, unit)?));
        }
        objects.push(data_object(vm, &entries)?);
    }
    array_of_values(vm, &objects)
}

/// An array of `{ type, value, source }` objects.
pub(super) fn sourced_parts_array(vm: &mut Vm, parts: &[(Part, &str)]) -> VmResult<Value> {
    let mut objects = Vec::with_capacity(parts.len());
    for (part, source) in parts {
        let kind = string_value(vm, part.kind)?;
        let value = string_value(vm, &part.value)?;
        let source = string_value(vm, source)?;
        let entries = [("type", kind), ("value", value), ("source", source)];
        objects.push(data_object(vm, &entries)?);
    }
    array_of_values(vm, &objects)
}

// -------------------------------------------------------------------------------- legacy calls

/// Whether `value` inherits from the prototype of `class` (OrdinaryHasInstance of its
/// constructor, whose `prototype` cannot change).
fn inherits_from(vm: &mut Vm, value: Value, class: u8) -> VmResult<bool> {
    let wanted = Value::object(vm.realm.intl_protos[usize::from(class)]);
    let mut object = value.as_object();
    while let Some(current) = object {
        let proto = vm.prototype_of_object(current)?;
        if proto == wanted {
            return Ok(true);
        }
        object = proto.as_object();
    }
    Ok(false)
}

/// The symbol %Intl%.[[FallbackSymbol]] of the current realm.
fn fallback_symbol(vm: &mut Vm) -> VmResult<Value> {
    let holder = vm.realm.intl_fallback;
    get(vm, Value::object(holder), "symbol")
}

/// ChainNumberFormat and ChainDateTimeFormat: a constructor called without `new` on an object
/// that inherits from its prototype stores the formatter there and returns that object.
pub(super) fn chain(
    vm: &mut Vm,
    formatter: Value,
    class: u8,
    this: Value,
    construct: bool,
) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Ok(formatter);
    };
    if construct || !inherits_from(vm, this, class)? {
        return Ok(formatter);
    }
    let symbol = fallback_symbol(vm)?;
    let key = vm.property_key(symbol, true)?;
    let descriptor = PropertyDescriptor {
        value: Some(formatter),
        writable: Some(false),
        enumerable: Some(false),
        configurable: Some(false),
        ..PropertyDescriptor::default()
    };
    if !vm.define_property(object, key, descriptor)? {
        return Err(vm.throw_error(ErrorKind::Type, "cannot define the formatter property"));
    }
    Ok(this)
}

/// UnwrapNumberFormat and UnwrapDateTimeFormat.
pub(super) fn unwrap(vm: &mut Vm, value: Value, class: u8) -> VmResult<Value> {
    if super::slot(vm, value, class, 0)?.is_none() && inherits_from(vm, value, class)? {
        let symbol = fallback_symbol(vm)?;
        return vm.get_keyed(value, symbol);
    }
    Ok(value)
}

/// The object that holds the fallback symbol of a realm.
pub(crate) fn fallback_holder(heap: &mut crate::heap::Heap) -> Result<ObjRef, crate::heap::Fault> {
    let holder = heap.alloc_object(Value::NULL, crate::heap::Kind::Ordinary)?;
    let description = crate::string::JsStr::from_str_lossless("IntlLegacyConstructedSymbol");
    let symbol: Atom = heap.new_symbol(Some(description))?;
    let key = heap.intern_str("symbol")?;
    heap.add_property_with(holder, key, Value::symbol(symbol.0), ATTR_DEFAULT)?;
    Ok(holder)
}
