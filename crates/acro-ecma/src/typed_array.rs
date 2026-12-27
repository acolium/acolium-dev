//! ArrayBuffer and the typed arrays. A buffer keeps its bytes in a record of their own, which no
//! script can reach, so that its indexed properties are ordinary ones. A typed array is an exotic object over a window of its buffer:
//! its integer-indexed properties read and write that window, and every other property is ordinary.

use crate::bigint::BigNum;
use crate::heap::{Kind, NO_OBJECT, Object, names};
use crate::ops::{Key, PropertyDescriptor};
use crate::string::{number_to_string, string_to_number, to_uint32};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// The element types of the typed arrays, in the order of their constructors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Element {
    Int8,
    Uint8,
    Uint8Clamped,
    Int16,
    Uint16,
    Int32,
    Uint32,
    Float16,
    Float32,
    Float64,
    BigInt64,
    BigUint64,
}

impl Element {
    pub(crate) const ALL: [Element; 12] = [
        Element::Int8,
        Element::Uint8,
        Element::Uint8Clamped,
        Element::Int16,
        Element::Uint16,
        Element::Int32,
        Element::Uint32,
        Element::Float16,
        Element::Float32,
        Element::Float64,
        Element::BigInt64,
        Element::BigUint64,
    ];

    pub(crate) fn size(self) -> usize {
        match self {
            Element::Int8 | Element::Uint8 | Element::Uint8Clamped => 1,
            Element::Int16 | Element::Uint16 | Element::Float16 => 2,
            Element::Int32 | Element::Uint32 | Element::Float32 => 4,
            Element::Float64 | Element::BigInt64 | Element::BigUint64 => 8,
        }
    }

    /// The suffix of a DataView accessor, such as `Int8` in `getInt8`.
    pub(crate) fn view_suffix(self) -> &'static str {
        match self {
            Element::Int8 => "Int8",
            Element::Uint8 | Element::Uint8Clamped => "Uint8",
            Element::Int16 => "Int16",
            Element::Uint16 => "Uint16",
            Element::Int32 => "Int32",
            Element::Uint32 => "Uint32",
            Element::Float16 => "Float16",
            Element::Float32 => "Float32",
            Element::Float64 => "Float64",
            Element::BigInt64 => "BigInt64",
            Element::BigUint64 => "BigUint64",
        }
    }

    pub(crate) fn is_bigint(self) -> bool {
        matches!(self, Element::BigInt64 | Element::BigUint64)
    }

    /// The constructor's name, such as `Int8Array`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Element::Int8 => "Int8Array",
            Element::Uint8 => "Uint8Array",
            Element::Uint8Clamped => "Uint8ClampedArray",
            Element::Int16 => "Int16Array",
            Element::Uint16 => "Uint16Array",
            Element::Int32 => "Int32Array",
            Element::Uint32 => "Uint32Array",
            Element::Float16 => "Float16Array",
            Element::Float32 => "Float32Array",
            Element::Float64 => "Float64Array",
            Element::BigInt64 => "BigInt64Array",
            Element::BigUint64 => "BigUint64Array",
        }
    }

    pub(crate) fn index(self) -> u8 {
        Element::ALL
            .iter()
            .position(|&kind| kind == self)
            .unwrap_or(0) as u8
    }

    pub(crate) fn from_index(index: u8) -> Element {
        Element::ALL[usize::from(index) % Element::ALL.len()]
    }
}

/// A value to store in a typed array: a number, or a BigInt for the BigInt element types.
#[derive(Clone, Debug)]
pub(crate) enum Numeric {
    Number(f64),
    Big(BigNum),
}

/// The most bytes an ArrayBuffer may hold in this engine, past which allocation is a RangeError.
pub(crate) const MAX_BUFFER_BYTES: usize = 1 << 30;

/// The byte length of a buffer: that of its bytes, or of the shared block of a
/// SharedArrayBuffer.
pub(crate) fn buffer_len(vm: &Vm, buffer: ObjRef) -> VmResult<usize> {
    if let Some(block) = vm.shared_block(buffer)? {
        return Ok(block.lock().bytes.len());
    }
    match buffer_bytes(vm, buffer)? {
        Some(bytes) => Ok(vm.heap.bytes_len(bytes)? as usize),
        None => Ok(0),
    }
}

