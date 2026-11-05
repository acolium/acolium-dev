//! The `Iterator` global: `Iterator.from`, the lazy helpers (`map`, `filter`, `take`, `drop`,
//! `flatMap`), the eager ones (`reduce`, `toArray`, `forEach`, `some`, `every`, `find`), and the
//! objects the helpers return.
//!
//! A helper object keeps its state in an internal array, stored in its private `ITER_TARGET` slot.
//! The array's elements are the record below, so one object holds one record.

use crate::builtins::{arg, iter_result, new_array, own_descriptor, store_element};
use crate::heap::{ATTR_DEFAULT, Kind, names};
use crate::ops::Key;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// The iterator and its `next` method, which every record holds.
const ITERATOR: u32 = 0;
const NEXT: u32 = 1;
/// The kind of a lazy helper, and the callback or limit it was given.
const KIND: u32 = 2;
const CALLBACK: u32 = 3;
/// The counter that a callback receives, the count left for `take` and `drop`, and the state of
/// the helper, which is one of the `STATE_` constants.
const COUNTER: u32 = 4;
const REMAINING: u32 = 5;
const STATE: u32 = 6;
/// The inner iterator and its `next` method of `flatMap`, while one is being walked.
const INNER: u32 = 7;
const INNER_NEXT: u32 = 8;

const MAP: f64 = 0.0;
const FILTER: f64 = 1.0;
const TAKE: f64 = 2.0;
const DROP: f64 = 3.0;
const FLAT_MAP: f64 = 4.0;

const STATE_START: f64 = 0.0;
const STATE_YIELD: f64 = 1.0;
const STATE_RUNNING: f64 = 2.0;
const STATE_DONE: f64 = 3.0;

fn slot(vm: &mut Vm, record: ObjRef, index: u32) -> VmResult<Value> {
    let object = *vm.heap.object(record)?;
    Ok(vm.heap.element(&object, index)?.unwrap_or(Value::UNDEFINED))
}

fn number_slot(vm: &mut Vm, record: ObjRef, index: u32) -> VmResult<f64> {
    Ok(slot(vm, record, index)?.as_number().unwrap_or(0.0))
}

fn set_slot(vm: &mut Vm, record: ObjRef, index: u32, value: Value) -> VmResult<()> {
    store_element(vm, record, index, value)
}

fn new_record(vm: &mut Vm, iterator: Value, next: Value) -> VmResult<ObjRef> {
    let record = new_array(vm)?;
    set_slot(vm, record, ITERATOR, iterator)?;
    set_slot(vm, record, NEXT, next)?;
    set_slot(vm, record, STATE, Value::number(STATE_START))?;
    set_slot(vm, record, COUNTER, Value::number(0.0))?;
    Ok(record)
}

/// The record of the object that `this` names, which must have been made by `make_helper` or
/// `make_wrapper`.
fn record_of(vm: &mut Vm, this: Value, what: &str) -> VmResult<ObjRef> {
    let stored = match this.as_object() {
        Some(object) => vm.heap.get_own(object, names::ITER_TARGET)?,
        None => None,
    };
    match stored.and_then(|value| value.as_object()) {
        Some(record) => Ok(record),
        None => {
            let message = format!("{what} called on an incompatible receiver");
            Err(vm.throw_error(ErrorKind::Type, &message))
        }
    }
}

/// An object of `proto` whose private slot holds `record`.
fn make_object(vm: &mut Vm, proto: ObjRef, record: ObjRef) -> VmResult<Value> {
    let object = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
    vm.heap
        .add_property_with(object, names::ITER_TARGET, Value::object(record), 0)?;
    Ok(Value::object(object))
}

/// The `next` method of an iterator, read as GetIteratorDirect reads it.
fn next_method(vm: &mut Vm, iterator: Value) -> VmResult<Value> {
    let next = vm.heap.intern_str("next")?;
    vm.get_named_uncached(iterator, next)
}

/// The `return` method of an iterator, when it has one.
fn return_method(vm: &mut Vm, iterator: Value) -> VmResult<Option<Value>> {
    let name = vm.heap.intern_str("return")?;
    let method = vm.get_named_uncached(iterator, name)?;
    if method.is_nullish() {
        return Ok(None);
    }
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "iterator.return is not a function"));
    }
    Ok(Some(method))
}

