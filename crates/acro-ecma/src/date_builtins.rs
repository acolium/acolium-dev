//! Date objects and their built-in methods, over the calendar arithmetic in `date.rs`.

use crate::builtins::{arg, array_receiver};
use crate::date::{self, Fields};
use crate::heap::{ATTR_WRITABLE, Kind, names};
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Vm, VmResult};

/// The calendar field a getter reads.
#[derive(Clone, Copy)]
pub enum Field {
    /// The timezone offset, which is always zero because local time is UTC.
    Offset,
    Year,
    Month,
    Date,
    Weekday,
    Hours,
    Minutes,
    Seconds,
    Milliseconds,
    /// The Annex B `getYear`: the year minus 1900.
    LegacyYear,
}

/// The string form a conversion method writes.
#[derive(Clone, Copy)]
pub enum Format {
    Full,
    DateOnly,
    TimeOnly,
    Utc,
    Iso,
}

pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_millis() as f64)
}

/// The time value of a Date object, or a TypeError for any other receiver.
pub(crate) fn this_time(vm: &mut Vm, this: Value) -> VmResult<f64> {
    let is_date = match this.as_object() {
        Some(object) => vm.heap.object(object)?.kind == Kind::Date,
        None => false,
    };
    if !is_date {
        return Err(vm.throw_error(ErrorKind::Type, "this is not a Date object."));
    }
    Ok(vm
        .get_named_uncached(this, names::DATE_VALUE)?
        .as_number()
        .unwrap_or(f64::NAN))
}

/// The `toLocale` methods: with Intl a date in the asked language, and otherwise `format`.
pub(crate) fn to_locale_string(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    format: Format,
    defaults: crate::intl::Defaults,
) -> VmResult<Value> {
    if !vm.realm.intl_defined {
        return to_string(vm, this, format);
    }
    let time = this_time(vm, this)?;
    crate::intl::format_date(vm, time, args, defaults)
}

fn store_time(vm: &mut Vm, this: Value, time: f64) -> VmResult<Value> {
    vm.set_named_with(this, names::DATE_VALUE, Value::number(time), None)?;
    Ok(Value::number(time))
}

/// A new Date object with the given time value.
pub fn create(vm: &mut Vm, proto: ObjRef, time: f64) -> VmResult<Value> {
    let object = vm.heap.alloc_object(Value::object(proto), Kind::Date)?;
    vm.heap.add_property_with(
        object,
        names::DATE_VALUE,
        Value::number(time),
        ATTR_WRITABLE,
    )?;
    Ok(Value::object(object))
}

/// The time value a Date constructor call computes from its arguments.
fn time_from_arguments(vm: &mut Vm, args: &[Value]) -> VmResult<f64> {
    if args.is_empty() {
        return Ok(now());
    }
    if args.len() == 1 {
        let value = args[0];
        if let Some(object) = value.as_object() {
            if vm.heap.object(object)?.kind == Kind::Date {
                return this_time(vm, value);
            }
        }
        let primitive = vm.convert_to_primitive(value, "default")?;
        if primitive.as_string().is_some() {
            let text = vm.coerce_js_string(primitive)?;
            return Ok(date::parse(&text.to_rust_string()));
        }
        let number = vm.coerce_number(primitive)?;
        return Ok(date::time_clip(number));
    }
    components_time(vm, args)
}

