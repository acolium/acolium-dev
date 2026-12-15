//! Explicit resource management: DisposableStack, AsyncDisposableStack and SuppressedError.
//!
//! A stack's record is an array of four slots: the state (pending or disposed), the array of
//! entries, the count of entries, and the kind (sync or async). Each entry takes four slots: the
//! value to call the method on, the method, its argument, and how it is called. `use` adds a
//! value's dispose method, `adopt` adds a callback that takes the value as its argument, and `defer`
//! adds a callback that takes none. Disposal runs the entries in reverse order, and an error from
//! one that follows another is kept as the `suppressed` of a SuppressedError whose `error` is the
//! later one. An async stack awaits the result of each entry before the next. A sync dispose method
//! that an async stack uses has its result ignored, and the wait is on `undefined`.

use crate::builtins::{Native, arg, create_error_with_prototype, new_array, store_element};
use crate::heap::{ATTR_CONFIGURABLE, ATTR_WRITABLE, Kind, names};
use crate::promise::{REJECTED, resolve_value};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

const STATE: u32 = 0;
const RESOURCES: u32 = 1;
const COUNT: u32 = 2;
const KIND: u32 = 3;
const ENTRY: u32 = 4;
const PENDING_STATE: f64 = 0.0;
const DISPOSED_STATE: f64 = 1.0;

/// The kind of a stack: a DisposableStack, or an AsyncDisposableStack.
pub(crate) const SYNC: f64 = 0.0;
pub(crate) const ASYNC: f64 = 1.0;

/// How an entry is called: with no argument, with its value as the argument, or as the sync dispose
/// method of a value that an async stack uses, whose result is then `undefined`.
const NO_ARG: f64 = 0.0;
const WITH_ARG: f64 = 1.0;
const SYNC_FALLBACK: f64 = 2.0;

/// The slots of the state an async disposal runs with: the stack's record, the reason of the error
/// kept so far and whether there is one, the index of the next entry, and the result promise.
const A_RECORD: u32 = 0;
const A_REASON: u32 = 1;
const A_HAS: u32 = 2;
const A_INDEX: u32 = 3;
const A_OUTER: u32 = 4;

/// The element of `array` at `index`, or undefined past its end.
fn element(vm: &Vm, array: ObjRef, index: u32) -> VmResult<Value> {
    let record = *vm.heap.object(array)?;
    Ok(vm.heap.element(&record, index)?.unwrap_or(Value::UNDEFINED))
}

/// The number at `index` of a record, or zero.
fn number(vm: &Vm, record: ObjRef, index: u32) -> VmResult<f64> {
    Ok(element(vm, record, index)?.as_number().unwrap_or(0.0))
}

/// The object at `index` of a record.
fn object_at(vm: &Vm, record: ObjRef, index: u32) -> VmResult<ObjRef> {
    element(vm, record, index)?
        .as_object()
        .ok_or(Exn::Internal("disposal record"))
}

/// A new record of a pending stack of `kind`, with no resources.
fn new_record(vm: &mut Vm, kind: f64) -> VmResult<ObjRef> {
    let record = new_array(vm)?;
    store_element(vm, record, STATE, Value::number(PENDING_STATE))?;
    let resources = new_array(vm)?;
    store_element(vm, record, RESOURCES, Value::object(resources))?;
    store_element(vm, record, COUNT, Value::number(0.0))?;
    store_element(vm, record, KIND, Value::number(kind))?;
    Ok(record)
}

/// An object of `proto` that holds `record` in its private slot.
fn make_stack(vm: &mut Vm, proto: ObjRef, record: ObjRef) -> VmResult<Value> {
    let object = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
    vm.heap
        .add_property_with(object, names::DISPOSABLE_STACK, Value::object(record), 0)?;
    Ok(Value::object(object))
}

fn class_name(kind: f64) -> &'static str {
    if kind == ASYNC {
        "AsyncDisposableStack"
    } else {
        "DisposableStack"
    }
}

