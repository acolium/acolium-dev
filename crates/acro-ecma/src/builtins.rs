//! Realm creation and the staged built-in library.

use crate::heap::{Fault, Heap, Kind, names};
use crate::ops::Key;
use crate::string::{JsStr, number_to_string};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Realm, Vm, VmResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum Native {
    Noop,
    ObjectCtor,
    ObjectToString,
    ObjectValueOf,
    ObjectHasOwnProperty,
    ArrayCtor,
    ArrayPush,
    ArrayPop,
    ArrayJoin,
    ArrayIndexOf,
    FunctionCall,
    ErrorCtor,
    TypeErrorCtor,
    RangeErrorCtor,
    ReferenceErrorCtor,
    SyntaxErrorCtor,
    ErrorToString,
    StringCtor,
    StringCharCodeAt,
    StringIndexOf,
    StringSlice,
    NumberCtor,
    IsNaN,
    MathFloor,
    MathCeil,
    MathAbs,
    MathSqrt,
    MathMax,
    MathMin,
    MathRound,
    MathPow,
    ArrayToString,
}

const ALL: [Native; 32] = [
    Native::Noop,
    Native::ObjectCtor,
    Native::ObjectToString,
    Native::ObjectValueOf,
    Native::ObjectHasOwnProperty,
    Native::ArrayCtor,
    Native::ArrayPush,
    Native::ArrayPop,
    Native::ArrayJoin,
    Native::ArrayIndexOf,
    Native::FunctionCall,
    Native::ErrorCtor,
    Native::TypeErrorCtor,
    Native::RangeErrorCtor,
    Native::ReferenceErrorCtor,
    Native::SyntaxErrorCtor,
    Native::ErrorToString,
    Native::StringCtor,
    Native::StringCharCodeAt,
    Native::StringIndexOf,
    Native::StringSlice,
    Native::NumberCtor,
    Native::IsNaN,
    Native::MathFloor,
    Native::MathCeil,
    Native::MathAbs,
    Native::MathSqrt,
    Native::MathMax,
    Native::MathMin,
    Native::MathRound,
    Native::MathPow,
    Native::ArrayToString,
];

const _: () = {
    let mut index = 0;
    while index < ALL.len() {
        assert!(ALL[index] as usize == index);
        index += 1;
    }
};

struct Builder<'h> {
    heap: &'h mut Heap,
    function_proto: ObjRef,
}

impl Builder<'_> {
    fn object(&mut self, proto: ObjRef) -> Result<ObjRef, Fault> {
        self.heap.alloc_object(Value::object(proto), Kind::Ordinary)
    }

    fn native(&mut self, id: Native) -> Result<ObjRef, Fault> {
        self.heap
            .alloc_object(Value::object(self.function_proto), Kind::Native(id as u16))
    }

    fn define(&mut self, target: ObjRef, name: &str, value: Value) -> Result<(), Fault> {
        let atom = self.heap.intern_str(name)?;
        self.heap.add_property(target, atom, value)?;
        Ok(())
    }

    fn method(&mut self, target: ObjRef, name: &str, id: Native) -> Result<ObjRef, Fault> {
        let function = self.native(id)?;
        self.define(target, name, Value::object(function))?;
        Ok(function)
    }

    fn string(&mut self, text: &str) -> Result<Value, Fault> {
        Ok(Value::string(
            self.heap.alloc_string(JsStr::from_str_lossless(text))?,
        ))
    }

    fn constructor(
        &mut self,
        global: ObjRef,
        name: &str,
        id: Native,
        proto: ObjRef,
    ) -> Result<(), Fault> {
        let constructor = self.method(global, name, id)?;
        self.heap
            .add_property(constructor, names::PROTOTYPE, Value::object(proto))?;
        self.heap
            .add_property(proto, names::CONSTRUCTOR, Value::object(constructor))?;
        Ok(())
    }
}

