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
use crate::vm::{ErrorKind, Exn, Failure, Frame, Vm, VmResult};

/// The state of an async generator whose body has finished, while the value of a queued `return`
/// is awaited.
const AWAITING_RETURN: u32 = 4;

// Private request-record states used only while completing the front request.
// The body has already advanced by this point. Keep its outcome in the existing
// record so an allocation failure cannot discard the only copy of that result.
const COMPLETING_YIELD: u32 = 3;
const COMPLETING_DONE: u32 = 4;
const COMPLETING_THROW: u32 = 5;
const COMPLETING_RESULT: u32 = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestPhase {
    Pending,
    Yield,
    Done,
    Throw,
    Result,
}

/// A queued request: the kind of call, its argument, and the promise of the call's result.
struct Request {
    record: ObjRef,
    kind: Resume,
    phase: RequestPhase,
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
        return Err(Exn(&Failure::Internal("async generator kind")));
    };
    Ok(state)
}

fn set_state(vm: &mut Vm, generator: ObjRef, state: u32) -> VmResult<()> {
    if state == DONE {
        vm.clear_finished_generator_frame(generator)?;
    }
    set_state_raw(vm, generator, state)
}

/// A temporary state transition that never changes the generator-frame lifetime.
/// Completion uses this to guard user-defined `then` getters and restore the
/// original state without repeatedly clearing a finished frame for each drain.
fn set_state_raw(vm: &mut Vm, generator: ObjRef, state: u32) -> VmResult<()> {
    let object = vm.heap.object_mut(generator)?;
    let Kind::AsyncGenerator { head, .. } = object.kind else {
        return Err(Exn(&Failure::Internal("async generator kind")));
    };
    object.kind = Kind::AsyncGenerator { state, head };
    Ok(())
}

fn queue_head(vm: &Vm, generator: ObjRef) -> VmResult<u32> {
    let Kind::AsyncGenerator { head, .. } = vm.heap.object(generator)?.kind else {
        return Err(Exn(&Failure::Internal("async generator kind")));
    };
    Ok(head)
}

fn set_queue_head(vm: &mut Vm, generator: ObjRef, head: u32) -> VmResult<()> {
    let object = vm.heap.object_mut(generator)?;
    let Kind::AsyncGenerator { state, .. } = object.kind else {
        return Err(Exn(&Failure::Internal("async generator kind")));
    };
    object.kind = Kind::AsyncGenerator { state, head };
    Ok(())
}

fn generator_arg(args: &[Value]) -> VmResult<ObjRef> {
    arg(args, 0)
        .as_object()
        .ok_or(Exn(&Failure::Internal("async generator")))
}

fn queue_of(vm: &mut Vm, generator: ObjRef) -> VmResult<ObjRef> {
    vm.get_named_uncached(Value::object(generator), names::ASYNC_GENERATOR_QUEUE)?
        .as_object()
        .ok_or(Exn(&Failure::Internal("async generator queue")))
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
        return Err(Exn(&Failure::Internal("async generator queue cursor")));
    }
    let record = vm
        .heap
        .element(&queue_record, head)?
        .and_then(|value| value.as_object())
        .ok_or(Exn(&Failure::Internal("async generator request")))?;
    let record_data = *vm.heap.object(record)?;
    let kind = vm
        .heap
        .element(&record_data, 0)?
        .and_then(|value| value.as_number())
        .unwrap_or(0.0);
    let phase = match kind as u32 {
        COMPLETING_YIELD => RequestPhase::Yield,
        COMPLETING_DONE => RequestPhase::Done,
        COMPLETING_THROW => RequestPhase::Throw,
        COMPLETING_RESULT => RequestPhase::Result,
        _ => RequestPhase::Pending,
    };
    let value = vm
        .heap
        .element(&record_data, 1)?
        .unwrap_or(Value::UNDEFINED);
    let promise = vm
        .heap
        .element(&record_data, 2)?
        .and_then(|value| value.as_object())
        .ok_or(Exn(&Failure::Internal("async generator request")))?;
    Ok(Some(Request {
        record,
        kind: kind_of(kind),
        phase,
        value,
        promise,
    }))
}

/// Updates two existing elements; neither write grows the array. Store the
/// outcome first, then publish the phase so a failure cannot expose a new phase
/// with an old value. The request remains rooted in the queue throughout.
fn stage_completion(vm: &mut Vm, request: &Request, phase: u32, value: Value) -> VmResult<()> {
    if !vm.heap.set_element(request.record, 1, value)?
        || !vm
            .heap
            .set_element(request.record, 0, Value::number(f64::from(phase)))?
    {
        return Err(Exn(&Failure::Internal("async generator request stage")));
    }
    Ok(())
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
        return Err(Exn(&Failure::Internal("async generator queue cursor")));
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
            return Err(Exn(&Failure::Internal("async generator request slot")));
        }
        set_queue_head(vm, generator, next)
    }
}

