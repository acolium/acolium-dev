//! Intl.RelativeTimeFormat (ECMA-402 section 18).

use super::cldr::{Locale, plural_text};
use super::numbers::{
    NumberOptions, Part, Width, default_numbering, numbering_index, numbering_name, part, text_of,
};
use super::service::{
    keyword_option, named_option, numeric_of, read_locale_matcher, resolve_locale, unit_parts_array,
};
use super::{
    Op, RELATIVE_TIME_FORMAT, arg, canonicalize_locale_list, coerce_options, incompatible, index_at,
};
use crate::temporal::string_value;
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

const UNITS: [&str; 8] = [
    "second", "minute", "hour", "day", "week", "month", "quarter", "year",
];
const NUMERIC: [&str; 2] = ["always", "auto"];

fn construct(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(RELATIVE_TIME_FORMAT)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let requested = canonicalize_locale_list(vm, arg(args, 0))?;
    let options = coerce_options(vm, arg(args, 1))?;
    read_locale_matcher(vm, options)?;
    let numbering = keyword_option(vm, options, "numberingSystem")?;
    let resolved = resolve_locale(&requested, &[("nu", numbering)], |_, _, value| {
        numbering_index(value).is_some()
    })?;
    let numbering = resolved.values.first().cloned().flatten();
    let numbering = numbering
        .and_then(|name| numbering_index(&name))
        .unwrap_or_else(|| default_numbering(resolved.locale));
    let style = named_option(vm, options, "style", Width::NAMES, Width::Long as usize)?;
    let numeric = named_option(vm, options, "numeric", &NUMERIC, 0)?;
    let mut slots = vec![string_value(vm, &resolved.tag)?];
    let numbers = [resolved.locale.index(), numbering, style, numeric];
    slots.extend(numbers.map(|number| Value::number(number as f64)));
    super::alloc(vm, RELATIVE_TIME_FORMAT, proto, &slots)
}

/// PartitionRelativeTimePattern: the parts, each with whether it belongs to the number.
fn partition(slots: &[Value], value: f64, unit: &str) -> Vec<(Part, bool)> {
    let locale = Locale::at(index_at(slots, 1));
    let style = Width::from_index(index_at(slots, 3)).name();
    if index_at(slots, 4) == 1 {
        let names = locale.parts(&format!("relative.{style}.{unit}.auto"));
        let number = crate::string::number_to_string(value);
        let name = names
            .iter()
            .find_map(|name| name.strip_prefix(number.as_str())?.strip_prefix('='));
        if let Some(name) = name {
            return vec![(part("literal", name), false)];
        }
    }
    let direction = if value.is_sign_negative() {
        "past"
    } else {
        "future"
    };
    let patterns = locale.parts(&format!("relative.{style}.{unit}.{direction}"));
    let format = NumberOptions::new(locale, index_at(slots, 2));
    let number = numeric_of(value.abs());
    let pattern = plural_text(&patterns, format.plural_category(&number, false));
    let Some((before, after)) = pattern.split_once("{0}") else {
        return vec![(part("literal", pattern), false)];
    };
    let mut parts = Vec::new();
    if !before.is_empty() {
        parts.push((part("literal", before), false));
    }
    parts.extend(format.format(&number).into_iter().map(|part| (part, true)));
    if !after.is_empty() {
        parts.push((part("literal", after), false));
    }
    parts
}

/// Runs the RelativeTimeFormat function `op`.
pub(super) fn dispatch(vm: &mut Vm, op: Op, this: Value, args: &[Value]) -> VmResult<Value> {
    if op == Op::RelativeTimeFormatCtor {
        return construct(vm, args);
    }
    let Some(slots) = super::slots(vm, this, RELATIVE_TIME_FORMAT)? else {
        let method = match op {
            Op::RelativeTimeFormatFormat => "format",
            Op::RelativeTimeFormatToParts => "formatToParts",
            _ => "resolvedOptions",
        };
        return Err(incompatible(vm, RELATIVE_TIME_FORMAT, method));
    };
    if op == Op::RelativeTimeFormatResolvedOptions {
        let style = Width::from_index(index_at(&slots, 3)).name();
        let numeric = NUMERIC[index_at(&slots, 4).min(1)];
        let numbering = numbering_name(index_at(&slots, 2));
        let entries = [
            ("locale", slots[0]),
            ("style", string_value(vm, style)?),
            ("numeric", string_value(vm, numeric)?),
            ("numberingSystem", string_value(vm, numbering)?),
        ];
        return super::data_object(vm, &entries);
    }
    let value = vm.coerce_number(arg(args, 0))?;
    let text = vm.coerce_js_string(arg(args, 1))?.to_rust_string();
    // SingularRelativeTimeUnit.
    let singular = text.strip_suffix('s').unwrap_or(&text);
    let Some(unit) = UNITS.into_iter().find(|&unit| unit == singular) else {
        let message = format!("{text:?} is not a unit of relative time");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    if !value.is_finite() {
        return Err(vm.throw_error(ErrorKind::Range, "a relative time must be finite"));
    }
    let parts = partition(&slots, value, unit);
    if op == Op::RelativeTimeFormatToParts {
        let parts: Vec<(Part, Option<&str>)> = parts
            .into_iter()
            .map(|(part, numeric)| (part, numeric.then_some(unit)))
            .collect();
        return unit_parts_array(vm, &parts);
    }
    let parts: Vec<Part> = parts.into_iter().map(|(part, _)| part).collect();
    string_value(vm, &text_of(&parts))
}
