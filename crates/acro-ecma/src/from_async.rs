//! Array.fromAsync. The collection runs as a state machine over a heap array that the await
//! handlers share. Each await subscribes a continuation to the awaited promise, and the
//! continuation reads the stage that was saved before the await.

use crate::builtins::{
    arg, array_like_length, array_receiver, create_data_index, new_array, set_length, store_element,
};
use crate::heap::names;
use crate::ops::Key;
use crate::promise::resolve_value;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

/// Slots of the state array.
const KIND: u32 = 0;
const RESULT: u32 = 1;
const INDEX: u32 = 2;
const ITERATOR: u32 = 3;
const NEXT: u32 = 4;
const MAPPER: u32 = 5;
const THIS_ARG: u32 = 6;
const ARRAY_LIKE: u32 = 7;
const LENGTH: u32 = 8;
const RESOLVE: u32 = 9;
const REJECT: u32 = 10;
const STAGE: u32 = 11;
const REASON: u32 = 12;

/// Kinds of source: an async iterator, a sync iterator, or an array-like.
const ASYNC_ITERATOR_KIND: f64 = 0.0;
const SYNC_ITERATOR_KIND: f64 = 1.0;
const ARRAY_LIKE_KIND: f64 = 2.0;

/// The await a continuation resumes at.
const ITERATOR_RESULT: f64 = 0.0;
const MAPPED: f64 = 1.0;
const ELEMENT: f64 = 2.0;
const ELEMENT_MAPPED: f64 = 3.0;
const SYNC_VALUE: f64 = 4.0;
/// The await of the iterator's `return` after an abrupt completion, which keeps `REASON`.
const CLOSE: f64 = 5.0;

/// Array.fromAsync(items, mapfn, thisArg). Its result promise settles when collection ends.
pub(crate) fn from_async(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    let (resolve, reject) = vm.resolving_functions(promise)?;
    let state = new_array(vm)?;
    for slot in 0..=REASON {
        store_element(vm, state, slot, Value::UNDEFINED)?;
    }
    store_element(vm, state, RESOLVE, resolve)?;
    store_element(vm, state, REJECT, reject)?;
    if let Err(error) = start(vm, state, this, args) {
        let reason = vm.thrown_value(error)?;
        vm.call_value(reject, Value::UNDEFINED, &[reason])?;
    }
    Ok(Value::object(promise))
}

/// The handlers that resume collection once an awaited promise fulfils or rejects.
pub(crate) fn fulfilled(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let state = state_of(args)?;
    if let Err(error) = resume(vm, state, arg(args, 1)) {
        let reason = vm.thrown_value(error)?;
        reject(vm, state, reason)?;
    }
    Ok(Value::UNDEFINED)
}

pub(crate) fn rejected(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let state = state_of(args)?;
    let stage = number(vm, state, STAGE)?;
    match stage {
        // A rejected value from a sync iterator, or a rejected mapping, closes the iterator.
        SYNC_VALUE | MAPPED | ELEMENT_MAPPED => close_and_reject(vm, state, arg(args, 1))?,
        // The `return` call failed after an abrupt completion, which keeps its own reason.
        CLOSE => {
            let reason = entry(vm, state, REASON)?;
            reject(vm, state, reason)?;
        }
        _ => reject(vm, state, arg(args, 1))?,
    }
    Ok(Value::UNDEFINED)
}

fn state_of(args: &[Value]) -> VmResult<ObjRef> {
    arg(args, 0)
        .as_object()
        .ok_or(Exn(&Failure::Internal("fromAsync state")))
}

fn entry(vm: &Vm, state: ObjRef, slot: u32) -> VmResult<Value> {
    let record = *vm.heap.object(state)?;
    Ok(vm.heap.element(&record, slot)?.unwrap_or(Value::UNDEFINED))
}

fn number(vm: &Vm, state: ObjRef, slot: u32) -> VmResult<f64> {
    Ok(entry(vm, state, slot)?.as_number().unwrap_or(0.0))
}

fn set_entry(vm: &mut Vm, state: ObjRef, slot: u32, value: Value) -> VmResult<()> {
    store_element(vm, state, slot, value)
}