/// IteratorStepValue: the next value, or `None` once the iterator is done.
pub(crate) fn step_value(vm: &mut Vm, iterator: Value, next: Value) -> VmResult<Option<Value>> {
    if !vm.is_callable(next) {
        return Err(vm.throw_error(ErrorKind::Type, "iterator.next is not a function"));
    }
    let result = vm.call_value(next, iterator, &[])?;
    if result.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
    }
    let done_name = vm.heap.intern_str("done")?;
    let done = vm.get_named_uncached(result, done_name)?;
    if vm.to_boolean(done)? {
        return Ok(None);
    }
    let value_name = vm.heap.intern_str("value")?;
    Ok(Some(vm.get_named_uncached(result, value_name)?))
}

/// IteratorClose for a normal completion: calls `return` when there is one, and requires an
/// object result.
pub(crate) fn close_normal(vm: &mut Vm, iterator: Value) -> VmResult<()> {
    let Some(method) = return_method(vm, iterator)? else {
        return Ok(());
    };
    let result = vm.call_value(method, iterator, &[])?;
    if result.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
    }
    Ok(())
}

/// IteratorClose for a throw completion: any error from `return` is dropped, and the error that
/// began the close is the one that propagates.
fn close_with_error(vm: &mut Vm, iterator: Value, error: Exn) -> Exn {
    if let Ok(Some(method)) = return_method(vm, iterator) {
        let _ = vm.call_value(method, iterator, &[]);
    }
    error
}

/// The `this` of a method that takes an iterator, which must be an object.
fn require_object(vm: &mut Vm, this: Value, method: &str) -> VmResult<Value> {
    if this.as_object().is_none() {
        let message = format!("Iterator.prototype.{method} called on non-object");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    Ok(this)
}

/// A callable argument, or a TypeError that closes the iterator first.
fn callable_or_close(vm: &mut Vm, this: Value, callback: Value, method: &str) -> VmResult<()> {
    if vm.is_callable(callback) {
        return Ok(());
    }
    let message = format!("Iterator.prototype.{method} requires a callable argument");
    let error = vm.throw_error(ErrorKind::Type, &message);
    Err(close_with_error(vm, this, error))
}

/// GetIteratorFlattenable: an iterator for `value`, from its `@@iterator` method when it has one.
/// Strings are iterated only when `allow_strings` is set.
fn flattenable(vm: &mut Vm, value: Value, allow_strings: bool) -> VmResult<(Value, Value)> {
    if value.as_object().is_none() && !(allow_strings && value.as_string().is_some()) {
        return Err(vm.throw_error(ErrorKind::Type, "value is not an iterable object"));
    }
    let method = vm.get_named_uncached(value, names::ITERATOR)?;
    let iterator = if method.is_nullish() {
        value
    } else {
        if !vm.is_callable(method) {
            return Err(vm.throw_error(ErrorKind::Type, "Symbol.iterator is not a function"));
        }
        vm.call_value(method, value, &[])?
    };
    if iterator.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Result of Symbol.iterator is not an object",
        ));
    }
    let next = next_method(vm, iterator)?;
    Ok((iterator, next))
}

/// Whether `object` inherits from `prototype`, as OrdinaryHasInstance decides it.
fn inherits_from(vm: &mut Vm, object: Value, prototype: ObjRef) -> VmResult<bool> {
    let mut current = object.as_object();
    let mut steps = 0;
    while let Some(candidate) = current {
        let parent = vm.prototype_of_object(candidate)?;
        match parent.as_object() {
            Some(parent) if parent == prototype => return Ok(true),
            Some(parent) => current = Some(parent),
            None => return Ok(false),
        }
        steps += 1;
        if steps > 100_000 {
            return Err(Exn::Internal("prototype chain too long"));
        }
    }
    Ok(false)
}

