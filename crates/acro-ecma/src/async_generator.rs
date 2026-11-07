//! Async generator objects. Each `next`, `throw` and `return` call queues a request, and the body
//! runs for the request at the front of the queue. A `yield` completes that request and moves on to
//! the next one, and the end of the body completes the last one. An `await` in the body suspends it
//! through the handlers of an async function, and the compiled code awaits each `yield` operand
//! before it yields.

use crate::builtins::{Native, arg, iter_result, new_array, store_element};
use crate::generator::{DONE, RUNNING, Resume, START, SUSPENDED};
use crate::heap::{ATTR_WRITABLE, Heap, Kind, names};
use crate::ops::Key;
use crate::promise::{REJECTED, resolve_value};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Frame, Vm, VmResult};

/// The state of an async generator whose body has finished, while the value of a queued `return`
/// is awaited.
const AWAITING_RETURN: u32 = 4;

/// A queued request: the kind of call, its argument, and the promise of the call's result.
struct Request {
    kind: Resume,
    value: Value,
    promise: ObjRef,
}

/// The number a request record stores for each kind of call.
fn kind_number(kind: Resume) -> f64 {
    match kind {
        Resume::Next => 0.0,
        Resume::Throw => 1.0,
        Resume::Return => 2.0,
    }
}

fn kind_of(number: f64) -> Resume {
    match number as u32 {
        1 => Resume::Throw,
        2 => Resume::Return,
        _ => Resume::Next,
    }
}

pub(crate) fn is_async_generator(vm: &Vm, object: ObjRef) -> bool {
    vm.heap
        .object(object)
        .is_ok_and(|record| matches!(record.kind, Kind::AsyncGenerator { .. }))
}

fn state_of(vm: &mut Vm, generator: ObjRef) -> VmResult<u32> {
    let Kind::AsyncGenerator { state, .. } = vm.heap.object(generator)?.kind else {
        return Err(Exn::Internal("async generator kind"));
    };
    Ok(state)
}

fn set_state(vm: &mut Vm, generator: ObjRef, state: u32) -> VmResult<()> {
    if state == DONE {
        vm.clear_finished_generator_frame(generator)?;
    }
    let object = vm.heap.object_mut(generator)?;
    let Kind::AsyncGenerator { head, .. } = object.kind else {
        return Err(Exn::Internal("async generator kind"));
    };
    object.kind = Kind::AsyncGenerator { state, head };
    Ok(())
}

fn queue_head(vm: &Vm, generator: ObjRef) -> VmResult<u32> {
    let Kind::AsyncGenerator { head, .. } = vm.heap.object(generator)?.kind else {
        return Err(Exn::Internal("async generator kind"));
    };
    Ok(head)
}

fn set_queue_head(vm: &mut Vm, generator: ObjRef, head: u32) -> VmResult<()> {
    let object = vm.heap.object_mut(generator)?;
    let Kind::AsyncGenerator { state, .. } = object.kind else {
        return Err(Exn::Internal("async generator kind"));
    };
    object.kind = Kind::AsyncGenerator { state, head };
    Ok(())
}

fn generator_arg(args: &[Value]) -> VmResult<ObjRef> {
    arg(args, 0)
        .as_object()
        .ok_or(Exn::Internal("async generator"))
}

fn queue_of(vm: &mut Vm, generator: ObjRef) -> VmResult<ObjRef> {
    vm.get_named_uncached(Value::object(generator), names::ASYNC_GENERATOR_QUEUE)?
        .as_object()
        .ok_or(Exn::Internal("async generator queue"))
}

/// Appends a request to the queue. Each request is a record of its kind, argument and promise.
fn enqueue(
    vm: &mut Vm,
    generator: ObjRef,
    kind: Resume,
    value: Value,
    promise: ObjRef,
) -> VmResult<()> {
    let record = new_array(vm)?;
    store_element(vm, record, 0, Value::number(kind_number(kind)))?;
    store_element(vm, record, 1, value)?;
    store_element(vm, record, 2, Value::object(promise))?;
    let queue = queue_of(vm, generator)?;
    let length = Heap::element_len(vm.heap.object(queue)?);
    store_element(vm, queue, length, Value::object(record))
}

