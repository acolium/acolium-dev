//! Calendars and calendar fields. The iso8601 calendar is handled here on ISO dates; the others
//! go through [`calendar_math`], which computes them by rule or from a
//! small table of lunar years.

use super::calendar_math;
use super::iso::{self, IsoDate, Time};
use super::parse::{self, is_annotation_value};
use super::time_zone::Zone;
use super::{
    PLAIN_DATE, PLAIN_DATE_TIME, PLAIN_MONTH_DAY, PLAIN_YEAR_MONTH, get, is_temporal_object, slots,
    to_integer_with_truncation, to_positive_integer_with_truncation,
};
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// A supported calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Calendar {
    Iso8601,
    Buddhist,
    Chinese,
    Coptic,
    Dangi,
    Ethioaa,
    Ethiopic,
    Gregory,
    Hebrew,
    Indian,
    IslamicCivil,
    IslamicTbla,
    IslamicUmalqura,
    Japanese,
    Persian,
    Roc,
}

/// Every supported calendar with its identifier, in the order of the enum.
const CALENDARS: [(Calendar, &str); 16] = [
    (Calendar::Iso8601, "iso8601"),
    (Calendar::Buddhist, "buddhist"),
    (Calendar::Chinese, "chinese"),
    (Calendar::Coptic, "coptic"),
    (Calendar::Dangi, "dangi"),
    (Calendar::Ethioaa, "ethioaa"),
    (Calendar::Ethiopic, "ethiopic"),
    (Calendar::Gregory, "gregory"),
    (Calendar::Hebrew, "hebrew"),
    (Calendar::Indian, "indian"),
    (Calendar::IslamicCivil, "islamic-civil"),
    (Calendar::IslamicTbla, "islamic-tbla"),
    (Calendar::IslamicUmalqura, "islamic-umalqura"),
    (Calendar::Japanese, "japanese"),
    (Calendar::Persian, "persian"),
    (Calendar::Roc, "roc"),
];

impl Calendar {
    /// The identifiers of all calendars, sorted.
    pub(crate) fn ids() -> Vec<&'static str> {
        let mut ids: Vec<&str> = CALENDARS.iter().map(|(_, id)| *id).collect();
        ids.sort_unstable();
        ids
    }

    /// The calendar with an identifier in canonical form.
    pub(crate) fn named(id: &str) -> Option<Calendar> {
        let found = CALENDARS.iter().find(|(_, name)| *name == id);
        found.map(|(calendar, _)| *calendar)
    }

    pub(crate) fn id(self) -> &'static str {
        CALENDARS[self as usize].1
    }

    /// The Number a Temporal object's calendar slot holds.
    pub(crate) fn slot(self) -> f64 {
        f64::from(self as u8)
    }

    pub(crate) fn from_slot(slot: f64) -> Calendar {
        CALENDARS
            .get(slot as usize)
            .map_or(Calendar::Iso8601, |&(calendar, _)| calendar)
    }

    /// CalendarSupportsEra.
    pub(crate) fn has_eras(self) -> bool {
        !matches!(
            self,
            Calendar::Iso8601 | Calendar::Chinese | Calendar::Dangi
        )
    }
}

/// CanonicalizeCalendar: the supported calendar named by `id`, ignoring ASCII case.
pub(crate) fn canonicalize(vm: &mut Vm, id: &str) -> VmResult<Calendar> {
    let known = CALENDARS
        .iter()
        .find(|(_, name)| id.eq_ignore_ascii_case(name));
    if let Some(&(calendar, _)) = known {
        return Ok(calendar);
    }
    if id.eq_ignore_ascii_case("islamicc") {
        return Ok(Calendar::IslamicCivil);
    }
    if id.eq_ignore_ascii_case("ethiopic-amete-alem") {
        return Ok(Calendar::Ethioaa);
    }
    let message = format!("{id:?} is not a supported calendar");
    Err(vm.throw_error(ErrorKind::Range, &message))
}