/// Iterator.prototype.map, filter, flatMap, take and drop: validate the arguments, read `next`,
/// and return a helper object of the given kind.
fn lazy(vm: &mut Vm, this: Value, args: &[Value], kind: f64) -> VmResult<Value> {
    let method = match kind {
        MAP => "map",
        FILTER => "filter",
        FLAT_MAP => "flatMap",
        TAKE => "take",
        _ => "drop",
    };
    require_object(vm, this, method)?;
    let argument = arg(args, 0);
    let mut limit = f64::NAN;
    if kind == TAKE || kind == DROP {
        limit = match vm.coerce_number(argument) {
            Ok(number) => number,
            Err(error) => return Err(close_with_error(vm, this, error)),
        };
        if limit.is_nan() {
            let error = vm.throw_error(ErrorKind::Range, "limit must be a number");
            return Err(close_with_error(vm, this, error));
        }
        limit = if limit.is_infinite() {
            limit
        } else {
            limit.trunc()
        };
        if limit < 0.0 {
            let error = vm.throw_error(ErrorKind::Range, "limit must not be negative");
            return Err(close_with_error(vm, this, error));
        }
    } else {
        callable_or_close(vm, this, argument, method)?;
    }
    let next = next_method(vm, this)?;
    let record = new_record(vm, this, next)?;
    set_slot(vm, record, KIND, Value::number(kind))?;
    if kind == TAKE || kind == DROP {
        set_slot(vm, record, REMAINING, Value::number(limit))?;
    } else {
        set_slot(vm, record, CALLBACK, argument)?;
    }
    let proto = vm.realm.iterator_helper_proto;
    make_object(vm, proto, record)
}

pub(crate) fn map(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    lazy(vm, this, args, MAP)
}

pub(crate) fn filter(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    lazy(vm, this, args, FILTER)
}

pub(crate) fn take(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    lazy(vm, this, args, TAKE)
}

pub(crate) fn drop_items(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    lazy(vm, this, args, DROP)
}

pub(crate) fn flat_map(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    lazy(vm, this, args, FLAT_MAP)
}

/// Iterator.concat(...items): an iterator that yields the values of each item's iterator in turn.
/// Each item must be an object with a callable @@iterator, which is read now. The iterators are
/// made when the walk reaches them.
pub(crate) fn concat(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let items = new_array(vm)?;
    for (index, &item) in args.iter().enumerate() {
        if item.as_object().is_none() {
            return Err(
                vm.throw_error(ErrorKind::Type, "Iterator.concat argument is not an object")
            );
        }
        let method = vm.get_named_uncached(item, names::ITERATOR)?;
        if !vm.is_callable(method) {
            return Err(vm.throw_error(ErrorKind::Type, "Iterator.concat argument is not iterable"));
        }
        let position = (index as u32) * 2;
        set_slot(vm, items, position, item)?;
        set_slot(vm, items, position + 1, method)?;
    }
    let record = new_record(vm, Value::UNDEFINED, Value::UNDEFINED)?;
    set_slot(vm, record, KIND, Value::number(CONCAT))?;
    set_slot(vm, record, CALLBACK, Value::object(items))?;
    set_slot(vm, record, REMAINING, Value::number(args.len() as f64))?;
    let proto = vm.realm.iterator_helper_proto;
    make_object(vm, proto, record)
}

/// The next value of a concat iterator. Each item's iterator is opened when the walk reaches it,
/// and an error from an iterator propagates without closing the others.
fn concat_step(vm: &mut Vm, record: ObjRef) -> VmResult<Option<Value>> {
    loop {
        let inner = slot(vm, record, INNER)?;
        if inner.is_nullish() {
            let index = number_slot(vm, record, COUNTER)?;
            if index >= number_slot(vm, record, REMAINING)? {
                return Ok(None);
            }
            let items = slot(vm, record, CALLBACK)?
                .as_object()
                .ok_or(Exn::Internal("concat items"))?;
            let position = (index as u32) * 2;
            let item = slot(vm, items, position)?;
            let method = slot(vm, items, position + 1)?;
            set_slot(vm, record, COUNTER, Value::number(index + 1.0))?;
            let iterator = vm.call_value(method, item, &[])?;
            if iterator.as_object().is_none() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Iterator.concat inner iterator is not an object",
                ));
            }
            let next = next_method(vm, iterator)?;
            set_slot(vm, record, INNER, iterator)?;
            set_slot(vm, record, INNER_NEXT, next)?;
            continue;
        }
        let inner_next = slot(vm, record, INNER_NEXT)?;
        match step_value(vm, inner, inner_next)? {
            Some(value) => return Ok(Some(value)),
            None => set_slot(vm, record, INNER, Value::UNDEFINED)?,
        }
    }
}