/// The record of a stack of `kind` that `this` names. Any other receiver is a TypeError.
fn stack_record(vm: &mut Vm, this: Value, method: &str, kind: f64) -> VmResult<ObjRef> {
    if this.as_object().is_some() {
        let record = vm.get_named_uncached(this, names::DISPOSABLE_STACK)?;
        if let Some(record) = record.as_object() {
            if number(vm, record, KIND)? == kind {
                return Ok(record);
            }
        }
    }
    Err(vm.throw_error(
        ErrorKind::Type,
        &format!(
            "{}.prototype.{method} called on an incompatible receiver",
            class_name(kind)
        ),
    ))
}

/// The prototype of an object made by a constructor: the `prototype` of `new_target`, or
/// `fallback` when there is no new.target or it is not an object.
fn prototype_of(vm: &mut Vm, new_target: Value, fallback: ObjRef) -> VmResult<ObjRef> {
    if new_target.is_undefined() {
        return Ok(fallback);
    }
    let prototype = vm.get_named_uncached(new_target, names::PROTOTYPE)?;
    Ok(prototype.as_object().unwrap_or(fallback))
}

fn is_disposed(vm: &Vm, record: ObjRef) -> VmResult<bool> {
    Ok(number(vm, record, STATE)? == DISPOSED_STATE)
}

/// Adding a resource to a stack, or moving from it, is not allowed once it is disposed.
fn check_pending(vm: &mut Vm, record: ObjRef) -> VmResult<()> {
    if is_disposed(vm, record)? {
        return Err(vm.throw_error(ErrorKind::Reference, "DisposableStack is already disposed"));
    }
    Ok(())
}

/// Adds an entry to the end of a stack.
fn push_entry(
    vm: &mut Vm,
    record: ObjRef,
    this_value: Value,
    method: Value,
    argument: Value,
    flag: f64,
) -> VmResult<()> {
    let count = number(vm, record, COUNT)? as u32;
    let resources = object_at(vm, record, RESOURCES)?;
    let base = count * ENTRY;
    store_element(vm, resources, base, this_value)?;
    store_element(vm, resources, base + 1, method)?;
    store_element(vm, resources, base + 2, argument)?;
    store_element(vm, resources, base + 3, Value::number(flag))?;
    store_element(vm, record, COUNT, Value::number(f64::from(count + 1)))?;
    Ok(())
}

/// Defines a writable, configurable, non-enumerable own property named `key`.
fn define_hidden(vm: &mut Vm, object: ObjRef, key: &str, value: Value) -> VmResult<()> {
    let atom = vm.heap.intern_str(key)?;
    vm.heap
        .add_property_with(object, atom, value, ATTR_WRITABLE | ATTR_CONFIGURABLE)?;
    Ok(())
}

/// A SuppressedError with no message, whose `error` is `error` and whose `suppressed` is
/// `suppressed`. Disposal makes these when a second error follows a first.
fn suppressed_error(vm: &mut Vm, error: Value, suppressed: Value) -> VmResult<Value> {
    let proto = vm.realm.suppressed_error_proto;
    let value = create_error_with_prototype(vm, proto, Value::UNDEFINED, Value::UNDEFINED)?;
    let object = value.as_object().ok_or(Exn::Internal("suppressed error"))?;
    define_hidden(vm, object, "error", error)?;
    define_hidden(vm, object, "suppressed", suppressed)?;
    Ok(value)
}