/// The calendar of a Temporal object that has one.
pub(crate) fn calendar_of(vm: &Vm, value: Value) -> VmResult<Option<Calendar>> {
    if let Some(date) = slots::<4>(vm, value, PLAIN_DATE)? {
        return Ok(Some(Calendar::from_slot(date[3])));
    }
    if let Some(date_time) = slots::<10>(vm, value, PLAIN_DATE_TIME)? {
        return Ok(Some(Calendar::from_slot(date_time[9])));
    }
    if let Some(zoned) = super::zoned_date_time::read(vm, value)? {
        return Ok(Some(zoned.calendar));
    }
    for class in [PLAIN_YEAR_MONTH, PLAIN_MONTH_DAY] {
        if let Some(slots) = slots::<4>(vm, value, class)? {
            return Ok(Some(Calendar::from_slot(slots[3])));
        }
    }
    Ok(None)
}

/// ToTemporalCalendarIdentifier.
pub(crate) fn to_calendar_identifier(vm: &mut Vm, value: Value) -> VmResult<Calendar> {
    if let Some(calendar) = calendar_of(vm, value)? {
        return Ok(calendar);
    }
    if value.as_string().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "a calendar must be a string"));
    }
    let text = vm.coerce_js_string(value)?.to_rust_string();
    // ParseTemporalCalendarString: an ISO string's calendar annotation, or the string itself
    // when it is a calendar identifier.
    if let Some(parsed) = parse::parse_any(&text) {
        let id = parsed.calendar.unwrap_or_else(|| "iso8601".to_owned());
        return canonicalize(vm, &id);
    }
    if !is_annotation_value(&text) {
        let message = format!("{text:?} is not a valid calendar identifier");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    canonicalize(vm, &text)
}

/// GetTemporalCalendarIdentifierWithISODefault on a property bag or Temporal object.
pub(crate) fn calendar_with_iso_default(vm: &mut Vm, item: Value) -> VmResult<Calendar> {
    if let Some(calendar) = calendar_of(vm, item)? {
        return Ok(calendar);
    }
    let value = get(vm, item, "calendar")?;
    if value.is_undefined() {
        return Ok(Calendar::Iso8601);
    }
    to_calendar_identifier(vm, value)
}

/// The calendar of a parsed string: its annotation, or iso8601.
pub(crate) fn parsed_calendar(vm: &mut Vm, parsed: &parse::Parsed) -> VmResult<Calendar> {
    match &parsed.calendar {
        Some(id) => {
            let id = id.clone();
            canonicalize(vm, &id)
        }
        None => Ok(Calendar::Iso8601),
    }
}

// --------------------------------------------------------------------------------- fields

/// The calendar fields a property bag can give, as PrepareCalendarFields reads them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Fields {
    pub(crate) day: Option<f64>,
    pub(crate) era: Option<String>,
    pub(crate) era_year: Option<f64>,
    pub(crate) hour: Option<f64>,
    pub(crate) microsecond: Option<f64>,
    pub(crate) millisecond: Option<f64>,
    pub(crate) minute: Option<f64>,
    pub(crate) month: Option<f64>,
    /// A well-formed month code: its number and whether it names a leap month.
    pub(crate) month_code: Option<(u8, bool)>,
    pub(crate) nanosecond: Option<f64>,
    /// An offset string's offset in nanoseconds.
    pub(crate) offset: Option<i64>,
    pub(crate) second: Option<f64>,
    pub(crate) time_zone: Option<Zone>,
    pub(crate) year: Option<f64>,
}

/// Which fields PrepareCalendarFields reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FieldSet(u16);

impl FieldSet {
    pub(crate) const DAY: FieldSet = FieldSet(1);
    pub(crate) const MONTH: FieldSet = FieldSet(1 << 1);
    pub(crate) const MONTH_CODE: FieldSet = FieldSet(1 << 2);
    pub(crate) const YEAR: FieldSet = FieldSet(1 << 3);
    pub(crate) const TIME: FieldSet = FieldSet(1 << 4);
    pub(crate) const OFFSET: FieldSet = FieldSet(1 << 5);
    pub(crate) const TIME_ZONE: FieldSet = FieldSet(1 << 6);
    pub(crate) const DATE: FieldSet = FieldSet(0b1111);

    pub(crate) const fn with(self, other: FieldSet) -> FieldSet {
        FieldSet(self.0 | other.0)
    }

    fn has(self, other: FieldSet) -> bool {
        self.0 & other.0 == other.0
    }
}

