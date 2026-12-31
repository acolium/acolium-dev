//! Intl (ECMA-402): the shared machinery of the internationalization built-ins. Like Temporal,
//! its functions are natives with ids from [`BASE`] up, dispatched by [`dispatch`], and its
//! objects are `Kind::Intl` objects whose `data` array holds their internal slots.
//!
//! The `Intl` global is not defined by default: a host opts in with `Runtime::define_intl`,
//! which builds the namespace then, so other hosts pay nothing for it at start-up.

mod cldr;
mod collation;
mod collator;
mod date_patterns;
mod date_ranges;
mod date_time_format;
mod dates;
mod decimal;
mod display_names;
mod durations;
mod lists;
mod locale;
mod locale_data;
mod locale_tag;
mod number_format;
mod numbers;
mod plural;
mod plural_rules;
mod relative;
mod segment_data;
mod segmenter;
mod service;
mod zone_names;

pub(crate) use service::fallback_holder;

use crate::builtins::{array_like_length, array_of_values, present_element};
use crate::heap::{ATTR_DEFAULT, Heap, Kind};
use crate::temporal::string_value;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};
pub(crate) use collator::locale_compare;
pub(crate) use date_time_format::{Defaults, format_date, format_temporal};
pub(crate) use durations::format_duration;
use locale_tag::LocaleTag;
pub(crate) use number_format::format_number;
pub(crate) use service::special_casing;

/// The native id of the first Intl function.
pub(crate) const BASE: u16 = 0x5000;

macro_rules! ops {
    ($($name:ident),* $(,)?) => {
        /// An Intl built-in function, numbered from [`BASE`] in declaration order.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub(crate) enum Op {
            $($name),*
        }

        const OPS: &[Op] = &[$(Op::$name),*];
    };
}

ops! {
    GetCanonicalLocales,
    SupportedValuesOf,
    LocaleCtor,
    LocaleMaximize,
    LocaleMinimize,
    LocaleToString,
    LocaleGetCalendars,
    LocaleGetCollations,
    LocaleGetHourCycles,
    LocaleGetNumberingSystems,
    LocaleGetTimeZones,
    LocaleGetTextInfo,
    LocaleGetWeekInfo,
    LocaleBaseName,
    LocaleCalendar,
    LocaleCaseFirst,
    LocaleCollation,
    LocaleFirstDayOfWeek,
    LocaleHourCycle,
    LocaleLanguage,
    LocaleNumberingSystem,
    LocaleNumeric,
    LocaleRegion,
    LocaleScript,
    LocaleVariants,
    SupportedLocalesOf,
    NumberFormatCtor,
    NumberFormatFormat,
    NumberFormatBound,
    NumberFormatToParts,
    NumberFormatRange,
    NumberFormatRangeToParts,
    NumberFormatResolvedOptions,
    PluralRulesCtor,
    PluralRulesSelect,
    PluralRulesSelectRange,
    PluralRulesResolvedOptions,
    ListFormatCtor,
    ListFormatFormat,
    ListFormatToParts,
    ListFormatResolvedOptions,
    RelativeTimeFormatCtor,
    RelativeTimeFormatFormat,
    RelativeTimeFormatToParts,
    RelativeTimeFormatResolvedOptions,
    DurationFormatCtor,
    DurationFormatFormat,
    DurationFormatToParts,
    DurationFormatResolvedOptions,
    DisplayNamesCtor,
    DisplayNamesOf,
    DisplayNamesResolvedOptions,
    SegmenterCtor,
    SegmenterSegment,
    SegmenterResolvedOptions,
    SegmentsContaining,
    SegmentsIterator,
    SegmentIteratorNext,
    CollatorCtor,
    CollatorCompare,
    CollatorBound,
    CollatorResolvedOptions,
    DateTimeFormatCtor,
    DateTimeFormatFormat,
    DateTimeFormatBound,
    DateTimeFormatToParts,
    DateTimeFormatRange,
    DateTimeFormatRangeToParts,
    DateTimeFormatResolvedOptions,
}

/// The native id of `op`.
pub(crate) fn id(op: Op) -> u16 {
    BASE + op as u16
}

