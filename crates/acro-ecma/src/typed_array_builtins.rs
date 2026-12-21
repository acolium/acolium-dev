//! The ArrayBuffer and typed array constructors, and their accessors.

use crate::builtins::arg;
use crate::heap::{Kind, names};
use crate::ops::Key;
use crate::typed_array::{
    Element, View, allocate_buffer, buffer_detached, buffer_immutable, buffer_len,
    buffer_max_length, convert, view,
};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Vm, VmResult};

/// ToIndex: an integer from 0 to 2^53 - 1, where undefined is zero.
pub(crate) fn to_index(vm: &mut Vm, value: Value, message: &str) -> VmResult<usize> {
    if value.is_undefined() {
        return Ok(0);
    }
    let number = vm.coerce_number(value)?;
    let integer = if number.is_nan() { 0.0 } else { number.trunc() };
    if !(0.0..=9_007_199_254_740_991.0).contains(&integer) {
        return Err(vm.throw_error(ErrorKind::Range, message));
    }
    Ok(integer as usize)
}

/// `new ArrayBuffer(length, { maxByteLength })`.
pub(crate) fn array_buffer_constructor(
    vm: &mut Vm,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(ErrorKind::Type, "Constructor ArrayBuffer requires 'new'"));
    }
    let length = to_index(vm, arg(args, 0), "Invalid array buffer length")?;
    let mut max = None;
    if let Some(options) = arg(args, 1).as_object() {
        let key = Key::Atom(vm.heap.intern_str("maxByteLength")?);
        let value = vm.get_by_key(Value::object(options), key)?;
        if !value.is_undefined() {
            let limit = to_index(vm, value, "Invalid array buffer max length")?;
            if length > limit {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid array buffer max length"));
            }
            max = Some(limit);
        }
    }
    let fallback = vm.realm.array_buffer_proto;
    let proto = prototype_from_new_target(vm, fallback)?;
    Ok(Value::object(allocate_buffer(
        vm, length, max, proto, false,
    )?))
}

/// GetPrototypeFromConstructor(new.target, `fallback`), or `fallback` when a native allocates
/// the object without `new`. A throwing `prototype` getter wins over an allocation failure.
pub(crate) fn prototype_from_new_target(vm: &mut Vm, fallback: ObjRef) -> VmResult<ObjRef> {
    let new_target = vm.native_new_target;
    if new_target.is_undefined() {
        return Ok(fallback);
    }
    let candidate = vm.get_named_uncached(new_target, crate::heap::names::PROTOTYPE)?;
    match candidate.as_object() {
        Some(prototype) => Ok(prototype),
        None => vm.intrinsic_in_realm_of(new_target, fallback),
    }
}

/// The buffer object `value` names, or a TypeError.
fn this_buffer(vm: &mut Vm, this: Value, method: &str) -> VmResult<ObjRef> {
    if let Some(object) = this.as_object() {
        if matches!(
            vm.heap.object(object)?.kind,
            Kind::ArrayBuffer { shared: false, .. }
        ) {
            return Ok(object);
        }
    }
    let message = format!("{method} called on incompatible receiver");
    Err(vm.throw_error(ErrorKind::Type, &message))
}

/// ArrayBuffer.prototype.byteLength, which is zero once the buffer is detached.
pub(crate) fn array_buffer_byte_length(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_buffer(vm, this, "ArrayBuffer.prototype.byteLength")?;
    if buffer_detached(vm, buffer)? {
        return Ok(Value::number(0.0));
    }
    Ok(Value::number(buffer_len(vm, buffer)? as f64))
}

/// ArrayBuffer.prototype.maxByteLength.
pub(crate) fn array_buffer_max_byte_length(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_buffer(vm, this, "ArrayBuffer.prototype.maxByteLength")?;
    if buffer_detached(vm, buffer)? {
        return Ok(Value::number(0.0));
    }
    let length = match buffer_max_length(vm, buffer)? {
        Some(max) => max,
        None => buffer_len(vm, buffer)?,
    };
    Ok(Value::number(length as f64))
}