/// Runs the entries of a sync stack in reverse order. The first error is kept, and each later error
/// becomes a SuppressedError whose `suppressed` is the error kept so far.
fn dispose_resources(vm: &mut Vm, record: ObjRef) -> VmResult<()> {
    let count = number(vm, record, COUNT)? as u32;
    let resources = object_at(vm, record, RESOURCES)?;
    let mut pending: Option<Value> = None;
    for index in (0..count).rev() {
        let base = index * ENTRY;
        let this_value = element(vm, resources, base)?;
        let method = element(vm, resources, base + 1)?;
        let argument = element(vm, resources, base + 2)?;
        let outcome = if number(vm, resources, base + 3)? == WITH_ARG {
            vm.call_value(method, this_value, &[argument])
        } else {
            vm.call_value(method, this_value, &[])
        };
        if let Err(error) = outcome {
            let reason = vm.thrown_value(error)?;
            pending = Some(match pending {
                None => reason,
                Some(earlier) => suppressed_error(vm, reason, earlier)?,
            });
        }
    }
    match pending {
        Some(reason) => Err(vm.throw_value(reason)),
        None => Ok(()),
    }
}

/// `new DisposableStack()` and `new AsyncDisposableStack()`.
pub(crate) fn constructor(vm: &mut Vm, construct: bool, kind: f64) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(
            ErrorKind::Type,
            &format!("Constructor {} requires 'new'", class_name(kind)),
        ));
    }
    let new_target = vm.native_new_target;
    let fallback = if kind == ASYNC {
        vm.realm.async_disposable_stack_proto
    } else {
        vm.realm.disposable_stack_proto
    };
    let proto = prototype_of(vm, new_target, fallback)?;
    let record = new_record(vm, kind)?;
    make_stack(vm, proto, record)
}

/// `use(value)`: adds the value's dispose method. Null and undefined add nothing. A sync stack
/// needs `Symbol.dispose`; an async stack takes `Symbol.asyncDispose`, or else `Symbol.dispose`,
/// whose result is ignored.
pub(crate) fn use_value(vm: &mut Vm, this: Value, args: &[Value], kind: f64) -> VmResult<Value> {
    let record = stack_record(vm, this, "use", kind)?;
    check_pending(vm, record)?;
    let value = arg(args, 0);
    if value.is_nullish() {
        // An async stack still takes an entry for null and undefined, and waits on it when disposed.
        if kind == ASYNC {
            push_entry(
                vm,
                record,
                value,
                Value::UNDEFINED,
                Value::UNDEFINED,
                NO_ARG,
            )?;
        }
        return Ok(value);
    }
    if kind == ASYNC {
        let method = vm.get_named_uncached(value, names::ASYNC_DISPOSE)?;
        if !method.is_nullish() {
            if !vm.is_callable(method) {
                return Err(vm.throw_error(ErrorKind::Type, "value is not async disposable"));
            }
            push_entry(vm, record, value, method, Value::UNDEFINED, NO_ARG)?;
            return Ok(value);
        }
        let method = vm.get_named_uncached(value, names::DISPOSE)?;
        if !vm.is_callable(method) {
            return Err(vm.throw_error(ErrorKind::Type, "value is not disposable"));
        }
        push_entry(vm, record, value, method, Value::UNDEFINED, SYNC_FALLBACK)?;
        return Ok(value);
    }
    let method = vm.get_named_uncached(value, names::DISPOSE)?;
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "value is not disposable"));
    }
    push_entry(vm, record, value, method, Value::UNDEFINED, NO_ARG)?;
    Ok(value)
}

/// `adopt(value, onDispose)`: adds `onDispose`, which is called with the value.
pub(crate) fn adopt(vm: &mut Vm, this: Value, args: &[Value], kind: f64) -> VmResult<Value> {
    let record = stack_record(vm, this, "adopt", kind)?;
    check_pending(vm, record)?;
    let value = arg(args, 0);
    let on_dispose = arg(args, 1);
    if !vm.is_callable(on_dispose) {
        return Err(vm.throw_error(ErrorKind::Type, "adopt requires a callable onDispose"));
    }
    push_entry(vm, record, Value::UNDEFINED, on_dispose, value, WITH_ARG)?;
    Ok(value)
}

