//! Intl.DateTimeFormat (ECMA-402 section 11), with the parts of Temporal and Date that use it.

use super::cldr::Locale;
use super::date_patterns::{
    DAY, DAY_PERIOD, DateData, ERA, FRACTION, Field, HOUR, MINUTE, MONTH, Pattern, SECOND,
    Skeleton, TIME_MASK, WEEKDAY, YEAR, ZONE, style_pattern,
};
use super::dates::{Formatter, Moment, data_calendar};
use super::numbers::{Part, default_numbering, numbering_index, numbering_name, text_of};
use super::service::{
    boolean_option, chain, keyword_option, named_option, number_option, parts_array,
    read_locale_matcher, resolve_locale, sourced_parts_array, unwrap,
};
use super::{
    DATE_TIME_FORMAT, Op, arg, canonicalize_locale_list, coerce_options, incompatible, index_at,
    set_slot, text_at,
};
use crate::temporal::calendar::{Calendar, named_zone};
use crate::temporal::iso::{IsoDate, Time};
use crate::temporal::time_zone::Zone;
use crate::temporal::{
    self, PLAIN_DATE, PLAIN_DATE_TIME, PLAIN_MONTH_DAY, PLAIN_TIME, PLAIN_YEAR_MONTH, get,
    string_option, string_value,
};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

// The internal slots: the locale tag, the bound format function, the skeleton of the options,
// these numbers, and then the pattern of each of the `Kind`s once it is needed.
const TAG: u32 = 0;
const BOUND: u32 = 1;
const OPTIONS: u32 = 2;
const LOCALE: usize = 3;
const CALENDAR: usize = 4;
const NUMBERING: usize = 5;
const ZONE_SLOT: usize = 6;
const HOUR_LETTER: usize = 7;
/// One more than the index of the style, or 0.
const DATE_STYLE: usize = 8;
const TIME_STYLE: usize = 9;
const DEFAULTS: usize = 10;
const PATTERNS: usize = 11;

const STYLES: [&str; 4] = ["full", "long", "medium", "short"];
const HOUR_CYCLES: [(&str, u8); 4] = [("h11", b'K'), ("h12", b'h'), ("h23", b'H'), ("h24", b'k')];
const TEXT_LENGTHS: [&str; 3] = ["narrow", "short", "long"];
const NUMBER_LENGTHS: [&str; 2] = ["2-digit", "numeric"];
const MONTH_LENGTHS: [&str; 5] = ["2-digit", "numeric", "narrow", "short", "long"];
const ZONE_NAMES: [(&str, Field); 6] = [
    ("short", Field::new(b'z', 1)),
    ("long", Field::new(b'z', 4)),
    ("shortOffset", Field::new(b'O', 1)),
    ("longOffset", Field::new(b'O', 4)),
    ("shortGeneric", Field::new(b'v', 1)),
    ("longGeneric", Field::new(b'v', 4)),
];

/// The fields that say what a format is for.
const DATE_FIELDS: u16 = 1 << WEEKDAY | 1 << YEAR | 1 << MONTH | 1 << DAY;
const TIME_FIELDS: u16 = TIME_MASK & !(1 << ZONE);

/// The `required` and `defaults` arguments of CreateDateTimeFormat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Defaults {
    /// Any fields, and the date by default.
    Date,
    /// Any fields, and the date and time by default.
    All,
    /// A date.
    OnlyDate,
    /// A time.
    OnlyTime,
    /// Any fields, and the date, time and zone by default.
    Zoned,
}

const DEFAULTS_LIST: [Defaults; 5] = [
    Defaults::Date,
    Defaults::All,
    Defaults::OnlyDate,
    Defaults::OnlyTime,
    Defaults::Zoned,
];

/// The kinds of values with a pattern of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Number,
    Instant,
    PlainDate,
    PlainYearMonth,
    PlainMonthDay,
    PlainTime,
    PlainDateTime,
    /// A Temporal.ZonedDateTime, which only its own method formats.
    Zoned,
}

const KIND_COUNT: usize = 7;

/// The options of a DateTimeFormat.
struct DateOptions {
    formatter: Formatter,
    zone: Zone,
    /// The letter of the hour cycle.
    hour_letter: u8,
    date_style: Option<usize>,
    time_style: Option<usize>,
    defaults: Defaults,
    /// The fields that the options ask for.
    fields: Vec<Field>,
}