/// ArrayBuffer.prototype.resizable.
pub(crate) fn array_buffer_resizable(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_buffer(vm, this, "ArrayBuffer.prototype.resizable")?;
    Ok(Value::bool(buffer_max_length(vm, buffer)?.is_some()))
}

/// ArrayBuffer.prototype.detached.
pub(crate) fn array_buffer_detached(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_buffer(vm, this, "ArrayBuffer.prototype.detached")?;
    Ok(Value::bool(buffer_detached(vm, buffer)?))
}

/// ArrayBuffer.isView: whether an argument is a typed array or a DataView.
pub(crate) fn array_buffer_is_view(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let Some(object) = arg(args, 0).as_object() else {
        return Ok(Value::FALSE);
    };
    Ok(Value::bool(
        view(vm, object)?.is_some() || crate::data_view::is_data_view(vm, arg(args, 0))?,
    ))
}

/// The constructor of a typed array of `element`.
pub(crate) fn typed_array_constructor(
    vm: &mut Vm,
    args: &[Value],
    construct: bool,
    element: Element,
) -> VmResult<Value> {
    if !construct {
        let message = format!("Constructor {} requires 'new'", element.name());
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let fallback = vm.realm.typed_protos[usize::from(element.index())];
    let first = arg(args, 0);
    let Some(source) = first.as_object() else {
        let length = to_index(vm, first, "Invalid typed array length")?;
        let proto = prototype_from_new_target(vm, fallback)?;
        return allocate_typed(vm, element, length, proto);
    };
    // AllocateTypedArray reads the prototype before the arguments are converted.
    let proto = prototype_from_new_target(vm, fallback)?;
    if let Kind::ArrayBuffer { .. } = vm.heap.object(source)?.kind {
        return from_buffer(vm, element, source, arg(args, 1), arg(args, 2), proto);
    }
    if let Some(from) = view(vm, source)? {
        return from_typed(vm, element, from, proto);
    }
    from_object(vm, element, source, proto)
}

/// A typed array of `length` zero elements, over a new buffer.
pub(crate) fn allocate_typed(
    vm: &mut Vm,
    element: Element,
    length: usize,
    proto: ObjRef,
) -> VmResult<Value> {
    let bytes = length
        .checked_mul(element.size())
        .ok_or_else(|| vm.throw_error(ErrorKind::Range, "Invalid typed array length"))?;
    let buffer_proto = vm.realm.array_buffer_proto;
    let buffer = allocate_buffer(vm, bytes, None, buffer_proto, false)?;
    Ok(Value::object(vm.new_typed_array(
        element,
        buffer,
        0,
        Some(length),
        proto,
    )?))
}

/// `new X(buffer, byteOffset, length)`.
fn from_buffer(
    vm: &mut Vm,
    element: Element,
    buffer: ObjRef,
    offset_value: Value,
    length_value: Value,
    proto: ObjRef,
) -> VmResult<Value> {
    let size = element.size();
    let offset = to_index(vm, offset_value, "Invalid typed array offset")?;
    if offset % size != 0 {
        let message = format!(
            "start offset of {} should be a multiple of {size}",
            element.name()
        );
        return Err(vm.throw_error(ErrorKind::Range, &message));
    }
    // ToIndex(length) runs before the detach check, so a coercion that
    // detaches the buffer is observed (InitializeTypedArrayFromArrayBuffer).
    let new_length = if length_value.is_undefined() {
        None
    } else {
        Some(to_index(vm, length_value, "Invalid typed array length")?)
    };
    if buffer_detached(vm, buffer)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot perform Construct on a detached ArrayBuffer",
        ));
    }
    let bytes = buffer_len(vm, buffer)?;
    let resizable = buffer_max_length(vm, buffer)?.is_some();
    let length = if let Some(length) = new_length {
        let end = length
            .checked_mul(size)
            .and_then(|byte_length| offset.checked_add(byte_length))
            .ok_or_else(|| vm.throw_error(ErrorKind::Range, "Invalid typed array length"))?;
        if end > bytes {
            return Err(vm.throw_error(ErrorKind::Range, "Invalid typed array length"));
        }
        Some(length)
    } else {
        if resizable {
            if offset > bytes {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "Start offset is outside the bounds of the buffer",
                ));
            }
            None
        } else {
            if bytes % size != 0 {
                let message = format!(
                    "byte length of {} should be a multiple of {size}",
                    element.name()
                );
                return Err(vm.throw_error(ErrorKind::Range, &message));
            }
            if offset > bytes {
                return Err(vm.throw_error(
                    ErrorKind::Range,
                    "Start offset is outside the bounds of the buffer",
                ));
            }
            Some((bytes - offset) / size)
        }
    };
    Ok(Value::object(
        vm.new_typed_array(element, buffer, offset, length, proto)?,
    ))
}