/// The request at the front of the queue, which is the one the body is serving.
fn front(vm: &mut Vm, generator: ObjRef) -> VmResult<Option<Request>> {
    let queue = queue_of(vm, generator)?;
    let head = queue_head(vm, generator)?;
    let queue_record = *vm.heap.object(queue)?;
    let length = Heap::element_len(&queue_record);
    if length == 0 && head == 0 {
        return Ok(None);
    }
    if head >= length {
        return Err(Exn::Internal("async generator queue cursor"));
    }
    let record = vm
        .heap
        .element(&queue_record, head)?
        .and_then(|value| value.as_object())
        .ok_or(Exn::Internal("async generator request"))?;
    let record = *vm.heap.object(record)?;
    let kind = vm
        .heap
        .element(&record, 0)?
        .and_then(|value| value.as_number())
        .unwrap_or(0.0);
    let value = vm.heap.element(&record, 1)?.unwrap_or(Value::UNDEFINED);
    let promise = vm
        .heap
        .element(&record, 2)?
        .and_then(|value| value.as_object())
        .ok_or(Exn::Internal("async generator request"))?;
    Ok(Some(Request {
        kind: kind_of(kind),
        value,
        promise,
    }))
}

/// Removes a request in O(1). Periodically rebase only the unread suffix,
/// yielding O(total requests) aggregate copying even for a huge backlog.
fn dequeue(vm: &mut Vm, generator: ObjRef) -> VmResult<()> {
    let queue = queue_of(vm, generator)?;
    let length = Heap::element_len(vm.heap.object(queue)?);
    let head = queue_head(vm, generator)?;
    if length == 0 && head == 0 {
        return Ok(());
    }
    if head >= length {
        return Err(Exn::Internal("async generator queue cursor"));
    }
    let next = head + 1;
    if next == length {
        vm.heap.truncate_elements(queue, 0)?;
        return set_queue_head(vm, generator, 0);
    }
    if next >= 1024 && next >= length / 2 {
        // In-place, allocation-free compaction is already amortized linear.
        // Do not introduce a new interrupt between Yield and settling its
        // request: the generator has already advanced to the next PC.
        vm.heap.discard_element_prefix(queue, next)?;
        set_queue_head(vm, generator, 0)
    } else {
        if !vm.heap.set_element(queue, head, Value::UNDEFINED)? {
            return Err(Exn::Internal("async generator request slot"));
        }
        set_queue_head(vm, generator, next)
    }
}

/// AsyncGeneratorCompleteStep: completes the front request. A normal outcome resolves its promise
/// with an iterator result, and a throw rejects it.
fn complete(vm: &mut Vm, generator: ObjRef, outcome: Result<(Value, bool), Value>) -> VmResult<()> {
    let Some(request) = front(vm, generator)? else {
        return Ok(());
    };
    dequeue(vm, generator)?;
    match outcome {
        Ok((value, done)) => {
            let result = iter_result(vm, value, done)?;
            vm.resolve_promise(request.promise, result)
        }
        Err(reason) => vm.settle_promise(request.promise, REJECTED, reason),
    }
}

/// AsyncGeneratorDrainQueue: a finished generator completes the requests that are left. A queued
/// `return` awaits its value, and the requests after it wait for that.
fn drain(vm: &mut Vm, generator: ObjRef) -> VmResult<()> {
    while let Some(request) = front(vm, generator)? {
        match request.kind {
            Resume::Next => complete(vm, generator, Ok((Value::UNDEFINED, true)))?,
            Resume::Throw => complete(vm, generator, Err(request.value))?,
            Resume::Return => {
                set_state(vm, generator, AWAITING_RETURN)?;
                return await_return(vm, generator, request.value);
            }
        }
    }
    Ok(())
}