/// Validates the arguments, picks the source, and starts the first step.
fn start(vm: &mut Vm, state: ObjRef, constructor: Value, args: &[Value]) -> VmResult<()> {
    let items = arg(args, 0);
    let mapper = arg(args, 1);
    let this_arg = arg(args, 2);
    if !mapper.is_undefined() && !vm.is_callable(mapper) {
        return Err(vm.throw_error(ErrorKind::Type, "Array.fromAsync: mapper is not a function"));
    }
    set_entry(vm, state, MAPPER, mapper)?;
    set_entry(vm, state, THIS_ARG, this_arg)?;
    let async_method = method_of(vm, items, names::ASYNC_ITERATOR)?;
    let sync_method = match async_method {
        Some(_) => None,
        None => method_of(vm, items, names::ITERATOR)?,
    };
    let source = async_method
        .map(|method| (ASYNC_ITERATOR_KIND, method))
        .or(sync_method.map(|method| (SYNC_ITERATOR_KIND, method)));
    if let Some((kind, method)) = source {
        let iterator = vm.call_value(method, items, &[])?;
        if iterator.as_object().is_none() {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "Result of the iterator method is not an object",
            ));
        }
        let next_name = vm.heap.intern_str("next")?;
        let next = vm.get_named_uncached(iterator, next_name)?;
        set_entry(vm, state, KIND, Value::number(kind))?;
        set_entry(vm, state, ITERATOR, iterator)?;
        set_entry(vm, state, NEXT, next)?;
        let result = if vm.is_constructor(constructor) {
            vm.construct_value(constructor, &[])?
        } else {
            Value::object(new_array(vm)?)
        };
        set_entry(vm, state, RESULT, result)?;
    } else {
        let array_like = array_receiver(vm, items)?;
        let length = array_like_length(vm, array_like)?;
        let length_value = Value::number(length as f64);
        set_entry(vm, state, KIND, Value::number(ARRAY_LIKE_KIND))?;
        set_entry(vm, state, ARRAY_LIKE, array_like)?;
        set_entry(vm, state, LENGTH, length_value)?;
        let result = if vm.is_constructor(constructor) {
            vm.construct_value(constructor, &[length_value])?
        } else {
            crate::builtins::array_create_length(vm, length as u64)?;
            Value::object(new_array(vm)?)
        };
        set_entry(vm, state, RESULT, result)?;
    }
    set_entry(vm, state, INDEX, Value::number(0.0))?;
    step(vm, state)
}

/// The method under `atom`, or none when the value has none.
fn method_of(vm: &mut Vm, value: Value, atom: crate::heap::Atom) -> VmResult<Option<Value>> {
    let method = vm.get_by_key(value, Key::Atom(atom))?;
    if method.is_nullish() {
        return Ok(None);
    }
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "Symbol method is not a function"));
    }
    Ok(Some(method))
}

/// Starts the next item: one call of `next` for an iterator, or one element for an array-like.
fn step(vm: &mut Vm, state: ObjRef) -> VmResult<()> {
    let kind = number(vm, state, KIND)?;
    if kind == ARRAY_LIKE_KIND {
        let index = number(vm, state, INDEX)?;
        let length = number(vm, state, LENGTH)?;
        if index >= length {
            let result = entry(vm, state, RESULT)?;
            set_length(vm, result, index as u64)?;
            return resolve(vm, state, result);
        }
        let array_like = entry(vm, state, ARRAY_LIKE)?;
        let element = vm.get_by_key(array_like, Key::Index(index as u32))?;
        return await_value(vm, state, element, ELEMENT);
    }
    let iterator = entry(vm, state, ITERATOR)?;
    let next = entry(vm, state, NEXT)?;
    let result = vm.call_value(next, iterator, &[])?;
    await_value(vm, state, result, ITERATOR_RESULT)
}

/// Saves `stage`, then subscribes the continuation to the promise of `value`.
fn await_value(vm: &mut Vm, state: ObjRef, value: Value, stage: f64) -> VmResult<()> {
    set_entry(vm, state, STAGE, Value::number(stage))?;
    let promise = resolve_value(vm, value)?;
    let on_fulfilled = vm.bound_native(
        crate::builtins::Native::FromAsyncFulfilled,
        Value::UNDEFINED,
        &[Value::object(state)],
    )?;
    let on_rejected = vm.bound_native(
        crate::builtins::Native::FromAsyncRejected,
        Value::UNDEFINED,
        &[Value::object(state)],
    )?;
    vm.perform_then(promise, on_fulfilled, on_rejected, Value::UNDEFINED)
}