/// `new X(typedArray)`: a copy of the source's elements, which must share the content type.
fn from_typed(vm: &mut Vm, element: Element, source: View, proto: ObjRef) -> VmResult<Value> {
    if buffer_detached_view(vm, &source)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot perform Construct on a detached ArrayBuffer",
        ));
    }
    if element.is_bigint() != source.element.is_bigint() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Content types of the typed arrays do not match",
        ));
    }
    let length = source.length(vm)?.ok_or_else(|| {
        vm.throw_error(
            ErrorKind::Type,
            "Cannot construct from a detached or out-of-bounds typed array",
        )
    })?;
    let target = allocate_typed(vm, element, length, proto)?
        .as_object()
        .ok_or(crate::vm::Exn::Internal("typed array"))?;
    let target_view = view(vm, target)?.ok_or(crate::vm::Exn::Internal("typed array"))?;
    if source.element == element {
        source.copy_elements(vm, 0, length, &target_view, 0)?;
        return Ok(Value::object(target));
    }
    for index in 0..length {
        let value = source.get(vm, index)?;
        let converted = convert(vm, element, value)?;
        target_view.store(vm, index, &converted)?;
    }
    Ok(Value::object(target))
}

fn buffer_detached_view(vm: &Vm, source: &View) -> VmResult<bool> {
    buffer_detached(vm, source.buffer)
}

/// `new X(iterable)` or `new X(arrayLike)`.
fn from_object(vm: &mut Vm, element: Element, source: ObjRef, proto: ObjRef) -> VmResult<Value> {
    let source_value = Value::object(source);
    let iterator_method = vm.get_by_key(source_value, Key::Atom(names::ITERATOR))?;
    if !iterator_method.is_nullish() && !vm.is_callable(iterator_method) {
        return Err(vm.throw_error(ErrorKind::Type, "Symbol.iterator is not callable"));
    }
    if !vm.is_callable(iterator_method) {
        // An array-like source allocates its buffer before any element is read, so a length that
        // cannot be allocated fails without reading the source. Each element is converted before
        // the next is read, as InitializeTypedArrayFromArrayLike requires.
        let length_value = vm.get_by_key(source_value, Key::Atom(names::LENGTH))?;
        let length = vm.coerce_number(length_value)?;
        let length = (if length.is_nan() {
            0.0
        } else {
            length.trunc().max(0.0)
        }) as usize;
        let target = allocate_typed(vm, element, length, proto)?;
        let target_object = target
            .as_object()
            .ok_or(crate::vm::Exn::Internal("typed array"))?;
        let target_view =
            view(vm, target_object)?.ok_or(crate::vm::Exn::Internal("typed array"))?;
        for index in 0..length {
            let value = vm.get_keyed(source_value, Value::number(index as f64))?;
            let converted = convert(vm, element, value)?;
            target_view.store(vm, index, &converted)?;
        }
        return Ok(target);
    }
    let iterator = vm.iterator_from_method(source_value, iterator_method)?;
    let next_method = vm.iterator_next_method(iterator)?;
    let mut values = Vec::new();
    while let Some(value) = vm.iterator_step(iterator, next_method)? {
        if values.len() == values.capacity() {
            values
                .try_reserve(1)
                .map_err(|_| crate::vm::Exn::OutOfMemory)?;
        }
        values.push(value);
    }
    let target = allocate_typed(vm, element, values.len(), proto)?;
    let target_object = target
        .as_object()
        .ok_or(crate::vm::Exn::Internal("typed array"))?;
    let target_view = view(vm, target_object)?.ok_or(crate::vm::Exn::Internal("typed array"))?;
    for (index, value) in values.into_iter().enumerate() {
        let converted = convert(vm, element, value)?;
        target_view.store(vm, index, &converted)?;
    }
    Ok(target)
}