/// MakeDate and TimeClip over the components of `Date.UTC` or a constructor call.
fn components_time(vm: &mut Vm, args: &[Value]) -> VmResult<f64> {
    let mut parts = [f64::NAN, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    for (index, slot) in parts.iter_mut().enumerate() {
        if index < args.len() {
            *slot = vm.coerce_number(args[index])?;
        }
    }
    let mut year = parts[0];
    if year.is_finite() {
        let whole = year.trunc();
        if (0.0..=99.0).contains(&whole) {
            year = 1900.0 + whole;
        }
    }
    let day = date::make_day(year, parts[1], parts[2]);
    let time = date::make_time(parts[3], parts[4], parts[5], parts[6]);
    Ok(date::time_clip(date::make_date(day, time)))
}

/// The Date constructor. A call without `new` returns the current time as a string.
pub fn construct(vm: &mut Vm, args: &[Value], proto: ObjRef) -> VmResult<Value> {
    let time = time_from_arguments(vm, args)?;
    create(vm, proto, time)
}

pub fn call_as_function(vm: &mut Vm) -> VmResult<Value> {
    let text = date::to_date_string(date::time_clip(now()));
    vm.alloc_string_value(JsStr::from_str_lossless(&text))
}

pub fn utc(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    Ok(Value::number(components_time(vm, args)?))
}

pub fn parse_value(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let text = vm.coerce_js_string(arg(args, 0))?;
    Ok(Value::number(date::parse(&text.to_rust_string())))
}

/// A getter such as getFullYear or getUTCHours.
pub fn get(vm: &mut Vm, this: Value, field: Field) -> VmResult<Value> {
    let time = this_time(vm, this)?;
    if time.is_nan() {
        return Ok(Value::number(f64::NAN));
    }
    let fields = date::fields(time);
    Ok(Value::number(match field {
        Field::Offset => 0.0,
        Field::Year => fields.year,
        Field::Month => fields.month,
        Field::Date => fields.date,
        Field::Weekday => fields.weekday,
        Field::Hours => fields.hours,
        Field::Minutes => fields.minutes,
        Field::Seconds => fields.seconds,
        Field::Milliseconds => fields.milliseconds,
        Field::LegacyYear => fields.year - 1900.0,
    }))
}

/// The time value of a Date, as valueOf returns it.
pub fn get_time(vm: &mut Vm, this: Value) -> VmResult<Value> {
    Ok(Value::number(this_time(vm, this)?))
}

/// Which calendar components a setter replaces: the first index and how many arguments it takes.
#[derive(Clone, Copy)]
pub struct Setter {
    pub first: usize,
    pub count: usize,
}

pub const SET_FULL_YEAR: Setter = Setter { first: 0, count: 3 };
pub const SET_MONTH: Setter = Setter { first: 1, count: 2 };
pub const SET_DATE: Setter = Setter { first: 2, count: 1 };
pub const SET_HOURS: Setter = Setter { first: 3, count: 4 };
pub const SET_MINUTES: Setter = Setter { first: 4, count: 3 };
pub const SET_SECONDS: Setter = Setter { first: 5, count: 2 };
pub const SET_MILLISECONDS: Setter = Setter { first: 6, count: 1 };

/// A setter such as setMonth. A date with no time value starts from +0, but only setFullYear
/// accepts that; every other setter stores NaN.
pub fn set(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    setter: Setter,
    full_year: bool,
) -> VmResult<Value> {
    let time = this_time(vm, this)?;
    let base = if time.is_nan() {
        if full_year { 0.0 } else { f64::NAN }
    } else {
        time
    };
    let mut values = Vec::with_capacity(setter.count);
    for index in 0..setter.count.min(args.len().max(1)) {
        values.push(vm.coerce_number(arg(args, index))?);
    }
    if base.is_nan() {
        // The time value stays as it is: the argument conversions may have changed it.
        return Ok(Value::number(f64::NAN));
    }
    let fields: Fields = date::fields(base);
    let mut parts = [
        fields.year,
        fields.month,
        fields.date,
        fields.hours,
        fields.minutes,
        fields.seconds,
        fields.milliseconds,
    ];
    for (offset, value) in values.iter().enumerate() {
        parts[setter.first + offset] = *value;
    }
    let day = date::make_day(parts[0], parts[1], parts[2]);
    let time_of_day = date::make_time(parts[3], parts[4], parts[5], parts[6]);
    store_time(vm, this, date::time_clip(date::make_date(day, time_of_day)))
}

/// The Annex B `setYear`: a year from 0 to 99 means 1900 plus it (B.2.3.2).
pub fn set_year(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let time = this_time(vm, this)?;
    let year = vm.coerce_number(arg(args, 0))?;
    if year.is_nan() {
        return store_time(vm, this, f64::NAN);
    }
    // MakeFullYear.
    let truncated = year.trunc();
    let full_year = if (0.0..=99.0).contains(&truncated) {
        1900.0 + truncated
    } else {
        year
    };
    let fields: Fields = date::fields(if time.is_nan() { 0.0 } else { time });
    let day = date::make_day(full_year, fields.month, fields.date);
    let time_of_day = date::make_time(
        fields.hours,
        fields.minutes,
        fields.seconds,
        fields.milliseconds,
    );
    store_time(vm, this, date::time_clip(date::make_date(day, time_of_day)))
}

/// setTime.
pub fn set_time(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    this_time(vm, this)?;
    let time = vm.coerce_number(arg(args, 0))?;
    store_time(vm, this, date::time_clip(time))
}

/// The string conversions of Date.prototype.
pub fn to_string(vm: &mut Vm, this: Value, format: Format) -> VmResult<Value> {
    let time = this_time(vm, this)?;
    let text = if time.is_nan() {
        match format {
            Format::Iso => {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid time value"));
            }
            _ => "Invalid Date".to_string(),
        }
    } else {
        match format {
            Format::Full => date::to_date_string(time),
            Format::DateOnly => date::date_part(time),
            Format::TimeOnly => date::time_part(time),
            Format::Utc => date::utc_string(time),
            Format::Iso => date::iso_string(time),
        }
    };
    vm.alloc_string_value(JsStr::from_str_lossless(&text))
}

/// Date.prototype.toJSON.
pub fn to_json(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let object = array_receiver(vm, this)?;
    let primitive = vm.convert_to_primitive(object, "number")?;
    if let Some(number) = primitive.as_number() {
        if !number.is_finite() {
            return Ok(Value::NULL);
        }
    }
    let to_iso_name = vm.heap.intern_str("toISOString")?;
    let to_iso = vm.get_named_uncached(object, to_iso_name)?;
    if !vm.is_callable(to_iso) {
        return Err(vm.throw_error(ErrorKind::Type, "toISOString is not a function"));
    }
    vm.call_value(to_iso, object, &[])
}

/// Date.prototype[Symbol.toPrimitive]: the string hint and the default hint order the string
/// methods first; the number hint orders valueOf first.
pub fn to_primitive(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Date.prototype[Symbol.toPrimitive] called on non-object",
        ));
    }
    let hint = arg(args, 0);
    let hint_text = match hint.as_string() {
        Some(_) => vm.coerce_js_string(hint)?.to_rust_string(),
        None => String::new(),
    };
    let string_first = match hint_text.as_str() {
        "string" | "default" => true,
        "number" => false,
        _ => return Err(vm.throw_error(ErrorKind::Type, "Invalid hint")),
    };
    vm.ordinary_to_primitive(this, string_first)
}
