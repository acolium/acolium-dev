//! The methods of %TypedArray%.prototype and the statics of %TypedArray%.

use crate::builtins::{
    Merge, Work, append_join_units, append_number, arg, array_rounds, call_back, next_element,
    step_args, step_none, to_object_value,
};
use crate::ops::Key;
use crate::string::{JsStr, TextBuilder};
use crate::typed_array::{
    Element, Numeric, View, allocate_buffer, buffer_immutable, convert, plain_get, plain_set, view,
};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Rounds, Vm, VmResult};

/// ValidateTypedArray: the receiver must be a typed array whose buffer is in bounds. Its length is
/// returned with the view.
pub(crate) fn validate(vm: &mut Vm, this: Value, method: &str) -> VmResult<(View, usize)> {
    let view = vm.typed_array_view(this, method)?;
    match view.length(vm)? {
        Some(length) => Ok((view, length)),
        None => {
            let message = format!("{method} called on a detached or out-of-bounds typed array");
            Err(vm.throw_error(ErrorKind::Type, &message))
        }
    }
}

/// ValidateTypedArray with write access: as `validate`, but an immutable buffer is a TypeError
/// before the bounds are checked.
pub(crate) fn validate_write(vm: &mut Vm, this: Value, method: &str) -> VmResult<(View, usize)> {
    let view = vm.typed_array_view(this, method)?;
    reject_immutable(vm, &view, method)?;
    validate(vm, this, method)
}

/// A TypeError when the view's buffer is immutable, for a method that writes to it.
pub(crate) fn reject_immutable(vm: &mut Vm, view: &View, method: &str) -> VmResult<()> {
    if buffer_immutable(vm, view.buffer)? {
        let message = format!("{method} cannot write to an immutable buffer");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    Ok(())
}

/// ToIntegerOrInfinity of an argument, with NaN as zero.
fn integer(vm: &mut Vm, value: Value) -> VmResult<f64> {
    if value.is_undefined() {
        return Ok(0.0);
    }
    let number = vm.coerce_number(value)?;
    Ok(crate::string::to_integer(number))
}

/// A relative index clamped to [0, length]: a negative value counts from the end.
fn relative(vm: &mut Vm, value: Value, length: usize, default: usize) -> VmResult<usize> {
    if value.is_undefined() {
        return Ok(default);
    }
    let number = integer(vm, value)?;
    let length = length as f64;
    Ok(if number < 0.0 {
        (length + number).max(0.0) as usize
    } else {
        number.min(length) as usize
    })
}

/// The element values of a view, read in order.
fn read_all(vm: &mut Vm, view: &View, length: usize) -> VmResult<Vec<Value>> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(length)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    view.read_run(vm, 0, length, &mut values)?;
    Ok(values)
}

/// A new typed array of the same element type, over a new buffer of `length` elements.
fn allocate_same(vm: &mut Vm, element: Element, length: usize) -> VmResult<ObjRef> {
    let proto = vm.realm.typed_protos[usize::from(element.index())];
    let bytes = length
        .checked_mul(element.size())
        .ok_or_else(|| vm.throw_error(ErrorKind::Range, "Invalid typed array length"))?;
    let buffer_proto = vm.realm.array_buffer_proto;
    let buffer = allocate_buffer(vm, bytes, None, buffer_proto, false)?;
    vm.new_typed_array(element, buffer, 0, Some(length), proto)
}

/// TypedArraySpeciesCreate: the constructor the exemplar's species names, called with `args`. The
/// result must be a typed array of the same content type.
fn species_create(vm: &mut Vm, exemplar: &View, args: &[Value], write: bool) -> VmResult<ObjRef> {
    let default = vm.realm.typed_ctors[usize::from(exemplar.element.index())];
    let exemplar_value = Value::object(exemplar.object);
    let constructor_name = vm.heap.intern_str("constructor")?;
    let mut constructor = vm.get_named_uncached(exemplar_value, constructor_name)?;
    let species = if constructor.is_undefined() {
        Value::object(default)
    } else {
        if constructor.as_object().is_none() {
            return Err(
                vm.throw_error(ErrorKind::Type, "The constructor property is not an object")
            );
        }
        let picked = vm.get_by_key(constructor, Key::Atom(crate::heap::names::SPECIES))?;
        if picked.is_nullish() {
            Value::object(default)
        } else {
            picked
        }
    };
    if !vm.is_constructor(species) {
        return Err(vm.throw_error(ErrorKind::Type, "species is not a constructor"));
    }
    constructor = species;
    let result = vm.construct_value(constructor, args)?;
    let Some(object) = result.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "species constructor did not return a typed array",
        ));
    };
    let result_view = view(vm, object)?.ok_or_else(|| {
        vm.throw_error(
            ErrorKind::Type,
            "species constructor did not return a typed array",
        )
    })?;
    if write {
        reject_immutable(vm, &result_view, "TypedArraySpeciesCreate")?;
    }
    let Some(length) = result_view.length(vm)? else {
        return Err(vm.throw_error(ErrorKind::Type, "species result is detached"));
    };
    if result_view.element.is_bigint() != exemplar.element.is_bigint() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Content types of the typed arrays do not match",
        ));
    }
    if args.len() == 1 {
        if let Some(wanted) = args[0].as_number() {
            if (length as f64) < wanted {
                return Err(vm.throw_error(ErrorKind::Type, "species result is too short"));
            }
        }
    }
    Ok(object)
}