/// `%TypedArray%` itself, which only subclasses may call.
pub(crate) fn abstract_constructor(vm: &mut Vm) -> VmResult<Value> {
    Err(vm.throw_error(
        ErrorKind::Type,
        "Abstract class TypedArray not directly constructable",
    ))
}

/// The typed array `this` names, or a TypeError.
pub(crate) fn this_view(vm: &mut Vm, this: Value, method: &str) -> VmResult<View> {
    vm.typed_array_view(this, method)
}

/// The window's buffer, for `TypedArray.prototype.buffer`.
pub(crate) fn typed_array_buffer(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let view = this_view(vm, this, "get TypedArray.prototype.buffer")?;
    Ok(Value::object(view.buffer))
}

/// `byteLength`: the window's size in bytes, zero when it is out of bounds.
pub(crate) fn typed_array_byte_length(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let view = this_view(vm, this, "get TypedArray.prototype.byteLength")?;
    let length = view.length(vm)?.unwrap_or(0);
    Ok(Value::number((length * view.element.size()) as f64))
}

/// `byteOffset`: the window's offset, zero when it is out of bounds.
pub(crate) fn typed_array_byte_offset(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let view = this_view(vm, this, "get TypedArray.prototype.byteOffset")?;
    if view.length(vm)?.is_none() {
        return Ok(Value::number(0.0));
    }
    Ok(Value::number(view.offset as f64))
}

/// `length`: the element count, zero when it is out of bounds.
pub(crate) fn typed_array_length(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let view = this_view(vm, this, "get TypedArray.prototype.length")?;
    Ok(Value::number(view.length(vm)?.unwrap_or(0) as f64))
}

/// `@@toStringTag`: the element type's name for a typed array, and undefined otherwise.
pub(crate) fn typed_array_to_string_tag(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Ok(Value::UNDEFINED);
    };
    match view(vm, object)? {
        Some(view) => {
            vm.alloc_string_value(crate::string::JsStr::from_str_lossless(view.element.name()))
        }
        None => Ok(Value::UNDEFINED),
    }
}

/// `ArrayBuffer.prototype.slice(start, end)`: a new buffer of the bytes in the window.
pub(crate) fn array_buffer_slice(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let buffer = this_buffer(vm, this, "ArrayBuffer.prototype.slice")?;
    if buffer_detached(vm, buffer)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "ArrayBuffer.prototype.slice called on a detached buffer",
        ));
    }
    let length = buffer_len(vm, buffer)?;
    let first = relative_index(vm, arg(args, 0), length, 0)?;
    let last = relative_index(vm, arg(args, 1), length, length)?;
    let count = last.saturating_sub(first);
    // The result comes from the species constructor (ECMA-262 25.1.6.7 steps 15-21), and must
    // be a distinct, attached, non-shared buffer large enough for the bytes.
    let default = Value::object(vm.realm.array_buffer_ctor);
    let constructor = vm.species_constructor(Value::object(buffer), default)?;
    let created = vm.construct_value(constructor, &[Value::number(count as f64)])?;
    let target = created
        .as_object()
        .filter(|&object| {
            matches!(
                vm.heap.object(object).map(|record| record.kind),
                Ok(Kind::ArrayBuffer { shared: false, .. })
            )
        })
        .ok_or_else(|| {
            vm.throw_error(
                ErrorKind::Type,
                "ArrayBuffer species constructor did not return an ArrayBuffer",
            )
        })?;
    if buffer_detached(vm, target)? {
        return Err(vm.throw_error(ErrorKind::Type, "species result is detached"));
    }
    if buffer_immutable(vm, target)? {
        return Err(vm.throw_error(ErrorKind::Type, "species result is immutable"));
    }
    if target == buffer {
        return Err(vm.throw_error(ErrorKind::Type, "species result is the same buffer"));
    }
    if buffer_len(vm, target)? < count {
        return Err(vm.throw_error(ErrorKind::Type, "species result is too small"));
    }
    // The constructor may have detached or shrunk the source (steps 23-26).
    if buffer_detached(vm, buffer)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "ArrayBuffer.prototype.slice called on a detached buffer",
        ));
    }
    let current = buffer_len(vm, buffer)?;
    if first < current {
        let count = count.min(current - first);
        for offset in 0..count {
            let byte = vm
                .heap
                .element(vm.heap.object(buffer)?, (first + offset) as u32)?;
            vm.heap
                .set_element(target, offset as u32, byte.unwrap_or(Value::number(0.0)))?;
        }
    }
    Ok(created)
}

