//! Intl.Locale (ECMA-402 section 14). A locale object holds its canonical tag as a string, and
//! its getters read the parts from it.

use super::cldr::Locale;
use super::collation::kinds;
use super::locale_data::{self, LTR_SCRIPTS, RTL_SCRIPTS};
use super::locale_tag::{self, LocaleTag, is_language, is_region, is_script, is_value, is_variant};
use super::numbers::numbering_index;
use super::{LOCALE, Op, arg, coerce_options, data_object, incompatible, string_array};
use crate::packed::{texts, values};
use crate::temporal::{self, get, string_value};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// The tag of an Intl.Locale object, or `None` for any other value.
pub(super) fn tag_of(vm: &mut Vm, value: Value) -> VmResult<Option<LocaleTag>> {
    let Some(slot) = super::slot(vm, value, LOCALE, 0)? else {
        return Ok(None);
    };
    let text = vm.coerce_js_string(slot)?.to_rust_string();
    Ok(LocaleTag::parse(&text))
}

/// A new Intl.Locale object.
fn create(vm: &mut Vm, tag: &LocaleTag) -> VmResult<Value> {
    let text = string_value(vm, &tag.to_string())?;
    let proto = vm.realm.intl_protos[usize::from(LOCALE)];
    super::alloc(vm, LOCALE, proto, &[text])
}

/// GetOption for a string that `is_valid` must accept.
pub(super) fn checked_option(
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
    if !text.is_ascii() || !is_valid(&text) {
        let message = format!("{text:?} is not a valid value for {key}");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    Ok(Some(text))
}

/// Whether `text` is a list of distinct variants.
fn is_variant_list(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let mut seen: Vec<&str> = Vec::new();
    lower.split('-').all(|variant| {
        let valid = is_variant(variant) && !seen.contains(&variant);
        seen.push(variant);
        valid
    })
}

/// UpdateLanguageId.
fn update_language_id(vm: &mut Vm, tag: &mut LocaleTag, options: Value) -> VmResult<()> {
    let language = checked_option(vm, options, "language", is_language)?;
    let script = checked_option(vm, options, "script", is_script)?;
    let region = checked_option(vm, options, "region", is_region)?;
    let variants = checked_option(vm, options, "variants", is_variant_list)?;
    if let Some(language) = language {
        tag.id.language = language.to_ascii_lowercase();
    }
    if let Some(script) = script {
        tag.id.script = locale_tag::title_case(&script);
    }
    if let Some(region) = region {
        tag.id.region = region.to_ascii_uppercase();
    }
    if let Some(variants) = variants {
        let variants = variants.to_ascii_lowercase();
        tag.id.variants = variants.split('-').map(str::to_owned).collect();
    }
    Ok(())
}

/// The Intl.Locale constructor.
fn construct_locale(vm: &mut Vm, tag: Value, options: Value) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(LOCALE)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let mut tag = super::to_locale(vm, tag)?;
    let options = coerce_options(vm, options)?;
    update_language_id(vm, &mut tag, options)?;
    for (key, name) in [("ca", "calendar"), ("co", "collation")] {
        if let Some(value) = checked_option(vm, options, name, is_value)? {
            tag.set_keyword(key, &value.to_ascii_lowercase());
        }
    }
    let first_day = get(vm, options, "firstDayOfWeek")?;
    if !first_day.is_undefined() {
        let text = vm.coerce_js_string(first_day)?.to_rust_string();
        // WeekdayToString: 0 and 7 are both Sunday.
        let day = match text.as_bytes() {
            [digit @ b'0'..=b'7'] => WEEKDAYS[usize::from((digit - b'0' + 6) % 7)],
            _ => &text,
        };
        if !day.is_ascii() || !is_value(day) {
            let message = format!("{text:?} is not a valid value for firstDayOfWeek");
            return Err(vm.throw_error(ErrorKind::Range, &message));
        }
        tag.set_keyword("fw", &day.to_ascii_lowercase());
    }
    for (key, name, allowed) in [
        ("hc", "hourCycle", &["h11", "h12", "h23", "h24"][..]),
        ("kf", "caseFirst", &["upper", "lower", "false"]),
    ] {
        if let Some(index) = temporal::string_option(vm, options, name, allowed, None)? {
            tag.set_keyword(key, allowed[index]);
        }
    }
    let numeric = get(vm, options, "numeric")?;
    if !numeric.is_undefined() {
        let numeric = vm.to_boolean(numeric)?;
        tag.set_keyword("kn", if numeric { "true" } else { "false" });
    }
    if let Some(value) = checked_option(vm, options, "numberingSystem", is_value)? {
        tag.set_keyword("nu", &value.to_ascii_lowercase());
    }
    tag.canonicalize();
    let text = string_value(vm, &tag.to_string())?;
    super::alloc(vm, LOCALE, proto, &[text])
}