/// Calls `callback` with each element, the index and the receiver.
fn callback_arg(vm: &mut Vm, args: &[Value], method: &str) -> VmResult<Value> {
    let callback = arg(args, 0);
    if !vm.is_callable(callback) {
        let message = format!("{method} callback is not a function");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    Ok(callback)
}

/// `at`.
pub(crate) fn at(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.at")?;
    let relative_index = integer(vm, arg(args, 0))?;
    let index = if relative_index >= 0.0 {
        relative_index
    } else {
        length as f64 + relative_index
    };
    if index < 0.0 || index >= length as f64 {
        return Ok(Value::UNDEFINED);
    }
    view.get(vm, index as usize)
}

/// `copyWithin`.
pub(crate) fn copy_within(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate_write(vm, this, "%TypedArray%.prototype.copyWithin")?;
    let to = relative(vm, arg(args, 0), length, 0)?;
    let from = relative(vm, arg(args, 1), length, 0)?;
    let end = relative(vm, arg(args, 2), length, length)?;

    // ToIntegerOrInfinity can invoke user code, including resizing the buffer.
    // A fixed-length view may now be out of bounds; a length-tracking view
    // remains valid but has fewer present integer-indexed properties.
    let current_length = view.length(vm)?.ok_or_else(|| {
        vm.throw_error(
            ErrorKind::Type,
            "%TypedArray%.prototype.copyWithin called on a detached or out-of-bounds typed array",
        )
    })?;
    let count = end.saturating_sub(from).min(length - to);
    // A source index lost to resizing is absent, not an undefined element. CopyWithin deletes the
    // target in that case, which is a no-op for integer-indexed typed-array properties.
    let present = current_length.saturating_sub(from);
    view.copy_elements(vm, from, count.min(present), &view, to)?;
    Ok(Value::object(view.object))
}

/// Calls the callback for each index in order, with each index's value, until `stop` says so.
fn walk(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    method: &str,
    reverse: bool,
    stop: &dyn Fn(bool) -> bool,
) -> VmResult<Option<(usize, Value, bool)>> {
    let (_, length) = validate(vm, this, method)?;
    let callback = callback_arg(vm, args, method)?;
    let this_arg = arg(args, 1);
    let step = match (reverse, stop(false), stop(true)) {
        (true, ..) => step_find_last,
        (false, false, false) => step_for_each,
        (false, false, true) => step_while::<false>,
        (false, true, _) => step_while::<true>,
    };
    vm.with_roots(&[this, callback, this_arg, Value::UNDEFINED], |vm, at| {
        let mut rounds = array_rounds(step, at, length as u64, reverse);
        let mut first = true;
        while next_element(&mut rounds, first, reverse) {
            first = false;
            let value = root_element(vm, at, rounds.index as usize)?;
            // A BigInt element is made by the read, so it is kept where a collection finds it.
            vm.native_roots[at + 3] = value;
            let result = call_back(vm, &mut rounds, &[value])?;
            let value = vm.native_roots[at + 3];
            let truthy = vm.to_boolean(result)?;
            if stop(truthy) {
                return Ok(Some((rounds.index as usize, value, truthy)));
            }
        }
        Ok(None)
    })
}

/// The view of the typed array at `at` in the native roots.
fn root_view(vm: &mut Vm, at: usize) -> VmResult<View> {
    let object = vm.native_roots[at]
        .as_object()
        .ok_or(Exn(&Failure::Internal("typed array")))?;
    view_of(vm, object)
}

/// The element `index` of the typed array at `at` in the native roots, or undefined.
fn root_element(vm: &mut Vm, at: usize, index: usize) -> VmResult<Value> {
    if let (Some(object), Ok(index)) = (vm.native_roots[at].as_object(), u32::try_from(index)) {
        let value = plain_get(vm, vm.heap.object(object)?, index);
        if !value.is_hole() {
            return Ok(value);
        }
    }
    root_view(vm, at)?.get(vm, index)
}

/// Goes to the next element of a [`Rounds`] step and gives it, unless the array lost its buffer.
fn step_element(vm: &mut Vm, rounds: &mut Rounds, reverse: bool) -> Option<Value> {
    if rounds.left == 0 {
        return None;
    }
    let next = if reverse {
        rounds.index - 1
    } else {
        rounds.index + 1
    };
    let value = root_element(vm, rounds.at, next as usize).ok()?;
    rounds.index = next;
    rounds.left -= 1;
    Some(value)
}

fn step_for_each(vm: &mut Vm, rounds: &mut Rounds, _: Value, args: &mut [Value; 4]) -> usize {
    let Some(value) = step_element(vm, rounds, false) else {
        return 0;
    };
    vm.native_roots[rounds.at + 3] = value;
    step_args(vm, rounds, value, args)
}

/// For a method that goes on while the verdict is `GO`.
fn step_while<const GO: bool>(
    vm: &mut Vm,
    rounds: &mut Rounds,
    verdict: Value,
    args: &mut [Value; 4],
) -> usize {
    if vm.to_boolean(verdict) != Ok(GO) {
        return 0;
    }
    step_for_each(vm, rounds, verdict, args)
}

fn step_find_last(
    vm: &mut Vm,
    rounds: &mut Rounds,
    verdict: Value,
    args: &mut [Value; 4],
) -> usize {
    if vm.to_boolean(verdict) != Ok(false) {
        return 0;
    }
    let Some(value) = step_element(vm, rounds, true) else {
        return 0;
    };
    vm.native_roots[rounds.at + 3] = value;
    step_args(vm, rounds, value, args)
}

/// For a map whose callback gives a Number for an array of Numbers.
fn step_map(vm: &mut Vm, rounds: &mut Rounds, result: Value, args: &mut [Value; 4]) -> usize {
    if result.as_number().is_none() {
        return 0;
    }
    let index = rounds.index as usize;
    let Some(value) = step_element(vm, rounds, false) else {
        return 0;
    };
    if let (Some(mapped), Some(number), Ok(index)) = (
        vm.native_roots[rounds.at + 3].as_object(),
        result.as_number(),
        u32::try_from(index),
    ) {
        if plain_set(vm, mapped, index, number) {
            return step_args(vm, rounds, value, args);
        }
    }
    let stored = root_view(vm, rounds.at + 3).and_then(|mapped| {
        if mapped.element.is_bigint() {
            return Ok(false);
        }
        let converted = convert(vm, mapped.element, result)?;
        mapped.store(vm, index, &converted)?;
        Ok(true)
    });
    if stored != Ok(true) {
        return 0;
    }
    step_args(vm, rounds, value, args)
}

fn step_reduce<const REVERSE: bool>(
    vm: &mut Vm,
    rounds: &mut Rounds,
    result: Value,
    args: &mut [Value; 4],
) -> usize {
    let Some(value) = step_element(vm, rounds, REVERSE) else {
        return 0;
    };
    let position = Value::number(rounds.index as f64);
    *args = [result, value, position, vm.native_roots[rounds.at]];
    4
}

pub(crate) fn every(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk(
        vm,
        this,
        args,
        "%TypedArray%.prototype.every",
        false,
        &|truthy| !truthy,
    )?;
    Ok(Value::bool(found.is_none()))
}

pub(crate) fn some(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk(
        vm,
        this,
        args,
        "%TypedArray%.prototype.some",
        false,
        &|truthy| truthy,
    )?;
    Ok(Value::bool(found.is_some()))
}

pub(crate) fn find(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk(
        vm,
        this,
        args,
        "%TypedArray%.prototype.find",
        false,
        &|truthy| truthy,
    )?;
    Ok(found.map_or(Value::UNDEFINED, |(_, value, _)| value))
}

pub(crate) fn find_index(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk(
        vm,
        this,
        args,
        "%TypedArray%.prototype.findIndex",
        false,
        &|truthy| truthy,
    )?;
    Ok(Value::number(
        found.map_or(-1.0, |(index, _, _)| index as f64),
    ))
}

pub(crate) fn find_last(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk(
        vm,
        this,
        args,
        "%TypedArray%.prototype.findLast",
        true,
        &|truthy| truthy,
    )?;
    Ok(found.map_or(Value::UNDEFINED, |(_, value, _)| value))
}

pub(crate) fn find_last_index(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let found = walk(
        vm,
        this,
        args,
        "%TypedArray%.prototype.findLastIndex",
        true,
        &|truthy| truthy,
    )?;
    Ok(Value::number(
        found.map_or(-1.0, |(index, _, _)| index as f64),
    ))
}

pub(crate) fn for_each(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    walk(
        vm,
        this,
        args,
        "%TypedArray%.prototype.forEach",
        false,
        &|_| false,
    )?;
    Ok(Value::UNDEFINED)
}

/// `map`: a species-created array holds each callback result.
pub(crate) fn map(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.map")?;
    let callback = callback_arg(vm, args, "%TypedArray%.prototype.map")?;
    let this_arg = arg(args, 1);
    let result = species_create(vm, &view, &[Value::number(length as f64)], true)?;
    let roots = [this, callback, this_arg, Value::object(result)];
    vm.with_roots(&roots, |vm, at| {
        let mut rounds = array_rounds(step_map, at, length as u64, false);
        let mut first = true;
        while next_element(&mut rounds, first, false) {
            first = false;
            let value = root_element(vm, at, rounds.index as usize)?;
            let mapped = call_back(vm, &mut rounds, &[value])?;
            let result_view = root_view(vm, at + 3)?;
            let converted = convert(vm, result_view.element, mapped)?;
            result_view.store(vm, rounds.index as usize, &converted)?;
        }
        Ok(vm.native_roots[at + 3])
    })
}

fn view_of(vm: &mut Vm, object: ObjRef) -> VmResult<View> {
    view(vm, object)?.ok_or_else(|| {
        vm.throw_error(
            ErrorKind::Type,
            "TypedArray constructor or species must return a typed array",
        )
    })
}

/// `filter`: a species-created array of the elements the callback keeps.
pub(crate) fn filter(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (_, length) = validate(vm, this, "%TypedArray%.prototype.filter")?;
    let callback = callback_arg(vm, args, "%TypedArray%.prototype.filter")?;
    let this_arg = arg(args, 1);
    let (kept, this) = vm.with_roots(&[this, callback, this_arg], |vm, at| {
        let mut rounds = array_rounds(step_none, at, length as u64, false);
        let mut first = true;
        while next_element(&mut rounds, first, false) {
            first = false;
            let value = root_element(vm, at, rounds.index as usize)?;
            vm.native_roots
                .try_reserve(1)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            vm.native_roots.push(value);
            let result = call_back(vm, &mut rounds, &[value])?;
            if !vm.to_boolean(result)? {
                vm.native_roots.pop();
            }
        }
        Ok((vm.native_roots.split_off(at + 3), vm.native_roots[at]))
    })?;
    let view = vm.typed_array_view(this, "%TypedArray%.prototype.filter")?;
    let result = species_create(vm, &view, &[Value::number(kept.len() as f64)], true)?;
    let result_view = view_of(vm, result)?;
    result_view.store_run(vm, 0, &kept)?;
    Ok(Value::object(result))
}

/// `reduce` and `reduceRight`.
fn reduce_with(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    method: &str,
    reverse: bool,
) -> VmResult<Value> {
    let (_, length) = validate(vm, this, method)?;
    let callback = callback_arg(vm, args, method)?;
    let roots = [this, callback, Value::UNDEFINED, arg(args, 1)];
    let mut started = args.len() >= 2;
    let step = if reverse {
        step_reduce::<true>
    } else {
        step_reduce::<false>
    };
    vm.with_roots(&roots, |vm, at| {
        let mut rounds = array_rounds(step, at, length as u64, reverse);
        let mut first = true;
        while next_element(&mut rounds, first, reverse) {
            first = false;
            let value = root_view(vm, at)?.get(vm, rounds.index as usize)?;
            vm.native_roots[at + 3] = if started {
                call_back(vm, &mut rounds, &[vm.native_roots[at + 3], value])?
            } else {
                value
            };
            started = true;
        }
        if started {
            return Ok(vm.native_roots[at + 3]);
        }
        Err(vm.throw_error(
            ErrorKind::Type,
            "Reduce of empty array with no initial value",
        ))
    })
}

pub(crate) fn reduce(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    reduce_with(vm, this, args, "%TypedArray%.prototype.reduce", false)
}

pub(crate) fn reduce_right(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    reduce_with(vm, this, args, "%TypedArray%.prototype.reduceRight", true)
}

/// `fill(value, start, end)`.
pub(crate) fn fill(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate_write(vm, this, "%TypedArray%.prototype.fill")?;
    let value = convert(vm, view.element, arg(args, 0))?;
    let start = relative(vm, arg(args, 1), length, 0)?;
    let end = relative(vm, arg(args, 2), length, length)?;
    // Conversion of the value and bounds can resize/detach the backing
    // buffer. Fixed-length views must be revalidated before any writes.
    if view.length(vm)?.is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "%TypedArray%.prototype.fill called on a detached or out-of-bounds typed array",
        ));
    }
    view.fill_run(vm, start, end, &value)?;
    Ok(Value::object(view.object))
}