/// AsyncGeneratorAwaitReturn: awaits the value of a `return` that finds the generator finished.
fn await_return(vm: &mut Vm, generator: ObjRef, value: Value) -> VmResult<()> {
    let promise = match resolve_value(vm, value) {
        Ok(promise) => promise,
        Err(error) => {
            let reason = vm.thrown_value(error)?;
            set_state(vm, generator, DONE)?;
            complete(vm, generator, Err(reason))?;
            return drain(vm, generator);
        }
    };
    let on_fulfilled = vm.bound_native(
        Native::AsyncGenReturnFulfilled,
        Value::UNDEFINED,
        &[Value::object(generator)],
    )?;
    let on_rejected = vm.bound_native(
        Native::AsyncGenReturnRejected,
        Value::UNDEFINED,
        &[Value::object(generator)],
    )?;
    vm.perform_then(promise, on_fulfilled, on_rejected, Value::UNDEFINED)
}

/// The settlement of the value that a `return` awaited once the generator had finished.
pub(crate) fn return_settled(vm: &mut Vm, args: &[Value], rejected: bool) -> VmResult<Value> {
    let generator = generator_arg(args)?;
    set_state(vm, generator, DONE)?;
    let outcome = if rejected {
        Err(arg(args, 1))
    } else {
        Ok((arg(args, 1), true))
    };
    complete(vm, generator, outcome)?;
    drain(vm, generator)?;
    Ok(Value::UNDEFINED)
}

/// The settlement of the value that a `return` at a `yield` awaited: the body receives it as a
/// return, or as the reason of a rejection thrown at the `yield`.
pub(crate) fn resume_settled(vm: &mut Vm, args: &[Value], rejected: bool) -> VmResult<Value> {
    let generator = generator_arg(args)?;
    let kind = if rejected {
        Resume::Throw
    } else {
        Resume::Return
    };
    run(vm, generator, kind, arg(args, 1))?;
    Ok(Value::UNDEFINED)
}

/// The settlement of an `await` in the body: the body continues with the value, or with the reason
/// thrown at the `await`.
pub(crate) fn await_settled(
    vm: &mut Vm,
    generator: ObjRef,
    value: Value,
    rejected: bool,
) -> VmResult<()> {
    let kind = if rejected {
        Resume::Throw
    } else {
        Resume::Next
    };
    run(vm, generator, kind, value)
}

/// AsyncGeneratorStart: the generator for `frame`, with an empty queue, whose body runs when the
/// first request arrives.
pub(crate) fn create(vm: &mut Vm, frame: Frame, frame_size: usize) -> VmResult<Value> {
    let proto = match vm
        .get_named_uncached(frame.callee, names::PROTOTYPE)?
        .as_object()
    {
        Some(proto) => proto,
        None => vm.realm.async_generator_proto,
    };
    let generator = vm
        .heap
        .alloc_object(Value::object(proto), Kind::AsyncGenerator { state: START, head: 0 })?;
    let record = new_array(vm)?;
    vm.heap.add_property_with(
        generator,
        names::GENERATOR_RECORD,
        Value::object(record),
        ATTR_WRITABLE,
    )?;
    let queue = new_array(vm)?;
    vm.heap.add_property_with(
        generator,
        names::ASYNC_GENERATOR_QUEUE,
        Value::object(queue),
        ATTR_WRITABLE,
    )?;
    vm.save_frame(record, frame, frame_size)?;
    Ok(Value::object(generator))
}