/// The record with the bytes of an ArrayBuffer, or `None` for a detached or shared one.
#[inline]
pub(crate) fn buffer_bytes(vm: &Vm, buffer: ObjRef) -> VmResult<Option<ObjRef>> {
    Ok(match vm.heap.object(buffer)?.kind {
        Kind::ArrayBuffer {
            shared: false,
            block,
            ..
        } if block != NO_OBJECT => Some(ObjRef(block)),
        _ => None,
    })
}

/// Changes the number of bytes in a buffer's record. Clearing new ones is native work proportional
/// to their number, which is charged to the VM budget before a huge size is reserved.
pub(crate) fn resize_bytes(vm: &mut Vm, bytes: ObjRef, length: usize) -> VmResult<()> {
    let added = length.saturating_sub(vm.heap.bytes_len(bytes)? as usize);
    let mut work = crate::builtins::Work::new();
    work.add(vm, added)?;
    work.finish(vm)?;
    Ok(vm.heap.resize_bytes(bytes, length as u32)?)
}

/// Copies `count` bytes between two different buffers.
pub(crate) fn copy_bytes(
    vm: &mut Vm,
    from: ObjRef,
    start: usize,
    to: ObjRef,
    count: usize,
) -> VmResult<()> {
    for offset in (0..count).step_by(8) {
        let chunk = (count - offset).min(8);
        let raw = read_bytes(vm, from, start + offset, chunk)?;
        write_bytes(vm, to, offset, chunk, raw)?;
    }
    Ok(())
}

/// Whether a buffer has been detached by a transfer.
pub(crate) fn buffer_detached(vm: &Vm, buffer: ObjRef) -> VmResult<bool> {
    Ok(matches!(
        vm.heap.object(buffer)?.kind,
        Kind::ArrayBuffer { detached: true, .. }
    ))
}

/// Whether a buffer is an immutable ArrayBuffer (IsImmutableBuffer).
pub(crate) fn buffer_immutable(vm: &Vm, buffer: ObjRef) -> VmResult<bool> {
    Ok(matches!(
        vm.heap.object(buffer)?.kind,
        Kind::ArrayBuffer {
            immutable: true,
            ..
        }
    ))
}

/// IsTypedArrayFixedLength: a length-tracking view, or a view of a resizable ArrayBuffer, can
/// change length; a growable SharedArrayBuffer only grows, so its fixed-length views keep theirs.
pub(crate) fn is_fixed_length(vm: &Vm, view: &View) -> VmResult<bool> {
    if view.fixed.is_none() {
        return Ok(false);
    }
    Ok(!matches!(
        vm.heap.object(view.buffer)?.kind,
        Kind::ArrayBuffer {
            resizable: true,
            shared: false,
            ..
        }
    ))
}

/// The `maxByteLength` of a resizable buffer, or `None` for a fixed-length one.
pub(crate) fn buffer_max_length(vm: &Vm, buffer: ObjRef) -> VmResult<Option<usize>> {
    let record = *vm.heap.object(buffer)?;
    let Kind::ArrayBuffer {
        resizable: true, ..
    } = record.kind
    else {
        return Ok(None);
    };
    let max = match vm.heap.own_property(&record, names::BUFFER_MAX) {
        Some((slot, _)) => vm
            .heap
            .slot_value(&record, slot)?
            .as_number()
            .unwrap_or(0.0),
        None => 0.0,
    };
    Ok(Some(max as usize))
}