/// Continues at the stage that was saved before the await, with the awaited value.
fn resume(vm: &mut Vm, state: ObjRef, value: Value) -> VmResult<()> {
    let stage = number(vm, state, STAGE)?;
    if stage == ITERATOR_RESULT {
        if value.as_object().is_none() {
            return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
        }
        let done_name = vm.heap.intern_str("done")?;
        let done = vm.get_named_uncached(value, done_name)?;
        if vm.to_boolean(done)? {
            let result = entry(vm, state, RESULT)?;
            let index = number(vm, state, INDEX)?;
            set_length(vm, result, index as u64)?;
            return resolve(vm, state, result);
        }
        let value_name = vm.heap.intern_str("value")?;
        let item = vm.get_named_uncached(value, value_name)?;
        if number(vm, state, KIND)? == SYNC_ITERATOR_KIND {
            return await_value(vm, state, item, SYNC_VALUE);
        }
        return accept(vm, state, item, MAPPED);
    }
    match stage {
        SYNC_VALUE => accept(vm, state, value, MAPPED),
        MAPPED => store(vm, state, value),
        ELEMENT => accept(vm, state, value, ELEMENT_MAPPED),
        CLOSE => {
            let reason = entry(vm, state, REASON)?;
            reject(vm, state, reason)
        }
        _ => store(vm, state, value),
    }
}

/// Maps `item` when a mapper is present, then stores it. The mapped value is awaited first.
fn accept(vm: &mut Vm, state: ObjRef, item: Value, mapped_stage: f64) -> VmResult<()> {
    let mapper = entry(vm, state, MAPPER)?;
    if mapper.is_undefined() {
        return store(vm, state, item);
    }
    let this_arg = entry(vm, state, THIS_ARG)?;
    let index = number(vm, state, INDEX)?;
    match vm.call_value(mapper, this_arg, &[item, Value::number(index)]) {
        Ok(mapped) => await_value(vm, state, mapped, mapped_stage),
        Err(error) => fail_and_close(vm, state, error),
    }
}

/// Stores the item at the current index and moves on to the next one.
fn store(vm: &mut Vm, state: ObjRef, value: Value) -> VmResult<()> {
    let result = entry(vm, state, RESULT)?;
    let index = number(vm, state, INDEX)?;
    if let Err(error) = create_data_index(vm, result, index as u64, value) {
        return fail_and_close(vm, state, error);
    }
    set_entry(vm, state, INDEX, Value::number(index + 1.0))?;
    step(vm, state)
}

/// Rejects with the reason of an error thrown by the collection itself, closing the iterator
/// first when the error is one the spec closes on.
fn fail_and_close(vm: &mut Vm, state: ObjRef, error: Exn) -> VmResult<()> {
    let reason = vm.thrown_value(error)?;
    close_and_reject(vm, state, reason)
}

/// AsyncIteratorClose for an abrupt completion with `reason`. The iterator's `return` runs, and
/// its errors are dropped, because the original reason wins. An async iterator's `return` result
/// is awaited first, so the rejection waits for it.
fn close_and_reject(vm: &mut Vm, state: ObjRef, reason: Value) -> VmResult<()> {
    if number(vm, state, KIND)? == ARRAY_LIKE_KIND {
        return reject(vm, state, reason);
    }
    let iterator = entry(vm, state, ITERATOR)?;
    let return_name = vm.heap.intern_str("return")?;
    // An exception from `return` is dropped; an internal failure still propagates.
    let method = match vm.get_named_uncached(iterator, return_name) {
        Ok(method) => method,
        Err(error) => {
            vm.thrown_value(error)?;
            return reject(vm, state, reason);
        }
    };
    if method.is_nullish() || !vm.is_callable(method) {
        return reject(vm, state, reason);
    }
    let result = match vm.call_value(method, iterator, &[]) {
        Ok(result) => result,
        Err(error) => {
            vm.thrown_value(error)?;
            return reject(vm, state, reason);
        }
    };
    if number(vm, state, KIND)? == SYNC_ITERATOR_KIND {
        return reject(vm, state, reason);
    }
    set_entry(vm, state, REASON, reason)?;
    await_value(vm, state, result, CLOSE)
}

fn resolve(vm: &mut Vm, state: ObjRef, result: Value) -> VmResult<()> {
    let resolve = entry(vm, state, RESOLVE)?;
    vm.call_value(resolve, Value::UNDEFINED, &[result])?;
    Ok(())
}

fn reject(vm: &mut Vm, state: ObjRef, reason: Value) -> VmResult<()> {
    let reject = entry(vm, state, REJECT)?;
    vm.call_value(reject, Value::UNDEFINED, &[reason])?;
    Ok(())
}