// ------------------------------------------------------------------------------- options

/// The option for a field whose length is one of `names`.
fn field_option(
    vm: &mut Vm,
    options: Value,
    key: &str,
    letter: u8,
    names: &[&str],
) -> VmResult<Option<Field>> {
    let index = string_option(vm, options, key, names, None)?;
    Ok(index.map(|index| {
        let length = match names[index] {
            "numeric" => 1,
            "2-digit" => 2,
            "short" => 3,
            "long" => 4,
            _ => 5,
        };
        Field::new(letter, length)
    }))
}

/// The hour letter of a locale for an `hour12` option, or the one it prefers.
fn default_hour_letter(locale: Locale, hour12: Option<bool>) -> u8 {
    let tag = super::locale_tag::canonical(locale.name());
    let cycle = match hour12 {
        Some(false) => "h23",
        Some(true) => {
            let region = tag.map(|tag| super::locale::preferred_region(&tag));
            if region.as_deref() == Some("JP") {
                "h11"
            } else {
                "h12"
            }
        }
        None => {
            let cycles = tag.map(|tag| super::locale::hour_cycles(&tag));
            let first = cycles.and_then(|cycles| cycles.first().copied());
            first.unwrap_or("h23")
        }
    };
    hour_letter(cycle).unwrap_or(b'H')
}

fn hour_letter(cycle: &str) -> Option<u8> {
    let found = HOUR_CYCLES.iter().find(|(name, _)| *name == cycle);
    found.map(|(_, letter)| *letter)
}

/// CreateDateTimeFormat, with the resolved locale tag. `own_zone` is the time zone of a
/// Temporal.ZonedDateTime.
fn resolve(
    vm: &mut Vm,
    locales: Value,
    options: Value,
    defaults: Defaults,
    own_zone: Option<Zone>,
) -> VmResult<(DateOptions, String)> {
    let requested = canonicalize_locale_list(vm, locales)?;
    let options = coerce_options(vm, options)?;
    read_locale_matcher(vm, options)?;
    let calendar = keyword_option(vm, options, "calendar")?;
    let numbering = keyword_option(vm, options, "numberingSystem")?;
    let hour12 = boolean_option(vm, options, "hour12")?;
    let cycle_names = HOUR_CYCLES.map(|(name, _)| name);
    let cycle = string_option(vm, options, "hourCycle", &cycle_names, None)?;
    let cycle = cycle.map(|index| cycle_names[index].to_owned());
    let calendars = Calendar::ids();
    let keys = [("ca", calendar), ("hc", cycle), ("nu", numbering)];
    let resolved = resolve_locale(&requested, &keys, |_, key, value| match key {
        "ca" => calendars.contains(&value) || is_other_islamic(value),
        "hc" => hour12.is_none() && hour_letter(value).is_some(),
        _ => numbering_index(value).is_some(),
    })?;
    let locale = resolved.locale;
    let value = |index: usize| {
        resolved
            .values
            .get(index)
            .and_then(|value| value.as_deref())
    };
    let calendar = match value(0) {
        Some(name) if is_other_islamic(name) => Calendar::IslamicCivil,
        Some(name) => Calendar::named(name).unwrap_or(Calendar::Gregory),
        None => {
            let tag = super::locale_tag::canonical(locale.name());
            let calendars = tag.map(|tag| super::locale::calendars(&tag));
            let first = calendars.and_then(|calendars| calendars.first().copied());
            first.and_then(Calendar::named).unwrap_or(Calendar::Gregory)
        }
    };
    let hour_letter = value(1).and_then(hour_letter);
    let hour_letter = hour_letter.unwrap_or_else(|| default_hour_letter(locale, hour12));
    let numbering = value(2).and_then(numbering_index);
    let formatter = Formatter {
        data: DateData {
            locale,
            calendar: data_calendar(calendar),
            is_iso: calendar == Calendar::Iso8601,
        },
        calendar,
        numbering: numbering.unwrap_or_else(|| default_numbering(locale)),
    };

    let zone = get(vm, options, "timeZone")?;
    let zone = match own_zone {
        Some(_) if !zone.is_undefined() => {
            let message = "the time zone of a Temporal.ZonedDateTime is its own";
            return Err(vm.throw_error(ErrorKind::Type, message));
        }
        Some(own) => own,
        None if zone.is_undefined() => Zone::utc(),
        None => {
            let name = vm.coerce_js_string(zone)?.to_rust_string();
            named_zone(vm, &name)?
        }
    };

    let mut fields = Vec::new();
    fields.extend(field_option(vm, options, "weekday", b'E', &TEXT_LENGTHS)?);
    fields.extend(field_option(vm, options, "era", b'G', &TEXT_LENGTHS)?);
    fields.extend(field_option(vm, options, "year", b'y', &NUMBER_LENGTHS)?);
    fields.extend(field_option(vm, options, "month", b'M', &MONTH_LENGTHS)?);
    fields.extend(field_option(vm, options, "day", b'd', &NUMBER_LENGTHS)?);
    fields.extend(field_option(vm, options, "dayPeriod", b'B', &TEXT_LENGTHS)?);
    fields.extend(field_option(
        vm,
        options,
        "hour",
        hour_letter,
        &NUMBER_LENGTHS,
    )?);
    fields.extend(field_option(vm, options, "minute", b'm', &NUMBER_LENGTHS)?);
    fields.extend(field_option(vm, options, "second", b's', &NUMBER_LENGTHS)?);
    let digits = number_option(vm, options, "fractionalSecondDigits", 1, 3)?;
    fields.extend(digits.map(|digits| Field::new(b'S', digits as u8)));
    let names = ZONE_NAMES.map(|(name, _)| name);
    let name = string_option(vm, options, "timeZoneName", &names, None)?;
    fields.extend(name.map(|index| ZONE_NAMES[index].1));
    named_option(vm, options, "formatMatcher", &["basic", "best fit"], 1)?;
    let date_style = string_option(vm, options, "dateStyle", &STYLES, None)?;
    let time_style = string_option(vm, options, "timeStyle", &STYLES, None)?;
    if date_style.is_some() || time_style.is_some() {
        let message = match defaults {
            _ if !fields.is_empty() => "dateStyle and timeStyle exclude the options for fields",
            Defaults::OnlyDate if time_style.is_some() => "a date has no timeStyle",
            Defaults::OnlyTime if date_style.is_some() => "a time has no dateStyle",
            _ => "",
        };
        if !message.is_empty() {
            return Err(vm.throw_error(ErrorKind::Type, message));
        }
    }
    let options = DateOptions {
        formatter,
        zone,
        hour_letter,
        date_style,
        time_style,
        defaults,
        fields,
    };
    Ok((options, resolved.tag))
}

