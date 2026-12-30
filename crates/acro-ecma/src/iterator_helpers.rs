//! The `Iterator` global: `Iterator.from`, the lazy helpers (`map`, `filter`, `take`, `drop`,
//! `flatMap`), the eager ones (`reduce`, `toArray`, `forEach`, `some`, `every`, `find`), and the
//! objects the helpers return.
//!
//! A helper object keeps its state in an internal array, stored in its private `ITER_TARGET` slot.
//! The array's elements are the record below, so one object holds one record.

use crate::builtins::{
    Native, append_join_units, arg, is_native, iter_result, new_array, own_descriptor,
    store_element,
};
use crate::generator::Paused;
use crate::heap::{ATTR_DEFAULT, Kind, names};
use crate::ops::Key;
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{Callback, ErrorKind, Exn, Failure, Vm, VmResult};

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

#[inline]
fn slot(vm: &mut Vm, record: ObjRef, index: u32) -> VmResult<Value> {
    let value = vm.heap.dense_element(vm.heap.object(record)?, index);
    Ok(if value.is_hole() {
        Value::UNDEFINED
    } else {
        value
    })
}

fn number_slot(vm: &mut Vm, record: ObjRef, index: u32) -> VmResult<f64> {
    Ok(slot(vm, record, index)?.as_number().unwrap_or(0.0))
}

#[inline]
fn set_slot(vm: &mut Vm, record: ObjRef, index: u32, value: Value) -> VmResult<()> {
    if vm.heap.replace_element(record, index, value) {
        return Ok(());
    }
    store_element(vm, record, index, value)
}

fn new_record(vm: &mut Vm, iterator: Value, next: Value) -> VmResult<ObjRef> {
    let mut values = [Value::UNDEFINED; INNER_NEXT as usize + 1];
    values[ITERATOR as usize] = iterator;
    values[NEXT as usize] = next;
    values[STATE as usize] = Value::number(STATE_START);
    values[COUNTER as usize] = Value::number(0.0);
    let record = new_array(vm)?;
    vm.heap.reserve_element_capacity(record, INNER_NEXT + 1)?;
    vm.heap.append_cells(record, &values)?;
    Ok(record)
}

/// The record of the object that `this` names, which must have been made by `make_helper` or
/// `make_wrapper`.
#[inline]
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
    let next = crate::heap::names::NEXT;
    vm.get_named_uncached(iterator, next)
}

/// The `return` method of an iterator, when it has one.
fn return_method(vm: &mut Vm, iterator: Value) -> VmResult<Option<Value>> {
    let name = crate::heap::names::RETURN;
    let method = vm.get_named_uncached(iterator, name)?;
    if method.is_nullish() {
        return Ok(None);
    }
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "iterator.return is not a function"));
    }
    Ok(Some(method))
}

/// IteratorStep: the next result object, whose value is not read, or `None` once the iterator is
/// done.
fn step(vm: &mut Vm, iterator: Value, next: Value) -> VmResult<Option<Value>> {
    if !vm.is_callable(next) {
        return Err(vm.throw_error(ErrorKind::Type, "iterator.next is not a function"));
    }
    let result = vm.call_unheld(next, iterator, &[])?;
    unless_done(vm, result)
}

/// The iterator result `result`, or `None` if it is the last.
fn unless_done(vm: &mut Vm, result: Value) -> VmResult<Option<Value>> {
    if result.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator result is not an object"));
    }
    let done_name = crate::heap::names::DONE;
    let done = vm.get_named_uncached(result, done_name)?;
    Ok((!vm.to_boolean(done)?).then_some(result))
}