/// The next value of a lazy helper, or `None` once it is done. An error ends the helper.
fn helper_step(vm: &mut Vm, record: ObjRef) -> VmResult<Option<Value>> {
    let kind = number_slot(vm, record, KIND)?;
    let iterator = slot(vm, record, ITERATOR)?;
    let next = slot(vm, record, NEXT)?;
    if kind == MAP {
        let Some(value) = step_value(vm, iterator, next)? else {
            return Ok(None);
        };
        let callback = slot(vm, record, CALLBACK)?;
        let counter = number_slot(vm, record, COUNTER)?;
        let mapped =
            match vm.call_value(callback, Value::UNDEFINED, &[value, Value::number(counter)]) {
                Ok(mapped) => mapped,
                Err(error) => return Err(close_with_error(vm, iterator, error)),
            };
        set_slot(vm, record, COUNTER, Value::number(counter + 1.0))?;
        return Ok(Some(mapped));
    }
    if kind == FILTER {
        loop {
            let Some(value) = step_value(vm, iterator, next)? else {
                return Ok(None);
            };
            let callback = slot(vm, record, CALLBACK)?;
            let counter = number_slot(vm, record, COUNTER)?;
            let selected =
                match vm.call_value(callback, Value::UNDEFINED, &[value, Value::number(counter)]) {
                    Ok(selected) => selected,
                    Err(error) => return Err(close_with_error(vm, iterator, error)),
                };
            set_slot(vm, record, COUNTER, Value::number(counter + 1.0))?;
            if vm.to_boolean(selected)? {
                return Ok(Some(value));
            }
        }
    }
    if kind == TAKE {
        let remaining = number_slot(vm, record, REMAINING)?;
        if remaining == 0.0 {
            close_normal(vm, iterator)?;
            return Ok(None);
        }
        if remaining != f64::INFINITY {
            set_slot(vm, record, REMAINING, Value::number(remaining - 1.0))?;
        }
        return step_value(vm, iterator, next);
    }
    if kind == DROP {
        let mut remaining = number_slot(vm, record, REMAINING)?;
        while remaining > 0.0 {
            if remaining != f64::INFINITY {
                remaining -= 1.0;
                set_slot(vm, record, REMAINING, Value::number(remaining))?;
            }
            if step_value(vm, iterator, next)?.is_none() {
                return Ok(None);
            }
        }
        return step_value(vm, iterator, next);
    }
    if kind == CHUNKS {
        return chunk_step(vm, record, iterator, next);
    }
    if kind == WINDOWS {
        return window_step(vm, record, iterator, next);
    }
    if kind == CONCAT {
        return concat_step(vm, record);
    }
    // flatMap: walk each inner iterator in turn, closing the outer one when an error leaves it.
    loop {
        let inner = slot(vm, record, INNER)?;
        if inner.is_nullish() {
            let Some(value) = step_value(vm, iterator, next)? else {
                return Ok(None);
            };
            let callback = slot(vm, record, CALLBACK)?;
            let counter = number_slot(vm, record, COUNTER)?;
            let mapped =
                match vm.call_value(callback, Value::UNDEFINED, &[value, Value::number(counter)]) {
                    Ok(mapped) => mapped,
                    Err(error) => return Err(close_with_error(vm, iterator, error)),
                };
            set_slot(vm, record, COUNTER, Value::number(counter + 1.0))?;
            let (inner_iterator, inner_next) = match flattenable(vm, mapped, false) {
                Ok(pair) => pair,
                Err(error) => return Err(close_with_error(vm, iterator, error)),
            };
            set_slot(vm, record, INNER, inner_iterator)?;
            set_slot(vm, record, INNER_NEXT, inner_next)?;
            continue;
        }
        let inner_next = slot(vm, record, INNER_NEXT)?;
        match step_value(vm, inner, inner_next) {
            Ok(Some(value)) => return Ok(Some(value)),
            Ok(None) => set_slot(vm, record, INNER, Value::UNDEFINED)?,
            Err(error) => return Err(close_with_error(vm, iterator, error)),
        }
    }
}

const RUNNING_ERROR: &str = "Iterator helper is already running";