/// A new ArrayBuffer of `length` zero bytes, resizable up to `max` bytes when it is given.
pub(crate) fn allocate_buffer(
    vm: &mut Vm,
    length: usize,
    max: Option<usize>,
    proto: ObjRef,
    shared: bool,
) -> VmResult<ObjRef> {
    if length > MAX_BUFFER_BYTES || max.is_some_and(|max| max > MAX_BUFFER_BYTES) {
        return Err(vm.throw_error(ErrorKind::Range, "Array buffer allocation failed"));
    }
    // A SharedArrayBuffer keeps its bytes in a shared data block, which other agents may hold.
    let block = if shared {
        let mut work = crate::builtins::Work::new();
        work.add(vm, length)?;
        work.finish(vm)?;
        vm.new_shared_block(length, max)?
    } else {
        let bytes = vm.heap.alloc_bytes(0)?;
        resize_bytes(vm, bytes, length)?;
        bytes.0
    };
    let buffer = vm.heap.alloc_object(
        Value::object(proto),
        Kind::ArrayBuffer {
            resizable: max.is_some(),
            detached: false,
            shared,
            immutable: false,
            block,
        },
    )?;
    if let Some(max) = max {
        vm.heap
            .add_property_with(buffer, names::BUFFER_MAX, Value::number(max as f64), 0)?;
    }
    Ok(buffer)
}

/// Reads `count` bytes of a buffer from `start`, little-endian in the low bytes of the result.
pub(crate) fn read_bytes(vm: &Vm, buffer: ObjRef, start: usize, count: usize) -> VmResult<[u8; 8]> {
    match buffer_bytes(vm, buffer)? {
        Some(bytes) => Ok(vm.heap.read_bytes(bytes, start, count)?),
        None => read_shared(vm, buffer, start, count),
    }
}

/// `read_bytes` of a SharedArrayBuffer, whose bytes are in its shared block.
#[inline(never)]
fn read_shared(vm: &Vm, buffer: ObjRef, start: usize, count: usize) -> VmResult<[u8; 8]> {
    let mut raw = [0u8; 8];
    if let Some(block) = vm.shared_block(buffer)? {
        let state = block.lock();
        let end = (start + count).min(state.bytes.len());
        if start < end {
            raw[..end - start].copy_from_slice(&state.bytes[start..end]);
        }
    }
    Ok(raw)
}

/// Writes the low `count` bytes of `raw` into a buffer from `start`.
pub(crate) fn write_bytes(
    vm: &mut Vm,
    buffer: ObjRef,
    start: usize,
    count: usize,
    raw: [u8; 8],
) -> VmResult<()> {
    if let Some(bytes) = buffer_bytes(vm, buffer)? {
        return Ok(vm.heap.write_bytes(bytes, start, count, raw)?);
    }
    if let Some(block) = vm.shared_block(buffer)? {
        let mut state = block.lock();
        let end = (start + count).min(state.bytes.len());
        if start < end {
            state.bytes[start..end].copy_from_slice(&raw[..end - start]);
        }
    }
    Ok(())
}

/// The number whose bytes in an element of `element` are `raw`, unless it is a BigInt.
#[inline]
fn decode_number(element: Element, raw: [u8; 8]) -> Option<f64> {
    let bits = u64::from_le_bytes(raw);
    Some(match element {
        Element::Int8 => f64::from(bits as i8),
        Element::Uint8 | Element::Uint8Clamped => f64::from(bits as u8),
        Element::Int16 => f64::from(bits as i16),
        Element::Uint16 => f64::from(bits as u16),
        Element::Int32 => f64::from(bits as i32),
        Element::Uint32 => f64::from(bits as u32),
        Element::Float16 => float16_to_number(bits as u16),
        Element::Float32 => f64::from(f32::from_bits(bits as u32)),
        Element::Float64 => f64::from_bits(bits),
        Element::BigInt64 | Element::BigUint64 => return None,
    })
}

/// Decodes the element of `element` whose bytes are `raw`, in little-endian order.
pub(crate) fn decode(vm: &mut Vm, element: Element, raw: [u8; 8]) -> VmResult<Value> {
    if let Some(number) = decode_number(element, raw) {
        return Ok(Value::number(number));
    }
    vm.bigint_from_i128(if element == Element::BigUint64 {
        i128::from(u64::from_le_bytes(raw))
    } else {
        i128::from(i64::from_le_bytes(raw))
    })
}