/// AsyncGenerator.prototype.next, throw and return. The call queues its request and returns the
/// request's promise. An idle generator resumes its body for the request at once.
pub(crate) fn request(vm: &mut Vm, this: Value, kind: Resume, value: Value) -> VmResult<Value> {
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    let generator = match this.as_object() {
        Some(object) if is_async_generator(vm, object) => object,
        _ => {
            let error = vm.throw_error(ErrorKind::Type, "not an async generator object");
            let reason = vm.thrown_value(error)?;
            vm.settle_promise(promise, REJECTED, reason)?;
            return Ok(Value::object(promise));
        }
    };
    let mut state = state_of(vm, generator)?;
    if state == START && !matches!(kind, Resume::Next) {
        state = DONE;
        set_state(vm, generator, DONE)?;
    }
    if state == DONE {
        match kind {
            Resume::Next => {
                let result = iter_result(vm, Value::UNDEFINED, true)?;
                vm.resolve_promise(promise, result)?;
            }
            Resume::Throw => vm.settle_promise(promise, REJECTED, value)?,
            Resume::Return => {
                enqueue(vm, generator, kind, value, promise)?;
                set_state(vm, generator, AWAITING_RETURN)?;
                await_return(vm, generator, value)?;
            }
        }
        return Ok(Value::object(promise));
    }
    enqueue(vm, generator, kind, value, promise)?;
    if state == START || state == SUSPENDED {
        resume(vm, generator, kind, value)?;
    }
    Ok(Value::object(promise))
}

/// Resumes a suspended body for a request. A `return` at a `yield` first awaits its value, and the
/// body receives the awaited value, or the reason the await rejected with.
fn resume(vm: &mut Vm, generator: ObjRef, kind: Resume, value: Value) -> VmResult<()> {
    if matches!(kind, Resume::Return) {
        set_state(vm, generator, RUNNING)?;
        let promise = match resolve_value(vm, value) {
            Ok(promise) => promise,
            Err(error) => {
                let reason = vm.thrown_value(error)?;
                return run(vm, generator, Resume::Throw, reason);
            }
        };
        let on_fulfilled = vm.bound_native(
            Native::AsyncGenResumeFulfilled,
            Value::UNDEFINED,
            &[Value::object(generator)],
        )?;
        let on_rejected = vm.bound_native(
            Native::AsyncGenResumeRejected,
            Value::UNDEFINED,
            &[Value::object(generator)],
        )?;
        return vm.perform_then(promise, on_fulfilled, on_rejected, Value::UNDEFINED);
    }
    run(vm, generator, kind, value)
}

/// Runs the body from its suspension point until it awaits, yields or ends, and completes the
/// requests that this finishes. A yield with requests still queued resumes at once for the next.
fn run(vm: &mut Vm, generator: ObjRef, mut kind: Resume, mut value: Value) -> VmResult<()> {
    // A backlog of thousands of next() requests must not create thousands
    // of native frames. Only an awaited return crosses the asynchronous
    // resume boundary; ordinary yields can be served iteratively.
    loop {
        set_state(vm, generator, RUNNING)?;
        let record = vm.generator_record(generator)?;
        vm.restore_frame(generator, record)?;
        let depth = vm.frames.len() - 1;
        let sent = match kind {
            Resume::Throw => Value::UNDEFINED,
            Resume::Next | Resume::Return => value,
        };
        let thrown = matches!(kind, Resume::Throw).then_some(value);
        vm.native_depth += 1;
        vm.gc_inhibit += 1;
        vm.yielded = false;
        vm.awaiting = false;
        vm.resuming_return = matches!(kind, Resume::Return);
        let result = vm.run_entry(depth, sent, thrown);
        vm.resuming_return = false;
        vm.gc_inhibit -= 1;
        vm.native_depth -= 1;
        let yielded = core::mem::take(&mut vm.yielded);
        let awaiting = core::mem::take(&mut vm.awaiting);
        match result {
            Ok(_) if awaiting => return Ok(()),
            Ok(produced) if yielded => {
                set_state(vm, generator, SUSPENDED)?;
                complete(vm, generator, Ok((produced, false)))?;
                match front(vm, generator)? {
                    Some(next) if matches!(next.kind, Resume::Return) => {
                        return resume(vm, generator, next.kind, next.value);
                    }
                    Some(next) => {
                        kind = next.kind;
                        value = next.value;
                    }
                    None => return Ok(()),
                }
            }
            Ok(produced) => {
                set_state(vm, generator, DONE)?;
                complete(vm, generator, Ok((produced, true)))?;
                return drain(vm, generator);
            }
            Err(error) => {
                let reason = vm.thrown_value(error)?;
                set_state(vm, generator, DONE)?;
                complete(vm, generator, Err(reason))?;
                return drain(vm, generator);
            }
        }
    }
}