/// %IteratorHelperPrototype%.next
pub(crate) fn helper_next(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let record = record_of(vm, this, "Iterator Helper.prototype.next")?;
    let state = number_slot(vm, record, STATE)?;
    if state == STATE_RUNNING {
        return Err(vm.throw_error(ErrorKind::Type, RUNNING_ERROR));
    }
    if state == STATE_DONE {
        return iter_result(vm, Value::UNDEFINED, true);
    }
    set_slot(vm, record, STATE, Value::number(STATE_RUNNING))?;
    match helper_step(vm, record) {
        Ok(Some(value)) => {
            set_slot(vm, record, STATE, Value::number(STATE_YIELD))?;
            iter_result(vm, value, false)
        }
        Ok(None) => {
            set_slot(vm, record, STATE, Value::number(STATE_DONE))?;
            iter_result(vm, Value::UNDEFINED, true)
        }
        Err(error) => {
            set_slot(vm, record, STATE, Value::number(STATE_DONE))?;
            Err(error)
        }
    }
}

/// %IteratorHelperPrototype%.return: a helper that has not started, or has finished, only closes
/// its underlying iterator when it has not finished, and a suspended one closes its inner and
/// outer iterators.
pub(crate) fn helper_return(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let record = record_of(vm, this, "Iterator Helper.prototype.return")?;
    let state = number_slot(vm, record, STATE)?;
    if state == STATE_RUNNING {
        return Err(vm.throw_error(ErrorKind::Type, RUNNING_ERROR));
    }
    if state == STATE_DONE {
        return iter_result(vm, Value::UNDEFINED, true);
    }
    // A suspended helper closes as a resumption, so it is running while it closes and a
    // re-entrant call throws. A helper that has not started has nothing to resume.
    let suspended = state == STATE_YIELD;
    let closing = if suspended { STATE_RUNNING } else { STATE_DONE };
    set_slot(vm, record, STATE, Value::number(closing))?;
    let iterator = slot(vm, record, ITERATOR)?;
    let inner = slot(vm, record, INNER)?;
    let closed = close_helper(vm, iterator, inner);
    set_slot(vm, record, STATE, Value::number(STATE_DONE))?;
    closed?;
    iter_result(vm, Value::UNDEFINED, true)
}

/// Closes the inner iterator of a helper, then its outer iterator if it has one. An error from the
/// inner close is the one that propagates, and it still closes the outer iterator.
fn close_helper(vm: &mut Vm, iterator: Value, inner: Value) -> VmResult<()> {
    if !inner.is_nullish() {
        if let Err(error) = close_normal(vm, inner) {
            return Err(close_with_error(vm, iterator, error));
        }
    }
    if !iterator.is_undefined() {
        close_normal(vm, iterator)?;
    }
    Ok(())
}

/// Iterator.prototype.reduce, toArray, forEach, some, every and find: walk the iterator now.
fn walk_callback(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    method: &str,
    decide: fn(&mut Vm, Value, Value) -> VmResult<Option<Value>>,
) -> VmResult<Option<Value>> {
    require_object(vm, this, method)?;
    callable_or_close(vm, this, arg(args, 0), method)?;
    let next = next_method(vm, this)?;
    let mut counter = 0.0;
    while let Some(value) = step_value(vm, this, next)? {
        let callback = arg(args, 0);
        let result =
            match vm.call_value(callback, Value::UNDEFINED, &[value, Value::number(counter)]) {
                Ok(result) => result,
                Err(error) => return Err(close_with_error(vm, this, error)),
            };
        counter += 1.0;
        if let Some(found) = decide(vm, value, result)? {
            close_normal(vm, this)?;
            return Ok(Some(found));
        }
    }
    Ok(None)
}

pub(crate) fn for_each(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    walk_callback(vm, this, args, "forEach", |_, _, _| Ok(None))?;
    Ok(Value::UNDEFINED)
}

pub(crate) fn some(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk_callback(vm, this, args, "some", |vm, _, result| {
        Ok(vm.to_boolean(result)?.then_some(Value::TRUE))
    })?;
    Ok(found.unwrap_or(Value::FALSE))
}

pub(crate) fn every(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let failed = walk_callback(vm, this, args, "every", |vm, _, result| {
        Ok((!vm.to_boolean(result)?).then_some(Value::FALSE))
    })?;
    Ok(failed.unwrap_or(Value::TRUE))
}

pub(crate) fn find(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk_callback(vm, this, args, "find", |vm, value, result| {
        Ok(vm.to_boolean(result)?.then_some(value))
    })?;
    Ok(found.unwrap_or(Value::UNDEFINED))
}

