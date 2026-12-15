//! The Atomics object. The engine runs one thread, so a read-modify-write is a read of the element
//! bytes followed by a write. `wait` throws: the thread is a browser main thread, which may not
//! block, and no other agent exists that could wake a waiter.

use crate::builtins::arg;
use crate::heap::Kind;
use crate::typed_array::{
    Element, Numeric, View, convert, decode, encode, read_bytes, write_bytes,
};
use crate::typed_array_builtins::to_index;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// The view that an Atomics operation takes. `waitable` narrows the element types to the two that
/// `wait` and `notify` accept.
fn integer_view(vm: &mut Vm, array: Value, waitable: bool, write: bool) -> VmResult<View> {
    let view = vm.typed_array_view(array, "Atomics")?;
    if write {
        crate::typed_array_methods::reject_immutable(vm, &view, "Atomics")?;
    }
    let integer = !matches!(
        view.element,
        Element::Float16 | Element::Float32 | Element::Float64 | Element::Uint8Clamped
    );
    let waitable_element = matches!(view.element, Element::Int32 | Element::BigInt64);
    if !integer || (waitable && !waitable_element) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Atomics operation on an unsupported array type",
        ));
    }
    attached_length(vm, &view)?;
    Ok(view)
}

/// The current length of the view, or a TypeError when its buffer is detached.
fn attached_length(vm: &mut Vm, view: &View) -> VmResult<usize> {
    match view.length(vm)? {
        Some(length) => Ok(length),
        None => Err(vm.throw_error(ErrorKind::Type, "Atomics called on a detached buffer")),
    }
}

/// RevalidateAtomicAccess: the buffer must still be attached and the index still inside the view.
fn revalidate(vm: &mut Vm, view: &View, index: usize) -> VmResult<()> {
    if index < attached_length(vm, view)? {
        Ok(())
    } else {
        Err(vm.throw_error(ErrorKind::Range, "Atomics index is out of range"))
    }
}

/// ValidateAtomicAccess: the index converted to an integer, which must lie inside the view.
fn access_index(vm: &mut Vm, view: &View, index: Value) -> VmResult<usize> {
    let index = to_index(vm, index, "Atomics index is out of range")?;
    revalidate(vm, view, index)?;
    Ok(index)
}

/// Whether the buffer under the view is a SharedArrayBuffer.
fn is_shared(vm: &Vm, view: &View) -> VmResult<bool> {
    Ok(matches!(
        vm.heap.object(view.buffer)?.kind,
        Kind::ArrayBuffer { shared: true, .. }
    ))
}

/// The byte offset of the element at `index` in its buffer.
fn element_start(view: &View, index: usize) -> usize {
    view.offset + index * view.element.size()
}

/// The bytes of the element at `index`, as its element type lays them out.
fn element_raw(vm: &Vm, view: &View, index: usize) -> VmResult<[u8; 8]> {
    read_bytes(
        vm,
        view.buffer,
        element_start(view, index),
        view.element.size(),
    )
}

/// Stores an already converted value at `index`, wrapped to the element's width.
fn write_element(vm: &mut Vm, view: &View, index: usize, value: &Numeric) -> VmResult<()> {
    let size = view.element.size();
    write_bytes(
        vm,
        view.buffer,
        element_start(view, index),
        size,
        encode(view.element, value),
    )
}

/// The low `size` bytes of `raw` as an integer, which is how an element's bytes compare and combine.
fn bits_of(raw: [u8; 8], size: usize) -> u64 {
    let bits = u64::from_le_bytes(raw);
    if size == 8 {
        bits
    } else {
        bits & ((1u64 << (8 * size)) - 1)
    }
}

/// ToIntegerOrInfinity of a number, with NaN and negative zero both as +0.
fn integer_of(number: f64) -> f64 {
    if number.is_nan() {
        return 0.0;
    }
    let integer = number.trunc();
    if integer == 0.0 { 0.0 } else { integer }
}

#[derive(Clone, Copy)]
pub(crate) enum Operation {
    Add,
    Sub,
    And,
    Or,
    Xor,
    Exchange,
}

/// The element bits after a read-modify-write. Only the low bytes of the result are written, so
/// the carries above the element width are discarded.
fn combine(operation: Operation, old: u64, operand: u64) -> u64 {
    match operation {
        Operation::Add => old.wrapping_add(operand),
        Operation::Sub => old.wrapping_sub(operand),
        Operation::And => old & operand,
        Operation::Or => old | operand,
        Operation::Xor => old ^ operand,
        Operation::Exchange => operand,
    }
}