/// A relative index clamped to [0, length], for the buffer methods.
fn relative_index(vm: &mut Vm, value: Value, length: usize, default: usize) -> VmResult<usize> {
    if value.is_undefined() {
        return Ok(default);
    }
    let number = vm.coerce_number(value)?;
    let number = if number.is_nan() { 0.0 } else { number.trunc() };
    let length = length as f64;
    Ok(if number < 0.0 {
        (length + number).max(0.0) as usize
    } else {
        number.min(length) as usize
    })
}

/// `ArrayBuffer.prototype.resize(newLength)`.
pub(crate) fn array_buffer_resize(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let buffer = this_buffer(vm, this, "ArrayBuffer.prototype.resize")?;
    let Some(max) = buffer_max_length(vm, buffer)? else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "ArrayBuffer.prototype.resize called on a fixed-length buffer",
        ));
    };
    // ToIndex runs first: its valueOf may detach the buffer.
    let new_length = to_index(vm, arg(args, 0), "Invalid array buffer length")?;
    if buffer_detached(vm, buffer)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "ArrayBuffer.prototype.resize called on a detached buffer",
        ));
    }
    if new_length > max {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "ArrayBuffer.prototype.resize past the maximum length",
        ));
    }
    let current = buffer_len(vm, buffer)?;
    if new_length < current {
        vm.heap.truncate_elements(buffer, new_length as u32)?;
    } else {
        for index in current..new_length {
            vm.heap
                .set_element(buffer, index as u32, Value::number(0.0))?;
        }
    }
    Ok(Value::UNDEFINED)
}

/// What ArrayBufferCopyAndDetach makes of the new buffer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TransferMode {
    /// `transfer`: resizable when the source is.
    PreserveResizability,
    /// `transferToFixedLength`.
    FixedLength,
    /// `transferToImmutable`.
    Immutable,
}