pub fn create_realm(heap: &mut Heap) -> Result<Realm, Fault> {
    let object_proto = heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    let function_proto = heap.alloc_object(
        Value::object(object_proto),
        Kind::Native(Native::Noop as u16),
    )?;
    let mut b = Builder {
        heap,
        function_proto,
    };
    // Array.prototype is itself an array exotic object with length zero.
    let array_proto = b
        .heap
        .alloc_object(Value::object(object_proto), Kind::Array)?;
    let string_proto = b.object(object_proto)?;
    let error_proto = b.object(object_proto)?;
    let type_error_proto = b.object(error_proto)?;
    let range_error_proto = b.object(error_proto)?;
    let reference_error_proto = b.object(error_proto)?;
    let syntax_error_proto = b.object(error_proto)?;
    let global = b.object(object_proto)?;

    b.define(global, "globalThis", Value::object(global))?;
    b.constructor(global, "Object", Native::ObjectCtor, object_proto)?;
    b.method(object_proto, "toString", Native::ObjectToString)?;
    b.method(object_proto, "valueOf", Native::ObjectValueOf)?;
    b.method(object_proto, "hasOwnProperty", Native::ObjectHasOwnProperty)?;
    b.method(function_proto, "call", Native::FunctionCall)?;

    b.constructor(global, "Array", Native::ArrayCtor, array_proto)?;
    b.method(array_proto, "push", Native::ArrayPush)?;
    b.method(array_proto, "pop", Native::ArrayPop)?;
    b.method(array_proto, "join", Native::ArrayJoin)?;
    b.method(array_proto, "indexOf", Native::ArrayIndexOf)?;
    // Array.prototype.toString looks up the current `join` method on each call.
    b.method(array_proto, "toString", Native::ArrayToString)?;

    for (name, id, proto) in [
        ("Error", Native::ErrorCtor, error_proto),
        ("TypeError", Native::TypeErrorCtor, type_error_proto),
        ("RangeError", Native::RangeErrorCtor, range_error_proto),
        (
            "ReferenceError",
            Native::ReferenceErrorCtor,
            reference_error_proto,
        ),
        ("SyntaxError", Native::SyntaxErrorCtor, syntax_error_proto),
    ] {
        b.constructor(global, name, id, proto)?;
        let text = b.string(name)?;
        b.heap.add_property(proto, names::NAME, text)?;
    }
    let empty = b.string("")?;
    b.heap.add_property(error_proto, names::MESSAGE, empty)?;
    b.method(error_proto, "toString", Native::ErrorToString)?;

    b.constructor(global, "String", Native::StringCtor, string_proto)?;
    b.method(string_proto, "charCodeAt", Native::StringCharCodeAt)?;
    b.method(string_proto, "indexOf", Native::StringIndexOf)?;
    b.method(string_proto, "slice", Native::StringSlice)?;
    b.method(global, "Number", Native::NumberCtor)?;
    b.method(global, "isNaN", Native::IsNaN)?;

    let math = b.object(object_proto)?;
    b.define(global, "Math", Value::object(math))?;
    for (name, id) in [
        ("floor", Native::MathFloor),
        ("ceil", Native::MathCeil),
        ("abs", Native::MathAbs),
        ("sqrt", Native::MathSqrt),
        ("max", Native::MathMax),
        ("min", Native::MathMin),
        ("round", Native::MathRound),
        ("pow", Native::MathPow),
    ] {
        b.method(math, name, id)?;
    }
    b.define(math, "PI", Value::number(core::f64::consts::PI))?;
    b.define(math, "E", Value::number(core::f64::consts::E))?;

    Ok(Realm {
        global,
        object_proto,
        function_proto,
        array_proto,
        string_proto,
        error_proto,
        type_error_proto,
        range_error_proto,
        reference_error_proto,
        syntax_error_proto,
    })
}

/// Batches native loop work so the tick budget is charged once per `BATCH` units.
struct Work {
    pending: u64,
}

impl Work {
    const BATCH: u64 = 4096;

    const fn new() -> Self {
        Self { pending: 0 }
    }

    fn add(&mut self, vm: &mut Vm, units: usize) -> VmResult<()> {
        self.pending = self.pending.saturating_add(units as u64);
        if self.pending >= Self::BATCH {
            vm.charge_native_work(self.pending)?;
            self.pending = 0;
        }
        Ok(())
    }

    fn finish(self, vm: &mut Vm) -> VmResult<()> {
        vm.charge_native_work(self.pending)
    }
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).copied().unwrap_or(Value::UNDEFINED)
}