/// Finishes a staged request. A failed allocation or Promise settlement leaves
/// both the promise and the recorded outcome in the queue for a later retry.
/// While Promise resolution reads `then` (which can run arbitrary script), the
/// generator must appear to be executing, so reentrant requests enqueue instead
/// of resuming past the request whose settlement is still in progress.
fn finish_completion(vm: &mut Vm, generator: ObjRef) -> VmResult<()> {
    let request = front(vm, generator)?.ok_or(Exn(&Failure::Internal(
        "async generator completion without request",
    )))?;
    let settlement = match request.phase {
        RequestPhase::Yield | RequestPhase::Done => {
            let result = iter_result(vm, request.value, request.phase == RequestPhase::Done)?;
            stage_completion(vm, &request, COMPLETING_RESULT, result)?;
            Ok(result)
        }
        RequestPhase::Result => Ok(request.value),
        RequestPhase::Throw => Err(request.value),
        RequestPhase::Pending => {
            return Err(Exn(&Failure::Internal(
                "async generator request not staged",
            )));
        }
    };
    let state = state_of(vm, generator)?;
    set_state_raw(vm, generator, RUNNING)?;
    let settled = match settlement {
        Ok(result) => vm.resolve_promise(request.promise, result),
        Err(reason) => vm.settle_promise(request.promise, REJECTED, reason),
    };
    // Restore even on OOM. Any nested next()/throw()/return() was queued while
    // the state was RUNNING; no nested body execution or queue drain occurred.
    set_state_raw(vm, generator, state)?;
    settled?;
    dequeue(vm, generator)
}

/// AsyncGeneratorCompleteStep. Stage the outcome before any potentially
/// failing iterator-result allocation or Promise work; dequeue only on success.
fn complete(vm: &mut Vm, generator: ObjRef, outcome: Result<(Value, bool), Value>) -> VmResult<()> {
    let Some(request) = front(vm, generator)? else {
        return Ok(());
    };
    if request.phase != RequestPhase::Pending {
        return Err(Exn(&Failure::Internal(
            "async generator request completed twice",
        )));
    }
    let (phase, value) = match outcome {
        Ok((value, false)) => (COMPLETING_YIELD, value),
        Ok((value, true)) => (COMPLETING_DONE, value),
        Err(reason) => (COMPLETING_THROW, reason),
    };
    stage_completion(vm, &request, phase, value)?;
    finish_completion(vm, generator)
}

/// If an earlier evaluation ran out of memory during completion, first retry
/// that already-produced outcome. It would be incorrect to resume the body for
/// a newer request while an older request still owns the suspended yield.
fn recover_completion(vm: &mut Vm, generator: ObjRef) -> VmResult<()> {
    let state = state_of(vm, generator)?;
    if state == RUNNING {
        return Ok(());
    }
    if !front(vm, generator)?.is_some_and(|request| request.phase != RequestPhase::Pending) {
        return Ok(());
    }
    finish_completion(vm, generator)?;
    match state_of(vm, generator)? {
        SUSPENDED => {
            if let Some(request) = front(vm, generator)? {
                resume(vm, generator, request.kind, request.value)?;
            }
        }
        DONE => drain(vm, generator)?,
        _ => {}
    }
    Ok(())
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
        None => {
            let fallback = vm.realm.async_generator_proto;
            vm.intrinsic_in_realm_of(frame.callee, fallback)?
        }
    };
    let generator = vm.heap.alloc_object(
        Value::object(proto),
        Kind::AsyncGenerator {
            state: START,
            head: 0,
        },
    )?;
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
    let generator = this
        .as_object()
        .filter(|&object| is_async_generator(vm, object));
    // Retry any previously failed completion *before* allocating this call's
    // Promise. A Promise kept only in a Rust local would otherwise be an
    // unrooted object if recovery triggers a compacting collection.
    if let Some(generator) = generator {
        recover_completion(vm, generator)?;
    }
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    let generator = match generator {
        Some(object) => object,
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
        vm.check_native_reentry()?;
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
    let next_name = crate::heap::names::NEXT;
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
    let next_name = crate::heap::names::NEXT;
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
    raw: bool,
) -> VmResult<(bool, Value, f64)> {
    if kind == 3.0 {
        return Ok((true, result, 4.0));
    }
    if result.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
    }
    let done_name = crate::heap::names::DONE;
    let done = vm.get_by_key(result, Key::Atom(done_name))?;
    let done = vm.to_boolean(done)?;
    if raw && !done {
        return Ok((false, result, kind));
    }
    let value_name = crate::heap::names::VALUE;
    let value = vm.get_by_key(result, Key::Atom(value_name))?;
    if !done {
        return Ok((false, value, kind));
    }
    Ok((true, value, if kind == 2.0 { 4.0 } else { kind }))
}