/// `transfer`, `transferToFixedLength` and `transferToImmutable` (ArrayBufferCopyAndDetach): a
/// new buffer with the bytes, and the old one detached.
pub(crate) fn array_buffer_transfer(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    mode: TransferMode,
) -> VmResult<Value> {
    let method = match mode {
        TransferMode::PreserveResizability => "ArrayBuffer.prototype.transfer",
        TransferMode::FixedLength => "ArrayBuffer.prototype.transferToFixedLength",
        TransferMode::Immutable => "ArrayBuffer.prototype.transferToImmutable",
    };
    let buffer = this_buffer(vm, this, method)?;
    let new_length = if arg(args, 0).is_undefined() {
        buffer_len(vm, buffer)?
    } else {
        to_index(vm, arg(args, 0), "Invalid array buffer length")?
    };
    if buffer_detached(vm, buffer)? {
        let message = format!("{method} called on a detached buffer");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    if buffer_immutable(vm, buffer)? {
        let message = format!("{method} called on an immutable buffer");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let current = buffer_len(vm, buffer)?;
    let max = if mode == TransferMode::PreserveResizability {
        buffer_max_length(vm, buffer)?
    } else {
        None
    };
    if let Some(max) = max {
        if new_length > max {
            return Err(vm.throw_error(ErrorKind::Range, "transfer past the maximum length"));
        }
    }
    let proto = vm.realm.array_buffer_proto;
    let result = allocate_buffer(vm, new_length, max, proto, false)?;
    for index in 0..new_length.min(current) {
        let byte = vm.heap.element(vm.heap.object(buffer)?, index as u32)?;
        vm.heap
            .set_element(result, index as u32, byte.unwrap_or(Value::number(0.0)))?;
    }
    if mode == TransferMode::Immutable {
        make_immutable(vm, result)?;
    }
    let resizable = matches!(
        vm.heap.object(buffer)?.kind,
        Kind::ArrayBuffer {
            resizable: true,
            ..
        }
    );
    vm.heap.truncate_elements(buffer, 0)?;
    vm.heap.object_mut(buffer)?.kind = Kind::ArrayBuffer {
        resizable,
        detached: true,
        shared: false,
        immutable: false,
        block: 0,
    };
    Ok(Value::object(result))
}

/// Marks a freshly filled fixed-length buffer immutable (AllocateImmutableArrayBuffer).
pub(crate) fn make_immutable(vm: &mut Vm, buffer: ObjRef) -> VmResult<()> {
    vm.heap.object_mut(buffer)?.kind = Kind::ArrayBuffer {
        resizable: false,
        detached: false,
        shared: false,
        immutable: true,
        block: 0,
    };
    Ok(())
}

/// ArrayBuffer.prototype.immutable.
pub(crate) fn array_buffer_immutable(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_buffer(vm, this, "ArrayBuffer.prototype.immutable")?;
    Ok(Value::bool(buffer_immutable(vm, buffer)?))
}

/// `ArrayBuffer.prototype.sliceToImmutable(start, end)`: a new immutable buffer of the bytes in
/// the window.
pub(crate) fn array_buffer_slice_to_immutable(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
) -> VmResult<Value> {
    let method = "ArrayBuffer.prototype.sliceToImmutable";
    let buffer = this_buffer(vm, this, method)?;
    if buffer_detached(vm, buffer)? {
        let message = format!("{method} called on a detached buffer");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let length = buffer_len(vm, buffer)?;
    let first = relative_index(vm, arg(args, 0), length, 0)?;
    let last = relative_index(vm, arg(args, 1), length, length)?;
    let count = last.saturating_sub(first);
    // The coercions may have detached or shrunk the buffer.
    if buffer_detached(vm, buffer)? {
        let message = format!("{method} called on a detached buffer");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    if buffer_len(vm, buffer)? < last {
        return Err(vm.throw_error(ErrorKind::Range, "the buffer shrank below the slice"));
    }
    let proto = vm.realm.array_buffer_proto;
    let result = allocate_buffer(vm, count, None, proto, false)?;
    for offset in 0..count {
        let byte = vm
            .heap
            .element(vm.heap.object(buffer)?, (first + offset) as u32)?;
        vm.heap
            .set_element(result, offset as u32, byte.unwrap_or(Value::number(0.0)))?;
    }
    make_immutable(vm, result)?;
    Ok(Value::object(result))
}

/// `new SharedArrayBuffer(length, { maxByteLength })`.
pub(crate) fn shared_array_buffer_constructor(
    vm: &mut Vm,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Constructor SharedArrayBuffer requires 'new'",
        ));
    }
    let length = to_index(vm, arg(args, 0), "Invalid array buffer length")?;
    let mut max = None;
    if let Some(options) = arg(args, 1).as_object() {
        let key = Key::Atom(vm.heap.intern_str("maxByteLength")?);
        let value = vm.get_by_key(Value::object(options), key)?;
        if !value.is_undefined() {
            let limit = to_index(vm, value, "Invalid array buffer max length")?;
            if length > limit {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid array buffer max length"));
            }
            max = Some(limit);
        }
    }
    let fallback = vm.realm.shared_array_buffer_proto;
    let proto = prototype_from_new_target(vm, fallback)?;
    Ok(Value::object(allocate_buffer(
        vm, length, max, proto, true,
    )?))
}

/// The buffer `this` names when it is a SharedArrayBuffer, or a TypeError.
fn this_shared(vm: &mut Vm, this: Value, method: &str) -> VmResult<ObjRef> {
    if let Some(object) = this.as_object() {
        if matches!(
            vm.heap.object(object)?.kind,
            Kind::ArrayBuffer { shared: true, .. }
        ) {
            return Ok(object);
        }
    }
    let message = format!("{method} called on incompatible receiver");
    Err(vm.throw_error(ErrorKind::Type, &message))
}

/// SharedArrayBuffer.prototype.byteLength.
pub(crate) fn shared_byte_length(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_shared(vm, this, "SharedArrayBuffer.prototype.byteLength")?;
    Ok(Value::number(buffer_len(vm, buffer)? as f64))
}

/// SharedArrayBuffer.prototype.growable.
pub(crate) fn shared_growable(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_shared(vm, this, "SharedArrayBuffer.prototype.growable")?;
    Ok(Value::bool(buffer_max_length(vm, buffer)?.is_some()))
}

/// SharedArrayBuffer.prototype.maxByteLength.
pub(crate) fn shared_max_byte_length(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let buffer = this_shared(vm, this, "SharedArrayBuffer.prototype.maxByteLength")?;
    let length = match buffer_max_length(vm, buffer)? {
        Some(max) => max,
        None => buffer_len(vm, buffer)?,
    };
    Ok(Value::number(length as f64))
}

/// SharedArrayBuffer.prototype.grow(newLength): a growable buffer only grows, up to its maximum.
pub(crate) fn shared_grow(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let buffer = this_shared(vm, this, "SharedArrayBuffer.prototype.grow")?;
    let Some(max) = buffer_max_length(vm, buffer)? else {
        return Err(vm.throw_error(ErrorKind::Type, "SharedArrayBuffer is not growable"));
    };
    let length = to_index(
        vm,
        arg(args, 0),
        "Invalid length for SharedArrayBuffer.prototype.grow",
    )?;
    if length > max || !vm.grow_shared_block(buffer, length)? {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "SharedArrayBuffer.prototype.grow cannot shrink or exceed the maximum length",
        ));
    }
    Ok(Value::UNDEFINED)
}