/// ToMonthCode: a string of `M`, two digits and an optional `L`, other than `M00`.
fn to_month_code(vm: &mut Vm, value: Value) -> VmResult<(u8, bool)> {
    let primitive = vm.coerce_primitive(value, true)?;
    if primitive.as_string().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "monthCode must be a string"));
    }
    let text = vm.coerce_js_string(primitive)?.to_rust_string();
    let bytes = text.as_bytes();
    let well_formed = matches!(bytes.len(), 3 | 4)
        && bytes[0] == b'M'
        && bytes[1].is_ascii_digit()
        && bytes[2].is_ascii_digit()
        && (bytes.len() == 3 || bytes[3] == b'L');
    let number = if well_formed {
        (bytes[1] - b'0') * 10 + (bytes[2] - b'0')
    } else {
        0
    };
    let leap = bytes.len() == 4;
    if !well_formed || (number == 0 && !leap) {
        let message = format!("{text:?} is not a valid month code");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    Ok((number, leap))
}

/// ToString, for the `era` field.
fn to_era(vm: &mut Vm, value: Value) -> VmResult<String> {
    Ok(vm.coerce_js_string(value)?.to_rust_string())
}

/// ToOffsetString: an offset string's offset in nanoseconds.
fn to_offset_string(vm: &mut Vm, value: Value) -> VmResult<i64> {
    let primitive = vm.coerce_primitive(value, true)?;
    if primitive.as_string().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "offset must be a string"));
    }
    let text = vm.coerce_js_string(primitive)?.to_rust_string();
    match parse::parse_offset(&text) {
        Some(offset) => Ok(offset),
        None => {
            let message = format!("{text:?} is not a valid offset string");
            Err(vm.throw_error(ErrorKind::Range, &message))
        }
    }
}

/// ToTemporalTimeZoneIdentifier: the time zone of a Temporal.ZonedDateTime or a string.
pub(crate) fn to_zone(vm: &mut Vm, value: Value) -> VmResult<Zone> {
    if let Some(zoned) = super::zoned_date_time::read(vm, value)? {
        return Ok(zoned.zone);
    }
    if value.as_string().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "a time zone must be a string"));
    }
    let text = vm.coerce_js_string(value)?.to_rust_string();
    let identifier = if parse::is_time_zone_identifier(&text) {
        Some(text.clone())
    } else {
        parse::parse_date_time(&text).and_then(|parsed| match (parsed.time_zone, parsed.offset) {
            (Some(zone), _) => Some(zone),
            (None, Some(parse::Offset::Z)) => Some("UTC".to_owned()),
            (
                None,
                Some(parse::Offset::Numeric {
                    nanoseconds,
                    sub_minute: false,
                }),
            ) => Some(super::format_offset_minutes(nanoseconds)),
            _ => None,
        })
    };
    let Some(identifier) = identifier else {
        let message = format!("{text:?} is not a valid time zone");
        return Err(vm.throw_error(ErrorKind::Range, &message));
    };
    named_zone(vm, &identifier)
}

/// The time zone of an identifier, a RangeError when there is none.
pub(crate) fn named_zone(vm: &mut Vm, identifier: &str) -> VmResult<Zone> {
    match Zone::from_identifier(identifier) {
        Some(zone) => Ok(zone),
        None => {
            let message = format!("{identifier:?} is not a supported time zone");
            Err(vm.throw_error(ErrorKind::Range, &message))
        }
    }
}

/// PrepareCalendarFields: the fields in `set` that `item` gives, read and converted in
/// alphabetical order. A year brings the era fields with it in calendars that have eras. With
/// `partial`, a TypeError when none is given.
pub(crate) fn prepare_fields(
    vm: &mut Vm,
    calendar: Calendar,
    item: Value,
    set: FieldSet,
    partial: bool,
) -> VmResult<Fields> {
    let mut fields = Fields::default();
    let mut any = false;
    let time = set.has(FieldSet::TIME);
    let eras = calendar.has_eras() && set.has(FieldSet::YEAR);
    macro_rules! read {
        ($name:literal, $wanted:expr, $field:ident, $convert:expr) => {
            if $wanted {
                let value = get(vm, item, $name)?;
                if !value.is_undefined() {
                    any = true;
                    fields.$field = Some($convert(vm, value)?);
                }
            }
        };
    }
    read!(
        "day",
        set.has(FieldSet::DAY),
        day,
        to_positive_integer_with_truncation
    );
    read!("era", eras, era, to_era);
    read!("eraYear", eras, era_year, to_integer_with_truncation);
    read!("hour", time, hour, to_integer_with_truncation);
    read!("microsecond", time, microsecond, to_integer_with_truncation);
    read!("millisecond", time, millisecond, to_integer_with_truncation);
    read!("minute", time, minute, to_integer_with_truncation);
    read!(
        "month",
        set.has(FieldSet::MONTH),
        month,
        to_positive_integer_with_truncation
    );
    read!(
        "monthCode",
        set.has(FieldSet::MONTH_CODE),
        month_code,
        to_month_code
    );
    read!("nanosecond", time, nanosecond, to_integer_with_truncation);
    read!(
        "offset",
        set.has(FieldSet::OFFSET),
        offset,
        to_offset_string
    );
    read!("second", time, second, to_integer_with_truncation);
    read!("timeZone", set.has(FieldSet::TIME_ZONE), time_zone, to_zone);
    read!(
        "year",
        set.has(FieldSet::YEAR),
        year,
        to_integer_with_truncation
    );
    if partial && !any {
        return Err(vm.throw_error(ErrorKind::Type, "no calendar fields were given"));
    }
    Ok(fields)
}