/// The Islamic calendars that depend on sightings of the moon, for which the civil one stands in.
fn is_other_islamic(name: &str) -> bool {
    matches!(name, "islamic" | "islamic-rgsa")
}

// ------------------------------------------------------------------------------ patterns

impl DateOptions {
    /// The pattern of the date and time styles, with the special numbers it asks for.
    fn style(&self, date: Option<usize>, time: Option<usize>) -> (String, Pattern) {
        let data = self.formatter.data;
        let part = |key: &str, style: usize| style_pattern(data.part(key, style));
        let (digits, mut pattern) = match (date, time) {
            (Some(date), Some(time)) => {
                let (digits, date_pattern) = part("styles", date);
                let (_, time_pattern) = part("times", time);
                let join = data.part("join-at", date);
                let joined = super::date_patterns::fill(join, &[&time_pattern, &date_pattern]);
                (digits, joined)
            }
            (Some(date), None) => part("styles", date),
            (None, time) => part("times", time.unwrap_or(0)),
        };
        let mut digits = digits.to_owned();
        let hour = pattern.fields().find(|field| field.kind() == Some(HOUR));
        if hour.is_some_and(|hour| hour.letter != self.hour_letter) {
            // Another hour cycle may need another pattern.
            let fields = pattern.fields().filter_map(|field| match field.kind() {
                Some(DAY_PERIOD) => None,
                Some(HOUR) => Some(Field::new(self.hour_letter, field.length)),
                _ => Some(field),
            });
            let skeleton = Skeleton::new(fields);
            pattern = data
                .patterns()
                .best(&skeleton, self.formatter.numbering, false);
            pattern.set_hour_letter(self.hour_letter);
            digits.clear();
        }
        (digits, pattern)
    }