/// `includes` (SameValueZero) and `indexOf` (strict equality).
fn search(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    method: &str,
    same_value_zero: bool,
) -> VmResult<Option<usize>> {
    let (view, length) = validate(vm, this, method)?;
    if length == 0 {
        return Ok(None);
    }
    let start = relative(vm, arg(args, 1), length, 0)?;
    let needle = arg(args, 0);
    if let Some(number) = needle.as_number() {
        let found = view.find_run(vm, number, (start, length), same_value_zero, false)?;
        if let Some(found) = found {
            return Ok(found);
        }
    }
    for index in start..length {
        vm.tick()?;
        let value = view.get(vm, index)?;
        // Integer-indexed arrays never contain undefined elements. A resized
        // or detached buffer makes these indices absent; indexOf skips them,
        // whereas includes deliberately uses SameValueZero(Get(...), needle).
        if !same_value_zero && value.is_undefined() {
            continue;
        }
        let equal = if same_value_zero {
            match (value.as_number(), needle.as_number()) {
                (Some(x), Some(y)) if x.is_nan() && y.is_nan() => true,
                _ => vm.strict_equals(value, needle)?,
            }
        } else {
            vm.strict_equals(value, needle)?
        };
        if equal {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

pub(crate) fn includes(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    Ok(Value::bool(
        search(vm, this, args, "%TypedArray%.prototype.includes", true)?.is_some(),
    ))
}

pub(crate) fn index_of(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    Ok(Value::number(
        search(vm, this, args, "%TypedArray%.prototype.indexOf", false)?
            .map_or(-1.0, |index| index as f64),
    ))
}

/// `lastIndexOf`: searches downward from `fromIndex`.
pub(crate) fn last_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.lastIndexOf")?;
    if length == 0 {
        return Ok(Value::number(-1.0));
    }
    let from = if args.len() >= 2 {
        let number = integer(vm, args[1])?;
        if number < 0.0 {
            length as f64 + number
        } else {
            number.min(length as f64 - 1.0)
        }
    } else {
        length as f64 - 1.0
    };
    if from < 0.0 {
        return Ok(Value::number(-1.0));
    }
    let needle = arg(args, 0);
    let mut index = from as usize;
    if let Some(number) = needle.as_number() {
        if let Some(found) = view.find_run(vm, number, (0, index + 1), false, true)? {
            return Ok(Value::number(found.map_or(-1.0, |index| index as f64)));
        }
    }
    loop {
        vm.tick()?;
        let value = view.get(vm, index)?;
        if !value.is_undefined() && vm.strict_equals(value, needle)? {
            return Ok(Value::number(index as f64));
        }
        if index == 0 {
            return Ok(Value::number(-1.0));
        }
        index -= 1;
    }
}

/// `join(separator)`.
pub(crate) fn join(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.join")?;
    let separator = if arg(args, 0).is_undefined() {
        JsStr::from_str_lossless(",")
    } else {
        vm.coerce_js_string(arg(args, 0))?
    };
    let heap_limit = vm.heap.stats().limit_bytes;
    let mut units = TextBuilder::new();
    let mut work = Work::new();
    for index in 0..length {
        work.add(vm, 1)?;
        if index > 0 {
            work.add(vm, separator.len())?;
            append_join_units(&mut units, &separator, heap_limit)?;
        }
        let value = view.get(vm, index)?;
        // Join converts null/undefined (including elements lost to a shrink)
        // to the empty string. Other values use ToString.
        if let Some(number) = value.as_number() {
            append_number(&mut units, number, heap_limit)?;
        } else if !value.is_nullish() {
            let text = vm.coerce_js_string(value)?;
            append_join_units(&mut units, &text, heap_limit)?;
        }
    }
    work.finish(vm)?;
    vm.built_value(units)
}

/// `toLocaleString`: each element's `toLocaleString`, joined with commas. With Intl, it passes on
/// its arguments.
pub(crate) fn to_locale_string(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (_, length) = validate(vm, this, "%TypedArray%.prototype.toLocaleString")?;
    // Element ToLocaleString is observable. It can invoke JS, resize/detach the
    // receiver and trigger moving GC. Retain the receiver and intermediate
    // results in traced roots, rather than caching a stale View across calls.
    let base = vm.native_roots.len();
    vm.native_roots
        .try_reserve(3)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    vm.native_roots.push(this);
    let result = (|| {
        let name = vm.heap.intern_str("toLocaleString")?;
        let heap_limit = vm.heap.stats().limit_bytes;
        let mut units = TextBuilder::new();
        let mut work = Work::new();
        for index in 0..length {
            work.add(vm, 1)?;
            if index > 0 {
                units.push_unit(',' as u16).ok_or(Exn::OUT_OF_MEMORY)?;
            }
            let receiver = vm.native_roots[base];
            let view = vm.typed_array_view(receiver, "%TypedArray%.prototype.toLocaleString")?;
            let value = view.get(vm, index)?;
            // A shrunken buffer yields undefined at absent indices. The array
            // algorithm treats undefined and null as empty output fields.
            if value.is_nullish() {
                continue;
            }
            vm.native_roots.push(value);
            let value = vm.native_roots[base + 1];
            let method = vm.get_named_uncached(value, name)?;
            if !vm.is_callable(method) {
                return Err(vm.throw_error(ErrorKind::Type, "toLocaleString is not callable"));
            }
            let value = vm.native_roots[base + 1];
            let rendered = if vm.realm.has_intl() {
                vm.call_value(method, value, &[arg(args, 0), arg(args, 1)])?
            } else {
                vm.call_value(method, value, &[])?
            };
            vm.native_roots.push(rendered);
            let rendered = vm.native_roots[base + 2];
            let text = vm.coerce_js_string(rendered)?;
            work.add(vm, text.len())?;
            append_join_units(&mut units, &text, heap_limit)?;
            vm.native_roots.truncate(base + 1);
        }
        work.finish(vm)?;
        vm.built_value(units)
    })();
    vm.native_roots.truncate(base);
    result
}

/// `reverse`, in place.
pub(crate) fn reverse(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let (view, length) = validate_write(vm, this, "%TypedArray%.prototype.reverse")?;
    view.reverse_run(vm, length)?;
    Ok(Value::object(view.object))
}

/// `set(source, offset)`.
pub(crate) fn set(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let target = vm.typed_array_view(this, "%TypedArray%.prototype.set")?;
    reject_immutable(vm, &target, "%TypedArray%.prototype.set")?;
    let offset = integer(vm, arg(args, 1))?;
    if offset < 0.0 {
        return Err(vm.throw_error(ErrorKind::Range, "offset is out of bounds"));
    }
    let Some(target_length) = target.length(vm)? else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "set called on a detached or out-of-bounds typed array",
        ));
    };
    let source = arg(args, 0);
    if let Some(source_object) = source.as_object() {
        if let Some(from) = view(vm, source_object)? {
            let Some(from_length) = from.length(vm)? else {
                return Err(vm.throw_error(ErrorKind::Type, "source is detached or out of bounds"));
            };
            if from.element.is_bigint() != target.element.is_bigint() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Content types of the typed arrays do not match",
                ));
            }
            if from_length as f64 + offset > target_length as f64 {
                return Err(vm.throw_error(ErrorKind::Range, "offset is out of bounds"));
            }
            if from.element == target.element {
                from.copy_elements(vm, 0, from_length, &target, offset as usize)?;
                return Ok(Value::UNDEFINED);
            }
            // Views may overlap the same buffer: capture the source before any write.
            let values = read_all(vm, &from, from_length)?;
            target.store_run(vm, offset as usize, &values)?;
            return Ok(Value::UNDEFINED);
        }
    }
    // An array-like source is not snapshotted. Each Get, conversion and Set must
    // precede the next Get, since getters can observe earlier target writes.
    let object = to_object_value(vm, source)?;
    let length_value = vm.get_named_uncached(object, crate::heap::names::LENGTH)?;
    let length = vm.coerce_number(length_value)?;
    let length = if length.is_nan() {
        0.0
    } else {
        length.trunc().max(0.0)
    };
    if length + offset > target_length as f64 {
        return Err(vm.throw_error(ErrorKind::Range, "offset is out of bounds"));
    }
    target.store_array_like(vm, offset as usize, object, length as usize)?;
    Ok(Value::UNDEFINED)
}