/// The region whose customs a locale follows (RegionPreference): its `rg` keyword, its region,
/// the region of its `sd` keyword, its likely region, or the world.
pub(super) fn preferred_region(tag: &LocaleTag) -> String {
    /// The region that a subdivision code starts with.
    fn region_of(subdivision: &str) -> Option<String> {
        let digits = subdivision.starts_with(|first: char| first.is_ascii_digit());
        let (region, rest) = subdivision.split_at_checked(if digits { 3 } else { 2 })?;
        let valid = is_region(region) && matches!(rest.len(), 1..=4);
        valid.then(|| region.to_ascii_uppercase())
    }
    if let Some(region) = tag.keyword("rg").and_then(region_of) {
        return region;
    }
    if !tag.id.region.is_empty() {
        return tag.id.region.clone();
    }
    if let Some(region) = tag.keyword("sd").and_then(region_of) {
        return region;
    }
    let mut id = tag.id.clone();
    id.maximize();
    if id.region.is_empty() {
        "001".to_owned()
    } else {
        id.region
    }
}

texts!(static HOUR_CYCLES_OF_REGION = locale_data::HOUR_CYCLES_OF_REGION, 0, 1);
texts!(static CALENDARS_OF_REGION = locale_data::CALENDARS_OF_REGION, 0, 1);
texts!(static WEEK_REGIONS = locale_data::WEEK_OF_REGION, 0);
values!(static WEEKS: [u8; 4] = locale_data::WEEK_OF_REGION, 1);

/// The hour cycles in common use in a locale, the preferred one first.
pub(super) fn hour_cycles(tag: &LocaleTag) -> Vec<&'static str> {
    let region = preferred_region(tag);
    let language = format!("{}-{region}", tag.id.language);
    [&language, &region, "001"]
        .iter()
        .find_map(|name| HOUR_CYCLES_OF_REGION.value(name))
        .map_or_else(Vec::new, |cycles| cycles.split(' ').collect())
}

/// The calendars in common use in a locale, the preferred one first.
pub(super) fn calendars(tag: &LocaleTag) -> Vec<&'static str> {
    let known = temporal::calendar::Calendar::ids();
    let region = preferred_region(tag);
    let calendars = [&region, "001"]
        .iter()
        .find_map(|name| CALENDARS_OF_REGION.value(name));
    calendars.map_or_else(Vec::new, |calendars| {
        let usable = calendars.split(' ').filter(|name| known.contains(name));
        usable.collect()
    })
}

/// The first day of the week, and the first and last days of the weekend; 1 is Monday.
fn week(tag: &LocaleTag) -> [u8; 3] {
    let region = preferred_region(tag);
    let found = WEEK_REGIONS
        .find(&region)
        .or_else(|| WEEK_REGIONS.find("001"));
    let [mut first, start, end, _] = found
        .and_then(|row| WEEKS.get(row).copied())
        .unwrap_or([1, 6, 7, 1]);
    let own = tag.keyword("fw");
    if let Some(day) = own.and_then(|own| WEEKDAYS.iter().position(|day| *day == own)) {
        first = day as u8 + 1;
    }
    [first, start, end]
}

fn text_direction(tag: &LocaleTag) -> Option<&'static str> {
    let mut id = tag.id.clone();
    id.maximize();
    let is_in = |scripts: &str| scripts.split(' ').any(|script| script == id.script);
    if is_in(RTL_SCRIPTS) {
        Some("rtl")
    } else if is_in(LTR_SCRIPTS) {
        Some("ltr")
    } else {
        None
    }
}