    /// The pattern of the styles for a kind of value, if they have anything for it.
    fn styled(&self, kind: Kind) -> Option<(String, Pattern)> {
        const MONTH_FIELDS: u16 = 1 << ERA | 1 << YEAR | 1 << MONTH;
        const DAY_FIELDS: u16 = 1 << MONTH | 1 << DAY;
        let (date, time) = (self.date_style, self.time_style);
        let (date, time, fields) = match kind {
            Kind::Number | Kind::Instant | Kind::Zoned => (date, time, u16::MAX),
            Kind::PlainDate => (date, None, u16::MAX),
            Kind::PlainYearMonth => (date, None, MONTH_FIELDS),
            Kind::PlainMonthDay => (date, None, DAY_FIELDS),
            Kind::PlainTime => (None, time, !(1 << ZONE)),
            Kind::PlainDateTime => (date, time, !(1 << ZONE)),
        };
        if date.is_none() && time.is_none() {
            return None;
        }
        let (digits, pattern) = self.style(date, time);
        let skeleton = Skeleton::new(pattern.fields());
        if skeleton.mask() & !fields == 0 {
            return Some((digits, pattern));
        }
        let patterns = self.formatter.data.patterns();
        let mut pattern = patterns.best(&skeleton.only(fields), self.formatter.numbering, false);
        pattern.set_hour_letter(self.hour_letter);
        Some((digits, pattern))
    }

    /// GetDateTimeFormat: the pattern of a kind of value, if the options have anything for it.
    fn pattern(&self, kind: Kind) -> Option<(String, Pattern)> {
        if self.date_style.is_some() || self.time_style.is_some() {
            return self.styled(kind);
        }
        const YEAR_MONTH: u16 = 1 << YEAR | 1 << MONTH;
        const MONTH_DAY: u16 = 1 << MONTH | 1 << DAY;
        const ANY: u16 = DATE_FIELDS | TIME_FIELDS;
        const DATE: u16 = YEAR_MONTH | 1 << DAY;
        const TIME: u16 = 1 << HOUR | 1 << MINUTE | 1 << SECOND;
        let has_all = matches!(kind, Kind::Number | Kind::Instant | Kind::Zoned);
        let (required, defaults) = match (kind, self.defaults) {
            (Kind::PlainDate, _) => (DATE_FIELDS, DATE),
            (Kind::PlainYearMonth, _) => (YEAR_MONTH, YEAR_MONTH),
            (Kind::PlainMonthDay, _) => (MONTH_DAY, MONTH_DAY),
            (Kind::PlainTime, _) => (TIME_FIELDS, TIME),
            (Kind::PlainDateTime, _) => (ANY, DATE | TIME),
            (_, Defaults::Zoned) => (ANY, DATE | TIME | 1 << ZONE),
            (Kind::Instant, _) => (ANY, DATE | TIME),
            (_, Defaults::Date) => (ANY, DATE),
            (_, Defaults::All) => (ANY, DATE | TIME),
            (_, Defaults::OnlyDate) => (DATE_FIELDS, DATE),
            (_, Defaults::OnlyTime) => (TIME_FIELDS, TIME),
        };
        let is_in =
            |field: &Field, mask: u16| field.kind().is_some_and(|kind| mask & 1 << kind != 0);
        let needs_defaults = !self.fields.iter().any(|field| is_in(field, required));
        if needs_defaults && !has_all && self.fields.iter().any(|field| is_in(field, ANY)) {
            return None;
        }
        // The era goes with every kind of value that has a year.
        let kept = match kind {
            Kind::PlainMonthDay | Kind::PlainTime => required,
            _ if has_all => u16::MAX,
            _ => required | 1 << ERA,
        };
        let mut fields = self.fields.clone();
        fields.retain(|field| is_in(field, kept));
        if needs_defaults {
            for letter in [b'y', b'M', b'd', self.hour_letter, b'm', b's', b'z'] {
                let field = Field::new(letter, 1);
                let is_set = |other: &Field| other.kind() == field.kind();
                if is_in(&field, defaults) && !fields.iter().any(is_set) {
                    fields.push(field);
                }
            }
        }
        let patterns = self.formatter.data.patterns();
        let mut pattern = patterns.best(&Skeleton::new(fields), self.formatter.numbering, false);
        pattern.set_hour_letter(self.hour_letter);
        Some((String::new(), pattern))
    }
}

// ------------------------------------------------------------------------------- objects

fn construct(vm: &mut Vm, this: Value, args: &[Value], construct: bool) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(DATE_TIME_FORMAT)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let (options, tag) = resolve(vm, arg(args, 0), arg(args, 1), Defaults::Date, None)?;
    let slots = slots_of(vm, &options, &tag)?;
    let formatter = super::alloc(vm, DATE_TIME_FORMAT, proto, &slots)?;
    chain(vm, formatter, DATE_TIME_FORMAT, this, construct)
}