/// %AsyncFromSyncIteratorPrototype%.next, return and throw: calls the sync iterator, and settles
/// the value of its result before the returned promise reports the result.
/// `value` is the argument, when one was passed: the sync method is called without one otherwise.
pub(crate) fn from_sync_request(
    vm: &mut Vm,
    this: Value,
    kind: Resume,
    value: Option<Value>,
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
    value: Option<Value>,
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
    let argument = value.as_slice();
    let result = match kind {
        Resume::Next => vm.call_value(next, iterator, argument)?,
        Resume::Throw => match method_named(vm, iterator, "throw")? {
            Some(method) => vm.call_value(method, iterator, argument)?,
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
            Some(method) => vm.call_value(method, iterator, argument)?,
            None => {
                let done = iter_result(vm, value.unwrap_or(Value::UNDEFINED), true)?;
                return vm.resolve_promise(promise, done);
            }
        },
    };
    // AsyncFromSyncIteratorContinuation: `next` and `throw` close the sync iterator when the
    // value of a result that is not done rejects; `return` does not.
    let close_on_rejection = !matches!(kind, Resume::Return);
    if result.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
    }
    let done_name = crate::heap::names::DONE;
    let done = vm.get_by_key(result, Key::Atom(done_name))?;
    let done = vm.to_boolean(done)?;
    let value_name = crate::heap::names::VALUE;
    let value = vm.get_by_key(result, Key::Atom(value_name))?;
    let close = close_on_rejection && !done;
    let wrapper = match resolve_value(vm, value) {
        Ok(wrapper) => wrapper,
        Err(error) if close => {
            let error = vm.thrown_value(error)?;
            return close_after_throw(vm, iterator, error);
        }
        Err(error) => return Err(error),
    };
    let on_fulfilled = vm.bound_native(
        Native::AsyncFromSyncUnwrap,
        Value::UNDEFINED,
        &[Value::bool(done)],
    )?;
    let on_rejected = if close {
        vm.bound_native(Native::AsyncFromSyncClose, Value::UNDEFINED, &[iterator])?
    } else {
        Value::UNDEFINED
    };
    vm.perform_then(wrapper, on_fulfilled, on_rejected, Value::object(promise))
}

/// The rejection handler that closes the sync iterator of an async-from-sync iterator, then
/// rethrows the rejection reason. Arguments: the iterator, then the reason.
pub(crate) fn from_sync_close(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    close_after_throw(vm, arg(args, 0), arg(args, 1)).map(|()| Value::UNDEFINED)
}

/// IteratorClose(iterator, ThrowCompletion(error)): `return()` is called, an exception it throws
/// is dropped, and `error` is thrown.
fn close_after_throw(vm: &mut Vm, iterator: Value, error: Value) -> VmResult<()> {
    let closed = match method_named(vm, iterator, "return") {
        Ok(Some(method)) => vm.call_value(method, iterator, &[]).map(|_| ()),
        Ok(None) => Ok(()),
        Err(error) => Err(error),
    };
    match closed {
        Ok(()) | Err(Exn::THROWN) => Err(vm.throw_value(error)),
        Err(other) => Err(other),
    }
}