/// `slice(start, end)`: a species-created array of the window's elements.
pub(crate) fn slice(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.slice")?;
    let start = relative(vm, arg(args, 0), length, 0)?;
    let end = relative(vm, arg(args, 1), length, length)?;
    let count = end.saturating_sub(start);
    let result = species_create(vm, &view, &[Value::number(count as f64)], true)?;
    if count > 0 {
        let (_, current) = validate(vm, this, "%TypedArray%.prototype.slice")?;
        let source_end = end.min(current);
        let result_view = view_of(vm, result)?;
        if result_view.element == view.element {
            let present = source_end.saturating_sub(start);
            // The bytes are copied in ascending order: a result that overlaps the source ahead of
            // `start` repeats the elements already copied.
            let ahead = result_view.buffer == view.buffer
                && result_view.offset > view.offset + start * view.element.size();
            if !ahead {
                view.copy_elements(vm, start, present, &result_view, 0)?;
                return Ok(Value::object(result));
            }
            let room = result_view.length(vm)?.unwrap_or(0);
            for offset in 0..present.min(room) {
                vm.tick()?;
                view.copy_element(vm, start + offset, &result_view, offset)?;
            }
            return Ok(Value::object(result));
        }
        // Each element is read after the one before it is stored, which it may overlap.
        for (offset, index) in (start..source_end).enumerate() {
            vm.tick()?;
            let value = view.get(vm, index)?;
            let converted = convert(vm, result_view.element, value)?;
            result_view.store(vm, offset, &converted)?;
        }
    }
    Ok(Value::object(result))
}