pub(super) fn dispatch(vm: &mut Vm, op: Op, this: Value, args: &[Value]) -> VmResult<Value> {
    if op == Op::LocaleCtor {
        return construct_locale(vm, arg(args, 0), arg(args, 1));
    }
    let Some(tag) = tag_of(vm, this)? else {
        let specs = &super::CLASSES[usize::from(LOCALE)];
        let mut names = specs.getters.iter().chain(specs.methods);
        let name = names
            .find(|(_, known)| *known == op)
            .map_or("", |(name, _)| name);
        return Err(incompatible(vm, LOCALE, name));
    };
    let text = |vm: &mut Vm, text: &str| {
        if text.is_empty() {
            Ok(Value::UNDEFINED)
        } else {
            string_value(vm, text)
        }
    };
    let keyword = |vm: &mut Vm, key: &str| match tag.keyword(key) {
        Some(value) => string_value(vm, value),
        None => Ok(Value::UNDEFINED),
    };
    // A keyword is the only preference of a locale that has it.
    let preferences = |vm: &mut Vm, key: &str, others: &[&str]| match tag.keyword(key) {
        Some(value) => string_array(vm, &[value]),
        None => string_array(vm, others),
    };
    match op {
        Op::LocaleMaximize | Op::LocaleMinimize => {
            let mut tag = tag;
            if op == Op::LocaleMaximize {
                tag.id.maximize();
            } else {
                tag.id.minimize();
            }
            tag.canonicalize();
            create(vm, &tag)
        }
        Op::LocaleToString => string_value(vm, &tag.to_string()),
        Op::LocaleBaseName => string_value(vm, &tag.id.to_string()),
        Op::LocaleLanguage => string_value(vm, &tag.id.language),
        Op::LocaleScript => text(vm, &tag.id.script),
        Op::LocaleRegion => text(vm, &tag.id.region),
        Op::LocaleVariants => text(vm, &tag.id.variants.join("-")),
        Op::LocaleCalendar => keyword(vm, "ca"),
        Op::LocaleCaseFirst => keyword(vm, "kf"),
        Op::LocaleCollation => keyword(vm, "co"),
        Op::LocaleFirstDayOfWeek => keyword(vm, "fw"),
        Op::LocaleHourCycle => keyword(vm, "hc"),
        Op::LocaleNumberingSystem => keyword(vm, "nu"),
        Op::LocaleNumeric => Ok(Value::bool(tag.keyword("kn") == Some(""))),
        Op::LocaleGetCalendars => preferences(vm, "ca", &calendars(&tag)),
        Op::LocaleGetCollations => {
            // Those of the root order are for every locale.
            let kinds = Locale::matching(&tag).map_or_else(|| vec!["emoji", "eor"], kinds);
            preferences(vm, "co", &kinds)
        }
        Op::LocaleGetHourCycles => preferences(vm, "hc", &hour_cycles(&tag)),
        Op::LocaleGetNumberingSystems => {
            // The default and the native system.
            let mut names =
                Locale::matching(&tag).map_or_else(Vec::new, |locale| locale.parts("nu"));
            names.dedup();
            names.retain(|name| numbering_index(name).is_some());
            if names.is_empty() {
                names.push("latn");
            }
            preferences(vm, "nu", &names)
        }
        Op::LocaleGetTimeZones => {
            if tag.id.region.is_empty() {
                return Ok(Value::UNDEFINED);
            }
            string_array(vm, &temporal::time_zone::names_in_region(&tag.id.region))
        }
        Op::LocaleGetTextInfo => {
            let direction = match text_direction(&tag) {
                Some(direction) => string_value(vm, direction)?,
                None => Value::UNDEFINED,
            };
            data_object(vm, &[("direction", direction)])
        }
        _ => {
            let [first, start, end] = week(&tag);
            let mut days = Vec::new();
            for day in 1..=7 {
                let inside = if start <= end {
                    (start..=end).contains(&day)
                } else {
                    day >= start || day <= end
                };
                if inside {
                    days.push(Value::number(f64::from(day)));
                }
            }
            let weekend = crate::builtins::array_of_values(vm, &days)?;
            let first = Value::number(f64::from(first));
            data_object(vm, &[("firstDay", first), ("weekend", weekend)])
        }
    }
}
