//! Intl.DisplayNames (ECMA-402 section 12).

use super::cldr::Locale;
use super::locale_tag::{LanguageId, LocaleTag, is_region, is_script, is_value, title_case};
use super::numbers::Width;
use super::service::{named_option, read_locale_matcher, resolve_locale};
use super::{DISPLAY_NAMES, Op, arg, canonicalize_locale_list, incompatible, index_at};
use crate::temporal::{options_object, string_option, string_value};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

const TYPES: [&str; 6] = [
    "language",
    "region",
    "script",
    "currency",
    "calendar",
    "dateTimeField",
];
const FALLBACK: [&str; 2] = ["code", "none"];
const LANGUAGE_DISPLAY: [&str; 2] = ["dialect", "standard"];

/// The codes of the type `dateTimeField`.
const FIELDS: [&str; 12] = [
    "era",
    "year",
    "quarter",
    "month",
    "weekOfYear",
    "weekday",
    "day",
    "dayPeriod",
    "hour",
    "minute",
    "second",
    "timeZoneName",
];

fn construct(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(DISPLAY_NAMES)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let requested = canonicalize_locale_list(vm, arg(args, 0))?;
    if arg(args, 1).is_undefined() {
        return Err(vm.throw_error(ErrorKind::Type, "Intl.DisplayNames requires options"));
    }
    let options = options_object(vm, arg(args, 1))?;
    read_locale_matcher(vm, options)?;
    let resolved = resolve_locale(&requested, &[], |_, _, _| false)?;
    let style = named_option(vm, options, "style", Width::NAMES, Width::Long as usize)?;
    let Some(kind) = string_option(vm, options, "type", &TYPES, None)? else {
        return Err(vm.throw_error(ErrorKind::Type, "the option type is required"));
    };
    let fallback = named_option(vm, options, "fallback", &FALLBACK, 0)?;
    let display = named_option(vm, options, "languageDisplay", &LANGUAGE_DISPLAY, 0)?;
    let mut slots = vec![string_value(vm, &resolved.tag)?];
    let numbers = [resolved.locale.index(), style, kind, fallback, display];
    slots.extend(numbers.map(|number| Value::number(number as f64)));
    super::alloc(vm, DISPLAY_NAMES, proto, &slots)
}

/// CanonicalCodeForDisplayNames, or `None` for an invalid code.
fn canonical_code(kind: &str, code: &str) -> Option<String> {
    match kind {
        "language" => {
            let mut tag = LocaleTag::parse(code).filter(LocaleTag::is_language_id)?;
            tag.canonicalize();
            Some(tag.to_string())
        }
        "region" => is_region(code).then(|| code.to_ascii_uppercase()),
        "script" => is_script(code).then(|| title_case(code)),
        "calendar" => is_value(code).then(|| code.to_ascii_lowercase()),
        "dateTimeField" => FIELDS.contains(&code).then(|| code.to_owned()),
        _ => (code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_alphabetic()))
            .then(|| code.to_ascii_uppercase()),
    }
}

/// The name of one code: the short one if there is one and `short` is set.
fn name(locale: Locale, short: bool, kind: &str, code: &str) -> Option<&'static str> {
    let short = short.then(|| locale.get(&format!("name.short.{kind}.{code}")));
    short
        .flatten()
        .or_else(|| locale.get(&format!("name.{kind}.{code}")))
}

