//! DataView. A view is an ordinary object whose private slots hold its buffer, its byte offset,
//! and its byte length, which is undefined when the view tracks a resizable buffer's length.
//! Element access reuses the typed array codecs and reverses the bytes for big-endian reads.

use core::fmt::{Display, Formatter};

use crate::builtins::arg;
use crate::heap::{Atom, Kind, names};
use crate::typed_array::{
    Element, buffer_detached, buffer_len, buffer_max_length, convert, decode, encode,
    encode_number, read_bytes, write_bytes,
};
use crate::typed_array_builtins::to_index;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Vm, VmResult};

/// The private slot holding a view's buffer, which is an ArrayBuffer or SharedArrayBuffer.
const VIEW_BUFFER: Atom = names::DV_BUFFER;

/// The private slot holding a view's byte offset.
const VIEW_OFFSET: Atom = names::DV_OFFSET;

/// The private slot holding a view's byte length, or undefined for a length-tracking view.
const VIEW_LENGTH: Atom = names::DV_LENGTH;

/// The value of a private slot of `this`, or `None` when `this` is not a DataView.
fn view_slot(vm: &Vm, this: Value, atom: Atom) -> VmResult<Option<Value>> {
    let Some(object) = this.as_object() else {
        return Ok(None);
    };
    let record = *vm.heap.object(object)?;
    Ok(match vm.heap.own_property(&record, atom) {
        Some((slot, _)) => Some(vm.heap.slot_value(&record, slot)?),
        None => None,
    })
}

/// Whether `value` is a DataView (has a [[ViewedArrayBuffer]] slot).
pub(crate) fn is_data_view(vm: &Vm, value: Value) -> VmResult<bool> {
    Ok(view_slot(vm, value, VIEW_BUFFER)?.is_some())
}

/// The name of a method that reads or writes an element, which only errors need.
struct Accessor(&'static str, Element);

impl Display for Accessor {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        write!(f, "DataView.prototype.{}{}", self.0, self.1.view_suffix())
    }
}

/// The bytes that an access of `size` bytes at `index` of the view `this` reads or writes, as the
/// record with them and the place there. `None` stands for any case that is not plain: a view with
/// properties of its own or without a fixed length, a shared or detached buffer, an index that is
/// no number or out of bounds, and for a write also an immutable buffer.
#[inline]
fn plain_place(
    vm: &Vm,
    this: Value,
    index: Value,
    size: usize,
    write: bool,
) -> Option<(ObjRef, usize)> {
    let view = vm.heap.object(this.as_object()?).ok()?;
    if Some(view.shape) != vm.view_shape {
        return None;
    }
    let [buffer, offset, length] = *vm.heap.first_slots::<3>(view)?;
    let Kind::ArrayBuffer {
        shared: false,
        detached: false,
        immutable,
        block,
        ..
    } = vm.heap.object(buffer.as_object()?).ok()?.kind
    else {
        return None;
    };
    // The conversion to `i64` is the cheap one. Below, a negative index is a large one.
    let whole = |value: Value| Some(value.as_number()? as i64 as usize);
    let (offset, length) = (whole(offset)?, whole(length)?);
    let number = index.as_number()?;
    let index = whole(index)?;
    let bytes = ObjRef(block);
    // The bounds of the view hold even if the buffer has shrunk past them.
    let plain = index as i64 as f64 == number
        && index.checked_add(size)? <= length
        && offset + length <= vm.heap.bytes_len(bytes).ok()? as usize
        && !(write && immutable);
    plain.then_some((bytes, offset + index))
}

/// The buffer, byte offset and current byte length of a view, or why it has none.
type Window = Result<(ObjRef, usize, usize), &'static str>;

/// The window of the view `this`, which has none while its buffer is detached or has shrunk past
/// it (IsViewOutOfBounds). A TypeError is thrown when `this` is not a view.
fn view_bounds(vm: &mut Vm, this: Value, method: &dyn Display) -> VmResult<Window> {
    let buffer = view_slot(vm, this, VIEW_BUFFER)?.and_then(|value| value.as_object());
    let (Some(buffer), Some(offset)) = (buffer, view_slot(vm, this, VIEW_OFFSET)?) else {
        let message = format!("{method} called on an incompatible receiver");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    };
    let offset = offset.as_number().unwrap_or(0.0) as usize;
    let fixed = view_slot(vm, this, VIEW_LENGTH)?.and_then(|value| value.as_number());
    if buffer_detached(vm, buffer)? {
        return Ok(Err("DataView buffer is detached"));
    }
    let Some(available) = buffer_len(vm, buffer)?.checked_sub(offset) else {
        return Ok(Err("DataView is out of bounds"));
    };
    let length = fixed.map_or(available, |length| length as usize);
    Ok(if length <= available {
        Ok((buffer, offset, length))
    } else {
        Err("DataView is out of bounds")
    })
}

