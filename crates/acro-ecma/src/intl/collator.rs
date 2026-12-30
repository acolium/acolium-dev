//! Intl.Collator (ECMA-402 section 10).

use super::cldr::Locale;
use super::collation::{CaseFirst, Collation, Sensitivity, kinds, tailoring, tailoring_at};
use super::service::{
    boolean_option, keyword_option, named_option, read_locale_matcher, resolve_locale,
};
use super::{
    COLLATOR, Op, arg, canonicalize_locale_list, coerce_options, incompatible, index_at, set_slot,
};
use crate::string::JsStr;
use crate::temporal::{string_option, string_value};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{Vm, VmResult};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::sync::OnceLock;

const USAGE: [&str; 2] = ["sort", "search"];
const SENSITIVITY: [&str; 4] = ["base", "accent", "case", "variant"];
const CASE_FIRST: [&str; 3] = ["upper", "lower", "false"];

// The slots of a Collator: the locale tag, the bound compare function, the collation, and these
// numbers.
const BOUND: u32 = 1;
const COLLATION: usize = 2;
const USAGE_SLOT: usize = 3;
const TAILORING: usize = 4;
const SENSITIVITY_SLOT: usize = 5;
const CASE_FIRST_SLOT: usize = 6;
const PUNCTUATION: usize = 7;
const NUMERIC: usize = 8;

/// The slots of a new collator (InitializeCollator).
fn resolve(vm: &mut Vm, locales: Value, options: Value) -> VmResult<[Value; 9]> {
    let requested = canonicalize_locale_list(vm, locales)?;
    let options = coerce_options(vm, options)?;
    let usage = named_option(vm, options, "usage", &USAGE, 0)?;
    read_locale_matcher(vm, options)?;
    let collation = keyword_option(vm, options, "collation")?;
    let numeric = boolean_option(vm, options, "numeric")?.map(|numeric| numeric.to_string());
    let case_first = string_option(vm, options, "caseFirst", &CASE_FIRST, None)?;
    let case_first = case_first.map(|index| CASE_FIRST[index].to_owned());
    // Searching has its own rules, whatever the collation.
    let is_search = usage == 1;
    let accepts = |locale: Locale, key: &str, value: &str| match key {
        "co" => !is_search && kinds(locale).contains(&value),
        "kn" => matches!(value, "true" | "false"),
        _ => CASE_FIRST.contains(&value),
    };
    let keys = [("co", collation), ("kn", numeric), ("kf", case_first)];
    let resolved = resolve_locale(&requested, &keys, accepts)?;
    let value = |index: usize| resolved.values.get(index).cloned().flatten();
    let collation = value(0).unwrap_or_else(|| "default".to_owned());
    let kind = if is_search { "search" } else { &collation };
    let index = tailoring(resolved.locale, kind);
    let rules = tailoring_at(index);
    let default = if rules.upper_first { "upper" } else { "false" };
    let case_first = value(2);
    let case_first = case_first.as_deref().unwrap_or(default);
    let case_first = CASE_FIRST.iter().position(|&name| name == case_first);
    let sensitivity = named_option(vm, options, "sensitivity", &SENSITIVITY, 3)?;
    let punctuation = boolean_option(vm, options, "ignorePunctuation")?;
    Ok([
        string_value(vm, &resolved.tag)?,
        Value::UNDEFINED,
        string_value(vm, &collation)?,
        Value::number(usage as f64),
        Value::number(index as f64),
        Value::number(sensitivity as f64),
        Value::number(case_first.unwrap_or(2) as f64),
        Value::bool(punctuation.unwrap_or(rules.ignores_punctuation)),
        Value::bool(value(1).as_deref() == Some("true")),
    ])
}

fn stored(slots: &[Value]) -> Collation {
    Collation {
        tailoring: tailoring_at(index_at(slots, TAILORING)),
        sensitivity: match index_at(slots, SENSITIVITY_SLOT) {
            0 => Sensitivity::Base,
            1 => Sensitivity::Accent,
            2 => Sensitivity::Case,
            _ => Sensitivity::Variant,
        },
        case_first: match index_at(slots, CASE_FIRST_SLOT) {
            0 => CaseFirst::Upper,
            1 => CaseFirst::Lower,
            _ => CaseFirst::Default,
        },
        ignore_punctuation: slots[PUNCTUATION] == Value::TRUE,
        numeric: slots[NUMERIC] == Value::TRUE,
    }
}

fn order_value(order: Ordering) -> Value {
    Value::number(f64::from(order as i8))
}