/// The `length` of the function `op`.
pub(crate) fn length(op: Op) -> u8 {
    match op {
        Op::GetCanonicalLocales
        | Op::SupportedValuesOf
        | Op::LocaleCtor
        | Op::SupportedLocalesOf
        | Op::NumberFormatBound
        | Op::NumberFormatToParts
        | Op::ListFormatFormat
        | Op::ListFormatToParts
        | Op::DurationFormatFormat
        | Op::DurationFormatToParts
        | Op::DisplayNamesOf
        | Op::SegmenterSegment
        | Op::SegmentsContaining
        | Op::DateTimeFormatBound
        | Op::DateTimeFormatToParts
        | Op::PluralRulesSelect => 1,
        Op::RelativeTimeFormatFormat
        | Op::RelativeTimeFormatToParts
        | Op::DisplayNamesCtor
        | Op::CollatorBound
        | Op::NumberFormatRange
        | Op::NumberFormatRangeToParts
        | Op::DateTimeFormatRange
        | Op::DateTimeFormatRangeToParts
        | Op::PluralRulesSelectRange => 2,
        _ => 0,
    }
}

/// An Intl class: its constructor, static functions, prototype getters and methods.
pub(crate) struct ClassSpec {
    pub(crate) name: &'static str,
    pub(crate) constructor: Op,
    pub(crate) statics: &'static [(&'static str, Op)],
    pub(crate) getters: &'static [(&'static str, Op)],
    pub(crate) methods: &'static [(&'static str, Op)],
}

/// The `class` of each Intl class in `Kind::Intl`, which indexes [`CLASSES`] and
/// `Realm::intl_protos`.
pub(crate) const LOCALE: u8 = 0;
pub(crate) const NUMBER_FORMAT: u8 = 1;
pub(crate) const PLURAL_RULES: u8 = 2;
pub(crate) const LIST_FORMAT: u8 = 3;
pub(crate) const RELATIVE_TIME_FORMAT: u8 = 4;
pub(crate) const DURATION_FORMAT: u8 = 5;
pub(crate) const DISPLAY_NAMES: u8 = 6;
pub(crate) const SEGMENTER: u8 = 7;
pub(crate) const COLLATOR: u8 = 8;
pub(crate) const DATE_TIME_FORMAT: u8 = 9;

pub(crate) const CLASS_COUNT: usize = 10;

/// The `class` of the objects that no constructor names. Their prototypes come after those of
/// the classes in `Realm::intl_protos`.
pub(crate) const SEGMENTS: u8 = CLASS_COUNT as u8;
pub(crate) const SEGMENT_ITERATOR: u8 = SEGMENTS + 1;

pub(crate) const PROTO_COUNT: usize = CLASS_COUNT + 2;

/// The static function of every service.
const SERVICE: &[(&str, Op)] = &[("supportedLocalesOf", Op::SupportedLocalesOf)];