/// The window of the view `this`, or a TypeError when it has none.
fn view_window(vm: &mut Vm, this: Value, method: &dyn Display) -> VmResult<(ObjRef, usize, usize)> {
    let window = view_bounds(vm, this, method)?;
    window.map_err(|message| vm.throw_error(ErrorKind::Type, message))
}

/// The `DataView` constructor: `new DataView(buffer, byteOffset, byteLength)`.
pub(crate) fn construct(vm: &mut Vm, args: &[Value], construct: bool) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(ErrorKind::Type, "Constructor DataView requires 'new'"));
    }
    let buffer = match arg(args, 0).as_object() {
        Some(object) if matches!(vm.heap.object(object)?.kind, Kind::ArrayBuffer { .. }) => object,
        _ => {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "First argument to DataView constructor must be an ArrayBuffer",
            ));
        }
    };
    // Coercion of offset/length and access to newTarget.prototype can all
    // execute JS and compact the heap. Root the buffer, then the resolved
    // prototype and fresh view, for the entire constructor operation.
    let base = vm.native_roots.len();
    vm.native_roots
        .try_reserve(3)
        .map_err(|_| crate::vm::Exn::OUT_OF_MEMORY)?;
    vm.native_roots.push(Value::object(buffer));
    let result = (|| -> VmResult<Value> {
        let offset = to_index(
            vm,
            arg(args, 1),
            "Start offset is outside the bounds of the buffer",
        )?;
        let buffer = vm.native_roots[base].as_object().unwrap();
        if buffer_detached(vm, buffer)? {
            return Err(vm.throw_error(ErrorKind::Type, "DataView buffer is detached"));
        }
        let current = buffer_len(vm, buffer)?;
        if offset > current {
            return Err(vm.throw_error(
                ErrorKind::Range,
                "Start offset is outside the bounds of the buffer",
            ));
        }
        let resizable = buffer_max_length(vm, buffer)?.is_some();
        let length_arg = arg(args, 2);
        let length = if length_arg.is_undefined() {
            if resizable {
                Value::UNDEFINED
            } else {
                Value::number((current - offset) as f64)
            }
        } else {
            let length = to_index(vm, length_arg, "Invalid DataView length")?;
            // The buffer may have resized during byteLength coercion.
            let buffer = vm.native_roots[base].as_object().unwrap();
            if buffer_detached(vm, buffer)? {
                return Err(vm.throw_error(ErrorKind::Type, "DataView buffer is detached"));
            }
            let current = buffer_len(vm, buffer)?;
            if offset > current || length > current - offset {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid DataView length"));
            }
            Value::number(length as f64)
        };

        // GetPrototypeFromConstructor(newTarget, %DataView.prototype%) is
        // observable. Its getter can shrink/detach the buffer *after* the
        // initial offset and length checks.
        let new_target = vm.native_new_target;
        let candidate = vm.get_named_uncached(new_target, names::PROTOTYPE)?;
        let prototype = match candidate.as_object() {
            Some(prototype) => Value::object(prototype),
            None => {
                let fallback = vm.realm.data_view_proto;
                Value::object(vm.intrinsic_in_realm_of(new_target, fallback)?)
            }
        };
        vm.native_roots.push(prototype);

        let buffer = vm.native_roots[base].as_object().unwrap();
        if buffer_detached(vm, buffer)? {
            return Err(vm.throw_error(ErrorKind::Type, "DataView buffer is detached"));
        }
        let current = buffer_len(vm, buffer)?;
        if offset > current {
            return Err(vm.throw_error(
                ErrorKind::Range,
                "Start offset is outside the bounds of the buffer",
            ));
        }
        if let Some(fixed) = length.as_number() {
            if fixed as usize > current - offset {
                return Err(vm.throw_error(ErrorKind::Range, "Invalid DataView length"));
            }
        }

        let prototype = vm.native_roots[base + 1];
        let view = vm.heap.alloc_object(prototype, Kind::Ordinary)?;
        vm.native_roots.push(Value::object(view));

        let view = vm.native_roots[base + 2].as_object().unwrap();
        let buffer = vm.native_roots[base];
        vm.heap.add_property_with(view, VIEW_BUFFER, buffer, 0)?;
        let view = vm.native_roots[base + 2].as_object().unwrap();
        vm.heap
            .add_property_with(view, VIEW_OFFSET, Value::number(offset as f64), 0)?;
        let view = vm.native_roots[base + 2].as_object().unwrap();
        vm.heap.add_property_with(view, VIEW_LENGTH, length, 0)?;
        if vm.view_shape.is_none() {
            vm.view_shape = Some(vm.heap.object(view)?.shape);
        }
        Ok(vm.native_roots[base + 2])
    })();
    vm.native_roots.truncate(base);
    result
}

