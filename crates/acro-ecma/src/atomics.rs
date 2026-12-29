//! The Atomics object. On a SharedArrayBuffer, whose bytes other agents may hold, a
//! read-modify-write happens in one critical section of the buffer's shared block, and waiters
//! wait in the block's WaiterList, where `notify` of any agent finds them. `wait` throws unless the
//! host lets the agent suspend (a browser main thread may not); `waitAsync` waiters are woken by
//! `notify` or by their timeouts.

use crate::builtins::arg;
use crate::heap::Kind;
use crate::promise::FULFILLED;
use crate::shared_memory::SharedBlock;
use crate::typed_array::{
    Element, Numeric, View, convert, decode, encode, read_bytes, write_bytes,
};
use crate::typed_array_builtins::to_index;
use crate::value::Value;
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};
use std::sync::Arc;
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

/// Replaces the bytes of the element at `index` with what `update` makes of them, unless it gives
/// `None`, and returns the old bytes. On a shared buffer no other agent's access comes between.
fn update_element(
    vm: &mut Vm,
    view: &View,
    index: usize,
    update: impl FnOnce([u8; 8]) -> Option<[u8; 8]>,
) -> VmResult<[u8; 8]> {
    let start = element_start(view, index);
    let size = view.element.size();
    if let Some(block) = vm.shared_block(view.buffer)? {
        return Ok(block.update(start, size, update));
    }
    let old = read_bytes(vm, view.buffer, start, size)?;
    if let Some(new) = update(old) {
        write_bytes(vm, view.buffer, start, size, new)?;
    }
    Ok(old)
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
    let operand_bits = bits_of(encode(view.element, &operand), size);
    let old_raw = update_element(vm, &view, index, |old| {
        Some(combine(operation, bits_of(old, size), operand_bits).to_le_bytes())
    })?;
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
    let expected_bits = bits_of(encode(view.element, &expected), size);
    let replacement = encode(view.element, &replacement);
    let old_raw = update_element(vm, &view, index, |old| {
        (bits_of(old, size) == expected_bits).then_some(replacement)
    })?;
    decode(vm, view.element, old_raw)
}

/// Atomics.isLockFree: whether an operation on an element of `size` bytes is lock-free.
pub(crate) fn is_lock_free(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let size = integer_of(vm.coerce_number(arg(args, 0))?);
    Ok(Value::bool([1.0, 2.0, 4.0, 8.0].contains(&size)))
}

/// A pending `Atomics.waitAsync` wait: the block it waits in under `token`, the promise it
/// settles, and when it times out (never, when `None`).
pub(crate) struct AsyncWaiter {
    pub(crate) block: Arc<SharedBlock>,
    pub(crate) token: u64,
    pub(crate) promise: Value,
    pub(crate) deadline: Option<Instant>,
}

/// A runtime that ends withdraws its pending `Atomics.waitAsync` waiters, so a block that
/// other agents keep alive does not hand their notifications to a waiter no one settles.
impl Drop for Vm {
    fn drop(&mut self) {
        for waiter in &self.async_waiters {
            waiter.block.remove_waiter(&self.agent_signal, waiter.token);
        }
    }
}