/// IteratorStepValue: the next value, or `None` once the iterator is done.
pub(crate) fn step_value(vm: &mut Vm, iterator: Value, next: Value) -> VmResult<Option<Value>> {
    vm.iterator_step(iterator, next)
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
pub(crate) fn close_with_error(vm: &mut Vm, iterator: Value, error: Exn) -> Exn {
    // A close that throws would replace the pending reason, so the reason is kept first.
    let reason = match vm.thrown_value(error) {
        Ok(reason) => reason,
        Err(other) => return other,
    };
    if let Ok(Some(method)) = return_method(vm, iterator) {
        let _ = vm.call_value(method, iterator, &[]);
    }
    vm.throw_value(reason)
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
            return Err(vm.native_stack_error());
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
        if limit.is_finite() && limit > 9_007_199_254_740_991.0 {
            let error = vm.throw_error(ErrorKind::Range, "limit exceeds Number.MAX_SAFE_INTEGER");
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

// Iterator.zip and Iterator.zipKeyed.

const ZIP: f64 = 8.0;
const SHORTEST: f64 = 0.0;
const LONGEST: f64 = 1.0;
const STRICT: f64 = 2.0;

/// The zip state, kept in the record's CALLBACK slot. It holds the mode, the count of iterators,
/// the padding (an iterator for `zip`, or an array of values for `zipKeyed`), the padding
/// iterator's next method and its done flag, and the keys (an array for `zipKeyed`, otherwise
/// undefined). Each iterator follows, as its iterator, its next method and a done flag.
const Z_MODE: u32 = 0;
const Z_COUNT: u32 = 1;
const Z_PADDING: u32 = 2;
const Z_KEYS: u32 = 3;
const Z_BASE: u32 = 4;

/// Closes an iterator for an abrupt completion: its return method runs and its errors are ignored.
fn close_ignoring(vm: &mut Vm, iterator: Value) {
    if let Ok(Some(method)) = return_method(vm, iterator) {
        let _ = vm.call_value(method, iterator, &[]);
    }
}

/// Closes the open iterators of a zip for an abrupt completion, and returns `error` rethrown. Its
/// value is kept first, because a close may throw and replace it.
fn abort_zip(vm: &mut Vm, state: ObjRef, count: u32, error: Exn) -> Exn {
    let reason = match vm.thrown_value(error) {
        Ok(reason) => reason,
        Err(other) => return other,
    };
    for index in (0..count).rev() {
        let base = Z_BASE + 3 * index;
        if let Ok(done) = slot(vm, state, base + 2) {
            if done != Value::TRUE {
                let _ = set_slot(vm, state, base + 2, Value::TRUE);
                if let Ok(iterator) = slot(vm, state, base) {
                    close_ignoring(vm, iterator);
                }
            }
        }
    }
    vm.throw_value(reason)
}

/// Closes the open iterators of a zip in reverse order. The first error from a close propagates,
/// and the closes after it ignore their errors, as IteratorCloseAll does.
fn close_zip(vm: &mut Vm, state: ObjRef, count: u32) -> VmResult<()> {
    let mut failure: Option<Value> = None;
    for index in (0..count).rev() {
        let base = Z_BASE + 3 * index;
        if slot(vm, state, base + 2)? == Value::TRUE {
            continue;
        }
        set_slot(vm, state, base + 2, Value::TRUE)?;
        let iterator = slot(vm, state, base)?;
        if failure.is_some() {
            close_ignoring(vm, iterator);
        } else if let Err(error) = close_normal(vm, iterator) {
            failure = Some(vm.thrown_value(error)?);
        }
    }
    match failure {
        Some(reason) => Err(vm.throw_value(reason)),
        None => Ok(()),
    }
}

/// The mode and the padding option of a zip call. The mode must be one of the three names, and a
/// String object is not one of them. The padding is read only in `longest` mode.
fn zip_options(vm: &mut Vm, options: Value) -> VmResult<(f64, Value)> {
    if options.is_undefined() {
        return Ok((SHORTEST, Value::UNDEFINED));
    }
    if options.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator.zip options is not an object"));
    }
    let mode_name = vm.heap.intern_str("mode")?;
    let value = vm.get_named_uncached(options, mode_name)?;
    let mode = if value.is_undefined() {
        SHORTEST
    } else {
        let name = match value.as_string() {
            Some(text) => {
                let text = vm.heap.string(text)?;
                text.try_clone().ok_or(Exn::OUT_OF_MEMORY)?
            }
            None => JsStr::from_str_lossless(""),
        };
        if name == JsStr::from_str_lossless("shortest") {
            SHORTEST
        } else if name == JsStr::from_str_lossless("longest") {
            LONGEST
        } else if name == JsStr::from_str_lossless("strict") {
            STRICT
        } else {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "Iterator.zip mode is not shortest, longest or strict",
            ));
        }
    };
    let padding = if mode == LONGEST {
        let padding_name = vm.heap.intern_str("padding")?;
        let padding = vm.get_named_uncached(options, padding_name)?;
        if !padding.is_undefined() && padding.as_object().is_none() {
            return Err(vm.throw_error(ErrorKind::Type, "Iterator.zip padding is not an object"));
        }
        padding
    } else {
        Value::UNDEFINED
    };
    Ok((mode, padding))
}