/// A join result of N UTF-16 units needs at least N bytes of retained heap storage.
/// Check that necessary lower bound before growing the *unaccounted* temporary buffer,
/// and use fallible reservation so hostile separators cannot abort the process.
fn append_join_units(out: &mut Vec<u16>, source: &JsStr, heap_limit: usize) -> VmResult<()> {
    let next_len = out
        .len()
        .checked_add(source.len())
        .ok_or(Exn::OutOfMemory)?;
    if next_len > heap_limit {
        return Err(Exn::OutOfMemory);
    }
    out.try_reserve(source.len())
        .map_err(|_| Exn::OutOfMemory)?;
    source.push_units_to(out);
    Ok(())
}

fn object_to_string(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let tag = if this.is_undefined() {
        "[object Undefined]"
    } else if this.is_null() {
        "[object Null]"
    } else if this.as_string().is_some() {
        "[object String]"
    } else if this.as_number().is_some() {
        "[object Number]"
    } else if this.as_bool().is_some() {
        "[object Boolean]"
    } else if let Some(object) = this.as_object() {
        match vm.heap.object(object)?.kind {
            Kind::Array => "[object Array]",
            Kind::Closure { .. } | Kind::Native(_) => "[object Function]",
            _ => "[object Object]",
        }
    } else {
        "[object Object]"
    };
    vm.intern_value(tag)
}

fn number_arg(vm: &mut Vm, args: &[Value], index: usize) -> VmResult<f64> {
    vm.coerce_number(arg(args, index))
}

fn this_string(vm: &mut Vm, this: Value) -> VmResult<JsStr> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "String.prototype method called on null or undefined",
        ));
    }
    vm.coerce_js_string(this)
}

fn this_array(vm: &mut Vm, this: Value) -> VmResult<ObjRef> {
    match this.as_object() {
        Some(object) if vm.heap.object(object)?.kind == Kind::Array => Ok(object),
        _ => Err(vm.throw_error(
            ErrorKind::Type,
            "Array.prototype method called on a non-array",
        )),
    }
}

fn relative_index(relative: f64, length: usize) -> usize {
    let length_f = length as f64;
    let index = if relative.is_nan() {
        0.0
    } else if relative < 0.0 {
        (length_f + relative.trunc()).max(0.0)
    } else {
        relative.trunc().min(length_f)
    };
    index as usize
}

fn create_error(vm: &mut Vm, proto: ObjRef, message: Value) -> VmResult<Value> {
    let error = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
    if !message.is_undefined() {
        let message = vm.coerce_string_value(message)?;
        vm.heap.add_property(error, names::MESSAGE, message)?;
    }
    Ok(Value::object(error))
}