/// The `GetMethod` of `name` on `target`: the method, or `None` when it is undefined or null.
fn method_named(vm: &mut Vm, target: Value, name: &str) -> VmResult<Option<Value>> {
    let key = vm.heap.intern_str(name)?;
    let method = vm.get_by_key(target, Key::Atom(key))?;
    if method.is_nullish() {
        return Ok(None);
    }
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "The iterator method is not a function"));
    }
    Ok(Some(method))
}

/// The iterator of an operand of `yield*`. An async generator takes the async iterator of the
/// operand, which an operand without one replaces with its sync iterator, wrapped.
pub(crate) fn async_iterator_of(vm: &mut Vm, iterable: Value) -> VmResult<Value> {
    let method = if iterable.is_nullish() {
        Value::UNDEFINED
    } else {
        vm.get_by_key(iterable, Key::Atom(names::ASYNC_ITERATOR))?
    };
    if method.is_nullish() {
        let sync = vm.get_iterator(iterable)?;
        return create_from_sync(vm, sync);
    }
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "Symbol.asyncIterator is not a function"));
    }
    let iterator = vm.call_value(method, iterable, &[])?;
    if iterator.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Result of the Symbol.asyncIterator method is not an object",
        ));
    }
    Ok(iterator)
}

/// CreateAsyncFromSyncIterator: an async iterator over the sync iterator `sync`. Its records hold
/// the sync iterator and its `next` method, which the wrapper's calls use.
fn create_from_sync(vm: &mut Vm, sync: Value) -> VmResult<Value> {
    let next_name = vm.heap.intern_str("next")?;
    let next = vm.get_by_key(sync, Key::Atom(next_name))?;
    let record = new_array(vm)?;
    store_element(vm, record, 0, sync)?;
    store_element(vm, record, 1, next)?;
    let proto = vm.realm.async_from_sync_proto;
    let wrapper = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
    vm.heap.add_property_with(
        wrapper,
        names::ITER_TARGET,
        Value::object(record),
        ATTR_WRITABLE,
    )?;
    Ok(Value::object(wrapper))
}

/// The start of a `yield*`: the iterator of the operand, and its `next` method.
pub(crate) fn delegate_start(
    vm: &mut Vm,
    iterable: Value,
    is_async: bool,
) -> VmResult<(Value, Value)> {
    let iterator = if is_async {
        async_iterator_of(vm, iterable)?
    } else {
        vm.get_iterator(iterable)?
    };
    let next_name = vm.heap.intern_str("next")?;
    let next = vm.get_by_key(iterator, Key::Atom(next_name))?;
    Ok((iterator, next))
}

/// One call of a `yield*`: `next`, `throw` or `return` on the iterator, as `kind` names it. The
/// kind comes back changed to 3 when a `return` has no method to call.
pub(crate) fn delegate_call(
    vm: &mut Vm,
    iterator: Value,
    next: Value,
    kind: f64,
    value: Value,
) -> VmResult<(Value, f64)> {
    match kind as u32 {
        0 => Ok((vm.call_value(next, iterator, &[value])?, 0.0)),
        1 => match method_named(vm, iterator, "throw")? {
            Some(method) => Ok((vm.call_value(method, iterator, &[value])?, 1.0)),
            None => {
                // The protocol has no `throw`, so the iterator is closed before the error.
                if let Some(close) = method_named(vm, iterator, "return")? {
                    vm.call_value(close, iterator, &[])?;
                }
                Err(vm.throw_error(
                    ErrorKind::Type,
                    "The iterator does not provide a 'throw' method",
                ))
            }
        },
        _ => match method_named(vm, iterator, "return")? {
            Some(method) => Ok((vm.call_value(method, iterator, &[value])?, 2.0)),
            None => Ok((value, 3.0)),
        },
    }
}