/// SharedArrayBuffer.prototype.slice(start, end): a new shared buffer of the bytes in the window.
pub(crate) fn shared_slice(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let buffer = this_shared(vm, this, "SharedArrayBuffer.prototype.slice")?;
    let length = buffer_len(vm, buffer)?;
    let first = relative_index(vm, arg(args, 0), length, 0)?;
    let last = relative_index(vm, arg(args, 1), length, length)?;
    let count = last.saturating_sub(first);
    // The result comes from the species constructor, and must be another shared buffer, on
    // another data block, large enough for the bytes.
    let default = Value::object(vm.realm.shared_array_buffer_ctor);
    let constructor = vm.species_constructor(Value::object(buffer), default)?;
    vm.native_roots.push(Value::object(buffer));
    let created = vm.construct_value(constructor, &[Value::number(count as f64)]);
    let buffer = vm
        .native_roots
        .pop()
        .and_then(Value::as_object)
        .unwrap_or(buffer);
    let created = created?;
    let block_of = |vm: &Vm, object: ObjRef| match vm.heap.object(object).map(|record| record.kind)
    {
        Ok(Kind::ArrayBuffer {
            shared: true,
            block,
            ..
        }) => Some(block),
        _ => None,
    };
    let Some(target) = created
        .as_object()
        .filter(|&object| block_of(vm, object).is_some())
    else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "SharedArrayBuffer species constructor did not return a SharedArrayBuffer",
        ));
    };
    if block_of(vm, target) == block_of(vm, buffer) {
        return Err(vm.throw_error(ErrorKind::Type, "species result is the same buffer"));
    }
    if buffer_len(vm, target)? < count {
        return Err(vm.throw_error(ErrorKind::Type, "species result is too small"));
    }
    for offset in (0..count).step_by(8) {
        let chunk = (count - offset).min(8);
        let raw = crate::typed_array::read_bytes(vm, buffer, first + offset, chunk)?;
        crate::typed_array::write_bytes(vm, target, offset, chunk, raw)?;
    }
    Ok(created)
}