fn slots_of(vm: &mut Vm, options: &DateOptions, tag: &str) -> VmResult<Vec<Value>> {
    let fields = options.fields.iter().copied();
    let skeleton = Pattern(fields.map(super::date_patterns::Item::Field).collect());
    let style = |style: Option<usize>| style.map_or(0, |style| style + 1) as f64;
    let mut slots = vec![
        string_value(vm, tag)?,
        Value::UNDEFINED,
        string_value(vm, &skeleton.text())?,
    ];
    let numbers = [
        options.formatter.data.locale.index() as f64,
        options.formatter.calendar.slot(),
        options.formatter.numbering as f64,
        options.zone.slot(),
        f64::from(options.hour_letter),
        style(options.date_style),
        style(options.time_style),
        options.defaults as usize as f64,
    ];
    slots.extend(numbers.map(Value::number));
    slots.extend([Value::UNDEFINED; KIND_COUNT]);
    Ok(slots)
}

/// The options that the constructor stored.
fn stored(vm: &mut Vm, slots: &[Value]) -> VmResult<DateOptions> {
    let number = |index: usize| slots.get(index).and_then(|slot| slot.as_number());
    let number = |index: usize| number(index).unwrap_or(0.0);
    let calendar = Calendar::from_slot(number(CALENDAR));
    let fields = Pattern::parse(&text_at(vm, slots, OPTIONS)?);
    Ok(DateOptions {
        formatter: Formatter {
            data: DateData {
                locale: Locale::at(index_at(slots, LOCALE)),
                calendar: data_calendar(calendar),
                is_iso: calendar == Calendar::Iso8601,
            },
            calendar,
            numbering: index_at(slots, NUMBERING),
        },
        zone: Zone::from_slot(number(ZONE_SLOT)),
        hour_letter: index_at(slots, HOUR_LETTER) as u8,
        date_style: index_at(slots, DATE_STYLE).checked_sub(1),
        time_style: index_at(slots, TIME_STYLE).checked_sub(1),
        defaults: DEFAULTS_LIST[index_at(slots, DEFAULTS).min(DEFAULTS_LIST.len() - 1)],
        fields: fields.fields().collect(),
    })
}

/// The pattern of a formatter for a kind of value, which is chosen once.
fn stored_pattern(
    vm: &mut Vm,
    this: Value,
    slots: &[Value],
    options: &DateOptions,
    kind: Kind,
) -> VmResult<(String, Pattern)> {
    let index = PATTERNS + kind as usize;
    let known = slots.get(index).copied().unwrap_or(Value::UNDEFINED);
    if !known.is_undefined() {
        let text = text_at(vm, slots, index as u32)?;
        let (digits, pattern) = style_pattern(&text);
        return Ok((digits.to_owned(), pattern));
    }
    let (digits, pattern) = pattern_or_error(vm, options, kind)?;
    let text = string_value(vm, &format!("{digits}~{}", pattern.text()))?;
    set_slot(vm, this, index as u32, text)?;
    Ok((digits, pattern))
}

fn pattern_or_error(vm: &mut Vm, options: &DateOptions, kind: Kind) -> VmResult<(String, Pattern)> {
    match options.pattern(kind) {
        Some(found) => Ok(found),
        None => {
            let message = "the options of the formatter have nothing in common with the value";
            Err(vm.throw_error(ErrorKind::Type, message))
        }
    }
}

fn receiver(vm: &mut Vm, this: Value, method: &str) -> VmResult<Vec<Value>> {
    match super::slots(vm, this, DATE_TIME_FORMAT)? {
        Some(slots) => Ok(slots),
        None => Err(incompatible(vm, DATE_TIME_FORMAT, method)),
    }
}