/// The check after a `yield*` call: whether the iterator is done, the value to yield or to
/// finish with, and the kind of the completion. A done `return` becomes kind 4.
pub(crate) fn delegate_check(
    vm: &mut Vm,
    result: Value,
    kind: f64,
) -> VmResult<(bool, Value, f64)> {
    if kind == 3.0 {
        return Ok((true, result, 4.0));
    }
    if result.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
    }
    let done_name = vm.heap.intern_str("done")?;
    let done = vm.get_by_key(result, Key::Atom(done_name))?;
    let done = vm.to_boolean(done)?;
    let value_name = vm.heap.intern_str("value")?;
    let value = vm.get_by_key(result, Key::Atom(value_name))?;
    if !done {
        return Ok((false, value, kind));
    }
    Ok((true, value, if kind == 2.0 { 4.0 } else { kind }))
}

/// %AsyncFromSyncIteratorPrototype%.next, return and throw: calls the sync iterator, and settles
/// the value of its result before the returned promise reports the result.
pub(crate) fn from_sync_request(
    vm: &mut Vm,
    this: Value,
    kind: Resume,
    value: Value,
) -> VmResult<Value> {
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    if let Err(error) = from_sync_step(vm, this, kind, value, promise) {
        let reason = vm.thrown_value(error)?;
        vm.settle_promise(promise, REJECTED, reason)?;
    }
    Ok(Value::object(promise))
}

fn from_sync_step(
    vm: &mut Vm,
    this: Value,
    kind: Resume,
    value: Value,
    promise: ObjRef,
) -> VmResult<()> {
    let record = match vm.get_named_uncached(this, names::ITER_TARGET)?.as_object() {
        Some(record) => *vm.heap.object(record)?,
        None => {
            return Err(vm.throw_error(ErrorKind::Type, "not an async-from-sync iterator"));
        }
    };
    let iterator = vm.heap.element(&record, 0)?.unwrap_or(Value::UNDEFINED);
    let next = vm.heap.element(&record, 1)?.unwrap_or(Value::UNDEFINED);
    let result = match kind {
        Resume::Next => vm.call_value(next, iterator, &[value])?,
        Resume::Throw => match method_named(vm, iterator, "throw")? {
            Some(method) => vm.call_value(method, iterator, &[value])?,
            None => {
                if let Some(close) = method_named(vm, iterator, "return")? {
                    vm.call_value(close, iterator, &[])?;
                }
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "The iterator does not provide a 'throw' method",
                ));
            }
        },
        Resume::Return => match method_named(vm, iterator, "return")? {
            Some(method) => vm.call_value(method, iterator, &[value])?,
            None => {
                let done = iter_result(vm, value, true)?;
                return vm.resolve_promise(promise, done);
            }
        },
    };
    if result.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
    }
    let done_name = vm.heap.intern_str("done")?;
    let done = vm.get_by_key(result, Key::Atom(done_name))?;
    let done = vm.to_boolean(done)?;
    let value_name = vm.heap.intern_str("value")?;
    let value = vm.get_by_key(result, Key::Atom(value_name))?;
    let wrapper = resolve_value(vm, value)?;
    let on_fulfilled = vm.bound_native(
        Native::AsyncFromSyncUnwrap,
        Value::UNDEFINED,
        &[Value::bool(done)],
    )?;
    vm.perform_then(
        wrapper,
        on_fulfilled,
        Value::UNDEFINED,
        Value::object(promise),
    )
}

/// The fulfilment of a value that a sync iterator's step produced: the step's result, with the
/// settled value, and the `done` the bound argument records.
pub(crate) fn from_sync_unwrap(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let done = arg(args, 0) == Value::TRUE;
    iter_result(vm, arg(args, 1), done)
}