/// `subarray(begin, end)`: a view of the same buffer.
pub(crate) fn subarray(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let view = vm.typed_array_view(this, "%TypedArray%.prototype.subarray")?;
    let source_length = view.length(vm)?.unwrap_or(0);
    let begin = relative(vm, arg(args, 0), source_length, 0)?;
    let size = view.element.size();
    let begin_offset = view.offset + begin * size;
    let mut arguments = vec![
        Value::object(view.buffer),
        Value::number(begin_offset as f64),
    ];
    if view.fixed.is_some() || !arg(args, 1).is_undefined() {
        let end = relative(vm, arg(args, 1), source_length, source_length)?;
        arguments.push(Value::number(end.saturating_sub(begin) as f64));
    }
    let object = species_create(vm, &view, &arguments, false)?;
    Ok(Value::object(object))
}

/// `sort(comparefn)`: a stable sort, in place. The default order is numeric, with NaN last.
pub(crate) fn sort(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let comparator = arg(args, 0);
    if !comparator.is_undefined() && !vm.is_callable(comparator) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "The comparison function must be either a function or undefined",
        ));
    }
    let (view, length) = validate_write(vm, this, "%TypedArray%.prototype.sort")?;
    if comparator.is_undefined() && view.sort_run(vm, length)? {
        return Ok(this);
    }
    let values = read_all(vm, &view, length)?;
    let mut target = this;
    let sorted = sorted_values(vm, values, comparator, &mut target)?;
    let view = vm.typed_array_view(target, "%TypedArray%.prototype.sort")?;
    view.store_run(vm, 0, &sorted)?;
    Ok(target)
}