/// The bytes of a number as `element`, which is not a BigInt type, stores it.
#[inline]
fn encode_number(element: Element, number: f64) -> [u8; 8] {
    let bits = match element {
        Element::Int8 | Element::Uint8 => u64::from(to_uint32(number) as u8),
        Element::Uint8Clamped => u64::from(clamp_u8(number)),
        Element::Int16 | Element::Uint16 => u64::from(to_uint32(number) as u16),
        Element::Int32 | Element::Uint32 => u64::from(to_uint32(number)),
        Element::Float16 => u64::from(number_to_float16(number)),
        Element::Float32 => u64::from((number as f32).to_bits()),
        Element::Float64 => number.to_bits(),
        Element::BigInt64 | Element::BigUint64 => 0,
    };
    bits.to_le_bytes()
}

/// The bytes of `value` as `element` stores them. A BigInt element takes the value modulo 2^64.
pub(crate) fn encode(element: Element, value: &Numeric) -> [u8; 8] {
    match value {
        Numeric::Big(number) if element.is_bigint() => {
            let low = number.as_uint_n(64);
            low.limbs.first().copied().unwrap_or(0).to_le_bytes()
        }
        Numeric::Number(number) => encode_number(element, *number),
        Numeric::Big(_) => [0; 8],
    }
}

/// Round directly from binary64 to IEEE-754 binary16, ties to even. Taking an
/// intermediate f32 would double-round values halfway between binary16 numbers.
pub(crate) fn number_to_float16(number: f64) -> u16 {
    let bits = number.to_bits();
    let sign = ((bits >> 48) as u16) & 0x8000;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    if exponent == 0x7ff {
        if fraction == 0 {
            return sign | 0x7c00;
        }
        return sign | 0x7e00;
    }
    if exponent == 0 {
        // Binary64 subnormals are far below half of binary16's minimum unit.
        return sign;
    }
    let power = exponent - 1023;
    if power > 15 {
        return sign | 0x7c00;
    }
    if power < -25 {
        return sign;
    }
    let significand = (1u64 << 52) | fraction;
    let shift = if power >= -14 {
        42u32
    } else {
        (28 - power) as u32
    };
    let quotient = significand >> shift;
    let remainder = significand & ((1u64 << shift) - 1);
    let midpoint = 1u64 << (shift - 1);
    let rounded =
        quotient + u64::from(remainder > midpoint || (remainder == midpoint && quotient & 1 != 0));
    if power < -14 {
        // Rounding can carry the largest subnormal into the smallest normal.
        return sign | rounded as u16;
    }
    if rounded == 2048 {
        return sign | (((power + 16) as u16) << 10);
    }
    sign | (((power + 15) as u16) << 10) | ((rounded as u16) & 0x03ff)
}

/// Expand binary16 exactly into binary64 without any rounding.
pub(crate) fn float16_to_number(raw: u16) -> f64 {
    let negative = raw & 0x8000 != 0;
    let exponent = (raw >> 10) & 31;
    let fraction = raw & 0x03ff;
    if exponent == 31 {
        return if fraction == 0 {
            if negative {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }
        } else {
            f64::NAN
        };
    }
    if exponent == 0 {
        let magnitude = f64::from(fraction) / 16_777_216.0;
        return if negative { -magnitude } else { magnitude };
    }
    let bits = (u32::from(raw & 0x8000) << 16)
        | ((u32::from(exponent) + 112) << 23)
        | (u32::from(fraction) << 13);
    f64::from(f32::from_bits(bits))
}

/// ToUint8Clamp: NaN and values up to zero become zero, values from 255 up become 255, and a
/// fraction rounds half to even.
fn clamp_u8(number: f64) -> u8 {
    if number.is_nan() || number <= 0.0 {
        return 0;
    }
    if number >= 255.0 {
        return 255;
    }
    let floor = number.floor();
    let fraction = number - floor;
    let rounded = if fraction < 0.5 {
        floor
    } else if fraction > 0.5 {
        floor + 1.0
    } else if floor % 2.0 == 0.0 {
        floor
    } else {
        floor + 1.0
    };
    rounded as u8
}