/// RejectTemporalLikeObject: a TypeError for a Temporal object, or a bag with `calendar` or
/// `timeZone`.
pub(crate) fn reject_temporal_like(vm: &mut Vm, item: Value) -> VmResult<()> {
    if is_temporal_object(vm, item)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a Temporal object cannot be a partial property bag",
        ));
    }
    for key in ["calendar", "timeZone"] {
        if !get(vm, item, key)?.is_undefined() {
            let message = format!("a partial property bag cannot have {key}");
            return Err(vm.throw_error(ErrorKind::Type, &message));
        }
    }
    Ok(())
}

/// The fields of an ISO date (ISODateToFields with type date).
pub(crate) fn date_fields(calendar: Calendar, date: IsoDate) -> Fields {
    let (year, month_code, day) = if calendar == Calendar::Iso8601 {
        (date.year, (date.month, false), date.day)
    } else {
        let (date, record) = calendar_math::from_iso(calendar, date);
        (date.year, record.month_code(date.month), date.day)
    };
    Fields {
        year: Some(year as f64),
        month_code: Some(month_code),
        day: Some(f64::from(day)),
        ..Fields::default()
    }
}

/// CalendarMergeFields: `additional` over `fields`. A month or month code in `additional`
/// replaces both of them, and so does any of the year, era and era year. An era that starts
/// within a year cannot outlive a change of the month or day either.
pub(crate) fn merge_fields(calendar: Calendar, fields: Fields, additional: Fields) -> Fields {
    let replaces_month = additional.month.is_some() || additional.month_code.is_some();
    let replaces_year =
        additional.year.is_some() || additional.era.is_some() || additional.era_year.is_some();
    let mid_year_eras = calendar == Calendar::Japanese;
    let drops_era =
        replaces_year || (mid_year_eras && (replaces_month || additional.day.is_some()));
    Fields {
        day: additional.day.or(fields.day),
        era: if drops_era {
            additional.era
        } else {
            fields.era
        },
        era_year: if drops_era {
            additional.era_year
        } else {
            fields.era_year
        },
        hour: additional.hour.or(fields.hour),
        microsecond: additional.microsecond.or(fields.microsecond),
        millisecond: additional.millisecond.or(fields.millisecond),
        minute: additional.minute.or(fields.minute),
        month: if replaces_month {
            additional.month
        } else {
            fields.month
        },
        month_code: if replaces_month {
            additional.month_code
        } else {
            fields.month_code
        },
        nanosecond: additional.nanosecond.or(fields.nanosecond),
        offset: additional.offset.or(fields.offset),
        second: additional.second.or(fields.second),
        time_zone: additional.time_zone.or(fields.time_zone),
        year: if replaces_year {
            additional.year
        } else {
            fields.year
        },
    }
}

/// CalendarDateFromFields: the date the fields name, regulated with "reject" when `reject`,
/// and within the Temporal limits.
pub(crate) fn date_from_fields(
    vm: &mut Vm,
    calendar: Calendar,
    fields: &Fields,
    reject: bool,
) -> VmResult<IsoDate> {
    if calendar != Calendar::Iso8601 {
        let year = resolve_fields(vm, calendar, fields, true, true)?;
        let year = year.ok_or(crate::vm::Exn(&crate::vm::Failure::Internal(
            "a date has a year",
        )))?;
        let day = fields.day.unwrap_or(1.0);
        return calendar_date(vm, calendar, year, fields, day, reject);
    }
    let Some(year) = fields.year else {
        return Err(vm.throw_error(ErrorKind::Type, "year is required"));
    };
    let Some(day) = fields.day else {
        return Err(vm.throw_error(ErrorKind::Type, "day is required"));
    };
    let month = resolve_month(vm, fields)?;
    regulate_date(vm, year, month, day, reject)
}

