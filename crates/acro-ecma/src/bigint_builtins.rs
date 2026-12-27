//! The BigInt function, and the methods of BigInt.prototype.

use crate::bigint::{BigNum, parse_bigint_text};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{ErrorKind, Vm, VmResult};

/// The largest index, 2^53 - 1, that ToIndex accepts.
const MAX_INDEX: f64 = 9_007_199_254_740_991.0;
/// The most bits an asUintN result of a negative value may have, past which it throws.
const MAX_BITS: u64 = 1 << 30;

/// ToBigInt: the BigInt a value converts to. A number is a TypeError, and a string that is not a
/// BigInt is a SyntaxError.
pub(crate) fn to_bigint(vm: &mut Vm, value: Value) -> VmResult<BigNum> {
    let primitive = vm.convert_to_primitive(value, "number")?;
    if primitive.is_bigint() {
        return vm.read_bigint(primitive);
    }
    if let Some(boolean) = primitive.as_bool() {
        return Ok(BigNum::from_u64(u64::from(boolean)));
    }
    if primitive.is_undefined() || primitive.is_null() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot convert undefined or null to a BigInt",
        ));
    }
    if primitive.as_number().is_some() {
        return Err(vm.throw_error(ErrorKind::Type, "Cannot convert a Number to a BigInt"));
    }
    if primitive.as_symbol().is_some() {
        return Err(vm.throw_error(ErrorKind::Type, "Cannot convert a Symbol to a BigInt"));
    }
    let text = vm.coerce_js_string(primitive)?;
    match parse_bigint_text(&text) {
        Some(number) => Ok(number),
        None => {
            let message = format!("Cannot convert {} to a BigInt", text.to_rust_string());
            Err(vm.throw_error(ErrorKind::Syntax, &message))
        }
    }
}

/// BigInt(value): a number must be an integer, and anything else goes through ToBigInt.
pub(crate) fn constructor(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let primitive = vm.convert_to_primitive(arg(args, 0), "number")?;
    let number = match primitive.as_number() {
        Some(number) => match BigNum::from_f64(number) {
            Some(value) => value,
            None => {
                let message = format!(
                    "The number {} cannot be converted to a BigInt because it is not an integer",
                    crate::string::number_to_string(number)
                );
                return Err(vm.throw_error(ErrorKind::Range, &message));
            }
        },
        None => to_bigint(vm, primitive)?,
    };
    vm.bigint_value(&number)
}

/// ToIndex: an integer from 0 to 2^53 - 1, where undefined is zero.
fn to_index(vm: &mut Vm, value: Value) -> VmResult<u64> {
    if value.is_undefined() {
        return Ok(0);
    }
    let number = vm.coerce_number(value)?;
    let integer = if number.is_nan() { 0.0 } else { number.trunc() };
    if !(0.0..=MAX_INDEX).contains(&integer) {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "Invalid value: not (convertible to) a safe integer",
        ));
    }
    Ok(integer as u64)
}

/// BigInt.asIntN and BigInt.asUintN: the BigInt of `value` modulo 2^bits.
pub(crate) fn as_int_n(vm: &mut Vm, args: &[Value], signed: bool) -> VmResult<Value> {
    let bits = to_index(vm, arg(args, 0))?;
    let value = arg(args, 1);
    if value.is_bigint() && (1..=64).contains(&bits) {
        if let Some(short) = vm.bigint_i128(value)? {
            let modulus = 1i128 << bits;
            let low = short & (modulus - 1);
            return vm.bigint_from_i128(if signed && low >= modulus / 2 {
                low - modulus
            } else {
                low
            });
        }
    }
    let value = to_bigint(vm, value)?;
    let length = value.bit_length();
    let result = if signed {
        if bits == 0 {
            BigNum::zero()
        } else if bits > length {
            value
        } else {
            value.as_int_n(bits)
        }
    } else if !value.negative && bits >= length {
        value
    } else if bits > MAX_BITS {
        return Err(vm.throw_error(ErrorKind::Range, "Maximum BigInt size exceeded"));
    } else {
        value.as_uint_n(bits)
    };
    vm.bigint_value(&result)
}

/// The BigInt a receiver holds, as a primitive or in a wrapper.
fn this_bigint(vm: &mut Vm, this: Value, method: &str) -> VmResult<Value> {
    if this.is_bigint() {
        return Ok(this);
    }
    if let Some(object) = this.as_object() {
        let wrapped = vm.heap.object(object)?.kind.wrapped_value();
        if let Some(value) = wrapped.filter(|value| value.is_bigint()) {
            return Ok(value);
        }
    }
    let message = format!("{method} requires that 'this' be a BigInt");
    Err(vm.throw_error(ErrorKind::Type, &message))
}

/// BigInt.prototype.toString(radix).
pub(crate) fn to_string(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let value = this_bigint(vm, this, "BigInt.prototype.toString")?;
    let radix = if arg(args, 0).is_undefined() {
        10.0
    } else {
        let number = vm.coerce_number(arg(args, 0))?;
        if number.is_nan() { 0.0 } else { number.trunc() }
    };
    if !(2.0..=36.0).contains(&radix) {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "toString() radix must be between 2 and 36",
        ));
    }
    let number = vm.read_bigint(value)?;
    let text = number.to_string_radix(radix as u32);
    vm.alloc_string_value(crate::string::JsStr::from_str_lossless(&text))
}

/// BigInt.prototype.toLocaleString, which is the decimal `toString` without Intl.
pub(crate) fn to_locale_string(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let value = this_bigint(vm, this, "BigInt.prototype.toLocaleString")?;
    if vm.realm.intl_defined {
        return crate::intl::format_number(vm, value, args);
    }
    let number = vm.read_bigint(value)?;
    vm.alloc_string_value(crate::string::JsStr::from_str_lossless(
        &number.to_string_radix(10),
    ))
}

/// BigInt.prototype.valueOf.
pub(crate) fn value_of(vm: &mut Vm, this: Value) -> VmResult<Value> {
    this_bigint(vm, this, "BigInt.prototype.valueOf")
}