/// The window of a buffer that a typed array addresses.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    pub(crate) object: ObjRef,
    pub(crate) element: Element,
    pub(crate) buffer: ObjRef,
    pub(crate) offset: usize,
    /// The element count, or `None` for a length-tracking view of a resizable buffer.
    pub(crate) fixed: Option<usize>,
}

/// Where the element `index` of a typed array is: the record with the bytes and the first of them.
/// `None` stands for any case that is not plain: an index or a view that is out of bounds, a view
/// that tracks the length, or a shared or detached buffer.
#[inline]
fn plain_place(
    vm: &Vm,
    record: &Object,
    index: u32,
    write: bool,
) -> Option<(Element, ObjRef, usize)> {
    let Kind::TypedArray { element, buffer } = record.kind else {
        return None;
    };
    let element = Element::from_index(element);
    // `new_typed_array` makes these the first two properties.
    let offset = vm.heap.slot_value(record, 0).ok()?.as_number()? as usize;
    let length = vm.heap.slot_value(record, 1).ok()?.as_number()? as usize;
    let index = index as usize;
    if index >= length {
        return None;
    }
    let Kind::ArrayBuffer {
        shared: false,
        detached: false,
        immutable,
        block,
        ..
    } = vm.heap.object(ObjRef(buffer)).ok()?.kind
    else {
        return None;
    };
    if block == NO_OBJECT || write && immutable {
        return None;
    }
    let bytes = ObjRef(block);
    let size = element.size();
    let fits = offset + length * size <= vm.heap.bytes_len(bytes).ok()? as usize;
    fits.then_some((element, bytes, offset + index * size))
}

/// The number of elements of a typed array, in the plain cases of [`plain_place`].
pub(crate) fn plain_length(vm: &Vm, record: &Object) -> Option<Value> {
    let Kind::TypedArray { element, buffer } = record.kind else {
        return None;
    };
    let offset = vm.heap.slot_value(record, 0).ok()?.as_number()?;
    let length = vm.heap.slot_value(record, 1).ok()?;
    let Kind::ArrayBuffer {
        shared: false,
        detached: false,
        block,
        ..
    } = vm.heap.object(ObjRef(buffer)).ok()?.kind
    else {
        return None;
    };
    if block == NO_OBJECT {
        return None;
    }
    let size = Element::from_index(element).size() as f64;
    let bytes = f64::from(vm.heap.bytes_len(ObjRef(block)).ok()?);
    (offset + length.as_number()? * size <= bytes).then_some(length)
}

/// The element `index` of a typed array, in the plain cases of [`plain_place`].
#[inline]
pub(crate) fn plain_get(vm: &Vm, record: &Object, index: u32) -> Option<Value> {
    let (element, bytes, start) = plain_place(vm, record, index, false)?;
    let raw = vm.heap.read_bytes(bytes, start, element.size()).ok()?;
    decode_number(element, raw).map(Value::number)
}

/// Stores a number in the element `index` of a typed array, in the plain cases of
/// [`plain_place`]. The result is `false` when it did not.
#[inline]
pub(crate) fn plain_set(vm: &mut Vm, object: ObjRef, index: u32, value: f64) -> bool {
    let Ok(record) = vm.heap.object(object) else {
        return false;
    };
    let Some((element, bytes, start)) = plain_place(vm, record, index, true) else {
        return false;
    };
    if element.is_bigint() {
        return false;
    }
    let raw = encode_number(element, value);
    vm.heap
        .write_bytes(bytes, start, element.size(), raw)
        .is_ok()
}

/// The view of a typed array object, or `None` when `object` is not one.
pub(crate) fn view(vm: &Vm, object: ObjRef) -> VmResult<Option<View>> {
    let record = *vm.heap.object(object)?;
    let Kind::TypedArray { element, buffer } = record.kind else {
        return Ok(None);
    };
    let offset = match vm.heap.own_property(&record, names::TA_OFFSET) {
        Some((slot, _)) => vm
            .heap
            .slot_value(&record, slot)?
            .as_number()
            .unwrap_or(0.0),
        None => 0.0,
    };
    let fixed = match vm.heap.own_property(&record, names::TA_LENGTH) {
        Some((slot, _)) => vm
            .heap
            .slot_value(&record, slot)?
            .as_number()
            .map(|length| length as usize),
        None => Some(0),
    };
    Ok(Some(View {
        object,
        element: Element::from_index(element),
        buffer: ObjRef(buffer),
        offset: offset as usize,
        fixed,
    }))
}

