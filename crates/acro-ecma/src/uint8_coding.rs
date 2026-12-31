//! The six ES2026 Uint8Array Base64 and hexadecimal conversion methods.
//!
//! The decoders retain completed bytes and the last fully consumed input index.
//! SetFrom* must commit these bytes even if a later chunk is malformed.
//! Decoding never invokes script, and the typed array is revalidated after
//! observable option getters. No host codec, external crate, or unsafe code.

use crate::builtins::arg;
use crate::heap::{ATTR_DEFAULT, Kind, MAX_STRING_UNITS};
use crate::ops::Key;
use crate::string::JsStr;
use crate::typed_array::{Element, View, read_bytes, write_bytes};
use crate::typed_array_builtins::allocate_typed;
use crate::value::{StrRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

#[derive(Clone, Copy)]
enum Tail {
    Loose,
    Strict,
    Stop,
}

#[derive(Clone, Copy)]
struct Base64Options {
    url: bool,
    tail: Tail,
    omit_padding: bool,
}

struct Decoded {
    bytes: Vec<u8>,
    read: usize,
    invalid: bool,
}

fn is_text(vm: &mut Vm, value: Value, expected: &str) -> VmResult<bool> {
    let Some(handle) = value.as_string() else {
        return Ok(false);
    };
    let text = vm.heap.flat(handle)?;
    if text.len() != expected.len() {
        return Ok(false);
    }
    Ok(expected
        .bytes()
        .enumerate()
        .all(|(index, byte)| text.unit(index) == Some(u16::from(byte))))
}

fn options_object(vm: &mut Vm, value: Value) -> VmResult<Option<Value>> {
    if value.is_undefined() {
        return Ok(None);
    }
    if value.as_object().is_some() {
        return Ok(Some(value));
    }
    Err(vm.throw_error(ErrorKind::Type, "Options must be an object"))
}

fn option(vm: &mut Vm, object: Option<Value>, name: &str) -> VmResult<Value> {
    let Some(object) = object else {
        return Ok(Value::UNDEFINED);
    };
    let atom = vm.heap.intern_str(name)?;
    vm.get_by_key(object, Key::Atom(atom))
}

fn base64_options(vm: &mut Vm, input: Value, decoding: bool) -> VmResult<Base64Options> {
    let object = options_object(vm, input)?;
    let alphabet = option(vm, object, "alphabet")?;
    let url = if alphabet.is_undefined() || is_text(vm, alphabet, "base64")? {
        false
    } else if is_text(vm, alphabet, "base64url")? {
        true
    } else {
        return Err(vm.throw_error(ErrorKind::Type, "Invalid Base64 alphabet"));
    };
    let (tail, omit_padding) = if decoding {
        let handling = option(vm, object, "lastChunkHandling")?;
        let tail = if handling.is_undefined() || is_text(vm, handling, "loose")? {
            Tail::Loose
        } else if is_text(vm, handling, "strict")? {
            Tail::Strict
        } else if is_text(vm, handling, "stop-before-partial")? {
            Tail::Stop
        } else {
            return Err(vm.throw_error(ErrorKind::Type, "Invalid Base64 lastChunkHandling"));
        };
        (tail, false)
    } else {
        let omit = option(vm, object, "omitPadding")?;
        (Tail::Loose, vm.to_boolean(omit)?)
    };
    Ok(Base64Options {
        url,
        tail,
        omit_padding,
    })
}

fn string_input(vm: &mut Vm, value: Value) -> VmResult<StrRef> {
    let Some(handle) = value.as_string() else {
        return Err(vm.throw_error(ErrorKind::Type, "Input must be a String"));
    };
    // A rope's units are not directly addressable. Flatten once, charged to
    // the engine heap, before the allocation-free code-unit scan.
    vm.heap.flat(handle)?;
    Ok(handle)
}

fn uint8_view(vm: &mut Vm, this: Value, method: &str) -> VmResult<View> {
    let view = vm.typed_array_view(this, method)?;
    if view.element != Element::Uint8 {
        return Err(vm.throw_error(ErrorKind::Type, "Receiver must be a Uint8Array"));
    }
    Ok(view)
}

fn view_length(vm: &mut Vm, view: &View) -> VmResult<usize> {
    view.length(vm)?
        .ok_or_else(|| vm.throw_error(ErrorKind::Type, "Uint8Array is detached or out of bounds"))
}

fn hex_digit(unit: u16) -> Option<u8> {
    match unit {
        48..=57 => Some((unit - 48) as u8),
        65..=70 => Some((unit - 65 + 10) as u8),
        97..=102 => Some((unit - 97 + 10) as u8),
        _ => None,
    }
}

fn base64_digit(unit: u16, url: bool) -> Option<u8> {
    match unit {
        65..=90 => Some((unit - 65) as u8),
        97..=122 => Some((unit - 97 + 26) as u8),
        48..=57 => Some((unit - 48 + 52) as u8),
        43 if !url => Some(62),
        47 if !url => Some(63),
        45 if url => Some(62),
        95 if url => Some(63),
        _ => None,
    }
}

fn whitespace(unit: u16) -> bool {
    matches!(unit, 9 | 10 | 12 | 13 | 32)
}

fn unit(vm: &Vm, handle: StrRef, index: usize) -> VmResult<u16> {
    vm.heap
        .string(handle)?
        .unit(index)
        .ok_or(Exn(&Failure::Internal("string index")))
}

fn push_byte(output: &mut Vec<u8>, byte: u8, budget: usize) -> VmResult<()> {
    // A decoder's transient native vector must not bypass the configured
    // managed-heap allocation ceiling. The remaining live heap is separately
    // checked when the resulting typed array is allocated.
    if output.len() >= budget {
        return Err(Exn::OUT_OF_MEMORY);
    }
    if output.len() == output.capacity() {
        let capacity = output.capacity();
        let next = capacity.saturating_mul(2).max(64).min(budget);
        output
            .try_reserve_exact(next - output.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
    }
    output.push(byte);
    Ok(())
}

fn decoded(bytes: Vec<u8>, read: usize, invalid: bool) -> Decoded {
    Decoded {
        bytes,
        read,
        invalid,
    }
}

fn from_hex(vm: &mut Vm, input: StrRef, max: usize) -> VmResult<Decoded> {
    let length = vm.heap.string(input)?.len();
    let native_budget = vm.heap.stats().limit_bytes;
    let mut bytes = Vec::new();
    if length % 2 != 0 {
        return Ok(decoded(bytes, 0, true));
    }
    let mut read = 0;
    while read < length && bytes.len() < max {
        if read != 0 && read % 4096 == 0 {
            vm.charge_native_work(4096)?;
        }
        let left = hex_digit(unit(vm, input, read)?);
        let right = hex_digit(unit(vm, input, read + 1)?);
        let (Some(left), Some(right)) = (left, right) else {
            return Ok(decoded(bytes, read, true));
        };
        push_byte(&mut bytes, (left << 4) | right, native_budget)?;
        read += 2;
    }
    vm.charge_native_work((read % 4096) as u64)?;
    Ok(decoded(bytes, read, false))
}

fn decode_chunk(
    bytes: &mut Vec<u8>,
    chunk: &[u8; 4],
    count: usize,
    strict: bool,
    budget: usize,
) -> VmResult<bool> {
    if strict && ((count == 2 && chunk[1] & 15 != 0) || (count == 3 && chunk[2] & 3 != 0)) {
        return Ok(false);
    }
    push_byte(bytes, (chunk[0] << 2) | (chunk[1] >> 4), budget)?;
    if count >= 3 {
        push_byte(bytes, (chunk[1] << 4) | (chunk[2] >> 2), budget)?;
    }
    if count == 4 {
        push_byte(bytes, (chunk[2] << 6) | chunk[3], budget)?;
    }
    Ok(true)
}

fn skip_whitespace(vm: &mut Vm, input: StrRef, mut index: usize, length: usize) -> VmResult<usize> {
    while index < length && whitespace(unit(vm, input, index)?) {
        index += 1;
        if (index & 4095) == 0 {
            vm.charge_native_work(4096)?;
        }
    }
    Ok(index)
}

fn from_base64(
    vm: &mut Vm,
    input: StrRef,
    options: Base64Options,
    max: usize,
) -> VmResult<Decoded> {
    let length = vm.heap.string(input)?.len();
    let native_budget = vm.heap.stats().limit_bytes;
    let mut bytes = Vec::new();
    if max == 0 {
        return Ok(decoded(bytes, 0, false));
    }
    let mut chunk = [0u8; 4];
    let mut count = 0usize;
    let mut read = 0usize;
    let mut index = 0usize;
    loop {
        index = skip_whitespace(vm, input, index, length)?;
        if index == length {
            if count != 0 {
                match options.tail {
                    Tail::Stop => return Ok(decoded(bytes, read, false)),
                    Tail::Strict => return Ok(decoded(bytes, read, true)),
                    Tail::Loose => {
                        if count == 1 {
                            return Ok(decoded(bytes, read, true));
                        }
                        decode_chunk(&mut bytes, &chunk, count, false, native_budget)?;
                    }
                }
            }
            vm.charge_native_work((index % 4096) as u64)?;
            return Ok(decoded(bytes, length, false));
        }
        let character = unit(vm, input, index)?;
        index += 1;
        if (index & 4095) == 0 {
            vm.charge_native_work(4096)?;
        }
        if character == 61 {
            if count < 2 {
                return Ok(decoded(bytes, read, true));
            }
            index = skip_whitespace(vm, input, index, length)?;
            if count == 2 {
                if index == length {
                    return Ok(decoded(bytes, read, !matches!(options.tail, Tail::Stop)));
                }
                if unit(vm, input, index)? == 61 {
                    index = skip_whitespace(vm, input, index + 1, length)?;
                }
            }
            if index < length {
                return Ok(decoded(bytes, read, true));
            }
            if !decode_chunk(
                &mut bytes,
                &chunk,
                count,
                matches!(options.tail, Tail::Strict),
                native_budget,
            )? {
                return Ok(decoded(bytes, read, true));
            }
            return Ok(decoded(bytes, length, false));
        }
        let Some(digit) = base64_digit(character, options.url) else {
            return Ok(decoded(bytes, read, true));
        };
        let remaining = max - bytes.len();
        if (remaining == 1 && count == 2) || (remaining == 2 && count == 3) {
            return Ok(decoded(bytes, read, false));
        }
        chunk[count] = digit;
        count += 1;
        if count == 4 {
            decode_chunk(&mut bytes, &chunk, 4, false, native_budget)?;
            count = 0;
            chunk = [0; 4];
            read = index;
            if bytes.len() == max {
                return Ok(decoded(bytes, read, false));
            }
        }
    }
}

fn write_decoded(vm: &mut Vm, view: View, result: &Decoded) -> VmResult<()> {
    for (index, chunk) in result.bytes.chunks(8).enumerate() {
        let offset = index * 8;
        if offset != 0 && offset % 4096 == 0 {
            vm.charge_native_work(4096)?;
        }
        let mut raw = [0; 8];
        raw[..chunk.len()].copy_from_slice(chunk);
        write_bytes(vm, view.buffer, view.offset + offset, chunk.len(), raw)?;
    }
    vm.charge_native_work((result.bytes.len() % 4096) as u64)
}

fn syntax(vm: &mut Vm) -> Exn {
    vm.throw_error(ErrorKind::Syntax, "Invalid encoded string")
}

fn from_decoded(vm: &mut Vm, result: Decoded) -> VmResult<Value> {
    if result.invalid {
        return Err(syntax(vm));
    }
    let proto = vm.realm.typed_protos[usize::from(Element::Uint8.index())];
    let target = allocate_typed(vm, Element::Uint8, result.bytes.len(), proto)?;
    let view = uint8_view(vm, target, "Uint8Array")?;
    write_decoded(vm, view, &result)?;
    Ok(target)
}

fn write_result(vm: &mut Vm, result: &Decoded) -> VmResult<Value> {
    let object = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let read = vm.heap.intern_str("read")?;
    let written = vm.heap.intern_str("written")?;
    vm.heap.add_property_with(
        object,
        read,
        Value::number(result.read as f64),
        ATTR_DEFAULT,
    )?;
    vm.heap.add_property_with(
        object,
        written,
        Value::number(result.bytes.len() as f64),
        ATTR_DEFAULT,
    )?;
    Ok(Value::object(object))
}

pub(crate) fn from_hex_method(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let input = string_input(vm, arg(args, 0))?;
    let result = from_hex(vm, input, usize::MAX)?;
    from_decoded(vm, result)
}

pub(crate) fn from_base64_method(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    // The string type check precedes observable option getters.
    let input_value = arg(args, 0);
    if input_value.as_string().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Input must be a String"));
    }
    let options = base64_options(vm, arg(args, 1), true)?;
    let input = string_input(vm, input_value)?;
    let result = from_base64(vm, input, options, usize::MAX)?;
    from_decoded(vm, result)
}

pub(crate) fn set_from_hex(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let view = uint8_view(vm, this, "Uint8Array.prototype.setFromHex")?;
    crate::typed_array_methods::reject_immutable(vm, &view, "Uint8Array.prototype.setFromHex")?;
    let input = string_input(vm, arg(args, 0))?;
    let length = view_length(vm, &view)?;
    let result = from_hex(vm, input, length)?;
    write_decoded(vm, view, &result)?;
    if result.invalid {
        return Err(syntax(vm));
    }
    write_result(vm, &result)
}

pub(crate) fn set_from_base64(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let view = uint8_view(vm, this, "Uint8Array.prototype.setFromBase64")?;
    crate::typed_array_methods::reject_immutable(vm, &view, "Uint8Array.prototype.setFromBase64")?;
    let input_value = arg(args, 0);
    if input_value.as_string().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Input must be a String"));
    }
    let options = base64_options(vm, arg(args, 1), true)?;
    let length = view_length(vm, &view)?;
    let input = string_input(vm, input_value)?;
    let result = from_base64(vm, input, options, length)?;
    write_decoded(vm, view, &result)?;
    if result.invalid {
        return Err(syntax(vm));
    }
    write_result(vm, &result)
}