/// CalendarYearMonthFromFields for a calendar other than iso8601: the first day of the month
/// the fields name.
pub(crate) fn first_of_month_from_fields(
    vm: &mut Vm,
    calendar: Calendar,
    fields: &Fields,
    reject: bool,
) -> VmResult<IsoDate> {
    let year = resolve_fields(vm, calendar, fields, true, false)?;
    let year = year.ok_or(crate::vm::Exn(&crate::vm::Failure::Internal(
        "a year-month has a year",
    )))?;
    calendar_date_unlimited(vm, calendar, year, fields, 1.0, reject)
}

/// CalendarMonthDayFromFields for a calendar other than iso8601: the reference date of the
/// month and day the fields name. A year only decides which month and day they are.
pub(crate) fn month_day_from_fields(
    vm: &mut Vm,
    calendar: Calendar,
    fields: &Fields,
    reject: bool,
) -> VmResult<IsoDate> {
    let needs_year = fields.month.is_some();
    let year = resolve_fields(vm, calendar, fields, needs_year, true)?;
    let day = fields.day.unwrap_or(1.0);
    let (code, day, reject) = match (year, fields.month_code) {
        (None, Some(code)) => (code, day.min(32.0) as u8, reject),
        (None, None) => {
            return Err(crate::vm::Exn(&crate::vm::Failure::Internal(
                "a month was resolved",
            )));
        }
        (Some(year), _) => {
            let date = calendar_date(vm, calendar, year, fields, day, reject)?;
            let (date, record) = calendar_math::from_iso(calendar, date);
            (record.month_code(date.month), date.day, reject)
        }
    };
    match calendar_math::reference_date(calendar, code, day, reject) {
        Some(date) => Ok(date),
        None => Err(vm.throw_error(ErrorKind::Range, "the month and day do not exist")),
    }
}

/// CalendarResolveFields for a calendar other than iso8601: the arithmetic year, when the
/// fields give one. Missing fields are TypeErrors, which come before the RangeErrors of fields
/// that name nothing or contradict each other.
fn resolve_fields(
    vm: &mut Vm,
    calendar: Calendar,
    fields: &Fields,
    needs_year: bool,
    needs_day: bool,
) -> VmResult<Option<f64>> {
    if fields.era.is_some() != fields.era_year.is_some() {
        return Err(vm.throw_error(ErrorKind::Type, "era and eraYear must be given together"));
    }
    if needs_year && fields.year.is_none() && fields.era.is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "year, or era and eraYear, is required"));
    }
    if needs_day && fields.day.is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "day is required"));
    }
    if fields.month.is_none() && fields.month_code.is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "month or monthCode is required"));
    }
    let mut year = fields.year;
    if let (Some(era), Some(era_year)) = (&fields.era, fields.era_year) {
        let Some(named) = calendar_math::year_of_era(calendar, era, era_year) else {
            let message = format!("{era:?} is not an era of the {} calendar", calendar.id());
            return Err(vm.throw_error(ErrorKind::Range, &message));
        };
        if year.is_some_and(|year| year != named) {
            return Err(vm.throw_error(ErrorKind::Range, "year and eraYear disagree"));
        }
        year = Some(named);
    }
    if fields
        .month_code
        .is_some_and(|code| !calendar_math::has_month_code(calendar, code))
    {
        let message = format!("monthCode is not a month of the {} calendar", calendar.id());
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    Ok(year)
}