impl View {
    /// The element count now, or `None` when the buffer is detached or the window no longer fits.
    pub(crate) fn length(&self, vm: &Vm) -> VmResult<Option<usize>> {
        if buffer_detached(vm, self.buffer)? {
            return Ok(None);
        }
        let bytes = buffer_len(vm, self.buffer)?;
        let size = self.element.size();
        match self.fixed {
            Some(length) => {
                if self.offset + length * size > bytes {
                    Ok(None)
                } else {
                    Ok(Some(length))
                }
            }
            None => {
                if self.offset > bytes {
                    Ok(None)
                } else {
                    Ok(Some((bytes - self.offset) / size))
                }
            }
        }
    }

    /// Copies one in-bounds element as raw bytes to `target`, a view of the same element type.
    /// The caller must establish that both indices are present and choose the overlap direction.
    /// Avoiding a Number/BigInt round trip preserves NaN payload bits and
    /// does not allocate a BigInt for each element copied.
    pub(crate) fn copy_element(
        &self,
        vm: &mut Vm,
        from: usize,
        target: &View,
        to: usize,
    ) -> VmResult<()> {
        let size = self.element.size();
        let source_offset = self.offset + from * size;
        let target_offset = target.offset + to * size;
        let raw = read_bytes(vm, self.buffer, source_offset, size)?;
        write_bytes(vm, target.buffer, target_offset, size, raw)
    }

    /// Copies `count` elements to `target`, a view of the same element type, as raw bytes, so NaN
    /// payloads are kept. The source is read before any write, since the views may overlap. The
    /// caller must establish that the source elements are present; a target element that is not
    /// is skipped, as `store` skips it.
    pub(crate) fn copy_elements(
        &self,
        vm: &mut Vm,
        from: usize,
        count: usize,
        target: &View,
        to: usize,
    ) -> VmResult<()> {
        let size = self.element.size();
        let present = target.length(vm)?.unwrap_or(0).saturating_sub(to);
        let count = count.min(present);
        let mut raw = Vec::new();
        raw.try_reserve_exact(count).map_err(|_| Exn::OutOfMemory)?;
        for index in from..from + count {
            raw.push(read_bytes(
                vm,
                self.buffer,
                self.offset + index * size,
                size,
            )?);
        }
        for (index, bytes) in (to..).zip(raw) {
            write_bytes(vm, target.buffer, target.offset + index * size, size, bytes)?;
        }
        Ok(())
    }

    /// The element at `index` as a value, or undefined when the index is not in the window.
    pub(crate) fn get(&self, vm: &mut Vm, index: usize) -> VmResult<Value> {
        let length = self.length(vm)?;
        match length {
            Some(length) if index < length => {
                let size = self.element.size();
                let raw = read_bytes(vm, self.buffer, self.offset + index * size, size)?;
                decode(vm, self.element, raw)
            }
            _ => Ok(Value::UNDEFINED),
        }
    }

    /// Stores an already converted value at `index`, if the index is in the window.
    pub(crate) fn store(&self, vm: &mut Vm, index: usize, value: &Numeric) -> VmResult<()> {
        let length = self.length(vm)?;
        if let Some(length) = length {
            if index < length {
                let size = self.element.size();
                let raw = encode(self.element, value);
                write_bytes(vm, self.buffer, self.offset + index * size, size, raw)?;
            }
        }
        Ok(())
    }
}