pub(crate) const CLASSES: [ClassSpec; CLASS_COUNT] = [
    ClassSpec {
        name: "Locale",
        constructor: Op::LocaleCtor,
        statics: &[],
        getters: &[
            ("baseName", Op::LocaleBaseName),
            ("calendar", Op::LocaleCalendar),
            ("caseFirst", Op::LocaleCaseFirst),
            ("collation", Op::LocaleCollation),
            ("firstDayOfWeek", Op::LocaleFirstDayOfWeek),
            ("hourCycle", Op::LocaleHourCycle),
            ("language", Op::LocaleLanguage),
            ("numberingSystem", Op::LocaleNumberingSystem),
            ("numeric", Op::LocaleNumeric),
            ("region", Op::LocaleRegion),
            ("script", Op::LocaleScript),
            ("variants", Op::LocaleVariants),
        ],
        methods: &[
            ("maximize", Op::LocaleMaximize),
            ("minimize", Op::LocaleMinimize),
            ("toString", Op::LocaleToString),
            ("getCalendars", Op::LocaleGetCalendars),
            ("getCollations", Op::LocaleGetCollations),
            ("getHourCycles", Op::LocaleGetHourCycles),
            ("getNumberingSystems", Op::LocaleGetNumberingSystems),
            ("getTimeZones", Op::LocaleGetTimeZones),
            ("getTextInfo", Op::LocaleGetTextInfo),
            ("getWeekInfo", Op::LocaleGetWeekInfo),
        ],
    },
    ClassSpec {
        name: "NumberFormat",
        constructor: Op::NumberFormatCtor,
        statics: SERVICE,
        getters: &[("format", Op::NumberFormatFormat)],
        methods: &[
            ("resolvedOptions", Op::NumberFormatResolvedOptions),
            ("formatToParts", Op::NumberFormatToParts),
            ("formatRange", Op::NumberFormatRange),
            ("formatRangeToParts", Op::NumberFormatRangeToParts),
        ],
    },
    ClassSpec {
        name: "PluralRules",
        constructor: Op::PluralRulesCtor,
        statics: SERVICE,
        getters: &[],
        methods: &[
            ("resolvedOptions", Op::PluralRulesResolvedOptions),
            ("select", Op::PluralRulesSelect),
            ("selectRange", Op::PluralRulesSelectRange),
        ],
    },
    ClassSpec {
        name: "ListFormat",
        constructor: Op::ListFormatCtor,
        statics: SERVICE,
        getters: &[],
        methods: &[
            ("resolvedOptions", Op::ListFormatResolvedOptions),
            ("format", Op::ListFormatFormat),
            ("formatToParts", Op::ListFormatToParts),
        ],
    },
    ClassSpec {
        name: "RelativeTimeFormat",
        constructor: Op::RelativeTimeFormatCtor,
        statics: SERVICE,
        getters: &[],
        methods: &[
            ("resolvedOptions", Op::RelativeTimeFormatResolvedOptions),
            ("format", Op::RelativeTimeFormatFormat),
            ("formatToParts", Op::RelativeTimeFormatToParts),
        ],
    },
    ClassSpec {
        name: "DurationFormat",
        constructor: Op::DurationFormatCtor,
        statics: SERVICE,
        getters: &[],
        methods: &[
            ("resolvedOptions", Op::DurationFormatResolvedOptions),
            ("format", Op::DurationFormatFormat),
            ("formatToParts", Op::DurationFormatToParts),
        ],
    },
    ClassSpec {
        name: "DisplayNames",
        constructor: Op::DisplayNamesCtor,
        statics: SERVICE,
        getters: &[],
        methods: &[
            ("of", Op::DisplayNamesOf),
            ("resolvedOptions", Op::DisplayNamesResolvedOptions),
        ],
    },
    ClassSpec {
        name: "Segmenter",
        constructor: Op::SegmenterCtor,
        statics: SERVICE,
        getters: &[],
        methods: &[
            ("resolvedOptions", Op::SegmenterResolvedOptions),
            ("segment", Op::SegmenterSegment),
        ],
    },
    ClassSpec {
        name: "Collator",
        constructor: Op::CollatorCtor,
        statics: SERVICE,
        getters: &[("compare", Op::CollatorCompare)],
        methods: &[("resolvedOptions", Op::CollatorResolvedOptions)],
    },
    ClassSpec {
        name: "DateTimeFormat",
        constructor: Op::DateTimeFormatCtor,
        statics: SERVICE,
        getters: &[("format", Op::DateTimeFormatFormat)],
        methods: &[
            ("resolvedOptions", Op::DateTimeFormatResolvedOptions),
            ("formatToParts", Op::DateTimeFormatToParts),
            ("formatRange", Op::DateTimeFormatRange),
            ("formatRangeToParts", Op::DateTimeFormatRangeToParts),
        ],
    },
];

/// The functions of the Intl object.
pub(crate) const FUNCTIONS: &[(&str, Op)] = &[
    ("getCanonicalLocales", Op::GetCanonicalLocales),
    ("supportedValuesOf", Op::SupportedValuesOf),
];

fn op_of(id: u16) -> Option<Op> {
    OPS.get(usize::from(id.checked_sub(BASE)?)).copied()
}

/// Whether the Intl function with native id `id` has [[Construct]].
pub(crate) fn is_constructible_id(id: u16) -> bool {
    op_of(id).is_some_and(|op| CLASSES.iter().any(|class| class.constructor == op))
}

impl crate::vm::Realm {
    /// Whether the host defined `Intl`, so that the `toLocaleString` methods use it.
    #[inline]
    pub(crate) const fn has_intl(&self) -> bool {
        self.intl_defined
    }
}

/// Runs the Intl function with native id `id`.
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
        return Err(Exn(&Failure::Internal("unknown native function")));
    };
    if construct && !is_constructible_id(id) {
        return Err(vm.throw_error(ErrorKind::Type, "value is not a constructor"));
    }
    // The constructors that are older than classes can be called as functions.
    let can_call = matches!(
        op,
        Op::NumberFormatCtor | Op::CollatorCtor | Op::DateTimeFormatCtor
    );
    let class = CLASSES.iter().find(|class| class.constructor == op);
    if let Some(class) = class.filter(|_| !construct && !can_call) {
        let message = format!("Intl.{} must be called with new", class.name);
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    match op {
        Op::GetCanonicalLocales => {
            let locales = canonicalize_locale_list(vm, arg(args, 0))?;
            let tags: Vec<String> = locales.iter().map(LocaleTag::to_string).collect();
            string_array(vm, &tags)
        }
        Op::SupportedValuesOf => supported_values_of(vm, arg(args, 0)),
        Op::SupportedLocalesOf => service::supported_locales_of(vm, args),
        _ if op < Op::SupportedLocalesOf => locale::dispatch(vm, op, this, args),
        _ if op < Op::PluralRulesCtor => number_format::dispatch(vm, op, this, args, construct),
        _ if op < Op::ListFormatCtor => plural_rules::dispatch(vm, op, this, args),
        _ if op < Op::RelativeTimeFormatCtor => lists::dispatch(vm, op, this, args),
        _ if op < Op::DurationFormatCtor => relative::dispatch(vm, op, this, args),
        _ if op < Op::DisplayNamesCtor => durations::dispatch(vm, op, this, args),
        _ if op < Op::SegmenterCtor => display_names::dispatch(vm, op, this, args),
        _ if op < Op::CollatorCtor => segmenter::dispatch(vm, op, this, args),
        _ if op < Op::DateTimeFormatCtor => collator::dispatch(vm, op, this, args),
        _ => date_time_format::dispatch(vm, op, this, args, construct),
    }
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).copied().unwrap_or(Value::UNDEFINED)
}