/// The values in sorted order, by the comparator or by the default numeric order. `target` is what
/// the caller will write to, which can move.
pub(crate) fn sorted_values(
    vm: &mut Vm,
    values: Vec<Value>,
    comparator: Value,
    target: &mut Value,
) -> VmResult<Vec<Value>> {
    if comparator.is_undefined() {
        // Sort the values directly: sorting (value, value) pairs and then collecting
        // the second copy held the equivalent data in two extra heap vectors.
        let mut values = values;
        vm.need(values.len() * size_of::<Value>())?;
        vm.charge_native_work(values.len() as u64 * 8)?;
        values.sort_by(|left, right| default_order(vm, *left, *right));
        return Ok(values);
    }
    let count = values.len();
    let merge = Merge::new(count);
    let mut roots = values;
    roots.try_reserve_exact(2).map_err(|_| Exn::OUT_OF_MEMORY)?;
    roots.extend_from_slice(&[comparator, *target]);
    let (values, merge) = vm.with_roots(&roots, |vm, at| {
        let merge = crate::builtins::sort_roots(vm, merge, at, at + count)?;
        *target = vm.native_roots[at + count + 1];
        Ok((vm.native_roots.split_off(at), merge))
    })?;
    let order = merge.order.iter();
    Ok(order.map(|&index| values[index as usize]).collect())
}