pub fn call_native(
    vm: &mut Vm,
    id: u16,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let Some(&native) = ALL.get(usize::from(id)) else {
        return Err(Exn::Internal("unknown native function"));
    };
    // Only these natives have [[Construct]]. String and Number are constructors in ECMA-262,
    // but `new` must create wrapper objects, which this staged engine does not have yet;
    // rejecting is preferable to returning a primitive.
    let constructible = matches!(
        native,
        Native::ObjectCtor
            | Native::ArrayCtor
            | Native::ErrorCtor
            | Native::TypeErrorCtor
            | Native::RangeErrorCtor
            | Native::ReferenceErrorCtor
            | Native::SyntaxErrorCtor
    );
    if construct && !constructible {
        return Err(vm.throw_error(ErrorKind::Type, "value is not a constructor"));
    }
    match native {
        Native::Noop => Ok(Value::UNDEFINED),
        Native::ObjectCtor => {
            let value = arg(args, 0);
            if value.as_object().is_some() {
                return Ok(value);
            }
            let proto = Value::object(vm.realm.object_proto);
            Ok(Value::object(vm.heap.alloc_object(proto, Kind::Ordinary)?))
        }
        Native::ObjectToString => object_to_string(vm, this),
        Native::ObjectValueOf => Ok(this),
        Native::ObjectHasOwnProperty => {
            // ECMA-262 converts the key before converting the receiver.
            let key = vm.property_key(arg(args, 0), false)?;
            if this.is_nullish() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Object.prototype.hasOwnProperty called on null or undefined",
                ));
            }
            match this.as_object() {
                Some(object) => Ok(Value::bool(vm.has_own(object, key)?)),
                // A string's wrapper owns its index properties and `length`.
                None => Ok(Value::bool(match (this.as_string(), key) {
                    (Some(string), Key::Index(index)) => {
                        (index as usize) < vm.heap.string_len(string)?
                    }
                    (Some(_), Key::Atom(names::LENGTH)) => true,
                    _ => false,
                })),
            }
        }
        Native::ArrayCtor => {
            let proto = Value::object(vm.realm.array_proto);
            let array = vm.heap.alloc_object(proto, Kind::Array)?;
            if let [length] = args {
                if let Some(number) = length.as_number() {
                    let valid = number >= 0.0 && number.fract() == 0.0 && number < 4_294_967_296.0;
                    if !valid {
                        return Err(vm.throw_error(ErrorKind::Range, "Invalid array length"));
                    }
                    if number > 0.0
                        && !vm.heap.set_element(array, number as u32 - 1, Value::HOLE)?
                    {
                        return Err(vm.throw_error(ErrorKind::Range, "Invalid array length"));
                    }
                    return Ok(Value::object(array));
                }
            }
            for (index, &value) in args.iter().enumerate() {
                vm.heap.set_element(array, index as u32, value)?;
            }
            Ok(Value::object(array))
        }
        Native::ArrayPush => {
            let array = this_array(vm, this)?;
            for &value in args {
                let length = Heap::element_len(vm.heap.object(array)?);
                if length == u32::MAX || !vm.heap.set_element(array, length, value)? {
                    return Err(vm.throw_error(ErrorKind::Range, "Invalid array length"));
                }
            }
            Ok(Value::number(f64::from(Heap::element_len(
                vm.heap.object(array)?,
            ))))
        }
        Native::ArrayPop => {
            let array = this_array(vm, this)?;
            let record = *vm.heap.object(array)?;
            let length = Heap::element_len(&record);
            if length == 0 {
                return Ok(Value::UNDEFINED);
            }
            let value = vm
                .heap
                .element(&record, length - 1)?
                .unwrap_or(Value::UNDEFINED);
            vm.heap.truncate_elements(array, length - 1)?;
            Ok(value)
        }
        Native::ArrayJoin => {
            let array = this_array(vm, this)?;
            // Length is captured before separator coercion, which can run script.
            let length = Heap::element_len(vm.heap.object(array)?);
            // An Array may contain itself directly or through other arrays. A join that
            // re-enters on an already-active receiver contributes an empty string.
            if vm.joining.contains(&array) {
                return vm.intern_value("");
            }
            let separator = match arg(args, 0) {
                value if value.is_undefined() => JsStr::from_str_lossless(","),
                value => vm.coerce_js_string(value)?,
            };
            // Native calls inhibit GC, but keep the active handles visible to the root
            // walker as well so a future rooted-native implementation remains safe.
            vm.joining.try_reserve(1).map_err(|_| Exn::OutOfMemory)?;
            vm.joining.push(array);
            let result = (|| {
                let heap_limit = vm.heap.stats().limit_bytes;
                let mut units: Vec<u16> = Vec::new();
                let mut work = Work::new();
                for index in 0..length {
                    work.add(vm, 1)?;
                    if index > 0 {
                        work.add(vm, separator.len())?;
                        append_join_units(&mut units, &separator, heap_limit)?;
                    }
                    let record = *vm.heap.object(array)?;
                    let element = match vm.heap.element(&record, index)? {
                        Some(value) => value,
                        None => vm.get_by_key(this, Key::Index(index))?,
                    };
                    if !element.is_nullish() {
                        let text = vm.coerce_js_string(element)?;
                        work.add(vm, text.len())?;
                        append_join_units(&mut units, &text, heap_limit)?;
                    }
                }
                work.finish(vm)?;
                vm.alloc_string_value(JsStr::from_units(&units))
            })();
            vm.joining.pop();
            if vm.joining.is_empty() {
                // Do not retain an uncharged scratch capacity between evaluations.
                vm.joining = Vec::new();
            }
            result
        }
        Native::ArrayToString => {
            // The realm builder has interned `join` on Array.prototype.
            let join = vm
                .heap
                .atoms
                .lookup(&JsStr::from_str_lossless("join"))
                .ok_or(Exn::Internal("missing Array.prototype.join atom"))?;
            let function = vm.get_named_uncached(this, join)?;
            if vm.is_callable(function) {
                vm.call_value(function, this, &[])
            } else {
                object_to_string(vm, this)
            }
        }
        Native::ArrayIndexOf => {
            let array = this_array(vm, this)?;
            let needle = arg(args, 0);
            // ECMA-262 reads the length before coercing fromIndex, and an empty array
            // returns -1 without coercing it at all.
            let length = Heap::element_len(vm.heap.object(array)?);
            if length == 0 {
                return Ok(Value::number(-1.0));
            }
            let start = relative_index(number_arg(vm, args, 1)?, length as usize) as u32;
            // fromIndex's valueOf may have moved or shrunk the elements; re-read the record.
            let record = *vm.heap.object(array)?;
            let mut work = Work::new();
            for index in start..length {
                work.add(vm, 1)?;
                if let Some(element) = vm.heap.element(&record, index)? {
                    if vm.strict_equals(element, needle)? {
                        work.finish(vm)?;
                        return Ok(Value::number(f64::from(index)));
                    }
                } else if vm
                    .has_property_op(Value::number(f64::from(index)), this)?
                    .as_bool()
                    == Some(true)
                {
                    let inherited = vm.get_by_key(this, Key::Index(index))?;
                    if vm.strict_equals(inherited, needle)? {
                        work.finish(vm)?;
                        return Ok(Value::number(f64::from(index)));
                    }
                }
            }
            work.finish(vm)?;
            Ok(Value::number(-1.0))
        }
        Native::FunctionCall => {
            if !vm.is_callable(this) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Function.prototype.call called on non-function",
                ));
            }
            let rest = args.get(1..).unwrap_or_default();
            vm.call_value(this, arg(args, 0), rest)
        }
        Native::ErrorCtor
        | Native::TypeErrorCtor
        | Native::RangeErrorCtor
        | Native::ReferenceErrorCtor
        | Native::SyntaxErrorCtor => {
            let proto = match native {
                Native::TypeErrorCtor => vm.realm.type_error_proto,
                Native::RangeErrorCtor => vm.realm.range_error_proto,
                Native::ReferenceErrorCtor => vm.realm.reference_error_proto,
                Native::SyntaxErrorCtor => vm.realm.syntax_error_proto,
                _ => vm.realm.error_proto,
            };
            create_error(vm, proto, arg(args, 0))
        }
        Native::ErrorToString => {
            if this.as_object().is_none() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "Error.prototype.toString called on non-object",
                ));
            }
            let name = vm.get_named_uncached(this, names::NAME)?;
            let name = if name.is_undefined() {
                JsStr::from_str_lossless("Error")
            } else {
                vm.coerce_js_string(name)?
            };
            let message = vm.get_named_uncached(this, names::MESSAGE)?;
            let message = if message.is_undefined() {
                JsStr::from_str_lossless("")
            } else {
                vm.coerce_js_string(message)?
            };
            let joined = match (name.is_empty(), message.is_empty()) {
                (_, true) => name,
                (true, false) => message,
                (false, false) => name
                    .concat(&JsStr::from_str_lossless(": "))
                    .concat(&message),
            };
            vm.alloc_string_value(joined)
        }
        Native::StringCtor => {
            if args.is_empty() {
                return vm.intern_value("");
            }
            vm.coerce_string_value(arg(args, 0))
        }
        Native::StringCharCodeAt => {
            let string = this_string(vm, this)?;
            let position = number_arg(vm, args, 0)?;
            let position = if position.is_nan() {
                0.0
            } else {
                position.trunc()
            };
            if position < 0.0 {
                return Ok(Value::number(f64::NAN));
            }
            Ok(Value::number(
                string.unit(position as usize).map_or(f64::NAN, f64::from),
            ))
        }
        Native::StringIndexOf => {
            let string = this_string(vm, this)?;
            let search = vm.coerce_js_string(arg(args, 0))?;
            let start = number_arg(vm, args, 1)?;
            let start = if start.is_nan() { 0.0 } else { start.trunc() };
            let start = start.clamp(0.0, string.len() as f64) as usize;
            let mut haystack = Vec::new();
            string.push_units_to(&mut haystack);
            let mut needle = Vec::new();
            search.push_units_to(&mut needle);
            if needle.is_empty() {
                return Ok(Value::number(start as f64));
            }
            // Naive search costs up to one needle-length comparison per window, so each window
            // is charged as needle-length work.
            let mut work = Work::new();
            let mut found = None;
            if let Some(tail) = haystack.get(start..) {
                for (offset, window) in tail.windows(needle.len()).enumerate() {
                    work.add(vm, needle.len())?;
                    if window == needle.as_slice() {
                        found = Some(start + offset);
                        break;
                    }
                }
            }
            work.finish(vm)?;
            Ok(Value::number(found.map_or(-1.0, |index| index as f64)))
        }
        Native::StringSlice => {
            let string = this_string(vm, this)?;
            let length = string.len();
            let start = relative_index(number_arg(vm, args, 0)?, length);
            let end = if arg(args, 1).is_undefined() {
                length
            } else {
                relative_index(number_arg(vm, args, 1)?, length)
            };
            let mut units = Vec::new();
            string.push_units_to(&mut units);
            let slice = units.get(start..end.max(start)).unwrap_or_default();
            vm.alloc_string_value(JsStr::from_units(slice))
        }
        Native::NumberCtor => {
            if args.is_empty() {
                return Ok(Value::number(0.0));
            }
            Ok(Value::number(number_arg(vm, args, 0)?))
        }
        Native::IsNaN => Ok(Value::bool(number_arg(vm, args, 0)?.is_nan())),
        Native::MathFloor => Ok(Value::number(number_arg(vm, args, 0)?.floor())),
        Native::MathCeil => Ok(Value::number(number_arg(vm, args, 0)?.ceil())),
        Native::MathAbs => Ok(Value::number(number_arg(vm, args, 0)?.abs())),
        Native::MathSqrt => Ok(Value::number(number_arg(vm, args, 0)?.sqrt())),
        Native::MathMax | Native::MathMin => {
            let is_max = native == Native::MathMax;
            let mut result = if is_max {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
            let mut saw_nan = false;
            for index in 0..args.len() {
                let value = number_arg(vm, args, index)?;
                if value.is_nan() {
                    saw_nan = true;
                } else if is_max {
                    // +0 is larger than -0.
                    if value > result || (value == 0.0 && result == 0.0 && value.is_sign_positive())
                    {
                        result = value;
                    }
                } else if value < result
                    || (value == 0.0 && result == 0.0 && value.is_sign_negative())
                {
                    result = value;
                }
            }
            Ok(Value::number(if saw_nan { f64::NAN } else { result }))
        }
        Native::MathRound => {
            let value = number_arg(vm, args, 0)?;
            if !value.is_finite() || value.fract() == 0.0 {
                return Ok(Value::number(value));
            }
            if (-0.5..0.0).contains(&value) {
                return Ok(Value::number(-0.0));
            }
            let floor = value.floor();
            Ok(Value::number(if value - floor >= 0.5 {
                floor + 1.0
            } else {
                floor
            }))
        }
        Native::MathPow => {
            let base = number_arg(vm, args, 0)?;
            let exponent = number_arg(vm, args, 1)?;
            Ok(Value::number(crate::ops::exponentiate(base, exponent)))
        }
    }
}

/// Bounded host-facing summary of a thrown value.
pub fn describe_thrown(vm: &mut Vm, value: Value) -> (String, String) {
    const MAX: usize = 1024;
    let truncate = |mut text: String| {
        if text.len() > MAX {
            let mut end = MAX;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
        }
        text
    };
    if value.as_object().is_some() {
        let mut read = |atom| -> String {
            vm.get_named_uncached(value, atom)
                .ok()
                .and_then(|text| text.as_string())
                .and_then(|text| vm.heap.flat(text).ok().map(JsStr::to_rust_string))
                .unwrap_or_default()
        };
        let name = read(names::NAME);
        let message = read(names::MESSAGE);
        return (truncate(name), truncate(message));
    }
    let message = if let Some(number) = value.as_number() {
        number_to_string(number)
    } else {
        vm.coerce_js_string(value)
            .map(|text| text.to_rust_string())
            .unwrap_or_default()
    };
    (String::new(), truncate(message))
}