pub(crate) fn reduce(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    require_object(vm, this, "reduce")?;
    let reducer = arg(args, 0);
    callable_or_close(vm, this, reducer, "reduce")?;
    let next = next_method(vm, this)?;
    let (mut accumulator, mut counter) = if args.len() < 2 {
        match step_value(vm, this, next)? {
            Some(first) => (first, 1.0),
            None => {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Reduce of empty iterator with no initial value",
                ));
            }
        }
    } else {
        (args[1], 0.0)
    };
    while let Some(value) = step_value(vm, this, next)? {
        accumulator = match vm.call_value(
            reducer,
            Value::UNDEFINED,
            &[accumulator, value, Value::number(counter)],
        ) {
            Ok(result) => result,
            Err(error) => return Err(close_with_error(vm, this, error)),
        };
        counter += 1.0;
    }
    Ok(accumulator)
}

pub(crate) fn to_array(vm: &mut Vm, this: Value) -> VmResult<Value> {
    require_object(vm, this, "toArray")?;
    let next = next_method(vm, this)?;
    let mut items = Vec::new();
    while let Some(value) = step_value(vm, this, next)? {
        items.push(value);
    }
    crate::builtins::array_of_values(vm, &items)
}

/// Iterator: calling it directly throws, and a subclass gets the object it constructs.
pub(crate) fn constructor(vm: &mut Vm, construct: bool) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(ErrorKind::Type, "Constructor Iterator requires 'new'"));
    }
    let proto = vm.realm.iterator_proto;
    Ok(Value::object(
        vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?,
    ))
}

/// Iterator.from: an iterator that inherits from %Iterator.prototype% is returned as it is, and
/// any other is wrapped so that it gains the helper methods.
pub(crate) fn from(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let (iterator, next) = flattenable(vm, arg(args, 0), true)?;
    let iterator_proto = vm.realm.iterator_proto;
    if inherits_from(vm, iterator, iterator_proto)? {
        return Ok(iterator);
    }
    let record = new_record(vm, iterator, next)?;
    let proto = vm.realm.wrap_iterator_proto;
    make_object(vm, proto, record)
}

/// %WrapForValidIteratorPrototype%.next
pub(crate) fn wrap_next(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let record = record_of(vm, this, "next")?;
    let iterator = slot(vm, record, ITERATOR)?;
    let next = slot(vm, record, NEXT)?;
    vm.call_value(next, iterator, &[])
}

/// %WrapForValidIteratorPrototype%.return
pub(crate) fn wrap_return(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let record = record_of(vm, this, "return")?;
    let iterator = slot(vm, record, ITERATOR)?;
    match return_method(vm, iterator)? {
        Some(method) => vm.call_value(method, iterator, &[]),
        None => iter_result(vm, Value::UNDEFINED, true),
    }
}

/// The `Iterator.prototype.constructor` getter returns %Iterator%.
pub(crate) fn constructor_get(vm: &mut Vm) -> VmResult<Value> {
    let constructor = vm.realm.iterator_ctor;
    Ok(Value::object(constructor))
}

/// SetterThatIgnoresPrototypeProperties for `Iterator.prototype.constructor`.
pub(crate) fn constructor_set(vm: &mut Vm, this: Value, value: Value) -> VmResult<()> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Iterator.prototype.constructor setter called on non-object",
        ));
    };
    if object == vm.realm.iterator_proto {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot assign to the Iterator prototype's constructor",
        ));
    }
    if own_descriptor(vm, object, Key::Atom(names::CONSTRUCTOR))?.is_some() {
        vm.set_named_throwing(this, names::CONSTRUCTOR, value)
    } else {
        let created = vm.define_property(
            object,
            Key::Atom(names::CONSTRUCTOR),
            crate::builtins::data_descriptor(value, ATTR_DEFAULT),
        )?;
        if !created {
            return Err(vm.throw_error(ErrorKind::Type, "Cannot define the constructor property"));
        }
        Ok(())
    }
}

const CHUNKS: f64 = 5.0;
const WINDOWS: f64 = 6.0;
const CONCAT: f64 = 7.0;
/// The mode of `windows`: a window is yielded only when it is full, or, with `allow-partial`, when
/// the iterator never filled one.
const ONLY_FULL: f64 = 0.0;
const ALLOW_PARTIAL: f64 = 1.0;

/// Whether `left` and `right` are the same value under SameValueZero.
fn same_value_zero(vm: &mut Vm, left: Value, right: Value) -> VmResult<bool> {
    if let (Some(x), Some(y)) = (left.as_number(), right.as_number()) {
        return Ok(x == y || (x.is_nan() && y.is_nan()));
    }
    vm.strict_equals(left, right)
}