/// ToNumber, or ToBigInt for the BigInt element types, of a value about to be stored.
pub(crate) fn convert(vm: &mut Vm, element: Element, value: Value) -> VmResult<Numeric> {
    if element.is_bigint() {
        Ok(Numeric::Big(crate::bigint_builtins::to_bigint(vm, value)?))
    } else {
        Ok(Numeric::Number(vm.coerce_number(value)?))
    }
}

/// The numeric value of a key that names an integer-indexed property. A key that is not a
/// canonical numeric string names an ordinary property, which gives `None`.
pub(crate) fn numeric_key(vm: &Vm, key: Key) -> Option<f64> {
    match key {
        Key::Index(index) => Some(f64::from(index)),
        Key::Atom(atom) => {
            if vm.heap.atoms.is_symbol(atom) {
                return None;
            }
            // A canonical numeric string starts like one.
            let first = vm.heap.atoms.name(atom).and_then(|name| name.unit(0));
            if !matches!(first, Some(0x2D | 0x30..=0x39 | 0x49 | 0x4E)) {
                return None;
            }
            let text = vm.atom_text(atom);
            if text == "-0" {
                return Some(-0.0);
            }
            let number = string_to_number(&crate::string::JsStr::from_str_lossless(&text));
            if number_to_string(number) == text {
                Some(number)
            } else {
                None
            }
        }
        Key::Absent => None,
    }
}

/// Whether `number` is an index in the window of `view`, and which one.
fn valid_index(vm: &Vm, view: &View, number: f64) -> VmResult<Option<usize>> {
    if number.fract() != 0.0 || (number == 0.0 && number.is_sign_negative()) || number < 0.0 {
        return Ok(None);
    }
    let Some(length) = view.length(vm)? else {
        return Ok(None);
    };
    if number < length as f64 {
        Ok(Some(number as usize))
    } else {
        Ok(None)
    }
}

/// [[Get]] for an integer-indexed key. `None` leaves the key to the ordinary path.
pub(crate) fn get_key(vm: &mut Vm, object: ObjRef, key: Key) -> VmResult<Option<Value>> {
    let Some(view) = view(vm, object)? else {
        return Ok(None);
    };
    let Some(number) = numeric_key(vm, key) else {
        return Ok(None);
    };
    match valid_index(vm, &view, number)? {
        Some(index) => Ok(Some(view.get(vm, index)?)),
        None => Ok(Some(Value::UNDEFINED)),
    }
}

/// [[Set]] for an integer-indexed key. The value converts before the index is checked.
pub(crate) fn set_key(
    vm: &mut Vm,
    object: ObjRef,
    key: Key,
    value: Value,
) -> VmResult<Option<bool>> {
    let Some(view) = view(vm, object)? else {
        return Ok(None);
    };
    let Some(number) = numeric_key(vm, key) else {
        return Ok(None);
    };
    if buffer_immutable(vm, view.buffer)? {
        return Ok(Some(false));
    }
    let converted = convert(vm, view.element, value)?;
    if let Some(index) = valid_index(vm, &view, number)? {
        view.store(vm, index, &converted)?;
    }
    Ok(Some(true))
}

/// [[HasProperty]] for an integer-indexed key.
pub(crate) fn has_key(vm: &Vm, object: ObjRef, key: Key) -> VmResult<Option<bool>> {
    let Some(view) = view(vm, object)? else {
        return Ok(None);
    };
    let Some(number) = numeric_key(vm, key) else {
        return Ok(None);
    };
    Ok(Some(valid_index(vm, &view, number)?.is_some()))
}

/// The own property of an integer-indexed key, which is writable, enumerable and configurable,
/// or only enumerable over an immutable buffer.
pub(crate) fn own_descriptor_key(
    vm: &mut Vm,
    object: ObjRef,
    key: Key,
) -> VmResult<Option<Option<PropertyDescriptor>>> {
    let Some(view) = view(vm, object)? else {
        return Ok(None);
    };
    let Some(number) = numeric_key(vm, key) else {
        return Ok(None);
    };
    match valid_index(vm, &view, number)? {
        Some(index) => {
            let value = view.get(vm, index)?;
            let mutable = !buffer_immutable(vm, view.buffer)?;
            Ok(Some(Some(PropertyDescriptor {
                value: Some(value),
                writable: Some(mutable),
                enumerable: Some(true),
                configurable: Some(mutable),
                ..PropertyDescriptor::default()
            })))
        }
        None => Ok(Some(None)),
    }
}