/// NonISOCalendarDateToISO followed by the ISODateWithinLimits check.
fn calendar_date(
    vm: &mut Vm,
    calendar: Calendar,
    year: f64,
    fields: &Fields,
    day: f64,
    reject: bool,
) -> VmResult<IsoDate> {
    let date = calendar_date_unlimited(vm, calendar, year, fields, day, reject)?;
    if !date.within_limits() {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    Ok(date)
}

/// NonISOCalendarDateToISO: the date of a day in the month that the resolved fields name.
fn calendar_date_unlimited(
    vm: &mut Vm,
    calendar: Calendar,
    year: f64,
    fields: &Fields,
    day: f64,
    reject: bool,
) -> VmResult<IsoDate> {
    // Every year this far out is outside the limits; the bound keeps the arithmetic exact.
    if year.abs() > 1e9 {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    let record = calendar_math::year(calendar, year as i64);
    let month = match (fields.month_code, fields.month) {
        (Some(code), month) => {
            let Some(ordinal) =
                calendar_math::constrain_month_code(calendar, &record, code, reject)
            else {
                return Err(vm.throw_error(ErrorKind::Range, "the year has no such month"));
            };
            if month.is_some_and(|month| month != f64::from(ordinal)) {
                return Err(vm.throw_error(ErrorKind::Range, "month and monthCode disagree"));
            }
            ordinal
        }
        (None, month) => {
            let month = month.unwrap_or(1.0);
            let last = f64::from(record.months);
            if reject && month > last {
                return Err(vm.throw_error(ErrorKind::Range, "the month does not exist"));
            }
            month.min(last) as u8
        }
    };
    let last = f64::from(record.days_in_month(month));
    if reject && day > last {
        return Err(vm.throw_error(ErrorKind::Range, "the date does not exist"));
    }
    Ok(calendar_math::to_iso(&record, month, day.min(last) as u8))
}

/// The month of resolved fields: `month`, or the month of `monthCode`, which must agree.
pub(crate) fn resolve_month(vm: &mut Vm, fields: &Fields) -> VmResult<f64> {
    match (fields.month, fields.month_code) {
        (None, None) => Err(vm.throw_error(ErrorKind::Type, "month or monthCode is required")),
        (Some(month), None) => Ok(month),
        (month, Some((number, leap))) => {
            if leap || number > 12 {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "monthCode is not a month of the iso8601 calendar",
                ));
            }
            if month.is_some_and(|month| month != f64::from(number)) {
                return Err(vm.throw_error(ErrorKind::Range, "month and monthCode disagree"));
            }
            Ok(f64::from(number))
        }
    }
}

/// RegulateISODate followed by the ISODateWithinLimits check.
pub(crate) fn regulate_date(
    vm: &mut Vm,
    year: f64,
    month: f64,
    day: f64,
    reject: bool,
) -> VmResult<IsoDate> {
    if reject && !iso::is_valid_date(year, month, day) {
        return Err(vm.throw_error(ErrorKind::Range, "the date does not exist"));
    }
    // Every year this far out is outside the limits; the bound keeps the arithmetic exact.
    if year.abs() > 1e9 {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    let date = iso::constrain_date(year as i64, month.min(13.0) as i64, day.min(32.0) as i64);
    if !date.within_limits() {
        return Err(vm.throw_error(ErrorKind::Range, "the date is out of range"));
    }
    Ok(date)
}

/// RegulateTime: a Time Record from the time fields, constrained or rejected when out of
/// range.
pub(crate) fn regulate_time(vm: &mut Vm, fields: &Fields, reject: bool) -> VmResult<Time> {
    let parts = [
        (fields.hour.unwrap_or(0.0), 23.0),
        (fields.minute.unwrap_or(0.0), 59.0),
        (fields.second.unwrap_or(0.0), 59.0),
        (fields.millisecond.unwrap_or(0.0), 999.0),
        (fields.microsecond.unwrap_or(0.0), 999.0),
        (fields.nanosecond.unwrap_or(0.0), 999.0),
    ];
    if reject && parts.iter().any(|&(value, max)| value < 0.0 || value > max) {
        return Err(vm.throw_error(ErrorKind::Range, "the time does not exist"));
    }
    let part = |index: usize| parts[index].0.clamp(0.0, parts[index].1);
    Ok(Time {
        hour: part(0) as u8,
        minute: part(1) as u8,
        second: part(2) as u8,
        millisecond: part(3) as u16,
        microsecond: part(4) as u16,
        nanosecond: part(5) as u16,
    })
}

/// FormatCalendarAnnotation.
pub(crate) fn annotation(calendar: Calendar, show: super::ShowCalendar) -> String {
    use super::ShowCalendar;
    match show {
        ShowCalendar::Never => String::new(),
        ShowCalendar::Auto if calendar == Calendar::Iso8601 => String::new(),
        ShowCalendar::Critical => format!("[!u-ca={}]", calendar.id()),
        _ => format!("[u-ca={}]", calendar.id()),
    }
}