fn resolved_options(vm: &mut Vm, this: Value, slots: &[Value]) -> VmResult<Value> {
    let options = stored(vm, slots)?;
    let (_, pattern) = stored_pattern(vm, this, slots, &options, Kind::Number)?;
    let zone = options.zone.id();
    let formatter = &options.formatter;
    let mut names = vec![
        ("calendar", formatter.calendar.id()),
        ("numberingSystem", numbering_name(formatter.numbering)),
        ("timeZone", zone.as_str()),
    ];
    let find = |kind: usize| pattern.fields().find(|field| field.kind() == Some(kind));
    let mut entries = vec![("locale", slots[TAG as usize])];
    if let Some(hour) = find(HOUR) {
        let cycle = HOUR_CYCLES
            .iter()
            .find(|(_, letter)| *letter == hour.letter);
        names.push(("hourCycle", cycle.map_or("h23", |(name, _)| *name)));
    }
    for (key, name) in names {
        entries.push((key, string_value(vm, name)?));
    }
    if let Some(hour) = find(HOUR) {
        entries.push(("hour12", Value::bool(matches!(hour.letter, b'h' | b'K'))));
    }
    if options.date_style.is_none() && options.time_style.is_none() {
        for (key, kind) in [
            ("weekday", WEEKDAY),
            ("era", ERA),
            ("year", YEAR),
            ("month", MONTH),
            ("day", DAY),
            ("dayPeriod", DAY_PERIOD),
            ("hour", HOUR),
            ("minute", MINUTE),
            ("second", SECOND),
            ("fractionalSecondDigits", FRACTION),
            ("timeZoneName", ZONE),
        ] {
            let Some(field) = find(kind) else {
                continue;
            };
            let name = match (kind, field.length) {
                (DAY_PERIOD, _) if field.letter != b'B' => continue,
                (FRACTION, length) => {
                    entries.push((key, Value::number(f64::from(length))));
                    continue;
                }
                (ZONE, length) => {
                    let is_long = length >= 4;
                    let is_it = |known: &&(&str, Field)| {
                        known.1.letter == field.letter && (known.1.length == 4) == is_long
                    };
                    ZONE_NAMES
                        .iter()
                        .find(is_it)
                        .map_or("short", |known| known.0)
                }
                (WEEKDAY | ERA | DAY_PERIOD, 4) | (MONTH, 4) => "long",
                (WEEKDAY | ERA | DAY_PERIOD, 5) | (MONTH, 5) => "narrow",
                (WEEKDAY | ERA | DAY_PERIOD, _) | (MONTH, 3) => "short",
                (_, 2) => "2-digit",
                _ => "numeric",
            };
            entries.push((key, string_value(vm, name)?));
        }
    }
    for (key, style) in [
        ("dateStyle", options.date_style),
        ("timeStyle", options.time_style),
    ] {
        if let Some(name) = style.and_then(|style| STYLES.get(style)) {
            entries.push((key, string_value(vm, name)?));
        }
    }
    super::data_object(vm, &entries)
}

// -------------------------------------------------------------------------------- values

/// A value to format, as ToDateTimeFormattable leaves it.
#[derive(Clone, Copy, Debug)]
enum Subject {
    Number(f64),
    Instant(i128),
    /// A date and time without a zone, and the calendar of the object that has one.
    Plain(Kind, IsoDate, Time, Option<Calendar>),
    Zoned,
}

impl Subject {
    fn kind(&self) -> Kind {
        match self {
            Subject::Number(_) => Kind::Number,
            Subject::Instant(_) => Kind::Instant,
            Subject::Plain(kind, ..) => *kind,
            Subject::Zoned => Kind::Zoned,
        }
    }

    /// HandleDateTimeValue: the date and time to show.
    fn moment(self, vm: &mut Vm, options: &DateOptions) -> VmResult<Moment> {
        match self {
            Subject::Number(time) => {
                if time.is_nan() || time.abs() > 8.64e15 {
                    let message = "the date is out of range";
                    return Err(vm.throw_error(ErrorKind::Range, message));
                }
                let instant = time.trunc() as i128 * 1_000_000;
                Ok(Moment::new(instant, options.zone))
            }
            Subject::Instant(instant) => Ok(Moment::new(instant, options.zone)),
            Subject::Zoned => {
                let message = "only its toLocaleString method formats a Temporal.ZonedDateTime";
                Err(vm.throw_error(ErrorKind::Type, message))
            }
            Subject::Plain(kind, date, time, calendar) => {
                let wanted = options.formatter.calendar;
                let is_partial = matches!(kind, Kind::PlainYearMonth | Kind::PlainMonthDay);
                check_calendar(vm, calendar.unwrap_or(wanted), wanted, is_partial)?;
                Ok(Moment {
                    date,
                    time,
                    zone: Zone::utc(),
                    instant: 0,
                })
            }
        }
    }
}

