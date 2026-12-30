//! Takes the place of `temporal` in a build without that feature. No realm has Temporal there, so
//! none of its functions exist.

use crate::value::Value;
use crate::vm::{Exn, Failure, Vm, VmResult};

pub(crate) const CLASS_COUNT: usize = 0;

pub(crate) fn is_constructible_id(_: u16) -> bool {
    false
}

pub(crate) fn dispatch(_: &mut Vm, _: u16, _: Value, _: &[Value], _: bool) -> VmResult<Value> {
    Err(Exn(&Failure::Internal("unknown native function")))
}