const HEX: &[u8; 16] = b"0123456789abcdef";
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(crate) fn to_hex(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let view = uint8_view(vm, this, "Uint8Array.prototype.toHex")?;
    let length = view_length(vm, &view)?;
    let capacity = length.checked_mul(2).ok_or(Exn::OUT_OF_MEMORY)?;
    if capacity > MAX_STRING_UNITS || capacity > vm.heap.stats().limit_bytes {
        return Err(Exn::OUT_OF_MEMORY);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(capacity)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    for index in 0..length {
        if index != 0 && (index & 4095) == 0 {
            vm.charge_native_work(4096)?;
        }
        let byte = read_bytes(vm, view.buffer, view.offset + index, 1)?[0];
        output.push(HEX[usize::from(byte >> 4)]);
        output.push(HEX[usize::from(byte & 15)]);
    }
    vm.charge_native_work((length % 4096) as u64)?;
    vm.alloc_string_value(JsStr::Latin1(output.into()))
}

pub(crate) fn to_base64(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let view = uint8_view(vm, this, "Uint8Array.prototype.toBase64")?;
    let options = base64_options(vm, arg(args, 0), false)?;
    let length = view_length(vm, &view)?;
    let capacity = length
        .checked_add(2)
        .and_then(|count| count.checked_div(3))
        .and_then(|count| count.checked_mul(4))
        .ok_or(Exn::OUT_OF_MEMORY)?;
    if capacity > MAX_STRING_UNITS || capacity > vm.heap.stats().limit_bytes {
        return Err(Exn::OUT_OF_MEMORY);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(capacity)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    let alphabet = if options.url { BASE64URL } else { BASE64 };
    let mut index = 0;
    while index < length {
        if index != 0 && index % 4096 < 3 {
            vm.charge_native_work(4096)?;
        }
        let count = (length - index).min(3);
        let first = read_bytes(vm, view.buffer, view.offset + index, 1)?[0];
        let second = if count >= 2 {
            read_bytes(vm, view.buffer, view.offset + index + 1, 1)?[0]
        } else {
            0
        };
        let third = if count == 3 {
            read_bytes(vm, view.buffer, view.offset + index + 2, 1)?[0]
        } else {
            0
        };
        output.push(alphabet[usize::from(first >> 2)]);
        output.push(alphabet[usize::from(((first & 3) << 4) | (second >> 4))]);
        if count >= 2 {
            output.push(alphabet[usize::from(((second & 15) << 2) | (third >> 6))]);
        } else if !options.omit_padding {
            output.push(b'=');
        }
        if count == 3 {
            output.push(alphabet[usize::from(third & 63)]);
        } else if !options.omit_padding {
            output.push(b'=');
        }
        index += count;
    }
    vm.charge_native_work((length % 4096) as u64)?;
    vm.alloc_string_value(JsStr::Latin1(output.into()))
}