/// A RangeError for a value of another calendar than the formatter. The ISO calendar goes with
/// every one, except for values that are only part of a date.
fn check_calendar(
    vm: &mut Vm,
    calendar: Calendar,
    wanted: Calendar,
    is_partial: bool,
) -> VmResult<()> {
    if calendar == wanted || calendar == Calendar::Iso8601 && !is_partial {
        return Ok(());
    }
    let (calendar, wanted) = (calendar.id(), wanted.id());
    let message = format!("a {wanted} formatter cannot format a value in the {calendar} calendar");
    Err(vm.throw_error(ErrorKind::Range, &message))
}

/// ToDateTimeFormattable.
fn to_subject(vm: &mut Vm, value: Value) -> VmResult<Subject> {
    if !temporal::is_temporal_object(vm, value)? {
        return vm.coerce_number(value).map(Subject::Number);
    }
    if let Some(instant) = temporal::instant::read(vm, value)? {
        return Ok(Subject::Instant(instant));
    }
    let date_of = |slots: &[f64]| IsoDate {
        year: slots[0] as i64,
        month: slots[1] as u8,
        day: slots[2] as u8,
    };
    let time_of = |slots: &[f64]| Time {
        hour: slots[0] as u8,
        minute: slots[1] as u8,
        second: slots[2] as u8,
        millisecond: slots[3] as u16,
        microsecond: slots[4] as u16,
        nanosecond: slots[5] as u16,
    };
    for (class, kind) in [
        (PLAIN_DATE, Kind::PlainDate),
        (PLAIN_YEAR_MONTH, Kind::PlainYearMonth),
        (PLAIN_MONTH_DAY, Kind::PlainMonthDay),
    ] {
        if let Some(slots) = temporal::slots::<4>(vm, value, class)? {
            let calendar = Calendar::from_slot(slots[3]);
            let noon = Time {
                hour: 12,
                ..Time::default()
            };
            return Ok(Subject::Plain(kind, date_of(&slots), noon, Some(calendar)));
        }
    }
    if let Some(slots) = temporal::slots::<6>(vm, value, PLAIN_TIME)? {
        let epoch = date_of(&[1970.0, 1.0, 1.0]);
        return Ok(Subject::Plain(
            Kind::PlainTime,
            epoch,
            time_of(&slots),
            None,
        ));
    }
    if let Some(slots) = temporal::slots::<10>(vm, value, PLAIN_DATE_TIME)? {
        let calendar = Calendar::from_slot(slots[9]);
        let (date, time) = (date_of(&slots), time_of(&slots[3..]));
        return Ok(Subject::Plain(
            Kind::PlainDateTime,
            date,
            time,
            Some(calendar),
        ));
    }
    if temporal::zoned_date_time::read(vm, value)?.is_some() {
        return Ok(Subject::Zoned);
    }
    vm.coerce_number(value).map(Subject::Number)
}

/// PartitionDateTimePattern for the argument of `format` and `formatToParts`.
fn format_argument(vm: &mut Vm, this: Value, slots: &[Value], date: Value) -> VmResult<Vec<Part>> {
    let subject = if date.is_undefined() {
        Subject::Number(crate::date_builtins::now())
    } else {
        to_subject(vm, date)?
    };
    let options = stored(vm, slots)?;
    let moment = subject.moment(vm, &options)?;
    let (digits, pattern) = stored_pattern(vm, this, slots, &options, subject.kind())?;
    Ok(options.formatter.format(&pattern, &digits, &moment))
}

/// PartitionDateTimeRangePattern for the arguments of `formatRange` and `formatRangeToParts`.
fn format_range(
    vm: &mut Vm,
    this: Value,
    slots: &[Value],
    args: &[Value],
) -> VmResult<Vec<(Part, &'static str)>> {
    let (start, end) = (arg(args, 0), arg(args, 1));
    if start.is_undefined() || end.is_undefined() {
        return Err(vm.throw_error(ErrorKind::Type, "a range needs a start and an end"));
    }
    let start = to_subject(vm, start)?;
    let end = to_subject(vm, end)?;
    if start.kind() != end.kind() {
        let message = "a range needs a start and an end of the same type";
        return Err(vm.throw_error(ErrorKind::Type, message));
    }
    let options = stored(vm, slots)?;
    let kind = start.kind();
    let start = start.moment(vm, &options)?;
    let end = end.moment(vm, &options)?;
    let (digits, pattern) = stored_pattern(vm, this, slots, &options, kind)?;
    let formatter = &options.formatter;
    Ok(formatter.format_range(&pattern, &digits, &start, &end))
}