fn units(string: &JsStr) -> Vec<u16> {
    let mut units = Vec::with_capacity(string.len());
    string.push_units_to(&mut units);
    units
}

fn compare(collation: &Collation, left: &JsStr, right: &JsStr) -> Ordering {
    if let (JsStr::Latin1(left), JsStr::Latin1(right)) = (left, right) {
        if left.is_ascii() && right.is_ascii() {
            if let Some(order) = collation.compare_ascii(left, right) {
                return order;
            }
        }
    }
    collation.compare(&units(left), &units(right))
}

/// The longest locale tag that [`LAST`] keeps.
const LONGEST_TAG: usize = 64;

thread_local! {
    /// The last locale tag that a comparison without options named, with its order.
    static LAST: RefCell<Option<(JsStr, Collation)>> = const { RefCell::new(None) };
}

/// CompareStrings with a collator for `locales` and `options`.
pub(crate) fn locale_compare(
    vm: &mut Vm,
    left: &JsStr,
    right: &JsStr,
    locales: Value,
    options: Value,
) -> VmResult<Value> {
    /// The order of the default locale without options.
    static DEFAULT: OnceLock<Collation> = OnceLock::new();
    if !options.is_undefined() {
        let collation = stored(&resolve(vm, locales, options)?);
        return Ok(order_value(compare(&collation, left, right)));
    }
    let collation = if locales.is_undefined() {
        match DEFAULT.get() {
            Some(collation) => *collation,
            None => {
                let collation = stored(&resolve(vm, locales, options)?);
                *DEFAULT.get_or_init(|| collation)
            }
        }
    } else if let Some(tag) = locales.as_string() {
        // A sort names the same locale for each comparison. What a tag means never changes.
        let tag = vm.heap.flat(tag)?;
        let tag = tag.try_clone().ok_or(crate::vm::Exn::OUT_OF_MEMORY)?;
        let last = LAST.with_borrow(|last| match last {
            Some((known, collation)) if known.cmp_units(&tag).is_eq() => Some(*collation),
            _ => None,
        });
        match last {
            Some(collation) => collation,
            None => {
                let collation = stored(&resolve(vm, locales, options)?);
                if tag.len() <= LONGEST_TAG {
                    LAST.set(Some((tag, collation)));
                }
                collation
            }
        }
    } else {
        stored(&resolve(vm, locales, options)?)
    };
    Ok(order_value(compare(&collation, left, right)))
}

/// Runs the Collator function `op`.
pub(super) fn dispatch(vm: &mut Vm, op: Op, this: Value, args: &[Value]) -> VmResult<Value> {
    if op == Op::CollatorCtor {
        let fallback = vm.realm.intl_protos[usize::from(COLLATOR)];
        let proto = prototype_from_new_target(vm, fallback)?;
        let slots = resolve(vm, arg(args, 0), arg(args, 1))?;
        return super::alloc(vm, COLLATOR, proto, &slots);
    }
    let Some(slots) = super::slots(vm, this, COLLATOR)? else {
        let method = match op {
            Op::CollatorResolvedOptions => "resolvedOptions",
            _ => "compare",
        };
        return Err(incompatible(vm, COLLATOR, method));
    };
    match op {
        Op::CollatorCompare => {
            let bound = slots[BOUND as usize];
            if !bound.is_undefined() {
                return Ok(bound);
            }
            let bound = vm.bound_function(super::id(Op::CollatorBound), 2, this)?;
            set_slot(vm, this, BOUND, bound)?;
            Ok(bound)
        }
        Op::CollatorBound => {
            let left = vm.coerce_js_string(arg(args, 0))?;
            let right = vm.coerce_js_string(arg(args, 1))?;
            let order = compare(&stored(&slots), &left, &right);
            Ok(order_value(order))
        }
        _ => {
            let usage = USAGE[index_at(&slots, USAGE_SLOT).min(1)];
            let sensitivity = SENSITIVITY[index_at(&slots, SENSITIVITY_SLOT).min(3)];
            let case_first = CASE_FIRST[index_at(&slots, CASE_FIRST_SLOT).min(2)];
            let entries = [
                ("locale", slots[0]),
                ("usage", string_value(vm, usage)?),
                ("sensitivity", string_value(vm, sensitivity)?),
                ("ignorePunctuation", slots[PUNCTUATION]),
                ("collation", slots[COLLATION]),
                ("numeric", slots[NUMERIC]),
                ("caseFirst", string_value(vm, case_first)?),
            ];
            super::data_object(vm, &entries)
        }
    }
}