/// Opens each iterable of `zip`, flattened to an iterator and its next method.
fn open_zip(vm: &mut Vm, iterables: Value, opened: &mut Vec<(Value, Value)>) -> VmResult<()> {
    let outer = vm.get_iterator(iterables)?;
    let outer_next = next_method(vm, outer)?;
    while let Some(element) = step_value(vm, outer, outer_next)? {
        match flattenable(vm, element, false) {
            Ok(pair) => vm.push_within(opened, pair)?,
            Err(error) => {
                // The opened iterators close first, then the iterables' iterator.
                let reason = vm.thrown_value(error)?;
                for (iterator, _) in opened.iter().rev() {
                    close_ignoring(vm, *iterator);
                }
                opened.clear();
                close_ignoring(vm, outer);
                return Err(vm.throw_value(reason));
            }
        }
    }
    Ok(())
}

/// Opens each enumerable own property of `zipKeyed`'s iterables that has a value, and records its key.
fn open_keyed(
    vm: &mut Vm,
    source: ObjRef,
    opened: &mut Vec<(Value, Value)>,
    keys: &mut Vec<Value>,
) -> VmResult<()> {
    for key in vm.own_keys(source)? {
        vm.tick()?;
        let enumerable = match own_descriptor(vm, source, key)? {
            Some(descriptor) => descriptor.enumerable == Some(true),
            None => false,
        };
        if !enumerable {
            continue;
        }
        let value = vm.get_by_key(Value::object(source), key)?;
        if value.is_undefined() {
            continue;
        }
        opened.push(flattenable(vm, value, false)?);
        keys.push(crate::builtins::key_value(vm, key)?);
    }
    Ok(())
}

/// Opens the iterables, then reads the padding in `longest` mode: an iterator for `zip`, or the
/// padding value of each key for `zipKeyed`. It returns the padding and the padding's next method.
fn open_all(
    vm: &mut Vm,
    source: ObjRef,
    keyed: bool,
    mode: f64,
    padding_option: Value,
    opened: &mut Vec<(Value, Value)>,
    keys: &mut Vec<Value>,
) -> VmResult<(Value, Value)> {
    if keyed {
        open_keyed(vm, source, opened, keys)?;
    } else {
        open_zip(vm, Value::object(source), opened)?;
    }
    if mode != LONGEST || padding_option.is_undefined() {
        return Ok((Value::UNDEFINED, Value::UNDEFINED));
    }
    if keyed {
        let values = new_array(vm)?;
        for (index, key) in keys.iter().enumerate() {
            let key = vm.property_key(*key, true)?;
            let value = vm.get_by_key(padding_option, key)?;
            store_element(vm, values, index as u32, value)?;
        }
        return Ok((Value::object(values), Value::UNDEFINED));
    }
    // The padding is read now, one value per iterator. An iterator that is still open after that
    // is closed, and the values past the end of the padding are undefined.
    let iterator = vm.get_iterator(padding_option)?;
    let next = next_method(vm, iterator)?;
    let values = new_array(vm)?;
    let mut exhausted = false;
    for index in 0..opened.len() as u32 {
        match step_value(vm, iterator, next)? {
            Some(value) => store_element(vm, values, index, value)?,
            None => {
                exhausted = true;
                break;
            }
        }
    }
    if !exhausted {
        close_normal(vm, iterator)?;
    }
    Ok((Value::object(values), Value::UNDEFINED))
}

/// Iterator.zip(iterables, options) and Iterator.zipKeyed(iterables, options): an iterator of one
/// value per iterable, or of one value per key.
pub(crate) fn zip(vm: &mut Vm, args: &[Value], keyed: bool) -> VmResult<Value> {
    let Some(source) = arg(args, 0).as_object() else {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator.zip argument is not an object"));
    };
    let (mode, padding_option) = zip_options(vm, arg(args, 1))?;
    let mut opened = Vec::new();
    let mut keys = Vec::new();
    let padding = match open_all(
        vm,
        source,
        keyed,
        mode,
        padding_option,
        &mut opened,
        &mut keys,
    ) {
        Ok(padding) => padding,
        Err(error) => {
            let reason = vm.thrown_value(error)?;
            for (iterator, _) in opened.iter().rev() {
                close_ignoring(vm, *iterator);
            }
            return Err(vm.throw_value(reason));
        }
    };
    let state = new_array(vm)?;
    set_slot(vm, state, Z_MODE, Value::number(mode))?;
    set_slot(vm, state, Z_COUNT, Value::number(opened.len() as f64))?;
    for (index, &(iterator, next)) in opened.iter().enumerate() {
        let base = Z_BASE + 3 * index as u32;
        set_slot(vm, state, base, iterator)?;
        set_slot(vm, state, base + 1, next)?;
        set_slot(vm, state, base + 2, Value::FALSE)?;
    }
    set_slot(vm, state, Z_PADDING, padding.0)?;
    if keyed {
        let key_array = new_array(vm)?;
        for (index, key) in keys.into_iter().enumerate() {
            store_element(vm, key_array, index as u32, key)?;
        }
        set_slot(vm, state, Z_KEYS, Value::object(key_array))?;
    }
    let record = new_record(vm, Value::UNDEFINED, Value::UNDEFINED)?;
    set_slot(vm, record, KIND, Value::number(ZIP))?;
    set_slot(vm, record, CALLBACK, Value::object(state))?;
    let proto = vm.realm.iterator_helper_proto;
    make_object(vm, proto, record)
}