/// The fulfilment of a value that a sync iterator's step produced: the step's result, with the
/// settled value, and the `done` the bound argument records.
pub(crate) fn from_sync_unwrap(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let done = arg(args, 0) == Value::TRUE;
    iter_result(vm, arg(args, 1), done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::promise::{FULFILLED, PENDING};
    use crate::vm::VmLimits;

    const TEST_LIMIT: usize = 16 * 1024 * 1024;

    fn setup() -> (Vm, ObjRef, ObjRef) {
        let mut heap = Heap::new(TEST_LIMIT);
        let realm = crate::builtins::create_realm(&mut heap, 0).expect("realm");
        let mut vm = Vm::new(
            heap,
            realm,
            VmLimits {
                max_stack_values: 1024,
                max_frames: 16,
                max_native_depth: 16,
                native_stack_bytes: 1024 * 1024,
                tick_budget: 1_000_000,
                source_bytes: 1024,
            },
        );
        let generator = vm
            .heap
            .alloc_object(
                Value::object(vm.realm.async_generator_proto),
                Kind::AsyncGenerator {
                    state: SUSPENDED,
                    head: 0,
                },
            )
            .expect("generator");
        let frame_record = new_array(&mut vm).expect("frame record");
        vm.heap
            .add_property_with(
                generator,
                names::GENERATOR_RECORD,
                Value::object(frame_record),
                ATTR_WRITABLE,
            )
            .expect("private frame");
        let queue = new_array(&mut vm).expect("queue");
        vm.heap
            .add_property_with(
                generator,
                names::ASYNC_GENERATOR_QUEUE,
                Value::object(queue),
                ATTR_WRITABLE,
            )
            .expect("private queue");
        let promise = vm.new_promise(vm.realm.promise_proto).expect("promise");
        enqueue(&mut vm, generator, Resume::Next, Value::UNDEFINED, promise)
            .expect("queued request");
        (vm, generator, promise)
    }

    fn assert_promise_state(vm: &Vm, promise: ObjRef, expected: u32) {
        assert!(matches!(
            vm.heap.object(promise).expect("promise object").kind,
            Kind::Promise { state } if state == expected
        ));
    }

    #[test]
    fn iterator_result_oom_keeps_original_yield_for_retry() {
        let (mut vm, generator, promise) = setup();
        vm.heap.fail_next_object_allocation_for_test();
        assert_eq!(
            complete(&mut vm, generator, Ok((Value::number(17.0), false))),
            Err(Exn::OUT_OF_MEMORY)
        );
        let request = front(&mut vm, generator).expect("front").expect("retained");
        assert!(request.phase == RequestPhase::Yield);
        assert_eq!(request.value, Value::number(17.0));
        assert_promise_state(&vm, promise, PENDING);
        recover_completion(&mut vm, generator).expect("retry");
        assert!(front(&mut vm, generator).expect("empty").is_none());
        assert_promise_state(&vm, promise, FULFILLED);
    }

    #[test]
    fn promise_reaction_oom_preserves_request_and_reactions() {
        let (mut vm, generator, promise) = setup();
        vm.perform_then(
            promise,
            Value::UNDEFINED,
            Value::UNDEFINED,
            Value::UNDEFINED,
        )
        .expect("register reaction");
        let queued_before = Heap::element_len(vm.heap.object(vm.realm.job_queue).expect("jobs"));
        vm.heap.fail_next_object_allocation_for_test();
        assert_eq!(
            complete(&mut vm, generator, Err(Value::number(42.0))),
            Err(Exn::OUT_OF_MEMORY)
        );
        let request = front(&mut vm, generator).expect("front").expect("retained");
        assert!(request.phase == RequestPhase::Throw);
        assert_eq!(request.value, Value::number(42.0));
        assert_promise_state(&vm, promise, PENDING);
        assert_eq!(
            Heap::element_len(vm.heap.object(vm.realm.job_queue).expect("jobs")),
            queued_before
        );
        recover_completion(&mut vm, generator).expect("retry");
        assert!(front(&mut vm, generator).expect("empty").is_none());
        assert_promise_state(&vm, promise, REJECTED);
        assert_eq!(
            Heap::element_len(vm.heap.object(vm.realm.job_queue).expect("jobs")),
            queued_before + 1
        );
    }

    #[test]
    fn prepared_iterator_result_survives_promise_settlement_oom() {
        let (mut vm, generator, promise) = setup();
        vm.perform_then(
            promise,
            Value::UNDEFINED,
            Value::UNDEFINED,
            Value::UNDEFINED,
        )
        .expect("register reaction");
        let result = iter_result(&mut vm, Value::number(9.0), false).expect("result");
        let request = front(&mut vm, generator).expect("front").expect("request");
        stage_completion(&mut vm, &request, COMPLETING_RESULT, result).expect("prepared");
        vm.heap.fail_next_object_allocation_for_test();
        assert_eq!(
            finish_completion(&mut vm, generator),
            Err(Exn::OUT_OF_MEMORY)
        );
        let retained = front(&mut vm, generator).expect("front").expect("retained");
        assert!(retained.phase == RequestPhase::Result);
        assert_eq!(retained.value, result);
        assert_promise_state(&vm, promise, PENDING);
        recover_completion(&mut vm, generator).expect("retry");
        assert!(front(&mut vm, generator).expect("empty").is_none());
        assert_promise_state(&vm, promise, FULFILLED);
    }

    #[test]
    fn retry_finished_result_drains_queued_requests_in_fifo_order() {
        let (mut vm, generator, first) = setup();
        let second = vm
            .new_promise(vm.realm.promise_proto)
            .expect("second promise");
        enqueue(&mut vm, generator, Resume::Next, Value::UNDEFINED, second)
            .expect("second request");
        set_state(&mut vm, generator, DONE).expect("body finished");
        vm.heap.fail_next_object_allocation_for_test();
        assert_eq!(
            complete(&mut vm, generator, Ok((Value::number(23.0), true))),
            Err(Exn::OUT_OF_MEMORY)
        );
        assert_promise_state(&vm, first, PENDING);
        assert_promise_state(&vm, second, PENDING);
        recover_completion(&mut vm, generator).expect("drain after retry");
        assert!(front(&mut vm, generator).expect("empty").is_none());
        assert_promise_state(&vm, first, FULFILLED);
        assert_promise_state(&vm, second, FULFILLED);
    }
}
