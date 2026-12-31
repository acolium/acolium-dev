//! `caller` and `arguments` of a running non-strict function, as every browser provides them.
//!
//! ECMA-262 makes both properties of `Function.prototype` accessors whose functions are
//! %ThrowTypeError%, and leaves what a non-strict function answers to the implementation (17.1
//! Forbidden Extensions). A property read that reaches that accessor on such a function is
//! answered here from the frame stack, so the accessors themselves stay as specified and calls
//! pay nothing for the feature.

use crate::builtins::{Native, is_native_value, is_sloppy_function};
use crate::bytecode::{Code, Instr};
use crate::heap::{Atom, Kind};
use crate::value::Value;
use crate::vm::{Frame, Vm, VmResult};

/// The value of `receiver[key]` when `getter`, the accessor that the read found, is
/// %ThrowTypeError% and `receiver` is a plain non-strict function. `None` leaves the read to the
/// getter.
#[cold]
pub(crate) fn read(
    vm: &mut Vm,
    receiver: Value,
    getter: Value,
    key: Atom,
) -> VmResult<Option<Value>> {
    if !is_native_value(vm, getter, Native::ThrowTypeError) || !is_sloppy_function(vm, receiver) {
        return Ok(None);
    }
    // The accessor under another name is no more than %ThrowTypeError%.
    let is_caller = match vm.atom_text(key).as_str() {
        "caller" => true,
        "arguments" => false,
        _ => return Ok(None),
    };
    let Some(active) = vm.frames.iter().rposition(|frame| frame.callee == receiver) else {
        // The function is not running.
        return Ok(Some(Value::NULL));
    };
    let value = if is_caller {
        caller(vm, active)
    } else {
        arguments(vm, active)?
    };
    Ok(Some(value.unwrap_or(Value::NULL)))
}

fn code_of<'vm>(vm: &'vm Vm, frame: &Frame) -> Option<&'vm Code> {
    vm.codes.get(frame.code as usize).map(|code| &**code)
}

/// The function that called the frame at `active`, looking through direct evals. There is none
/// when a built-in or global code made the call. A caller that is strict, a generator, async, or
/// of another realm is not revealed.
fn caller(vm: &Vm, active: usize) -> Option<Value> {
    let mut at = active;
    // A frame entered from native code was called by a built-in.
    if vm.frames.get(at)?.entry {
        return None;
    }
    at = at.checked_sub(1)?;
    while vm.frames.get(at)?.callee.is_undefined() {
        // Script and eval code has no function. A direct eval runs right above the frame whose
        // instruction called it; anything else is global code.
        at = at.checked_sub(1)?;
        let below = vm.frames.get(at)?;
        let instruction = (below.pc as usize).checked_sub(1)?;
        let called = code_of(vm, below)?.instrs.get(instruction)?;
        if !matches!(called, Instr::CallEval { .. } | Instr::CallEvalArray { .. }) {
            return None;
        }
    }
    let frame = vm.frames.get(at)?;
    let code = code_of(vm, frame)?;
    let revealed = !code.is_strict
        && !code.is_generator
        && !code.is_async
        && code.realm == code_of(vm, vm.frames.get(active)?)?.realm;
    revealed.then_some(frame.callee)
}

/// The arguments object of the frame at `active`. Only a function that names `arguments`, or
/// that reads `arguments` through its own name, has one: a copy for every call would cost calls
/// that never need it.
fn arguments(vm: &Vm, active: usize) -> VmResult<Option<Value>> {
    let Some(frame) = vm.frames.get(active) else {
        return Ok(None);
    };
    let value = code_of(vm, frame)
        .and_then(|code| code.arguments_reg)
        .and_then(|reg| vm.stack.get(frame.base as usize + usize::from(reg)))
        .copied();
    let Some(object) = value.and_then(Value::as_object) else {
        return Ok(None);
    };
    // The register is the binding's, which the function may have assigned.
    let is_arguments = matches!(vm.heap.object(object)?.kind, Kind::Arguments { .. });
    Ok(value.filter(|_| is_arguments))
}