/// `defer(onDispose)`: adds `onDispose`, which is called with no argument.
pub(crate) fn defer(vm: &mut Vm, this: Value, args: &[Value], kind: f64) -> VmResult<Value> {
    let record = stack_record(vm, this, "defer", kind)?;
    check_pending(vm, record)?;
    let on_dispose = arg(args, 0);
    if !vm.is_callable(on_dispose) {
        return Err(vm.throw_error(ErrorKind::Type, "defer requires a callable onDispose"));
    }
    push_entry(
        vm,
        record,
        Value::UNDEFINED,
        on_dispose,
        Value::UNDEFINED,
        NO_ARG,
    )?;
    Ok(Value::UNDEFINED)
}

/// `dispose()` of a DisposableStack: marks the stack disposed, and runs its entries once.
pub(crate) fn dispose(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let record = stack_record(vm, this, "dispose", SYNC)?;
    if is_disposed(vm, record)? {
        return Ok(Value::UNDEFINED);
    }
    store_element(vm, record, STATE, Value::number(DISPOSED_STATE))?;
    dispose_resources(vm, record)?;
    Ok(Value::UNDEFINED)
}

/// `move()`: a new stack of `kind` with this one's entries. This one gives them up and is disposed
/// without running them.
pub(crate) fn move_stack(vm: &mut Vm, this: Value, kind: f64) -> VmResult<Value> {
    let record = stack_record(vm, this, "move", kind)?;
    check_pending(vm, record)?;
    let moved = new_record(vm, kind)?;
    let resources = element(vm, record, RESOURCES)?;
    let count = element(vm, record, COUNT)?;
    store_element(vm, moved, RESOURCES, resources)?;
    store_element(vm, moved, COUNT, count)?;
    let empty = new_array(vm)?;
    store_element(vm, record, RESOURCES, Value::object(empty))?;
    store_element(vm, record, COUNT, Value::number(0.0))?;
    store_element(vm, record, STATE, Value::number(DISPOSED_STATE))?;
    let proto = if kind == ASYNC {
        vm.realm.async_disposable_stack_proto
    } else {
        vm.realm.disposable_stack_proto
    };
    make_stack(vm, proto, moved)
}

/// The `disposed` accessor of a stack of `kind`.
pub(crate) fn disposed(vm: &mut Vm, this: Value, kind: f64) -> VmResult<Value> {
    let record = stack_record(vm, this, "disposed", kind)?;
    Ok(Value::bool(is_disposed(vm, record)?))
}

/// Records an error that an async disposal caught: it becomes the error, with the one kept so far
/// as its `suppressed`.
fn add_pending(vm: &mut Vm, state: ObjRef, reason: Value) -> VmResult<()> {
    let combined = if number(vm, state, A_HAS)? == 1.0 {
        let earlier = element(vm, state, A_REASON)?;
        suppressed_error(vm, reason, earlier)?
    } else {
        reason
    };
    store_element(vm, state, A_REASON, combined)?;
    store_element(vm, state, A_HAS, Value::number(1.0))?;
    Ok(())
}

/// Runs the entries of an async disposal from the next index. A call that throws records its error
/// and goes on. A call that returns waits on its result, and the wait continues the walk.
fn async_dispose_run(vm: &mut Vm, state: ObjRef) -> VmResult<()> {
    let record = object_at(vm, state, A_RECORD)?;
    let resources = object_at(vm, record, RESOURCES)?;
    loop {
        let index = number(vm, state, A_INDEX)?;
        if index < 0.0 {
            let outer = object_at(vm, state, A_OUTER)?;
            if number(vm, state, A_HAS)? == 1.0 {
                let reason = element(vm, state, A_REASON)?;
                vm.settle_promise(outer, REJECTED, reason)?;
            } else {
                vm.resolve_promise(outer, Value::UNDEFINED)?;
            }
            return Ok(());
        }
        store_element(vm, state, A_INDEX, Value::number(index - 1.0))?;
        let base = index as u32 * ENTRY;
        let this_value = element(vm, resources, base)?;
        let method = element(vm, resources, base + 1)?;
        let argument = element(vm, resources, base + 2)?;
        let flag = number(vm, resources, base + 3)?;
        let outcome = if method.is_undefined() {
            Ok(Value::UNDEFINED)
        } else if flag == WITH_ARG {
            vm.call_value(method, this_value, &[argument])
        } else {
            vm.call_value(method, this_value, &[])
        };
        match outcome {
            Err(error) => {
                let reason = vm.thrown_value(error)?;
                add_pending(vm, state, reason)?;
            }
            Ok(result) => {
                let awaited = if flag == SYNC_FALLBACK {
                    Value::UNDEFINED
                } else {
                    result
                };
                let promise = resolve_value(vm, awaited)?;
                let on_fulfilled = vm.bound_native(
                    Native::AsyncDisposeFulfilled,
                    Value::UNDEFINED,
                    &[Value::object(state)],
                )?;
                let on_rejected = vm.bound_native(
                    Native::AsyncDisposeRejected,
                    Value::UNDEFINED,
                    &[Value::object(state)],
                )?;
                vm.perform_then(promise, on_fulfilled, on_rejected, Value::UNDEFINED)?;
                return Ok(());
            }
        }
    }
}

