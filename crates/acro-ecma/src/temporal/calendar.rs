//! Calendars and calendar fields. Only the iso8601 calendar is supported: the other CLDR
//! calendars belong to ECMA-402, whose data acro-ecma does not bundle.

use super::iso::{self, IsoDate, Time};
use super::parse::{self, is_annotation_value};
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
}

impl Calendar {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Calendar::Iso8601 => "iso8601",
        }
    }

    /// The Number a Temporal object's calendar slot holds.
    pub(crate) fn slot(self) -> f64 {
        0.0
    }

    pub(crate) fn from_slot(_slot: f64) -> Calendar {
        Calendar::Iso8601
    }
}

/// CanonicalizeCalendar: the supported calendar named by `id`, ignoring ASCII case.
pub(crate) fn canonicalize(vm: &mut Vm, id: &str) -> VmResult<Calendar> {
    if id.eq_ignore_ascii_case("iso8601") {
        return Ok(Calendar::Iso8601);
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
    pub(crate) time_zone: Option<String>,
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

/// ToTemporalTimeZoneIdentifier for a value that is not a Temporal.ZonedDateTime: the
/// identifier of a time zone string. Without time zone data only UTC and UTC offsets exist.
pub(crate) fn to_time_zone_identifier(vm: &mut Vm, value: Value) -> VmResult<String> {
    if let Some(zoned) = super::zoned_date_time::read(vm, value)? {
        return Ok(zoned.zone.id());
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
    if let Some(offset) = parse::parse_minute_offset(&identifier) {
        return Ok(super::format_offset_minutes(offset));
    }
    if identifier.eq_ignore_ascii_case("UTC") || identifier.eq_ignore_ascii_case("Etc/UTC") {
        return Ok("UTC".to_owned());
    }
    let message = format!("{identifier:?} is not a supported time zone");
    Err(vm.throw_error(ErrorKind::Range, &message))
}

/// PrepareCalendarFields for the iso8601 calendar: the fields in `set` that `item` gives,
/// read and converted in alphabetical order. With `partial`, a TypeError when none is given.
pub(crate) fn prepare_fields(
    vm: &mut Vm,
    item: Value,
    set: FieldSet,
    partial: bool,
) -> VmResult<Fields> {
    let mut fields = Fields::default();
    let mut any = false;
    let time = set.has(FieldSet::TIME);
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
    read!(
        "timeZone",
        set.has(FieldSet::TIME_ZONE),
        time_zone,
        to_time_zone_identifier
    );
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
pub(crate) fn date_fields(date: IsoDate) -> Fields {
    Fields {
        year: Some(date.year as f64),
        month: Some(f64::from(date.month)),
        month_code: Some((date.month, false)),
        day: Some(f64::from(date.day)),
        ..Fields::default()
    }
}

/// CalendarMergeFields for the iso8601 calendar: `additional` over `fields`, where a month or
/// month code in `additional` replaces both of them.
pub(crate) fn merge_fields(fields: Fields, additional: Fields) -> Fields {
    let replaces_month = additional.month.is_some() || additional.month_code.is_some();
    Fields {
        day: additional.day.or(fields.day),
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
        year: additional.year.or(fields.year),
    }
}

/// CalendarDateFromFields for the iso8601 calendar: the date the fields name, regulated with
/// "reject" when `reject`, and within the Temporal limits.
pub(crate) fn date_from_fields(vm: &mut Vm, fields: &Fields, reject: bool) -> VmResult<IsoDate> {
    let Some(year) = fields.year else {
        return Err(vm.throw_error(ErrorKind::Type, "year is required"));
    };
    let Some(day) = fields.day else {
        return Err(vm.throw_error(ErrorKind::Type, "day is required"));
    };
    let month = resolve_month(vm, fields)?;
    regulate_date(vm, year, month, day, reject)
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
