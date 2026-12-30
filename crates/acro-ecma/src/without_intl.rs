//! Takes the place of `intl` in a build without that feature. No realm has Intl there
//! ([`crate::vm::Realm::has_intl`]), so nothing here runs.

use crate::string::JsStr;
use crate::unicode_case::SpecialCasing;
use crate::value::Value;
use crate::vm::{Exn, Failure, Realm, Vm, VmResult};

pub(crate) const BASE: u16 = 0x5000;
pub(crate) const PROTO_COUNT: usize = 0;

/// What a date shows without options.
#[derive(Clone, Copy)]
pub(crate) enum Defaults {
    All,
    OnlyDate,
    OnlyTime,
}

impl Realm {
    pub(crate) const fn has_intl(&self) -> bool {
        false
    }
}

fn missing<T>() -> VmResult<T> {
    Err(Exn(&Failure::Internal("built without Intl")))
}

pub(crate) fn is_constructible_id(_: u16) -> bool {
    false
}

pub(crate) fn dispatch(_: &mut Vm, _: u16, _: Value, _: &[Value], _: bool) -> VmResult<Value> {
    missing()
}

pub(crate) fn format_date(_: &mut Vm, _: f64, _: &[Value], _: Defaults) -> VmResult<Value> {
    missing()
}

pub(crate) fn format_number(_: &mut Vm, _: Value, _: &[Value]) -> VmResult<Value> {
    missing()
}

pub(crate) fn locale_compare(
    _: &mut Vm,
    _: &JsStr,
    _: &JsStr,
    _: Value,
    _: Value,
) -> VmResult<Value> {
    missing()
}

pub(crate) fn special_casing(_: &mut Vm, _: Value) -> VmResult<Option<SpecialCasing>> {
    missing()
}

#[cfg(feature = "temporal")]
pub(crate) fn format_temporal(_: &mut Vm, _: Value, _: &[Value]) -> VmResult<Value> {
    missing()
}

#[cfg(feature = "temporal")]
pub(crate) fn format_duration(_: &mut Vm, _: Value, _: &[Value]) -> VmResult<Value> {
    missing()
}