impl AsyncWaiter {
    /// Visits the values the waiter keeps alive.
    pub(crate) fn visit_values(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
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

/// DoWait. A synchronous waiter sleeps until another agent notifies it, its timeout passes, or
/// the evaluation is interrupted. An asynchronous waiter's promise is settled by `notify` in this
/// agent at once, and in another agent when this agent next settles its waiters.
fn do_wait(vm: &mut Vm, args: &[Value], asynchronous: bool) -> VmResult<Value> {
    let (view, length) = integer_view(vm, arg(args, 0), true, false)?;
    let Some(block) = vm.shared_block_arc(view.buffer)? else {
        return Err(vm.throw_error(ErrorKind::Type, "Atomics.wait requires a shared buffer"));
    };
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
    let byte_index = element_start(&view, index);
    let expected = encode(view.element, &expected);
    // A timeout too distant for `Instant` to represent waits without a deadline.
    let deadline = Duration::try_from_secs_f64(timeout / 1000.0)
        .ok()
        .and_then(|timeout| Instant::now().checked_add(timeout));
    // waitAsync with a zero timeout only compares; it never waits.
    let enlists = !asynchronous || timeout != 0.0;
    let token = vm.next_waiter_token;
    vm.next_waiter_token += 1;
    let signal = Arc::clone(&vm.agent_signal);
    let equal = block.compare_and_enlist(
        byte_index,
        size,
        &expected,
        enlists.then_some((&signal, token)),
    );
    if !asynchronous {
        if !equal {
            return vm.intern_value("not-equal");
        }
        return sleep_until(vm, &block, token, deadline);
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
            let promise = match vm.new_promise(vm.realm.promise_proto) {
                Ok(promise) => Value::object(promise),
                Err(error) => {
                    block.remove_waiter(&signal, token);
                    return Err(error);
                }
            };
            vm.async_waiters.push(AsyncWaiter {
                block,
                token,
                promise,
                deadline,
            });
            (true, promise)
        }
    };
    vm.native_roots.push(value);
    let result = wait_result(vm, is_async, value);
    vm.native_roots.pop();
    if result.is_err() && is_async {
        // Nothing can observe the promise, so withdraw the waiter it stands for.
        if let Some(waiter) = vm.async_waiters.pop() {
            if !waiter.block.remove_waiter(&signal, waiter.token) {
                signal.take(waiter.token);
            }
        }
    }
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

/// Suspends this agent until another agent notifies waiter `token`, or `deadline` passes (never,
/// when `None`). Termination and the evaluation deadline end the wait early.
fn sleep_until(
    vm: &mut Vm,
    block: &SharedBlock,
    token: u64,
    deadline: Option<Instant>,
) -> VmResult<Value> {
    let cancellation = vm.cancellation();
    let signal = Arc::clone(&vm.agent_signal);
    loop {
        if let Some(reason) = cancellation.check() {
            if !block.remove_waiter(&signal, token) {
                signal.take(token);
            }
            return Err(Exn::interrupted(reason));
        }
        // Wake now and then to notice an interruption.
        let slice = Instant::now() + Duration::from_millis(10);
        let until = deadline.map_or(slice, |deadline| deadline.min(slice));
        if signal.sleep_for(token, until) {
            return vm.intern_value("ok");
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            // A notify that removed the waiter first has already queued its token.
            if block.remove_waiter(&signal, token) {
                return vm.intern_value("timed-out");
            }
            signal.take(token);
            return vm.intern_value("ok");
        }
    }
}

/// Atomics.notify: wakes up to `count` waiters on the element, in the order they began waiting,
/// and returns how many were woken. A non-shared buffer has no waiters.
pub(crate) fn notify(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let (view, length) = integer_view(vm, arg(args, 0), true, false)?;
    let index = access_index(vm, length, arg(args, 1))?;
    let count = arg(args, 2);
    let count = if count.is_undefined() {
        f64::INFINITY
    } else {
        integer_of(vm.coerce_number(count)?).max(0.0)
    };
    let Some(block) = vm.shared_block_arc(view.buffer)? else {
        return Ok(Value::number(0.0));
    };
    let signal = Arc::clone(&vm.agent_signal);
    let (woken, mine) = block.notify(element_start(&view, index), count, &signal);
    // This agent's own waiters are asynchronous ones, settled now in the order they waited.
    for token in mine {
        if let Some(position) = vm.async_waiters.iter().position(|w| w.token == token) {
            let waiter = vm.async_waiters.remove(position);
            settle_waiter(vm, waiter.promise, "ok")?;
        }
    }
    Ok(Value::number(woken as f64))
}

/// Fulfills the promise of a removed waiter with `outcome`.
fn settle_waiter(vm: &mut Vm, promise: Value, outcome: &'static str) -> VmResult<()> {
    let promise = promise
        .as_object()
        .ok_or(Exn(&Failure::Internal("waiter promise")))?;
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
        // Waiters that other agents notified are settled first, with "ok".
        if self.agent_signal.any_notified() {
            let tokens = self.agent_signal.take_all();
            let mut position = 0;
            while position < self.async_waiters.len() {
                if tokens.contains(&self.async_waiters[position].token) {
                    let waiter = self.async_waiters.remove(position);
                    settle_waiter(self, waiter.promise, "ok")?;
                } else {
                    position += 1;
                }
            }
        }
        let now = Instant::now();
        let mut position = 0;
        while position < self.async_waiters.len() {
            if self.async_waiters[position]
                .deadline
                .is_some_and(|deadline| deadline <= now)
            {
                let waiter = self.async_waiters.remove(position);
                // A waiter that a notify removed first was woken, not timed out.
                let outcome = if waiter.block.remove_waiter(&self.agent_signal, waiter.token) {
                    "timed-out"
                } else {
                    self.agent_signal.take(waiter.token);
                    "ok"
                };
                settle_waiter(self, waiter.promise, outcome)?;
            } else {
                position += 1;
            }
        }
        Ok(())
    }

    /// Sleeps until another agent notifies a waiter of this agent, or until `until`.
    pub(crate) fn sleep_until_notified(&self, until: Instant) {
        self.agent_signal.sleep_until_notified(until);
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