/// The padding value of a zip iterator's `index`, which is read when that iterator is done in
/// `longest` mode. The padding values were read when the zip was made.
fn zip_padding(vm: &mut Vm, state: ObjRef, index: u32) -> VmResult<Value> {
    match slot(vm, state, Z_PADDING)?.as_object() {
        Some(values) => slot(vm, values, index),
        None => Ok(Value::UNDEFINED),
    }
}

/// The error of a strict zip whose iterators do not finish together. The open iterators close.
fn strict_mismatch(vm: &mut Vm, state: ObjRef, count: u32) -> Exn {
    let error = vm.throw_error(
        ErrorKind::Type,
        "Iterator.zip strict iterators finish at different times",
    );
    abort_zip(vm, state, count, error)
}

/// A strict zip whose first iterator is done: every other iterator must be done too, or it is an
/// error. Each is stepped once to check.
fn strict_rest(vm: &mut Vm, state: ObjRef, count: u32) -> VmResult<()> {
    for index in 1..count {
        let base = Z_BASE + 3 * index;
        let iterator = slot(vm, state, base)?;
        let next = slot(vm, state, base + 1)?;
        match step_value(vm, iterator, next) {
            Ok(None) => set_slot(vm, state, base + 2, Value::TRUE)?,
            Ok(Some(_)) => return Err(strict_mismatch(vm, state, count)),
            Err(error) => {
                set_slot(vm, state, base + 2, Value::TRUE)?;
                return Err(abort_zip(vm, state, count, error));
            }
        }
    }
    Ok(())
}

/// The result of one zip step: an array of the values, or an object keyed by the zipKeyed keys.
fn build_zip_result(vm: &mut Vm, state: ObjRef, values: Vec<Value>) -> VmResult<Value> {
    let keys = slot(vm, state, Z_KEYS)?;
    let Some(keys) = keys.as_object() else {
        let array = new_array(vm)?;
        for (position, value) in values.into_iter().enumerate() {
            store_element(vm, array, position as u32, value)?;
        }
        return Ok(Value::object(array));
    };
    let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    for (position, value) in values.into_iter().enumerate() {
        let key = slot(vm, keys, position as u32)?;
        match vm.property_key(key, true)? {
            Key::Index(index) => {
                vm.heap.set_element(object, index, value)?;
            }
            Key::Atom(atom) => {
                vm.heap
                    .add_property_with(object, atom, value, ATTR_DEFAULT)?;
            }
            Key::Absent => {}
        }
    }
    Ok(Value::object(object))
}

/// The next value of a zip. Its mode decides when the walk ends: `shortest` stops at the first
/// done iterator, `longest` pads each done iterator until all are done, and `strict` requires all
/// to finish together.
fn zip_step(vm: &mut Vm, record: ObjRef) -> VmResult<Option<Value>> {
    let state = slot(vm, record, CALLBACK)?
        .as_object()
        .ok_or(Exn(&Failure::Internal("zip state")))?;
    let mode = number_slot(vm, state, Z_MODE)?;
    let count = number_slot(vm, state, Z_COUNT)? as u32;
    if count == 0 {
        return Ok(None);
    }
    let mut values = Vec::new();
    values
        .try_reserve_exact(count as usize)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    let mut produced = false;
    for index in 0..count {
        let base = Z_BASE + 3 * index;
        if slot(vm, state, base + 2)? == Value::TRUE {
            match zip_padding(vm, state, index) {
                Ok(padding) => values.push(padding),
                Err(error) => return Err(abort_zip(vm, state, count, error)),
            }
            continue;
        }
        let iterator = slot(vm, state, base)?;
        let next = slot(vm, state, base + 1)?;
        match step_value(vm, iterator, next) {
            Ok(Some(value)) => {
                produced = true;
                values.push(value);
            }
            Ok(None) => {
                set_slot(vm, state, base + 2, Value::TRUE)?;
                if mode == SHORTEST {
                    close_zip(vm, state, count)?;
                    return Ok(None);
                }
                if mode == STRICT {
                    if index != 0 {
                        return Err(strict_mismatch(vm, state, count));
                    }
                    strict_rest(vm, state, count)?;
                    return Ok(None);
                }
                match zip_padding(vm, state, index) {
                    Ok(padding) => values.push(padding),
                    Err(error) => return Err(abort_zip(vm, state, count, error)),
                }
            }
            Err(error) => {
                set_slot(vm, state, base + 2, Value::TRUE)?;
                return Err(abort_zip(vm, state, count, error));
            }
        }
    }
    if mode == LONGEST && !produced {
        return Ok(None);
    }
    build_zip_result(vm, state, values).map(Some)
}