/// `disposeAsync()`: marks the stack disposed, and returns a promise that settles once every entry
/// has been run and awaited, in reverse order.
pub(crate) fn dispose_async(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let outer = vm.new_promise(vm.realm.promise_proto)?;
    // A receiver that is not an async stack rejects the promise rather than throwing.
    let record = match stack_record(vm, this, "disposeAsync", ASYNC) {
        Ok(record) => record,
        Err(error) => {
            let reason = vm.thrown_value(error)?;
            vm.settle_promise(outer, REJECTED, reason)?;
            return Ok(Value::object(outer));
        }
    };
    if is_disposed(vm, record)? {
        vm.resolve_promise(outer, Value::UNDEFINED)?;
        return Ok(Value::object(outer));
    }
    store_element(vm, record, STATE, Value::number(DISPOSED_STATE))?;
    let state = new_array(vm)?;
    let count = number(vm, record, COUNT)?;
    store_element(vm, state, A_RECORD, Value::object(record))?;
    store_element(vm, state, A_REASON, Value::UNDEFINED)?;
    store_element(vm, state, A_HAS, Value::number(0.0))?;
    store_element(vm, state, A_INDEX, Value::number(count - 1.0))?;
    store_element(vm, state, A_OUTER, Value::object(outer))?;
    async_dispose_run(vm, state)?;
    Ok(Value::object(outer))
}

/// The fulfilment of an awaited dispose result: the walk goes on.
pub(crate) fn async_dispose_fulfilled(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let state = arg(args, 0)
        .as_object()
        .ok_or(Exn::Internal("disposal state"))?;
    async_dispose_run(vm, state)?;
    Ok(Value::UNDEFINED)
}

/// The rejection of an awaited dispose result: its reason is recorded, and the walk goes on.
pub(crate) fn async_dispose_rejected(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let state = arg(args, 0)
        .as_object()
        .ok_or(Exn::Internal("disposal state"))?;
    add_pending(vm, state, arg(args, 1))?;
    async_dispose_run(vm, state)?;
    Ok(Value::UNDEFINED)
}

/// `new SuppressedError(error, suppressed, message)`. The message, when it is not undefined, is
/// converted first; then `error` and `suppressed` are defined.
pub(crate) fn suppressed_error_ctor(
    vm: &mut Vm,
    args: &[Value],
    new_target: Value,
) -> VmResult<Value> {
    let fallback = vm.realm.suppressed_error_proto;
    let proto = prototype_of(vm, new_target, fallback)?;
    let value = create_error_with_prototype(vm, proto, arg(args, 2), Value::UNDEFINED)?;
    let object = value.as_object().ok_or(Exn::Internal("suppressed error"))?;
    define_hidden(vm, object, "error", arg(args, 0))?;
    define_hidden(vm, object, "suppressed", arg(args, 1))?;
    Ok(value)
}