/// The name of a language identifier: the name of its language followed by those of the other
/// subtags, unless the dialect display has one name for language, script and region together. A subtag
/// without a name stands for itself if `codes` is set; otherwise there is no name.
fn language_name(
    locale: Locale,
    short: bool,
    dialect: bool,
    codes: bool,
    id: &LanguageId,
) -> Option<String> {
    let mut script = id.script.as_str();
    let mut region = id.region.as_str();
    let mut base = None;
    if dialect && !(script.is_empty() && region.is_empty()) {
        let subtags = [&id.language, script, region];
        let code = subtags.into_iter().filter(|subtag| !subtag.is_empty());
        let code = code.collect::<Vec<&str>>().join("-");
        base = name(locale, short, "language", &code);
        if base.is_some() {
            (script, region) = ("", "");
        }
    }
    let name_or_code = |kind: &str, code: &str| {
        let found = name(locale, short, kind, code).map(str::to_owned);
        found.or_else(|| codes.then(|| code.to_owned()))
    };
    let base = match base {
        Some(base) => base.to_owned(),
        None => name_or_code("language", &id.language)?,
    };
    let patterns = locale.parts("name.pattern");
    let pattern = |index: usize| patterns.get(index).copied().unwrap_or("{0}, {1}");
    let mut details = String::new();
    let variants = id.variants.iter().map(|variant| variant.to_uppercase());
    let variants = variants.map(|variant| ("variant", variant));
    let subtags = [("script", script.to_owned()), ("region", region.to_owned())];
    for (kind, code) in subtags.into_iter().chain(variants) {
        if code.is_empty() {
            continue;
        }
        let detail = name_or_code(kind, &code)?;
        // The parentheses of the pattern would be ambiguous inside it.
        let detail = if pattern(0).contains('（') {
            detail.replace('（', "［").replace('）', "］")
        } else {
            detail.replace('(', "[").replace(')', "]")
        };
        details = if details.is_empty() {
            detail
        } else {
            pattern(1)
                .replacen("{0}", &details, 1)
                .replacen("{1}", &detail, 1)
        };
    }
    if details.is_empty() {
        return Some(base);
    }
    Some(
        pattern(0)
            .replacen("{0}", &base, 1)
            .replacen("{1}", &details, 1),
    )
}

/// Runs the DisplayNames function `op`.
pub(super) fn dispatch(vm: &mut Vm, op: Op, this: Value, args: &[Value]) -> VmResult<Value> {
    if op == Op::DisplayNamesCtor {
        return construct(vm, args);
    }
    let Some(slots) = super::slots(vm, this, DISPLAY_NAMES)? else {
        let method = match op {
            Op::DisplayNamesOf => "of",
            _ => "resolvedOptions",
        };
        return Err(incompatible(vm, DISPLAY_NAMES, method));
    };
    let style = Width::from_index(index_at(&slots, 2));
    let kind = TYPES[index_at(&slots, 3).min(TYPES.len() - 1)];
    let fallback = FALLBACK[index_at(&slots, 4).min(1)];
    let display = LANGUAGE_DISPLAY[index_at(&slots, 5).min(1)];
    if op == Op::DisplayNamesResolvedOptions {
        let mut entries = vec![
            ("locale", slots[0]),
            ("style", string_value(vm, style.name())?),
            ("type", string_value(vm, kind)?),
            ("fallback", string_value(vm, fallback)?),
        ];
        if kind == "language" {
            entries.push(("languageDisplay", string_value(vm, display)?));
        }
        return super::data_object(vm, &entries);
    }
    let text = vm.coerce_js_string(arg(args, 0))?.to_rust_string();
    let Some(code) = canonical_code(kind, &text) else {
        let message = format!("{text:?} is not a valid {kind} code");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    let locale = Locale::at(index_at(&slots, 1));
    let short = style != Width::Long;
    let found = match kind {
        "language" => LocaleTag::parse(&code).and_then(|tag| {
            let dialect = display == "dialect";
            language_name(locale, short, dialect, fallback == "code", &tag.id)
        }),
        "dateTimeField" => {
            let key = format!("name.{}.field.{code}", style.name());
            locale.get(&key).map(str::to_owned)
        }
        "currency" => {
            let names = locale.parts(&format!("currency.{code}"));
            let name = names.first().filter(|name| !name.is_empty());
            name.map(|name| (*name).to_owned())
        }
        _ => name(locale, short, kind, &code).map(str::to_owned),
    };
    match found {
        Some(name) => string_value(vm, &name),
        None if fallback == "code" => string_value(vm, &code),
        None => Ok(Value::UNDEFINED),
    }
}
