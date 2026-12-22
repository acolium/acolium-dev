//! Intl.PluralRules (ECMA-402 section 17).

use super::cldr::Locale;
use super::number_format::range_arguments;
use super::numbers::{CompactDisplay, Notation, NumberOptions, default_numbering};
use super::plural;
use super::service::{
    digit_options, named_option, numeric_of, precision_entries, precision_from, precision_slots,
    read_locale_matcher, resolve_locale,
};
use super::{Op, PLURAL_RULES, arg, canonicalize_locale_list, coerce_options, incompatible};
use crate::temporal::string_value;
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

const TYPES: [&str; 2] = ["cardinal", "ordinal"];

// The internal slots: the tag, then the locale, the type, the notation and the compact display,
// then the digits options.
const FIRST_DIGITS: usize = 5;

fn construct(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(PLURAL_RULES)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let requested = canonicalize_locale_list(vm, arg(args, 0))?;
    let options = coerce_options(vm, arg(args, 1))?;
    read_locale_matcher(vm, options)?;
    let kind = named_option(vm, options, "type", &TYPES, 0)?;
    let notation = named_option(vm, options, "notation", Notation::NAMES, 0)?;
    let compact = named_option(vm, options, "compactDisplay", CompactDisplay::NAMES, 0)?;
    let precision = digit_options(vm, options, (0, 3), Notation::from_index(notation))?;
    let resolved = resolve_locale(&requested, &[], |_, _, _| false)?;
    let mut slots = vec![string_value(vm, &resolved.tag)?];
    let numbers = [resolved.locale.index(), kind, notation, compact];
    slots.extend(numbers.map(|number| Value::number(number as f64)));
    slots.extend(precision_slots(&precision));
    super::alloc(vm, PLURAL_RULES, proto, &slots)
}

/// The number options of a PluralRules object, and whether it is ordinal.
fn stored(slots: &[Value]) -> (NumberOptions, bool) {
    let number = |index: usize| {
        let slot = slots.get(index).and_then(|slot| slot.as_number());
        slot.unwrap_or(0.0) as usize
    };
    let locale = Locale::at(number(1));
    let mut format = NumberOptions::new(locale, default_numbering(locale));
    format.notation = Notation::from_index(number(3));
    format.compact_display = CompactDisplay::from_index(number(4));
    format.precision = precision_from(slots.get(FIRST_DIGITS..).unwrap_or_default());
    (format, number(2) == 1)
}

/// Runs the PluralRules function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    is_construct: bool,
) -> VmResult<Value> {
    if op == Op::PluralRulesCtor {
        if !is_construct {
            let message = "Intl.PluralRules must be called with new";
            return Err(vm.throw_error(ErrorKind::Type, message));
        }
        return construct(vm, args);
    }
    let Some(slots) = super::slots(vm, this, PLURAL_RULES)? else {
        let method = match op {
            Op::PluralRulesSelect => "select",
            Op::PluralRulesSelectRange => "selectRange",
            _ => "resolvedOptions",
        };
        return Err(incompatible(vm, PLURAL_RULES, method));
    };
    let (format, ordinal) = stored(&slots);
    match op {
        Op::PluralRulesSelect => {
            let number = vm.coerce_number(arg(args, 0))?;
            let category = format.plural_category(&numeric_of(number), ordinal);
            string_value(vm, category)
        }
        Op::PluralRulesSelectRange => {
            let (start, end) = range_arguments(vm, args)?;
            let same = format.format(&start) == format.format(&end);
            let start = format.plural_category(&start, ordinal);
            let end = format.plural_category(&end, ordinal);
            // CLDR has no data for ranges of ordinals, which end as their last number does.
            let category = if same || ordinal {
                end
            } else {
                plural::range_category(format.locale, start, end)
            };
            string_value(vm, category)
        }
        _ => {
            let kind = TYPES[usize::from(ordinal)];
            let mut entries = vec![
                ("locale", slots[0]),
                ("type", string_value(vm, kind)?),
                ("notation", string_value(vm, format.notation.name())?),
            ];
            if format.notation == Notation::Compact {
                let display = string_value(vm, format.compact_display.name())?;
                entries.push(("compactDisplay", display));
            }
            let [digits, rounding] = precision_entries(vm, &format.precision)?;
            entries.extend(digits);
            let categories = plural::categories(format.locale, ordinal);
            let categories = super::string_array(vm, &categories)?;
            entries.push(("pluralCategories", categories));
            entries.extend(rounding);
            super::data_object(vm, &entries)
        }
    }
}