// -------------------------------------------------------------------------------- objects

/// An Intl object of `class` with the prototype `proto`, whose internal slots are `slots`.
fn alloc(vm: &mut Vm, class: u8, proto: ObjRef, slots: &[Value]) -> VmResult<Value> {
    let data = array_of_values(vm, slots)?;
    let data = data
        .as_object()
        .ok_or(Exn(&Failure::Internal("Intl data")))?;
    let kind = Kind::Intl {
        class,
        data: data.0,
    };
    let object = vm.heap.alloc_object(Value::object(proto), kind)?;
    Ok(Value::object(object))
}

/// The internal slot `index` of an Intl object of `class`, or `None` for any other value.
fn slot(vm: &Vm, value: Value, class: u8, index: u32) -> VmResult<Option<Value>> {
    let Some(object) = value.as_object() else {
        return Ok(None);
    };
    match vm.heap.object(object)?.kind {
        Kind::Intl { class: found, data } if found == class => {
            vm.array_entry(ObjRef(data), index).map(Some)
        }
        _ => Ok(None),
    }
}

/// All internal slots of an Intl object of `class`, or `None` for any other value.
fn slots(vm: &mut Vm, value: Value, class: u8) -> VmResult<Option<Vec<Value>>> {
    let Some(object) = value.as_object() else {
        return Ok(None);
    };
    match vm.heap.object(object)?.kind {
        Kind::Intl { class: found, data } if found == class => {
            let length = Heap::element_len(vm.heap.object(ObjRef(data))?);
            let slots = (0..length).map(|index| vm.array_entry(ObjRef(data), index));
            slots.collect::<VmResult<Vec<Value>>>().map(Some)
        }
        _ => Ok(None),
    }
}

/// Changes the internal slot `index` of an Intl object.
fn set_slot(vm: &mut Vm, value: Value, index: u32, slot: Value) -> VmResult<()> {
    if let Some(object) = value.as_object() {
        if let Kind::Intl { data, .. } = vm.heap.object(object)?.kind {
            vm.heap.set_element(ObjRef(data), index, slot)?;
        }
    }
    Ok(())
}

/// The small integer in slot `index`.
fn index_at(slots: &[Value], index: usize) -> usize {
    let slot = slots.get(index).and_then(|slot| slot.as_number());
    slot.unwrap_or(0.0) as usize
}

/// The string in slot `index`.
fn text_at(vm: &mut Vm, slots: &[Value], index: u32) -> VmResult<String> {
    let slot = slots.get(index as usize).copied();
    let text = vm.coerce_js_string(slot.unwrap_or(Value::UNDEFINED))?;
    Ok(text.to_rust_string())
}

/// The TypeError of an Intl method called on a receiver of the wrong class.
fn incompatible(vm: &mut Vm, class: u8, method: &str) -> Exn {
    let name = CLASSES[usize::from(class)].name;
    let message = format!("Intl.{name}.prototype.{method} called on incompatible receiver");
    vm.throw_error(ErrorKind::Type, &message)
}

/// CreateArrayFromList of strings.
fn string_array<S: AsRef<str>>(vm: &mut Vm, strings: &[S]) -> VmResult<Value> {
    let mut values = Vec::with_capacity(strings.len());
    for text in strings {
        values.push(string_value(vm, text.as_ref())?);
    }
    array_of_values(vm, &values)
}