/// DataView.prototype.buffer.
pub(crate) fn buffer(vm: &mut Vm, this: Value) -> VmResult<Value> {
    match view_slot(vm, this, VIEW_BUFFER)? {
        Some(buffer) => Ok(buffer),
        None => Err(vm.throw_error(
            ErrorKind::Type,
            "DataView.prototype.buffer called on an incompatible receiver",
        )),
    }
}

/// DataView.prototype.byteLength, which is 0 for a view that is out of bounds.
pub(crate) fn byte_length(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let window = view_bounds(vm, this, &"DataView.prototype.byteLength")?;
    Ok(Value::number(
        window.map_or(0.0, |(_, _, length)| length as f64),
    ))
}

/// DataView.prototype.byteOffset, which is 0 for a view that is out of bounds.
pub(crate) fn byte_offset(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let window = view_bounds(vm, this, &"DataView.prototype.byteOffset")?;
    Ok(Value::number(
        window.map_or(0.0, |(_, offset, _)| offset as f64),
    ))
}

/// Whether the last argument of an access asks for little-endian bytes. It is mostly a boolean or
/// left out.
#[inline]
fn little_endian(vm: &Vm, value: Value) -> VmResult<bool> {
    match value {
        Value::TRUE => Ok(true),
        Value::FALSE | Value::UNDEFINED => Ok(false),
        _ => vm.to_boolean(value),
    }
}

/// The first `size` bytes in the other order, and zeros. `size` is 1, 2, 4 or 8.
#[inline]
fn reversed(raw: [u8; 8], size: usize) -> [u8; 8] {
    let bits = u64::from_be_bytes(raw) >> (64 - 8 * size);
    bits.to_le_bytes()
}

/// DataView.prototype.getInt8 and its siblings: reads one element at `index`.
pub(crate) fn get(vm: &mut Vm, this: Value, args: &[Value], element: Element) -> VmResult<Value> {
    let size = element.size();
    if let Some((bytes, at)) = plain_place(vm, this, arg(args, 0), size, false) {
        let mut raw = vm.heap.read_bytes(bytes, at, size)?;
        if !little_endian(vm, arg(args, 1))? {
            raw = reversed(raw, size);
        }
        return decode(vm, element, raw);
    }
    let method = Accessor("get", element);
    if view_slot(vm, this, VIEW_BUFFER)?.is_none() {
        let message = format!("{method} called on an incompatible receiver");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let index = to_index(
        vm,
        arg(args, 0),
        "Offset is outside the bounds of the DataView",
    )?;
    let little = vm.to_boolean(arg(args, 1))?;
    let (buffer, offset, length) = view_window(vm, this, &method)?;
    if index + size > length {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "Offset is outside the bounds of the DataView",
        ));
    }
    let mut raw = read_bytes(vm, buffer, offset + index, size)?;
    if !little {
        raw[..size].reverse();
    }
    decode(vm, element, raw)
}

/// DataView.prototype.setInt8 and its siblings: stores one element at `index`.
pub(crate) fn set(vm: &mut Vm, this: Value, args: &[Value], element: Element) -> VmResult<Value> {
    let size = element.size();
    if let (Some(number), false) = (arg(args, 1).as_number(), element.is_bigint()) {
        if let Some((bytes, at)) = plain_place(vm, this, arg(args, 0), size, true) {
            let mut raw = encode_number(element, number);
            if !little_endian(vm, arg(args, 2))? {
                raw = reversed(raw, size);
            }
            vm.heap.write_bytes(bytes, at, size, raw)?;
            return Ok(Value::UNDEFINED);
        }
    }
    let method = Accessor("set", element);
    let Some(buffer) = view_slot(vm, this, VIEW_BUFFER)? else {
        let message = format!("{method} called on an incompatible receiver");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    };
    let immutable = match buffer.as_object() {
        Some(buffer) => crate::typed_array::buffer_immutable(vm, buffer)?,
        None => false,
    };
    if immutable {
        let message = format!("{method} cannot write to an immutable buffer");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let index = to_index(
        vm,
        arg(args, 0),
        "Offset is outside the bounds of the DataView",
    )?;
    let value = convert(vm, element, arg(args, 1))?;
    let little = vm.to_boolean(arg(args, 2))?;
    let (buffer, offset, length) = view_window(vm, this, &method)?;
    if index + size > length {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "Offset is outside the bounds of the DataView",
        ));
    }
    let mut raw = encode(element, &value);
    if !little {
        raw[..size].reverse();
    }
    write_bytes(vm, buffer, offset + index, size, raw)?;
    Ok(Value::UNDEFINED)
}
