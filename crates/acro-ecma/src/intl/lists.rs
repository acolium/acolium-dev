//! Intl.ListFormat (ECMA-402 section 14), whose patterns the duration format uses too.

use super::cldr::Locale;
use super::numbers::{Part, Width, named_options, part, text_of};
use super::service::{named_option, parts_array, read_locale_matcher, resolve_locale};
use super::{LIST_FORMAT, Op, arg, canonicalize_locale_list, incompatible, index_at};
use crate::temporal::{options_object, string_value};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

named_options! {
    ListKind { Conjunction = "conjunction", Disjunction = "disjunction", Unit = "unit" }
}

/// Whether Spanish writes `e` for "and" (`conjunction`) or `u` for "or" before `next`, which
/// starts with the sound of the usual word.
fn spanish_word_changes(next: &str, conjunction: bool) -> bool {
    let next = next.to_lowercase();
    if conjunction {
        return next.starts_with(['i', 'í'])
            || next.starts_with("hí")
            || next.starts_with("hi") && !next.starts_with("hia") && !next.starts_with("hie");
    }
    let eleven = next
        .strip_prefix("11")
        .is_some_and(|rest| !rest.starts_with(|digit: char| digit.is_ascii_digit()));
    eleven || next.starts_with(['o', 'ó', '8']) || next.starts_with("ho") || next.starts_with("hó")
}

/// The text between two elements, by the pattern `{0}text{1}`, before the element `next`.
fn separator(locale: Locale, pattern: &str, next: &str) -> String {
    let text = pattern.replace("{0}", "").replace("{1}", "");
    match (locale.language(), text.as_str()) {
        ("es", " y ") if spanish_word_changes(next, true) => " e ".to_owned(),
        ("es", " o ") if spanish_word_changes(next, false) => " u ".to_owned(),
        // The Hebrew conjunction is part of the next word, or joined to a foreign one.
        ("he", " ו") if !next.starts_with(|first| matches!(first, '\u{590}'..='\u{5ff}')) => {
            " ו-".to_owned()
        }
        _ => text,
    }
}

/// CreatePartsFromList: the elements, whose parts are given, with literals between them.
pub(super) fn join(
    locale: Locale,
    kind: ListKind,
    style: Width,
    elements: Vec<Vec<Part>>,
) -> Vec<Part> {
    let patterns = locale.parts(&format!("list.{}.{}", kind.name(), style.name()));
    let count = elements.len();
    let mut parts = Vec::new();
    for (index, element) in elements.into_iter().enumerate() {
        if index > 0 {
            let position = match index {
                _ if count == 2 => 0,
                _ if index == count - 1 => 3,
                1 => 1,
                _ => 2,
            };
            let pattern = patterns.get(position).copied().unwrap_or("{0}, {1}");
            let text = separator(locale, pattern, &text_of(&element));
            parts.push(part("literal", text));
        }
        parts.extend(element);
    }
    parts
}

/// StringListFromIterable.
fn string_list(vm: &mut Vm, iterable: Value) -> VmResult<Vec<String>> {
    let mut strings = Vec::new();
    if iterable.is_undefined() {
        return Ok(strings);
    }
    let iterator = vm.get_iterator(iterable)?;
    let next = vm.iterator_next_method(iterator)?;
    while let Some(value) = vm.iterator_step(iterator, next)? {
        if value.as_string().is_none() {
            let error = vm.throw_error(ErrorKind::Type, "a list may contain only strings");
            return Err(vm.close_iterator_on_error(iterator, error));
        }
        strings.push(vm.coerce_js_string(value)?.to_rust_string());
    }
    Ok(strings)
}

fn construct(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(LIST_FORMAT)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let requested = canonicalize_locale_list(vm, arg(args, 0))?;
    let options = options_object(vm, arg(args, 1))?;
    read_locale_matcher(vm, options)?;
    let resolved = resolve_locale(&requested, &[], |_, _, _| false)?;
    let kind = named_option(vm, options, "type", ListKind::NAMES, 0)?;
    let style = named_option(vm, options, "style", Width::NAMES, Width::Long as usize)?;
    let mut slots = vec![string_value(vm, &resolved.tag)?];
    let numbers = [resolved.locale.index(), kind, style];
    slots.extend(numbers.map(|number| Value::number(number as f64)));
    super::alloc(vm, LIST_FORMAT, proto, &slots)
}

/// Runs the ListFormat function `op`.
pub(super) fn dispatch(vm: &mut Vm, op: Op, this: Value, args: &[Value]) -> VmResult<Value> {
    if op == Op::ListFormatCtor {
        return construct(vm, args);
    }
    let Some(slots) = super::slots(vm, this, LIST_FORMAT)? else {
        let method = match op {
            Op::ListFormatFormat => "format",
            Op::ListFormatToParts => "formatToParts",
            _ => "resolvedOptions",
        };
        return Err(incompatible(vm, LIST_FORMAT, method));
    };
    let kind = ListKind::from_index(index_at(&slots, 2));
    let style = Width::from_index(index_at(&slots, 3));
    if op == Op::ListFormatResolvedOptions {
        let entries = [
            ("locale", slots[0]),
            ("type", string_value(vm, kind.name())?),
            ("style", string_value(vm, style.name())?),
        ];
        return super::data_object(vm, &entries);
    }
    let strings = string_list(vm, arg(args, 0))?;
    let elements = strings.into_iter().map(|text| vec![part("element", text)]);
    let locale = Locale::at(index_at(&slots, 1));
    let parts = join(locale, kind, style, elements.collect());
    if op == Op::ListFormatToParts {
        parts_array(vm, &parts)
    } else {
        string_value(vm, &text_of(&parts))
    }
}
