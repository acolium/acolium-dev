//! The Atomics object. The engine runs one agent, so a read-modify-write is a read of the element
//! bytes followed by a write. `wait` throws unless the host lets the agent suspend (a browser main
//! thread may not); `waitAsync` waiters are woken by `notify` or by their timeouts.

use crate::builtins::arg;
use crate::heap::Kind;
use crate::promise::FULFILLED;
use crate::typed_array::{
    Element, Numeric, View, convert, decode, encode, read_bytes, write_bytes,
};
use crate::typed_array_builtins::to_index;
use crate::value::Value;
use crate::vm::{ErrorKind, Exn, Vm, VmResult};
use std::time::{Duration, Instant};

/// The view that an Atomics operation takes, with its length as ValidateIntegerTypedArray finds
/// it. `waitable` narrows the element types to the two that `wait` and `notify` accept.
fn integer_view(vm: &mut Vm, array: Value, waitable: bool, write: bool) -> VmResult<(View, usize)> {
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
    let length = attached_length(vm, &view)?;
    Ok((view, length))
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

/// ValidateAtomicAccess: the index converted to an integer, which must lie below the `length` that
/// the view had before the conversion.
fn access_index(vm: &mut Vm, length: usize, index: Value) -> VmResult<usize> {
    let index = to_index(vm, index, "Atomics index is out of range")?;
    if index < length {
        Ok(index)
    } else {
        Err(vm.throw_error(ErrorKind::Range, "Atomics index is out of range"))
    }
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
    let (view, length) = integer_view(vm, arg(args, 0), false, true)?;
    let index = access_index(vm, length, arg(args, 1))?;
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
    let (view, length) = integer_view(vm, arg(args, 0), false, false)?;
    let index = access_index(vm, length, arg(args, 1))?;
    revalidate(vm, &view, index)?;
    let raw = element_raw(vm, &view, index)?;
    decode(vm, view.element, raw)
}

/// Atomics.store: stores the converted value, and returns it as ToIntegerOrInfinity gives it rather
/// than as the element holds it.
pub(crate) fn store(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let (view, length) = integer_view(vm, arg(args, 0), false, true)?;
    let index = access_index(vm, length, arg(args, 1))?;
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
    let (view, length) = integer_view(vm, arg(args, 0), false, true)?;
    let index = access_index(vm, length, arg(args, 1))?;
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

/// A pending `Atomics.waitAsync` wait: the shared buffer and byte index it waits on, the promise
/// it settles, and when it times out (never, when `None`).
pub(crate) struct AsyncWaiter {
    pub(crate) buffer: Value,
    pub(crate) byte_index: usize,
    pub(crate) promise: Value,
    pub(crate) deadline: Option<Instant>,
}

impl AsyncWaiter {
    /// Visits the values the waiter keeps alive.
    pub(crate) fn visit_values(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
        visitor(&mut self.buffer);
        visitor(&mut self.promise);
    }
}

/// Atomics.wait.
pub(crate) fn wait(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    do_wait(vm, args, false)
}

/// Atomics.waitAsync.
pub(crate) fn wait_async(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    do_wait(vm, args, true)
}

/// DoWait. This agent is the only one, so no other agent can notify a synchronous waiter: when the
/// agent can suspend, such a wait sleeps until its timeout, the deadline or termination. An
/// asynchronous waiter is settled by `Atomics.notify` in this agent or by its timeout.
fn do_wait(vm: &mut Vm, args: &[Value], asynchronous: bool) -> VmResult<Value> {
    let (view, length) = integer_view(vm, arg(args, 0), true, false)?;
    if !is_shared(vm, &view)? {
        return Err(vm.throw_error(ErrorKind::Type, "Atomics.wait requires a shared buffer"));
    }
    let index = access_index(vm, length, arg(args, 1))?;
    let expected = convert(vm, view.element, arg(args, 2))?;
    let timeout = vm.coerce_number(arg(args, 3))?;
    let timeout = if timeout.is_nan() {
        f64::INFINITY
    } else {
        timeout.max(0.0)
    };
    if !asynchronous && !vm.agent_can_suspend {
        return Err(vm.throw_error(ErrorKind::Type, "Atomics.wait cannot block on this thread"));
    }
    let size = view.element.size();
    let current = bits_of(element_raw(vm, &view, index)?, size);
    let equal = current == bits_of(encode(view.element, &expected), size);
    let deadline = (timeout.is_finite())
        .then(|| Instant::now().checked_add(Duration::from_secs_f64(timeout / 1000.0)))
        .flatten();
    if !asynchronous {
        if !equal {
            return vm.intern_value("not-equal");
        }
        return sleep_until(vm, deadline);
    }
    let immediate = if !equal {
        Some("not-equal")
    } else if timeout == 0.0 {
        Some("timed-out")
    } else {
        None
    };
    let (is_async, value) = match immediate {
        Some(outcome) => (false, vm.intern_value(outcome)?),
        None => {
            let promise = Value::object(vm.new_promise(vm.realm.promise_proto)?);
            vm.async_waiters.push(AsyncWaiter {
                buffer: Value::object(view.buffer),
                byte_index: element_start(&view, index),
                promise,
                deadline,
            });
            (true, promise)
        }
    };
    vm.native_roots.push(value);
    let result = wait_result(vm, is_async, value);
    vm.native_roots.pop();
    result
}

/// The `{ async, value }` object that `Atomics.waitAsync` returns.
fn wait_result(vm: &mut Vm, is_async: bool, value: Value) -> VmResult<Value> {
    let object = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let async_name = vm.heap.intern_str("async")?;
    let value_name = vm.heap.intern_str("value")?;
    vm.heap
        .add_property(object, async_name, Value::bool(is_async))?;
    vm.heap.add_property(object, value_name, value)?;
    Ok(Value::object(object))
}

/// Suspends this agent until `deadline` (forever when `None`), then reports a timeout. Termination
/// and the evaluation deadline end the wait early.
fn sleep_until(vm: &mut Vm, deadline: Option<Instant>) -> VmResult<Value> {
    let cancellation = vm.cancellation();
    loop {
        if let Some(reason) = cancellation.check() {
            return Err(Exn::Interrupted(reason));
        }
        let slice = Duration::from_millis(10);
        let pause = match deadline {
            Some(deadline) => {
                let now = Instant::now();
                if now >= deadline {
                    return vm.intern_value("timed-out");
                }
                (deadline - now).min(slice)
            }
            None => slice,
        };
        std::thread::sleep(pause);
    }
}

/// Atomics.notify: wakes up to `count` asynchronous waiters on the element, in the order they
/// began waiting, and returns how many were woken. A non-shared buffer has no waiters.
pub(crate) fn notify(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let (view, length) = integer_view(vm, arg(args, 0), true, false)?;
    let index = access_index(vm, length, arg(args, 1))?;
    let count = arg(args, 2);
    let count = if count.is_undefined() {
        f64::INFINITY
    } else {
        integer_of(vm.coerce_number(count)?).max(0.0)
    };
    if !is_shared(vm, &view)? {
        return Ok(Value::number(0.0));
    }
    let buffer = Value::object(view.buffer);
    let byte_index = element_start(&view, index);
    let mut woken = 0usize;
    let mut position = 0;
    while position < vm.async_waiters.len() && (woken as f64) < count {
        let waiter = &vm.async_waiters[position];
        if waiter.buffer == buffer && waiter.byte_index == byte_index {
            let waiter = vm.async_waiters.remove(position);
            settle_waiter(vm, waiter.promise, "ok")?;
            woken += 1;
        } else {
            position += 1;
        }
    }
    Ok(Value::number(woken as f64))
}

/// Fulfills the promise of a removed waiter with `outcome`.
fn settle_waiter(vm: &mut Vm, promise: Value, outcome: &'static str) -> VmResult<()> {
    let promise = promise.as_object().ok_or(Exn::Internal("waiter promise"))?;
    vm.native_roots.push(Value::object(promise));
    let result = vm
        .intern_value(outcome)
        .and_then(|value| vm.settle_promise(promise, FULFILLED, value));
    vm.native_roots.pop();
    result
}

impl Vm {
    /// Settles every asynchronous waiter whose timeout has passed with "timed-out", in the order
    /// the waiters began waiting.
    pub(crate) fn expire_async_waiters(&mut self) -> VmResult<()> {
        let now = Instant::now();
        let mut position = 0;
        while position < self.async_waiters.len() {
            if self.async_waiters[position]
                .deadline
                .is_some_and(|deadline| deadline <= now)
            {
                let waiter = self.async_waiters.remove(position);
                settle_waiter(self, waiter.promise, "timed-out")?;
            } else {
                position += 1;
            }
        }
        Ok(())
    }

    /// The earliest timeout of a pending asynchronous waiter.
    pub(crate) fn next_async_waiter_deadline(&self) -> Option<Instant> {
        self.async_waiters
            .iter()
            .filter_map(|waiter| waiter.deadline)
            .min()
    }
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