// ------------------------------------------------------------------------------- methods

/// The `toLocaleString`, `toLocaleDateString` and `toLocaleTimeString` of a Date.
pub(crate) fn format_date(
    vm: &mut Vm,
    time: f64,
    args: &[Value],
    defaults: Defaults,
) -> VmResult<Value> {
    if time.is_nan() {
        return string_value(vm, "Invalid Date");
    }
    format_subject(vm, Subject::Number(time), args, defaults)
}

fn format_subject(
    vm: &mut Vm,
    subject: Subject,
    args: &[Value],
    defaults: Defaults,
) -> VmResult<Value> {
    let (options, _) = resolve(vm, arg(args, 0), arg(args, 1), defaults, None)?;
    let moment = subject.moment(vm, &options)?;
    let (digits, pattern) = pattern_or_error(vm, &options, subject.kind())?;
    let parts = options.formatter.format(&pattern, &digits, &moment);
    string_value(vm, &text_of(&parts))
}

/// The `toLocaleString` of the Temporal types other than Temporal.Duration.
pub(crate) fn format_temporal(vm: &mut Vm, value: Value, args: &[Value]) -> VmResult<Value> {
    if let Some(zoned) = temporal::zoned_date_time::read(vm, value)? {
        let (locales, options) = (arg(args, 0), arg(args, 1));
        let zone = Some(zoned.zone);
        let (options, _) = resolve(vm, locales, options, Defaults::Zoned, zone)?;
        check_calendar(vm, zoned.calendar, options.formatter.calendar, false)?;
        let moment = Moment::new(zoned.nanoseconds, zoned.zone);
        let (digits, pattern) = pattern_or_error(vm, &options, Kind::Instant)?;
        let parts = options.formatter.format(&pattern, &digits, &moment);
        return string_value(vm, &text_of(&parts));
    }
    let subject = to_subject(vm, value)?;
    let defaults = match subject.kind() {
        Kind::PlainDate | Kind::PlainYearMonth | Kind::PlainMonthDay => Defaults::OnlyDate,
        Kind::PlainTime => Defaults::OnlyTime,
        _ => Defaults::All,
    };
    format_subject(vm, subject, args, defaults)
}

/// Runs the DateTimeFormat function `op`.
pub(super) fn dispatch(
    vm: &mut Vm,
    op: Op,
    this: Value,
    args: &[Value],
    is_construct: bool,
) -> VmResult<Value> {
    match op {
        Op::DateTimeFormatCtor => construct(vm, this, args, is_construct),
        Op::DateTimeFormatFormat => {
            let this = unwrap(vm, this, DATE_TIME_FORMAT)?;
            let slots = receiver(vm, this, "format")?;
            let bound = slots[BOUND as usize];
            if !bound.is_undefined() {
                return Ok(bound);
            }
            let bound = vm.bound_function(super::id(Op::DateTimeFormatBound), 1, this)?;
            set_slot(vm, this, BOUND, bound)?;
            Ok(bound)
        }
        Op::DateTimeFormatBound => {
            let slots = receiver(vm, this, "format")?;
            let parts = format_argument(vm, this, &slots, arg(args, 0))?;
            string_value(vm, &text_of(&parts))
        }
        Op::DateTimeFormatToParts => {
            let slots = receiver(vm, this, "formatToParts")?;
            let parts = format_argument(vm, this, &slots, arg(args, 0))?;
            parts_array(vm, &parts)
        }
        Op::DateTimeFormatRange => {
            let slots = receiver(vm, this, "formatRange")?;
            let parts = format_range(vm, this, &slots, args)?;
            let text: String = parts.into_iter().map(|(part, _)| part.value).collect();
            string_value(vm, &text)
        }
        Op::DateTimeFormatRangeToParts => {
            let slots = receiver(vm, this, "formatRangeToParts")?;
            let parts = format_range(vm, this, &slots, args)?;
            sourced_parts_array(vm, &parts)
        }
        _ => {
            let this = unwrap(vm, this, DATE_TIME_FORMAT)?;
            let slots = receiver(vm, this, "resolvedOptions")?;
            resolved_options(vm, this, &slots)
        }
    }
}