/// The default order of typed array elements: numbers by value, with -0 before +0 and NaN last,
/// and BigInts by value.
fn default_order(vm: &mut Vm, left: Value, right: Value) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    if let (Some(x), Some(y)) = (left.as_number(), right.as_number()) {
        return match (x.is_nan(), y.is_nan()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            _ => {
                if x < y {
                    Ordering::Less
                } else if x > y {
                    Ordering::Greater
                } else if x == 0.0 && y == 0.0 {
                    x.is_sign_positive().cmp(&y.is_sign_positive())
                } else {
                    Ordering::Equal
                }
            }
        };
    }
    match (vm.read_bigint(left), vm.read_bigint(right)) {
        (Ok(x), Ok(y)) => x.compare(&y),
        _ => Ordering::Equal,
    }
}

/// `toReversed`, `toSorted` and `with`: a new array of the same element type.
pub(crate) fn to_reversed(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.toReversed")?;
    let copy = copy_of(vm, &view, length)?;
    copy.reverse_run(vm, length)?;
    Ok(Value::object(copy.object))
}

pub(crate) fn to_sorted(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let comparator = arg(args, 0);
    if !comparator.is_undefined() && !vm.is_callable(comparator) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "The comparison function must be either a function or undefined",
        ));
    }
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.toSorted")?;
    if comparator.is_undefined() {
        let copy = copy_of(vm, &view, length)?;
        if copy.sort_run(vm, length)? {
            return Ok(Value::object(copy.object));
        }
    }
    let values = read_all(vm, &view, length)?;
    let mut unused = Value::UNDEFINED;
    let sorted = sorted_values(vm, values, comparator, &mut unused)?;
    store_new(vm, view.element, sorted)
}

pub(crate) fn with(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (view, length) = validate(vm, this, "%TypedArray%.prototype.with")?;
    let relative_index = integer(vm, arg(args, 0))?;
    // Relative negative indices are resolved against the original snapshot.
    let index = if relative_index >= 0.0 {
        relative_index
    } else {
        length as f64 + relative_index
    };
    // Value coercion can resize the buffer. IsValidIntegerIndex is evaluated
    // afterwards against the *current* view, while the copied result retains
    // its original length. Re-read the view from a traced receiver after JS.
    let base = vm.native_roots.len();
    vm.native_roots
        .try_reserve(1)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    vm.native_roots.push(this);
    let result = (|| {
        let value = convert(vm, view.element, arg(args, 1))?;
        let receiver = vm.native_roots[base];
        let current_view = vm.typed_array_view(receiver, "%TypedArray%.prototype.with")?;
        let current_length = current_view.length(vm)?;
        if current_length.is_none_or(|current| index < 0.0 || index >= current as f64) {
            return Err(vm.throw_error(ErrorKind::Range, "Invalid typed array index"));
        }
        let mut values = read_all(vm, &current_view, length)?;
        let target = index as usize;
        if target < values.len() {
            let replacement = match value {
                Numeric::Number(number) => Value::number(number),
                Numeric::Big(number) => vm.bigint_value(&number)?,
            };
            values[target] = replacement;
        }
        store_new(vm, current_view.element, values)
    })();
    vm.native_roots.truncate(base);
    result
}

/// A new typed array of `element` holding `values`.
fn store_new(vm: &mut Vm, element: Element, values: Vec<Value>) -> VmResult<Value> {
    let array = allocate_same(vm, element, values.len())?;
    let array_view = view_of(vm, array)?;
    array_view.store_run(vm, 0, &values)?;
    Ok(Value::object(array))
}

/// A new typed array with the first `length` elements of `view`.
fn copy_of(vm: &mut Vm, view: &View, length: usize) -> VmResult<View> {
    let array = allocate_same(vm, view.element, length)?;
    let copy = view_of(vm, array)?;
    view.copy_elements(vm, 0, length, &copy, 0)?;
    Ok(copy)
}