/// The indices a typed array lists among its own keys, in order.
pub(crate) fn own_index_keys(vm: &Vm, object: ObjRef) -> VmResult<Option<Vec<Key>>> {
    let Some(view) = view(vm, object)? else {
        return Ok(None);
    };
    let length = view.length(vm)?.unwrap_or(0);
    Ok(Some(
        (0..length).map(|index| Key::Index(index as u32)).collect(),
    ))
}

/// [[DefineOwnProperty]] for an integer-indexed key. The property must be writable, enumerable
/// and configurable, and it may carry a value.
pub(crate) fn define_key(
    vm: &mut Vm,
    object: ObjRef,
    key: Key,
    desc: PropertyDescriptor,
) -> VmResult<Option<bool>> {
    let Some(view) = view(vm, object)? else {
        return Ok(None);
    };
    let Some(number) = numeric_key(vm, key) else {
        return Ok(None);
    };
    let Some(index) = valid_index(vm, &view, number)? else {
        return Ok(Some(false));
    };
    if buffer_immutable(vm, view.buffer)? {
        // The element is a non-configurable, non-writable data property, so only a definition
        // that changes nothing succeeds; any value differing by SameValue fails, even one that
        // would convert to the current value (ValidateAndApplyPropertyDescriptor).
        if desc.configurable == Some(true)
            || desc.enumerable == Some(false)
            || desc.is_accessor()
            || desc.writable == Some(true)
        {
            return Ok(Some(false));
        }
        if let Some(value) = desc.value {
            let current = view.get(vm, index)?;
            return Ok(Some(vm.same_value(value, current)?));
        }
        return Ok(Some(true));
    }
    if desc.configurable == Some(false)
        || desc.enumerable == Some(false)
        || desc.is_accessor()
        || desc.writable == Some(false)
    {
        return Ok(Some(false));
    }
    if let Some(value) = desc.value {
        let converted = convert(vm, view.element, value)?;
        view.store(vm, index, &converted)?;
    }
    Ok(Some(true))
}

/// [[Delete]] for an integer-indexed key: an index in the window cannot be deleted.
pub(crate) fn delete_key(vm: &Vm, object: ObjRef, key: Key) -> VmResult<Option<bool>> {
    let Some(view) = view(vm, object)? else {
        return Ok(None);
    };
    let Some(number) = numeric_key(vm, key) else {
        return Ok(None);
    };
    Ok(Some(valid_index(vm, &view, number)?.is_none()))
}

/// The `Vm` helpers of this module, which the constructors use.
impl Vm {
    /// A typed array of `element` over `buffer`, with the given byte offset and element count
    /// (`None` for a length-tracking view).
    pub(crate) fn new_typed_array(
        &mut self,
        element: Element,
        buffer: ObjRef,
        offset: usize,
        length: Option<usize>,
        proto: ObjRef,
    ) -> VmResult<ObjRef> {
        let object = self.heap.alloc_object(
            Value::object(proto),
            Kind::TypedArray {
                element: element.index(),
                buffer: buffer.0,
            },
        )?;
        self.heap
            .add_property_with(object, names::TA_OFFSET, Value::number(offset as f64), 0)?;
        let length_value = match length {
            Some(length) => Value::number(length as f64),
            None => Value::UNDEFINED,
        };
        self.heap
            .add_property_with(object, names::TA_LENGTH, length_value, 0)?;
        Ok(object)
    }

    /// The element type of a typed array, or a TypeError when `value` is not one.
    pub(crate) fn typed_array_view(&mut self, value: Value, method: &str) -> VmResult<View> {
        if let Some(object) = value.as_object() {
            if let Some(view) = view(self, object)? {
                return Ok(view);
            }
        }
        let message = format!("{method} called on incompatible receiver");
        Err(self.throw_error(ErrorKind::Type, &message))
    }
}