/// An ordinary object with the data properties `entries`, in order.
fn data_object(vm: &mut Vm, entries: &[(&str, Value)]) -> VmResult<Value> {
    let proto = Value::object(vm.realm.object_proto);
    let object = vm.heap.alloc_object(proto, Kind::Ordinary)?;
    for &(name, value) in entries {
        let key = vm.heap.intern_str(name)?;
        vm.heap
            .add_property_with(object, key, value, ATTR_DEFAULT)?;
    }
    Ok(Value::object(object))
}

/// CoerceOptionsToObject. A primitive other than undefined and null stands for its wrapper,
/// since reading a property treats both alike.
fn coerce_options(vm: &mut Vm, options: Value) -> VmResult<Value> {
    if options.is_undefined() {
        return crate::temporal::options_object(vm, options);
    }
    if options.is_nullish() {
        return Err(vm.throw_error(ErrorKind::Type, "options must not be null"));
    }
    Ok(options)
}

// -------------------------------------------------------------------------------- locales

/// The locale tag `text`, or a RangeError when it is malformed.
fn parse_locale(vm: &mut Vm, text: &str) -> VmResult<LocaleTag> {
    match locale_tag::canonical(text) {
        Some(tag) => Ok(tag),
        None => {
            let message = format!("{text:?} is not a valid language tag");
            Err(vm.throw_error(ErrorKind::Range, &message))
        }
    }
}

/// The canonical tag of a locale given as a string or an Intl.Locale.
fn to_locale(vm: &mut Vm, value: Value) -> VmResult<LocaleTag> {
    if value.as_string().is_none() && value.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "a locale must be a string or an object"));
    }
    if let Some(tag) = locale::tag_of(vm, value)? {
        return Ok(tag);
    }
    let text = vm.coerce_js_string(value)?.to_rust_string();
    parse_locale(vm, &text)
}

/// CanonicalizeLocaleList.
fn canonicalize_locale_list(vm: &mut Vm, locales: Value) -> VmResult<Vec<LocaleTag>> {
    if locales.is_undefined() {
        return Ok(Vec::new());
    }
    if locales.as_string().is_some() || locale::tag_of(vm, locales)?.is_some() {
        return Ok(vec![to_locale(vm, locales)?]);
    }
    let locales = crate::builtins::to_object_value(vm, locales)?;
    let length = array_like_length(vm, locales)?;
    let mut seen: Vec<LocaleTag> = Vec::new();
    for index in 0..length {
        vm.charge_native_work(1)?;
        if let Some(value) = present_element(vm, locales, index as u64)? {
            push_locale(vm, &mut seen, value)?;
        }
    }
    Ok(seen)
}

fn push_locale(vm: &mut Vm, seen: &mut Vec<LocaleTag>, value: Value) -> VmResult<()> {
    let tag = to_locale(vm, value)?;
    vm.charge_native_work(seen.len() as u64)?;
    if !seen.contains(&tag) {
        vm.push_within(seen, tag)?;
    }
    Ok(())
}

/// The simple units of ECMA-402, sorted.
const UNITS: [&str; 45] = [
    "acre",
    "bit",
    "byte",
    "celsius",
    "centimeter",
    "day",
    "degree",
    "fahrenheit",
    "fluid-ounce",
    "foot",
    "gallon",
    "gigabit",
    "gigabyte",
    "gram",
    "hectare",
    "hour",
    "inch",
    "kilobit",
    "kilobyte",
    "kilogram",
    "kilometer",
    "liter",
    "megabit",
    "megabyte",
    "meter",
    "microsecond",
    "mile",
    "mile-scandinavian",
    "milliliter",
    "millimeter",
    "millisecond",
    "minute",
    "month",
    "nanosecond",
    "ounce",
    "percent",
    "petabyte",
    "pound",
    "second",
    "stone",
    "terabit",
    "terabyte",
    "week",
    "yard",
    "year",
];

/// Intl.supportedValuesOf.
fn supported_values_of(vm: &mut Vm, key: Value) -> VmResult<Value> {
    let key = vm.coerce_js_string(key)?.to_rust_string();
    match key.as_str() {
        "calendar" => string_array(vm, &crate::temporal::calendar::Calendar::ids()),
        "collation" => string_array(vm, &collation::all_kinds()),
        "currency" => {
            let codes: Vec<&str> = locale_data::CURRENCIES.split(' ').collect();
            string_array(vm, &codes)
        }
        "numberingSystem" => string_array(vm, &numbers::numbering_names()),
        "timeZone" => string_array(vm, &crate::temporal::time_zone::primary_names()),
        "unit" => string_array(vm, &UNITS),
        _ => {
            let message = format!("{key:?} is not a key of Intl.supportedValuesOf");
            Err(vm.throw_error(ErrorKind::Range, &message))
        }
    }
}
