//! The URI functions: encodeURI, encodeURIComponent, decodeURI and decodeURIComponent, and the
//! legacy escape and unescape (Annex B.2.1).

use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// The ASCII marks that every URI function keeps unescaped.
const MARKS: &[u8] = b"-_.!~*'()";
/// The reserved characters. encodeURI keeps them, and decodeURI keeps their escapes.
const RESERVED: &[u8] = b";/?:@&=+$,#";

/// encodeURI (`reserved` true) and encodeURIComponent. A code point outside the kept set becomes
/// its UTF-8 bytes, each as an uppercase `%XX` escape. A lone surrogate cannot be encoded.
pub(crate) fn encode(vm: &mut Vm, args: &[Value], reserved: bool) -> VmResult<Value> {
    let text = vm.coerce_js_string(arg(args, 0))?;
    let mut units = Vec::new();
    // Two bytes for each of the up to nine units that one becomes, while the list grows.
    vm.need(text.len().saturating_mul(54))?;
    text.push_units_to(&mut units);
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        index += 1;
        if unit < 0x80 && is_kept(unit as u8, reserved) {
            out.push(unit);
            continue;
        }
        let code_point = match unit {
            0xD800..=0xDBFF => {
                let Some(low) = units
                    .get(index)
                    .copied()
                    .filter(|low| (0xDC00..=0xDFFF).contains(low))
                else {
                    return Err(malformed(vm));
                };
                index += 1;
                0x1_0000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00)
            }
            0xDC00..=0xDFFF => return Err(malformed(vm)),
            _ => u32::from(unit),
        };
        let Some(character) = char::from_u32(code_point) else {
            return Err(malformed(vm));
        };
        let mut buffer = [0u8; 4];
        for &byte in character.encode_utf8(&mut buffer).as_bytes() {
            push_escape(&mut out, byte);
        }
    }
    vm.units_value(&out)
}

/// decodeURI (`reserved` true) and decodeURIComponent. An escape of a reserved character is kept
/// as written when `reserved` is true. A malformed escape, or a UTF-8 sequence that is overlong,
/// a surrogate or past U+10FFFF, is a URIError.
pub(crate) fn decode(vm: &mut Vm, args: &[Value], reserved: bool) -> VmResult<Value> {
    let text = vm.coerce_js_string(arg(args, 0))?;
    let mut units = Vec::new();
    // Two bytes for each of the up to nine units that one becomes, while the list grows.
    vm.need(text.len().saturating_mul(54))?;
    text.push_units_to(&mut units);
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        if unit != u16::from(b'%') {
            out.push(unit);
            index += 1;
            continue;
        }
        let start = index;
        let Some(lead) = escape_at(&units, index) else {
            return Err(malformed(vm));
        };
        index += 3;
        if lead < 0x80 {
            if reserved && RESERVED.contains(&lead) {
                out.extend_from_slice(&units[start..index]);
            } else {
                out.push(u16::from(lead));
            }
            continue;
        }
        let count = lead.leading_ones() as usize;
        if !(2..=4).contains(&count) {
            return Err(malformed(vm));
        }
        let mut code_point = u32::from(lead) & (0x7F >> count);
        for _ in 1..count {
            let Some(next) = escape_at(&units, index) else {
                return Err(malformed(vm));
            };
            if next & 0xC0 != 0x80 {
                return Err(malformed(vm));
            }
            code_point = (code_point << 6) | u32::from(next & 0x3F);
            index += 3;
        }
        let minimum = match count {
            2 => 0x80,
            3 => 0x800,
            _ => 0x1_0000,
        };
        let Some(character) = char::from_u32(code_point).filter(|_| code_point >= minimum) else {
            return Err(malformed(vm));
        };
        let mut buffer = [0u16; 2];
        out.extend_from_slice(character.encode_utf16(&mut buffer));
    }
    vm.units_value(&out)
}

fn is_kept(byte: u8, reserved: bool) -> bool {
    byte.is_ascii_alphanumeric() || MARKS.contains(&byte) || (reserved && RESERVED.contains(&byte))
}

fn push_escape(out: &mut Vec<u16>, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.push(u16::from(b'%'));
    out.push(u16::from(HEX[usize::from(byte >> 4)]));
    out.push(u16::from(HEX[usize::from(byte & 0x0F)]));
}

/// The byte that the `%XX` escape starting at `index` names, if an escape starts there.
fn escape_at(units: &[u16], index: usize) -> Option<u8> {
    if units.get(index) != Some(&u16::from(b'%')) {
        return None;
    }
    let high = hex_digit(*units.get(index + 1)?)?;
    let low = hex_digit(*units.get(index + 2)?)?;
    Some(high << 4 | low)
}

fn hex_digit(unit: u16) -> Option<u8> {
    let byte = u8::try_from(unit).ok()?;
    (byte as char).to_digit(16).map(|digit| digit as u8)
}

fn malformed(vm: &mut Vm) -> Exn {
    vm.throw_error(ErrorKind::Uri, "URI malformed")
}

/// escape: a code unit outside `A-Za-z0-9@*_+-./` becomes `%XX` below 256 and `%uXXXX` above
/// (Annex B.2.1.1).
pub(crate) fn escape(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let text = vm.coerce_js_string(arg(args, 0))?;
    let mut units = Vec::new();
    // Two bytes for each of the up to nine units that one becomes, while the list grows.
    vm.need(text.len().saturating_mul(54))?;
    text.push_units_to(&mut units);
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    for unit in units {
        let kept = u8::try_from(unit)
            .is_ok_and(|byte| byte.is_ascii_alphanumeric() || b"@*_+-./".contains(&byte));
        if kept {
            out.push(unit);
        } else if unit < 0x100 {
            push_escape(&mut out, unit as u8);
        } else {
            out.extend([u16::from(b'%'), u16::from(b'u')]);
            for shift in [12, 8, 4, 0] {
                out.push(u16::from(HEX[usize::from((unit >> shift) & 0x0F)]));
            }
        }
    }
    vm.units_value(&out)
}

/// unescape: each `%uXXXX` and `%XX` escape becomes the code unit it names; any other `%` is
/// kept (Annex B.2.1.2).
pub(crate) fn unescape(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let text = vm.coerce_js_string(arg(args, 0))?;
    let mut units = Vec::new();
    // Two bytes for each of the up to nine units that one becomes, while the list grows.
    vm.need(text.len().saturating_mul(54))?;
    text.push_units_to(&mut units);
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let hex = |at: usize, count: usize| -> Option<u16> {
        let digits = units.get(at..at + count)?;
        digits.iter().try_fold(0u16, |value, &unit| {
            Some(value << 4 | u16::from(hex_digit(unit)?))
        })
    };
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        if unit == u16::from(b'%') {
            if units.get(index + 1) == Some(&u16::from(b'u')) {
                if let Some(value) = hex(index + 2, 4) {
                    out.push(value);
                    index += 6;
                    continue;
                }
            } else if let Some(value) = hex(index + 1, 2) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(unit);
        index += 1;
    }
    vm.units_value(&out)
}