/// Closes a zip for return: its open iterators in reverse order.
fn close_zip_helper(vm: &mut Vm, record: ObjRef) -> VmResult<()> {
    let state = slot(vm, record, CALLBACK)?
        .as_object()
        .ok_or(Exn(&Failure::Internal("zip state")))?;
    let count = number_slot(vm, state, Z_COUNT)? as u32;
    close_zip(vm, state, count)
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
                .ok_or(Exn(&Failure::Internal("concat items")))?;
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

/// Up to so many helpers over each other are stepped by one [`run_chain`].
const CHAIN: usize = 8;

/// What the iterator that a helper is over has given it, or that the helper is to begin a step.
enum Below {
    Begin,
    Value(Value),
    Done,
    Error(Exn),
}

/// Whether `iterator` is a helper that [`run_chain`] knows, with the original `next`.
fn chained_record(vm: &mut Vm, iterator: Value, next: Value) -> VmResult<Option<ObjRef>> {
    let (Some(object), Some(next)) = (iterator.as_object(), next.as_object()) else {
        return Ok(None);
    };
    match vm.heap.object(next)?.kind {
        Kind::Native(id, realm)
            if realm == vm.realm_id && is_native(id, Native::IteratorHelperNext) => {}
        _ => return Ok(None),
    }
    let record = vm.heap.get_own(object, names::ITER_TARGET)?;
    let Some(record) = record.and_then(|record| record.as_object()) else {
        return Ok(None);
    };
    Ok((number_slot(vm, record, KIND)? <= DROP).then_some(record))
}

/// The next value of the iterator below a helper. A value that is `dropped` is not read.
fn step_source(vm: &mut Vm, record: ObjRef, dropped: bool) -> VmResult<Option<Value>> {
    let &mut [iterator, next, ..] = cells(vm, record)?;
    step_under(vm, iterator, next, dropped)
}

/// The next value of an iterator, inside [`Vm::with_entries`].
#[inline]
fn step_under(vm: &mut Vm, iterator: Value, next: Value, dropped: bool) -> VmResult<Option<Value>> {
    match vm.run_generator_step(iterator, next)? {
        Some(Paused::Yield(value)) => Ok(Some(value)),
        Some(Paused::Done(_)) => Ok(None),
        Some(Paused::Result(result)) if dropped => unless_done(vm, result),
        Some(Paused::Result(result)) => vm.iterator_result(result),
        None if dropped => step(vm, iterator, next),
        None => step_value(vm, iterator, next),
    }
}

/// Helpers of `map`, `filter`, `take` and `drop` that are over each other, from the outermost on,
/// and what they call. They take their steps in the one loop of [`step_chain`] instead of by
/// native calls from each to the next.
///
/// This is only valid inside the [`Vm::with_entries`] it is made in, where nothing moves.
struct Chain {
    links: [Link; CHAIN],
    count: usize,
}

#[derive(Clone, Copy)]
struct Link {
    record: ObjRef,
    work: Work,
}

/// What a helper of a [`Chain`] does with the values from below.
#[derive(Clone, Copy)]
enum Work {
    Map(Callback),
    Filter(Callback),
    Take,
    Drop,
}

impl Chain {
    fn from(vm: &mut Vm, first: ObjRef) -> VmResult<Self> {
        let unused = Link {
            record: first,
            work: Work::Take,
        };
        let mut chain = Self {
            links: [unused; CHAIN],
            count: 0,
        };
        let mut record = first;
        loop {
            let [iterator, next, kind, callback, ..] = *cells(vm, record)?;
            let work = match kind.as_number() {
                Some(MAP) => Work::Map(vm.callback(callback)?),
                Some(FILTER) => Work::Filter(vm.callback(callback)?),
                Some(TAKE) => Work::Take,
                Some(DROP) => Work::Drop,
                _ => return Err(Exn(&Failure::Internal("helper kind"))),
            };
            chain.links[chain.count] = Link { record, work };
            chain.count += 1;
            if chain.count == CHAIN {
                return Ok(chain);
            }
            match chained_record(vm, iterator, next)? {
                Some(below) => record = below,
                None => return Ok(chain),
            }
        }
    }
}

/// The next value of the helper of `first`, one that [`Chain`] knows.
fn run_chain(vm: &mut Vm, first: ObjRef) -> VmResult<Option<Value>> {
    let kept = vm.native_roots.len();
    vm.native_roots
        .try_reserve(1)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    vm.native_roots.push(Value::UNDEFINED);
    let result = vm.with_entries(|vm| {
        let chain = Chain::from(vm, first)?;
        step_chain(vm, &chain, kept)
    });
    vm.native_roots.truncate(kept);
    result
}

/// The steps of a [`walk`] between which nothing moves. Finding out what to call is done once for
/// all of them, and garbage that is older than them stays until their end.
const WALK_STEPS: usize = 64;

/// Gives `each` the values of an iterator until it has a result. The iterator, its `next` method,
/// the callback that `each` gets, and a place for a value of [`step_chain`] are the roots from
/// `at` on.
fn walk(
    vm: &mut Vm,
    at: usize,
    mut each: impl FnMut(&mut Vm, &Callback, Value) -> VmResult<Option<Value>>,
) -> VmResult<Option<Value>> {
    loop {
        vm.collect_before(&mut []);
        let end = vm.with_entries(|vm| {
            let [iterator, next, callback] = [0, 1, 2].map(|index| vm.native_roots[at + index]);
            let callback = vm.callback(callback)?;
            let chain = match chained_record(vm, iterator, next)? {
                Some(first) => Some(Chain::from(vm, first)?),
                None => None,
            };
            for _ in 0..WALK_STEPS {
                let value = match &chain {
                    Some(chain) => step_chain(vm, chain, at + 3)?,
                    None => step_under(vm, iterator, next, false)?,
                };
                let Some(value) = value else {
                    return Ok(Some(None));
                };
                if let Some(found) = each(vm, &callback, value)? {
                    return Ok(Some(Some(found)));
                }
                if vm.collection_is_due() {
                    break;
                }
            }
            Ok(None)
        })?;
        if let Some(end) = end {
            return Ok(end);
        }
    }
}

/// The cells of the record of a chained helper.
#[inline]
fn cells(vm: &mut Vm, record: ObjRef) -> VmResult<&mut [Value; INNER as usize]> {
    vm.heap
        .record_cells(record)
        .and_then(|cells| cells.first_chunk_mut())
        .ok_or(Exn(&Failure::Internal("helper record")))
}

/// Takes one from the count that `remaining` holds, which can be infinite.
#[inline]
fn count_down(remaining: &mut Value) -> bool {
    let left = remaining.as_number().unwrap_or(0.0);
    if left > 0.0 {
        *remaining = Value::number(left - 1.0);
    }
    left > 0.0
}

/// The next value of the first helper of `chain`. The root `kept` is for the value that a filter
/// decides about.
fn step_chain(vm: &mut Vm, chain: &Chain, kept: usize) -> VmResult<Option<Value>> {
    let links = &chain.links[..chain.count];
    let mut at = 0;
    let mut below = Below::Begin;
    // The helpers that drop the value they wait for, by their bits.
    let mut dropping = 0_u8;
    loop {
        let Link { record, work } = &links[at];
        let record = *record;
        let bit = 1 << at;
        let [iterator, _, _, _, counter, remaining, state] = cells(vm, record)?;
        // The end of a step of this helper, unless it needs another value from below.
        let step = match below {
            Below::Begin => match state.as_number().unwrap_or(STATE_DONE) {
                STATE_RUNNING => {
                    // It belongs to a caller of this function, which goes on with it.
                    let error = vm.throw_error(ErrorKind::Type, RUNNING_ERROR);
                    if at == 0 {
                        return Err(error);
                    }
                    at -= 1;
                    below = Below::Error(error);
                    continue;
                }
                STATE_DONE => Some(Ok(None)),
                _ => {
                    *state = Value::number(STATE_RUNNING);
                    if matches!(work, Work::Take) && !count_down(remaining) {
                        let iterator = *iterator;
                        Some(close_normal(vm, iterator).map(|()| None))
                    } else {
                        if matches!(work, Work::Drop) && count_down(remaining) {
                            dropping |= bit;
                        }
                        None
                    }
                }
            },
            Below::Done => Some(Ok(None)),
            Below::Error(error) => Some(Err(error)),
            Below::Value(value) => match work {
                Work::Take => Some(Ok(Some(value))),
                Work::Drop if dropping & bit == 0 => Some(Ok(Some(value))),
                Work::Drop => {
                    if !count_down(remaining) {
                        dropping &= !bit;
                    }
                    None
                }
                Work::Map(callback) | Work::Filter(callback) => {
                    let is_filter = matches!(work, Work::Filter(_));
                    let args = [value, *counter];
                    let iterator = *iterator;
                    *counter = Value::number(counter.as_number().unwrap_or(0.0) + 1.0);
                    if is_filter {
                        vm.native_roots[kept] = value;
                    }
                    match vm.run_callback(callback, &args) {
                        Ok(result) if !is_filter => Some(Ok(Some(result))),
                        Ok(result) if vm.to_boolean(result)? => {
                            Some(Ok(Some(vm.native_roots[kept])))
                        }
                        Ok(_) => None,
                        Err(error) => Some(Err(close_with_error(vm, iterator, error))),
                    }
                }
            },
        };
        let Some(step) = step else {
            if at + 1 < links.len() {
                at += 1;
                below = Below::Begin;
            } else {
                below = match step_source(vm, record, dropping & bit != 0) {
                    Ok(Some(value)) => Below::Value(value),
                    Ok(None) => Below::Done,
                    Err(error) => Below::Error(error),
                };
            }
            continue;
        };
        let state = if matches!(step, Ok(Some(_))) {
            STATE_YIELD
        } else {
            STATE_DONE
        };
        cells(vm, record)?[STATE as usize] = Value::number(state);
        if at == 0 {
            return step;
        }
        at -= 1;
        below = match step {
            Ok(Some(value)) => Below::Value(value),
            Ok(None) => Below::Done,
            Err(error) => Below::Error(error),
        };
    }
}

/// The next value of a lazy helper that [`run_chain`] does not know, or `None` once it is done. An
/// error ends the helper.
fn helper_step(vm: &mut Vm, record: ObjRef) -> VmResult<Option<Value>> {
    let kind = number_slot(vm, record, KIND)?;
    let iterator = slot(vm, record, ITERATOR)?;
    let next = slot(vm, record, NEXT)?;
    if kind == CHUNKS {
        return chunk_step(vm, record, iterator, next);
    }
    if kind == WINDOWS {
        return window_step(vm, record, iterator, next);
    }
    if kind == ZIP {
        return zip_step(vm, record);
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
            let mapped = match vm.call_unheld_now(
                callback,
                Value::UNDEFINED,
                &[value, Value::number(counter)],
            ) {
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
    let value = helper_next_value(vm, this)?;
    iter_result(vm, value.unwrap_or(Value::UNDEFINED), value.is_none())
}

/// What [`helper_next`] puts in its result object: a value, or `None` once the helper is done.
pub(crate) fn helper_next_value(vm: &mut Vm, this: Value) -> VmResult<Option<Value>> {
    let record = record_of(vm, this, "Iterator Helper.prototype.next")?;
    let state = number_slot(vm, record, STATE)?;
    if state == STATE_RUNNING {
        return Err(vm.throw_error(ErrorKind::Type, RUNNING_ERROR));
    }
    if state == STATE_DONE {
        return Ok(None);
    }
    if number_slot(vm, record, KIND)? <= DROP {
        return run_chain(vm, record);
    }
    set_slot(vm, record, STATE, Value::number(STATE_RUNNING))?;
    let step = helper_step(vm, record);
    let state = match step {
        Ok(Some(_)) => STATE_YIELD,
        _ => STATE_DONE,
    };
    set_slot(vm, record, STATE, Value::number(state))?;
    step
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
    let zip = number_slot(vm, record, KIND)? == ZIP;
    let iterator = slot(vm, record, ITERATOR)?;
    let inner = slot(vm, record, INNER)?;
    let closed = if zip {
        close_zip_helper(vm, record)
    } else {
        close_helper(vm, iterator, inner)
    };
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
    // The last is the value that is being looked at.
    let (kept, none) = (Value::UNDEFINED, Value::UNDEFINED);
    vm.with_roots(&[this, next, arg(args, 0), kept, none], |vm, at| {
        let mut counter = 0.0;
        walk(vm, at, |vm, callback, value| {
            vm.native_roots[at + 4] = value;
            let result = vm
                .run_callback(callback, &[value, Value::number(counter)])
                .map_err(|error| close_with_error(vm, vm.native_roots[at], error))?;
            counter += 1.0;
            let found = decide(vm, vm.native_roots[at + 4], result)?;
            if found.is_some() {
                close_normal(vm, vm.native_roots[at])?;
            }
            Ok(found)
        })
    })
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
    // The last is the result so far.
    let roots = [this, next, reducer, Value::UNDEFINED, arg(args, 1)];
    let mut started = args.len() >= 2;
    vm.with_roots(&roots, |vm, at| {
        let mut counter = 0.0;
        walk(vm, at, |vm, reducer, value| {
            vm.native_roots[at + 4] = if started {
                let step = [vm.native_roots[at + 4], value, Value::number(counter)];
                vm.run_callback(reducer, &step)
                    .map_err(|error| close_with_error(vm, vm.native_roots[at], error))?
            } else {
                value
            };
            started = true;
            counter += 1.0;
            Ok(None)
        })?;
        if started {
            return Ok(vm.native_roots[at + 4]);
        }
        Err(vm.throw_error(
            ErrorKind::Type,
            "Reduce of empty iterator with no initial value",
        ))
    })
}

pub(crate) fn to_array(vm: &mut Vm, this: Value) -> VmResult<Value> {
    require_object(vm, this, "toArray")?;
    let next = next_method(vm, this)?;
    let none = Value::UNDEFINED;
    vm.with_roots(&[this, next, none, none], |vm, at| {
        walk(vm, at, |vm, _, value| {
            vm.native_roots
                .try_reserve(1)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            vm.native_roots.push(value);
            Ok(None)
        })?;
        let items = vm.native_roots.split_off(at + 4);
        crate::builtins::array_of_values(vm, &items)
    })
}

/// Iterator: calling it directly throws, and a subclass gets the object it constructs.
pub(crate) fn constructor(vm: &mut Vm, construct: bool) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(ErrorKind::Type, "Constructor Iterator requires 'new'"));
    }
    // Iterator is abstract: `new Iterator()` names the constructor itself as new.target.
    let new_target = vm.native_new_target;
    if crate::builtins::is_native_value(vm, new_target, crate::builtins::Native::IteratorCtor) {
        return Err(vm.throw_error(ErrorKind::Type, "Iterator is an abstract class"));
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

/// The step that a caller of [`wrap_next`] would take with its result.
pub(crate) fn wrap_next_value(vm: &mut Vm, this: Value) -> VmResult<Option<Value>> {
    let record = record_of(vm, this, "next")?;
    let iterator = slot(vm, record, ITERATOR)?;
    let next = slot(vm, record, NEXT)?;
    vm.iterator_step(iterator, next)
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
    if number.is_finite() && number.fract() != 0.0 {
        return Err(vm.throw_error(ErrorKind::Type, "skippedElements must be an integer"));
    }
    if number == f64::NEG_INFINITY || number < 0.0 {
        return Err(vm.throw_error(ErrorKind::Range, "skippedElements must not be negative"));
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
    let heap_limit = vm.heap.stats().limit_bytes;
    let mut units = crate::string::TextBuilder::new();
    let mut first = true;
    while let Some(value) = step_value(vm, this, next)? {
        if !first {
            vm.charge_native_work(separator.len() as u64)?;
            append_join_units(&mut units, &separator, heap_limit)?;
        }
        first = false;
        if !value.is_nullish() {
            match vm.coerce_js_string(value) {
                Ok(text) => {
                    vm.charge_native_work(text.len() as u64)?;
                    append_join_units(&mut units, &text, heap_limit)?;
                }
                Err(error) => return Err(close_with_error(vm, this, error)),
            }
        }
    }
    vm.built_value(units)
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
            Some(value) => vm.push_within(&mut items, value)?,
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
        .ok_or(Exn(&Failure::Internal("window buffer")))?;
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
    let mut items = Vec::new();
    items
        .try_reserve_exact(count)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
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

/// `%AsyncIteratorPrototype%[Symbol.asyncDispose]`: a promise for the result of `return()`, which
/// fulfills with undefined once that result settles. An abrupt step rejects it.
pub(crate) fn async_dispose(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    let returned = match return_method(vm, this) {
        Ok(Some(method)) => vm
            .call_value(method, this, &[])
            .and_then(|result| crate::promise::resolve_value(vm, result))
            .map(Some),
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    };
    match returned {
        Ok(Some(result)) => {
            let unwrap = vm.bound_native(Native::Noop, Value::UNDEFINED, &[])?;
            vm.perform_then(result, unwrap, Value::UNDEFINED, Value::object(promise))?;
        }
        Ok(None) => vm.resolve_promise(promise, Value::UNDEFINED)?,
        Err(error) => {
            let reason = vm.thrown_value(error)?;
            vm.settle_promise(promise, crate::promise::REJECTED, reason)?;
        }
    }
    Ok(Value::object(promise))
}