/// Atomics.add, and, exchange, or, sub and xor: stores the operation of the element and the value,
/// and returns the element's old value.
pub(crate) fn read_modify_write(
    vm: &mut Vm,
    args: &[Value],
    operation: Operation,
) -> VmResult<Value> {
    let view = integer_view(vm, arg(args, 0), false, true)?;
    let index = access_index(vm, &view, arg(args, 1))?;
    let operand = convert(vm, view.element, arg(args, 2))?;
    revalidate(vm, &view, index)?;
    let size = view.element.size();
    let old_raw = element_raw(vm, &view, index)?;
    let operand_bits = bits_of(encode(view.element, &operand), size);
    let new_bits = combine(operation, bits_of(old_raw, size), operand_bits);
    write_bytes(
        vm,
        view.buffer,
        element_start(&view, index),
        size,
        new_bits.to_le_bytes(),
    )?;
    decode(vm, view.element, old_raw)
}

/// Atomics.load: the element's value.
pub(crate) fn load(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let view = integer_view(vm, arg(args, 0), false, false)?;
    let index = access_index(vm, &view, arg(args, 1))?;
    let raw = element_raw(vm, &view, index)?;
    decode(vm, view.element, raw)
}

/// Atomics.store: stores the converted value, and returns it as ToIntegerOrInfinity gives it rather
/// than as the element holds it.
pub(crate) fn store(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let view = integer_view(vm, arg(args, 0), false, true)?;
    let index = access_index(vm, &view, arg(args, 1))?;
    let operand = convert(vm, view.element, arg(args, 2))?;
    revalidate(vm, &view, index)?;
    let returned = match &operand {
        Numeric::Number(number) => Value::number(integer_of(*number)),
        Numeric::Big(digits) => vm.bigint_value(digits)?,
    };
    write_element(vm, &view, index, &operand)?;
    Ok(returned)
}

/// Atomics.compareExchange: stores the replacement when the element's bytes equal the bytes of the
/// expected value, and returns the element's old value.
pub(crate) fn compare_exchange(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let view = integer_view(vm, arg(args, 0), false, true)?;
    let index = access_index(vm, &view, arg(args, 1))?;
    let expected = convert(vm, view.element, arg(args, 2))?;
    let replacement = convert(vm, view.element, arg(args, 3))?;
    revalidate(vm, &view, index)?;
    let size = view.element.size();
    let old_raw = element_raw(vm, &view, index)?;
    if bits_of(old_raw, size) == bits_of(encode(view.element, &expected), size) {
        write_element(vm, &view, index, &replacement)?;
    }
    decode(vm, view.element, old_raw)
}

/// Atomics.isLockFree: whether an operation on an element of `size` bytes is lock-free.
pub(crate) fn is_lock_free(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let size = integer_of(vm.coerce_number(arg(args, 0))?);
    Ok(Value::bool([1.0, 2.0, 4.0, 8.0].contains(&size)))
}

/// Atomics.wait. It validates and converts its arguments, as DoWait does, and then throws, because
/// AgentCanSuspend is false on this thread. Only an agent that can suspend can return from a wait.
pub(crate) fn wait(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let view = integer_view(vm, arg(args, 0), true, false)?;
    if !is_shared(vm, &view)? {
        return Err(vm.throw_error(ErrorKind::Type, "Atomics.wait requires a shared buffer"));
    }
    access_index(vm, &view, arg(args, 1))?;
    convert(vm, view.element, arg(args, 2))?;
    vm.coerce_number(arg(args, 3))?;
    Err(vm.throw_error(ErrorKind::Type, "Atomics.wait cannot block on this thread"))
}

/// Atomics.notify: with one thread no agent waits on the element, so no waiter is woken and the
/// count is zero.
pub(crate) fn notify(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let view = integer_view(vm, arg(args, 0), true, false)?;
    access_index(vm, &view, arg(args, 1))?;
    let count = arg(args, 2);
    if !count.is_undefined() {
        vm.coerce_number(count)?;
    }
    Ok(Value::number(0.0))
}

/// Atomics.pause: an optional integral count of spin iterations, and no result.
pub(crate) fn pause(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let count = arg(args, 0);
    if count.is_undefined() {
        return Ok(Value::UNDEFINED);
    }
    match count.as_number() {
        Some(number) if number.is_finite() && number.fract() == 0.0 => Ok(Value::UNDEFINED),
        _ => Err(vm.throw_error(ErrorKind::Type, "Atomics.pause requires an integer")),
    }
}