/// The `skippedElements` of `includes`: a number that is not negative and is an integer, or
/// `+Infinity`.
fn skipped_count(vm: &mut Vm, value: Value) -> VmResult<f64> {
    if value.is_undefined() {
        return Ok(0.0);
    }
    let Some(number) = value.as_number() else {
        return Err(vm.throw_error(ErrorKind::Type, "skippedElements must be a number"));
    };
    if number.is_nan() {
        return Err(vm.throw_error(ErrorKind::Type, "skippedElements must not be NaN"));
    }
    if number == f64::NEG_INFINITY || number < 0.0 {
        return Err(vm.throw_error(ErrorKind::Range, "skippedElements must not be negative"));
    }
    if number.is_finite() && number.fract() != 0.0 {
        return Err(vm.throw_error(ErrorKind::Type, "skippedElements must be an integer"));
    }
    if number.is_finite() && number > 9_007_199_254_740_991.0 {
        return Err(vm.throw_error(ErrorKind::Range, "skippedElements is too large"));
    }
    Ok(number)
}

/// The `windowSize` and `chunkSize` arguments: an integer from 1 to 2^32 - 1.
fn size_argument(vm: &mut Vm, value: Value) -> VmResult<f64> {
    let Some(number) = value.as_number() else {
        return Err(vm.throw_error(ErrorKind::Type, "size must be a number"));
    };
    if !number.is_finite() || number.fract() != 0.0 {
        return Err(vm.throw_error(ErrorKind::Type, "size must be an integer"));
    }
    if !(1.0..=4_294_967_295.0).contains(&number) {
        return Err(vm.throw_error(ErrorKind::Range, "size is out of range"));
    }
    Ok(number)
}

/// Iterator.prototype.join: the values, with null and undefined as empty strings, joined by the
/// separator, which is converted before the iterator is read.
pub(crate) fn join(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    require_object(vm, this, "join")?;
    let separator = match arg(args, 0) {
        value if value.is_undefined() => crate::string::JsStr::from_str_lossless(","),
        value => match vm.coerce_js_string(value) {
            Ok(text) => text,
            Err(error) => return Err(close_with_error(vm, this, error)),
        },
    };
    let next = next_method(vm, this)?;
    let mut units: Vec<u16> = Vec::new();
    let mut first = true;
    while let Some(value) = step_value(vm, this, next)? {
        if !first {
            separator.push_units_to(&mut units);
        }
        first = false;
        if !value.is_nullish() {
            match vm.coerce_js_string(value) {
                Ok(text) => text.push_units_to(&mut units),
                Err(error) => return Err(close_with_error(vm, this, error)),
            }
        }
    }
    let joined = crate::string::JsStr::from_units(&units);
    vm.alloc_string_value(joined)
}

/// Iterator.prototype.includes: whether a value under SameValueZero comes after the first
/// `skippedElements` values. A match closes the iterator.
pub(crate) fn includes(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    require_object(vm, this, "includes")?;
    let search = arg(args, 0);
    let mut remaining = match skipped_count(vm, arg(args, 1)) {
        Ok(count) => count,
        Err(error) => return Err(close_with_error(vm, this, error)),
    };
    let next = next_method(vm, this)?;
    while remaining > 0.0 {
        if remaining != f64::INFINITY {
            remaining -= 1.0;
        }
        if step_value(vm, this, next)?.is_none() {
            return Ok(Value::FALSE);
        }
    }
    while let Some(value) = step_value(vm, this, next)? {
        if same_value_zero(vm, value, search)? {
            close_normal(vm, this)?;
            return Ok(Value::TRUE);
        }
    }
    Ok(Value::FALSE)
}