/// `%TypedArray%.from(source, mapfn, thisArg)`.
pub(crate) fn from(vm: &mut Vm, mut this: Value, args: &[Value]) -> VmResult<Value> {
    if !vm.is_constructor(this) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "TypedArray.from called on a non-constructor",
        ));
    }
    let mut mapper = arg(args, 1);
    let mut this_arg = arg(args, 2);
    if !mapper.is_undefined() && !vm.is_callable(mapper) {
        return Err(vm.throw_error(ErrorKind::Type, "TypedArray.from mapper is not a function"));
    }
    let source = arg(args, 0);
    let iterator_method = vm.get_by_key(source, Key::Atom(crate::heap::names::ITERATOR))?;
    // GetMethod must reject a present non-callable @@iterator. Reuse the result
    // when opening the iterator so observable accessors are invoked only once.
    if !iterator_method.is_nullish() && !vm.is_callable(iterator_method) {
        return Err(vm.throw_error(ErrorKind::Type, "Symbol.iterator is not callable"));
    }
    // An iterable is drained first; an array-like gives its length, and its elements are read
    // after the target is created (ECMA-262 %TypedArray%.from steps 6-12).
    let (values, array_like, length) = if vm.is_callable(iterator_method) {
        let iterator = vm.iterator_from_method(source, iterator_method)?;
        let next_method = vm.iterator_next_method(iterator)?;
        let mut held = [this, mapper, this_arg];
        let collected = vm.drain_iterator(iterator, next_method, &mut held)?;
        [this, mapper, this_arg] = held;
        let length = collected.len();
        (collected, None, length)
    } else {
        let object = to_object_value(vm, source)?;
        let length_value = vm.get_named_uncached(object, crate::heap::names::LENGTH)?;
        let length = vm.coerce_number(length_value)?;
        let length = if length.is_nan() {
            0.0
        } else {
            length.trunc().max(0.0)
        } as usize;
        (Vec::new(), Some(object), length)
    };
    // The array-like source and the collected values stay reachable across the calls below.
    let mut roots = Vec::new();
    roots
        .try_reserve_exact(values.len() + 4)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    roots.extend_from_slice(&[mapper, this_arg, Value::UNDEFINED]);
    roots.push(array_like.unwrap_or(Value::UNDEFINED));
    roots.extend_from_slice(&values);
    drop(values);
    let array_like = array_like.is_some();
    vm.with_roots(&roots, |vm, at| {
        let target = vm.construct_value(this, &[Value::number(length as f64)])?;
        let target_object = target.as_object().ok_or_else(|| {
            vm.throw_error(
                ErrorKind::Type,
                "TypedArray.from did not construct a typed array",
            )
        })?;
        let target_view = view_of(vm, target_object)?;
        reject_immutable(vm, &target_view, "TypedArray.from")?;
        // TypedArrayCreate rejects an instance too short for the requested length.
        // Otherwise View::store would silently discard some elements.
        if target_view
            .length(vm)?
            .is_none_or(|current| current < length)
        {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "TypedArray.from constructor returned a short or invalid view",
            ));
        }
        vm.native_roots[at + 2] = target;
        let mut map_work = Work::new();
        for index in 0..length {
            map_work.add(vm, 1)?;
            let value = if array_like {
                let object = vm.native_roots[at + 3];
                vm.get_keyed(object, Value::number(index as f64))?
            } else {
                vm.native_roots[at + 4 + index]
            };
            let (mapper, this_arg) = (vm.native_roots[at], vm.native_roots[at + 1]);
            let mapped = if mapper.is_undefined() {
                value
            } else {
                vm.call_unheld(mapper, this_arg, &[value, Value::number(index as f64)])?
            };
            let target_view = root_view(vm, at + 2)?;
            let converted = convert(vm, target_view.element, mapped)?;
            target_view.store(vm, index, &converted)?;
        }
        map_work.finish(vm)?;
        Ok(vm.native_roots[at + 2])
    })
}

/// `%TypedArray%.of(...items)`.
pub(crate) fn of(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if !vm.is_constructor(this) {
        return Err(vm.throw_error(ErrorKind::Type, "TypedArray.of called on a non-constructor"));
    }
    let target = vm.construct_value(this, &[Value::number(args.len() as f64)])?;
    let target_object = target.as_object().ok_or_else(|| {
        vm.throw_error(
            ErrorKind::Type,
            "TypedArray.of did not construct a typed array",
        )
    })?;
    let target_view = view_of(vm, target_object)?;
    reject_immutable(vm, &target_view, "TypedArray.of")?;
    if target_view
        .length(vm)?
        .is_none_or(|length| length < args.len())
    {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "TypedArray.of constructor returned a short or invalid view",
        ));
    }
    for (index, &value) in args.iter().enumerate() {
        let converted = convert(vm, target_view.element, value)?;
        target_view.store(vm, index, &converted)?;
    }
    Ok(target)
}