/// Iterator.prototype.chunks and windows: validate the size (and the mode of `windows`), then
/// return a helper object that yields the chunks or the windows.
fn sized(vm: &mut Vm, this: Value, args: &[Value], kind: f64) -> VmResult<Value> {
    let method = if kind == CHUNKS { "chunks" } else { "windows" };
    require_object(vm, this, method)?;
    let size = match size_argument(vm, arg(args, 0)) {
        Ok(size) => size,
        Err(error) => return Err(close_with_error(vm, this, error)),
    };
    let mode = if kind == CHUNKS {
        ONLY_FULL
    } else {
        let requested = arg(args, 1);
        if requested.is_undefined() {
            ONLY_FULL
        } else {
            match requested.as_string() {
                Some(_) => match vm.coerce_js_string(requested)?.to_rust_string().as_str() {
                    "only-full" => ONLY_FULL,
                    "allow-partial" => ALLOW_PARTIAL,
                    _ => {
                        let error =
                            vm.throw_error(ErrorKind::Type, "undersized must be a known mode");
                        return Err(close_with_error(vm, this, error));
                    }
                },
                None => {
                    let error = vm.throw_error(ErrorKind::Type, "undersized must be a string");
                    return Err(close_with_error(vm, this, error));
                }
            }
        }
    };
    let next = next_method(vm, this)?;
    let record = new_record(vm, this, next)?;
    let buffer = new_array(vm)?;
    set_slot(vm, record, KIND, Value::number(kind))?;
    set_slot(vm, record, REMAINING, Value::number(size))?;
    set_slot(vm, record, CALLBACK, Value::object(buffer))?;
    set_slot(vm, record, COUNTER, Value::number(mode))?;
    let proto = vm.realm.iterator_helper_proto;
    make_object(vm, proto, record)
}

pub(crate) fn chunks(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    sized(vm, this, args, CHUNKS)
}

pub(crate) fn windows(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    sized(vm, this, args, WINDOWS)
}

/// The next chunk: up to `chunkSize` values, and a shorter last one.
fn chunk_step(
    vm: &mut Vm,
    record: ObjRef,
    iterator: Value,
    next: Value,
) -> VmResult<Option<Value>> {
    let size = number_slot(vm, record, REMAINING)?;
    let mut items = Vec::new();
    while (items.len() as f64) < size {
        match step_value(vm, iterator, next)? {
            Some(value) => items.push(value),
            None => break,
        }
    }
    if items.is_empty() {
        return Ok(None);
    }
    crate::builtins::array_of_values(vm, &items).map(Some)
}

/// The next window: each one is the last `windowSize` values, and the first is yielded as soon as
/// it is full. The count of values seen so far is kept in the `INNER_NEXT` slot, and it is -1
/// once a partial window has been yielded.
fn window_step(
    vm: &mut Vm,
    record: ObjRef,
    iterator: Value,
    next: Value,
) -> VmResult<Option<Value>> {
    let size = number_slot(vm, record, REMAINING)? as usize;
    let mode = number_slot(vm, record, COUNTER)?;
    let buffer = slot(vm, record, CALLBACK)?
        .as_object()
        .ok_or(Exn::Internal("window buffer"))?;
    let mut count = number_slot(vm, record, INNER_NEXT)?;
    if count < 0.0 {
        return Ok(None);
    }
    loop {
        match step_value(vm, iterator, next)? {
            None => {
                if mode == ALLOW_PARTIAL && count > 0.0 && count < size as f64 {
                    set_slot(vm, record, INNER_NEXT, Value::number(-1.0))?;
                    let items = read_items(vm, buffer, count as usize)?;
                    return crate::builtins::array_of_values(vm, &items).map(Some);
                }
                return Ok(None);
            }
            Some(value) => {
                if (count as usize) < size {
                    store_element(vm, buffer, count as u32, value)?;
                    count += 1.0;
                    set_slot(vm, record, INNER_NEXT, Value::number(count))?;
                    if count as usize == size {
                        let items = read_items(vm, buffer, size)?;
                        return crate::builtins::array_of_values(vm, &items).map(Some);
                    }
                    continue;
                }
                for index in 1..size {
                    let moved = slot(vm, buffer, index as u32)?;
                    store_element(vm, buffer, (index - 1) as u32, moved)?;
                }
                store_element(vm, buffer, (size - 1) as u32, value)?;
                let items = read_items(vm, buffer, size)?;
                return crate::builtins::array_of_values(vm, &items).map(Some);
            }
        }
    }
}

fn read_items(vm: &mut Vm, buffer: ObjRef, count: usize) -> VmResult<Vec<Value>> {
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        items.push(slot(vm, buffer, index as u32)?);
    }
    Ok(items)
}

/// %IteratorPrototype%[Symbol.dispose]: calls `return`, with no arguments, and returns undefined.
pub(crate) fn dispose(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if let Some(method) = return_method(vm, this)? {
        vm.call_value(method, this, &[])?;
    }
    Ok(Value::UNDEFINED)
}
