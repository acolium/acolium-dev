//! ECMA-262 abstract operations and property access for the interpreter.

use core::cell::Cell;

use crate::bigint::{NumericOp, parse_bigint_text};
use crate::bytecode::Code;
use crate::bytecode::Compare;
use crate::chain_lookup::End;
use crate::heap::{
    ATTR_ACCESSOR, ATTR_CONFIGURABLE, ATTR_DEFAULT, ATTR_ENUMERABLE, ATTR_WRITABLE, Atom, Fault,
    Heap, Kind, NO_OBJECT, Object, names,
};
use crate::string::{
    IdMap, JsStr, NumberText, as_exact_integer, integer_digits, parse_array_index, string_to_number,
};
use crate::value::{ObjRef, StrRef, Value};
use core::ops::ControlFlow;

use crate::vm::{
    ADD_TRANSITION, DICTIONARY_IC, ErrorKind, Exn, Failure, Ic, KNOWN_KEYS, SCRIPT_BINDING_IC, Vm,
    VmResult,
};

/// Bounds prototype-chain walks so a corrupted chain cannot spin forever.
const MAX_PROTO_DEPTH: usize = 100_000;

/// What an inherited property does to an assignment to an absent own property.
enum InheritedProperty {
    Writable,
    ReadOnly,
    Accessor(Value),
    /// A proxy on the chain answers the store through its own [[Set]].
    Proxy(ObjRef),
    /// An integer-indexed exotic parent handles canonical numeric keys.
    TypedArray(ObjRef),
}

/// A property descriptor after ToPropertyDescriptor. An absent field is `None`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PropertyDescriptor {
    pub value: Option<Value>,
    pub writable: Option<bool>,
    pub get: Option<Value>,
    pub set: Option<Value>,
    pub enumerable: Option<bool>,
    pub configurable: Option<bool>,
}

impl PropertyDescriptor {
    /// Whether the descriptor names a getter or a setter.
    #[must_use]
    pub fn is_accessor(&self) -> bool {
        self.get.is_some() || self.set.is_some()
    }

    /// Whether the descriptor names a value or a writable flag.
    #[must_use]
    pub fn is_data(&self) -> bool {
        self.value.is_some() || self.writable.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Atom(Atom),
    Index(u32),
    /// A string key that was never interned, so no object can own it.
    Absent,
}

#[must_use]
pub fn exponentiate(base: f64, exponent: f64) -> f64 {
    if exponent.is_nan() {
        return f64::NAN;
    }
    if exponent == 0.0 {
        return 1.0;
    }
    if base.abs() == 1.0 && exponent.is_infinite() {
        return f64::NAN;
    }
    base.powf(exponent)
}

/// ECMA-262 Number::remainder. Whole numbers use exact integer division instead of
/// `fmod`; the result keeps the dividend's sign, including negative zero.
#[inline]
#[must_use]
pub fn remainder(dividend: f64, divisor: f64) -> f64 {
    // A number that is not whole, or not in range, does not come back from the cast as it was.
    let (whole, by) = (dividend as i64, divisor as i64);
    if whole as f64 == dividend && by as f64 == divisor && by > 0 && by != i64::MAX {
        if whole == 0 {
            return dividend;
        }
        if whole != i64::MAX {
            let rest = whole % by;
            return if rest == 0 && whole < 0 {
                -0.0
            } else {
                rest as f64
            };
        }
    }
    dividend % divisor
}

/// [`remainder`] by a small whole number.
#[inline]
pub(crate) fn remainder_by(dividend: f64, divisor: i32) -> f64 {
    let whole = dividend as i32;
    if whole > 0 && divisor > 0 && f64::from(whole) == dividend {
        // Neither is negative, so this is the unsigned division, which is the faster one.
        return f64::from(whole as u32 % divisor as u32);
    }
    remainder(dividend, f64::from(divisor))
}

#[inline]
pub(crate) fn index_of_number(number: f64) -> Option<u32> {
    // Casting truncates toward zero. The round-trip rejects fractions without
    // a floating-point fract() call; the upper bound excludes the non-index key 2^32-1.
    if !(0.0..4_294_967_295.0).contains(&number) {
        return None;
    }
    let index = number as u32;
    (f64::from(index) == number).then_some(index)
}

/// The strings of one code unit that are kept.
const ASCII_COUNT: usize = 128;

/// How many strings of names are kept.
const KEPT_NAMES: usize = 256;

/// How many prototypes a cached store of a new property looks at.
const MAX_CACHED_ADD_DEPTH: usize = 8;

/// Fills `site` for an accessor that `receiver`, or its prototype, has in `slot`. `holder` is the
/// one of them that has it.
fn cache_accessor(site: &Cell<Ic>, marker: u32, receiver: &Object, holder: &Object, slot: u32) {
    if matches!(receiver.kind, Kind::Ordinary)
        && Heap::cacheable_shape(receiver.shape)
        && Heap::cacheable_shape(holder.shape)
    {
        site.set(Ic {
            shape: receiver.shape,
            slot,
            holder: marker,
            holder_shape: holder.shape,
        });
    }
}

/// See [`Vm::coerce_js_string`].
const TEXT_WORK: usize = 8;

/// The work on texts of up to this many units is not worth counting.
const LONG_TEXT: usize = 1024;

impl Vm {
    pub fn alloc_string_value(&mut self, string: JsStr) -> VmResult<Value> {
        Ok(Value::string(self.heap.alloc_string(string)?))
    }

    /// Counts the work of reading a text of `len` units, if it is long.
    #[inline]
    pub(crate) fn charge_text(&mut self, len: usize) -> VmResult<()> {
        if len > LONG_TEXT {
            return self.charge_native_work(len as u64);
        }
        Ok(())
    }

    /// Fails if a block of `bytes` cannot be had: for code that allocates about that much in all, by
    /// what script gives it, where it cannot fail.
    #[inline]
    pub(crate) fn need(&self, bytes: usize) -> VmResult<()> {
        crate::string::room_for_work(bytes).ok_or(Exn::OUT_OF_MEMORY)
    }

    /// The string value of `units`.
    pub(crate) fn units_value(&mut self, units: &[u16]) -> VmResult<Value> {
        crate::string::room(units.len() * 2).ok_or(Exn::OUT_OF_MEMORY)?;
        self.alloc_string_value(JsStr::from_units(units))
    }

    /// The string value of `text`.
    pub(crate) fn text_value(&mut self, text: &str) -> VmResult<Value> {
        crate::string::room(text.len() * 4).ok_or(Exn::OUT_OF_MEMORY)?;
        self.alloc_string_value(JsStr::from_str_lossless(text))
    }

    /// The string value of a text that is complete.
    pub(crate) fn built_value(&mut self, text: crate::string::TextBuilder) -> VmResult<Value> {
        let text = text.finish().ok_or(Exn::OUT_OF_MEMORY)?;
        self.alloc_string_value(text)
    }

    /// The string of one code unit. Those of ASCII are made once.
    pub(crate) fn unit_string(&mut self, unit: u16) -> VmResult<Value> {
        let index = usize::from(unit);
        if index >= ASCII_COUNT {
            return self.alloc_string_value(JsStr::from_units(&[unit]));
        }
        if self.unit_strings.is_empty() {
            self.unit_strings
                .try_reserve_exact(ASCII_COUNT)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            self.unit_strings.resize(ASCII_COUNT, Value::UNDEFINED);
        }
        let known = self.unit_strings[index];
        if !known.is_undefined() {
            return Ok(known);
        }
        let string = self.alloc_string_value(JsStr::Latin1([unit as u8][..].into()))?;
        self.unit_strings[index] = string;
        Ok(string)
    }

    /// The text of a name as a string value, with any unpaired surrogates.
    pub(crate) fn name_value(&mut self, atom: Atom) -> VmResult<Value> {
        let name = self.heap.atoms.name(atom);
        let name = name.ok_or(Exn(&Failure::Internal("name of an atom")))?;
        let name = name.try_clone().ok_or(Exn::OUT_OF_MEMORY)?;
        self.alloc_string_value(name)
    }

    /// As [`Vm::name_value`], but the strings of the last names are kept until the next collection.
    pub(crate) fn cached_name(&mut self, atom: Atom) -> VmResult<Value> {
        let place = atom.0 as usize % KEPT_NAMES;
        if let Some(&(name, value)) = self.name_strings.get(place) {
            if name == atom && !value.is_undefined() {
                self.note_name(atom, value);
                return Ok(value);
            }
        }
        let value = self.name_value(atom)?;
        if self.name_strings.is_empty() && self.name_strings.try_reserve_exact(KEPT_NAMES).is_ok() {
            self.name_strings
                .resize(KEPT_NAMES, (atom, Value::UNDEFINED));
        }
        if let Some(entry) = self.name_strings.get_mut(place) {
            *entry = (atom, value);
        }
        self.note_name(atom, value);
        Ok(value)
    }

    #[inline]
    fn note_name(&mut self, atom: Atom, value: Value) {
        if self.known_key(value) == Some(atom) {
            return;
        }
        let name = self.heap.atoms.name(atom);
        if name.is_some_and(|name| parse_array_index(name).is_none()) {
            self.know_key(atom, value);
        }
    }

    /// The name that the string `key` spells, if it was a key not long ago.
    #[inline]
    fn known_key(&self, key: Value) -> Option<Atom> {
        let string = key.as_string()?;
        let (atom, known) = self.known_keys[string.0 as usize % KNOWN_KEYS];
        (known == key).then_some(atom)
    }

    /// `key` is a string that spells `atom`, and not an array index.
    #[inline]
    pub(crate) fn know_key(&mut self, atom: Atom, key: Value) {
        if let Some(string) = key.as_string() {
            self.known_keys[string.0 as usize % KNOWN_KEYS] = (atom, key);
        }
    }

    /// Returns a cached heap string for short constant text such as `typeof` results.
    pub fn intern_value(&mut self, text: &'static str) -> VmResult<Value> {
        if let Some(&(_, value)) = self.common_strings.iter().find(|(name, _)| *name == text) {
            return Ok(value);
        }
        let value = self.text_value(text)?;
        self.common_strings
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.common_strings.push((text, value));
        Ok(value)
    }

    pub fn is_callable(&self, value: Value) -> bool {
        let mut current = value;
        loop {
            let Some(object) = current.as_object() else {
                return false;
            };
            match self.heap.object(object).map(|record| record.kind) {
                Ok(
                    Kind::Closure { .. }
                    | Kind::Native(..)
                    | Kind::Bound { .. }
                    | Kind::Wrapped { .. },
                ) => return true,
                Ok(Kind::Proxy { target, .. }) => {
                    // Proxy chains can be arbitrarily deep; classification must not
                    // recurse on the native stack merely to follow their targets.
                    current = Value::object(ObjRef(target));
                }
                _ => return false,
            }
        }
    }

    /// OrdinarySet with an explicit receiver. The property found along the prototype chain
    /// decides: an accessor's setter runs with the receiver as `this`, and a data property is
    /// written to the receiver. A proxy on the chain answers through its own [[Set]].
    pub(crate) fn set_with_receiver(
        &mut self,
        mut object: ObjRef,
        key: Key,
        value: Value,
        receiver: Value,
    ) -> VmResult<bool> {
        let desc = loop {
            if self.is_proxy(object) {
                return crate::proxy::set(self, object, key, value, receiver);
            }
            // Integer-indexed exotic [[Set]] distinguishes writes to the typed
            // array itself from writes to a different Receiver. An invalid
            // canonical numeric key succeeds without coercing the value when the
            // receiver differs; a valid key follows OrdinarySet in that case.
            // Do this before traversing the prototype chain or inherited setters.
            let view = match crate::typed_array::numeric_key(self, key) {
                Some(_) => crate::typed_array::view(self, object)?,
                None => None,
            };
            if let Some(view) = view {
                // Assignment to a canonical numeric key of an immutable buffer always fails.
                if crate::typed_array::buffer_immutable(self, view.buffer)? {
                    return Ok(false);
                }
                if self.same_value(receiver, Value::object(object))? {
                    return Ok(
                        crate::typed_array::set_key(self, object, key, value)?.unwrap_or(true)
                    );
                }
                if crate::typed_array::has_key(self, object, key)? == Some(false) {
                    return Ok(true);
                }
            }
            match crate::builtins::own_descriptor(self, object, key)? {
                Some(desc) => break desc,
                None => {
                    if let Some(parent) = self.prototype_of_object(object)?.as_object() {
                        self.charge_native_work(1)?;
                        object = parent;
                        continue;
                    }
                    break PropertyDescriptor {
                        value: Some(Value::UNDEFINED),
                        writable: Some(true),
                        enumerable: Some(true),
                        configurable: Some(true),
                        ..PropertyDescriptor::default()
                    };
                }
            }
        };
        if desc.is_accessor() {
            let Some(setter) = desc.set.filter(|setter| !setter.is_undefined()) else {
                return Ok(false);
            };
            self.call_value(setter, receiver, &[value])?;
            return Ok(true);
        }
        if desc.writable != Some(true) {
            return Ok(false);
        }
        let Some(receiver_object) = receiver.as_object() else {
            return Ok(false);
        };
        match crate::builtins::own_descriptor(self, receiver_object, key)? {
            Some(existing) => {
                if existing.is_accessor() || existing.writable != Some(true) {
                    return Ok(false);
                }
                let update = PropertyDescriptor {
                    value: Some(value),
                    ..PropertyDescriptor::default()
                };
                self.define_property(receiver_object, key, update)
            }
            None => {
                let created = PropertyDescriptor {
                    value: Some(value),
                    writable: Some(true),
                    enumerable: Some(true),
                    configurable: Some(true),
                    ..PropertyDescriptor::default()
                };
                self.define_property(receiver_object, key, created)
            }
        }
    }

    /// SpeciesConstructor(object, default) (ECMA-262 7.3.22): the constructor that
    /// `object.constructor[@@species]` names, or `default` when either is absent.
    pub(crate) fn species_constructor(&mut self, object: Value, default: Value) -> VmResult<Value> {
        let constructor = self.get_by_key(object, Key::Atom(names::CONSTRUCTOR))?;
        if constructor.is_undefined() {
            return Ok(default);
        }
        if constructor.as_object().is_none() {
            return Err(self.throw_error(ErrorKind::Type, "constructor is not an object"));
        }
        let species = self.get_by_key(constructor, Key::Atom(names::SPECIES))?;
        if species.is_nullish() {
            return Ok(default);
        }
        if self.is_constructor(species) {
            return Ok(species);
        }
        Err(self.throw_error(ErrorKind::Type, "species is not a constructor"))
    }

    /// Whether `object` is a proxy, whose internal methods call its handler.
    pub(crate) fn is_proxy(&self, object: ObjRef) -> bool {
        matches!(
            self.heap.object(object).map(|record| record.kind),
            Ok(Kind::Proxy { .. } | Kind::ModuleNamespace(_))
        )
    }

    /// IsCompatiblePropertyDescriptor: whether `desc` may be applied to an own property `current`,
    /// or to no property when `current` is `None`, which needs an extensible object.
    pub(crate) fn is_compatible_descriptor(
        &mut self,
        extensible: bool,
        desc: &PropertyDescriptor,
        current: Option<&PropertyDescriptor>,
    ) -> VmResult<bool> {
        let Some(current) = current else {
            return Ok(extensible);
        };
        if current.configurable != Some(false) {
            return Ok(true);
        }
        if desc.configurable == Some(true) {
            return Ok(false);
        }
        if desc
            .enumerable
            .is_some_and(|flag| Some(flag) != current.enumerable)
        {
            return Ok(false);
        }
        let generic = !desc.is_accessor() && !desc.is_data();
        if !generic && desc.is_accessor() != current.is_accessor() {
            return Ok(false);
        }
        if current.is_accessor() {
            let undefined = Value::UNDEFINED;
            if let Some(get) = desc.get {
                if !self.same_value(get, current.get.unwrap_or(undefined))? {
                    return Ok(false);
                }
            }
            if let Some(set) = desc.set {
                if !self.same_value(set, current.set.unwrap_or(undefined))? {
                    return Ok(false);
                }
            }
        } else if current.writable == Some(false) {
            if desc.writable == Some(true) {
                return Ok(false);
            }
            if let Some(value) = desc.value {
                if !self.same_value(value, current.value.unwrap_or(Value::UNDEFINED))? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// [[GetPrototypeOf]] for any object. A proxy asks its handler.
    pub(crate) fn prototype_of_object(&mut self, object: ObjRef) -> VmResult<Value> {
        if self.is_proxy(object) {
            return crate::proxy::get_prototype(self, object);
        }
        Ok(self.heap.object(object)?.proto())
    }

    /// [[IsExtensible]] for any object. A proxy asks its handler.
    pub(crate) fn is_extensible_object(&mut self, object: ObjRef) -> VmResult<bool> {
        if self.is_proxy(object) {
            return crate::proxy::is_extensible(self, object);
        }
        Ok(!self.heap.object(object)?.non_extensible())
    }

    /// [[PreventExtensions]] for any object. A proxy asks its handler.
    pub(crate) fn prevent_extensions_object(&mut self, object: ObjRef) -> VmResult<bool> {
        if self.is_proxy(object) {
            return crate::proxy::prevent_extensions(self, object);
        }
        // A typed array whose length can change refuses (TypedArray [[PreventExtensions]]).
        if let Some(view) = crate::typed_array::view(self, object)? {
            if !crate::typed_array::is_fixed_length(self, &view)? {
                return Ok(false);
            }
        }
        self.heap.object_mut(object)?.set_non_extensible();
        Ok(true)
    }

    // ------------------------------------------------------------------ conversions

    pub fn to_boolean(&self, value: Value) -> VmResult<bool> {
        if let Some(number) = value.as_number() {
            return Ok(number != 0.0 && !number.is_nan());
        }
        if let Some(boolean) = value.as_bool() {
            return Ok(boolean);
        }
        if let Some(string) = value.as_string() {
            return Ok(self.heap.string_len(string)? != 0);
        }
        if value.is_bigint() {
            // Zero has no heap object.
            return Ok(value.as_small_bigint() != Some(0));
        }
        if value.as_object().is_some() {
            return Ok(!self.is_html_dda(value));
        }
        Ok(value.as_symbol().is_some())
    }

    /// Whether `value` is an object with an [[IsHTMLDDA]] slot. Free until the host makes one.
    #[inline]
    pub(crate) fn is_html_dda(&self, value: Value) -> bool {
        self.html_dda_exists && self.html_dda_slot(value)
    }

    #[cold]
    #[inline(never)]
    fn html_dda_slot(&self, value: Value) -> bool {
        value.as_object().is_some_and(|object| {
            self.heap
                .object(object)
                .is_ok_and(|record| record.html_dda())
        })
    }

    pub fn coerce_primitive(&mut self, value: Value, prefer_string: bool) -> VmResult<Value> {
        self.convert_to_primitive(value, if prefer_string { "string" } else { "number" })
    }

    /// ToPrimitive with a hint of `"string"`, `"number"` or `"default"`. A `Symbol.toPrimitive`
    /// method takes precedence, and otherwise the ordinary order for the hint applies.
    #[inline]
    pub fn convert_to_primitive(&mut self, value: Value, hint: &str) -> VmResult<Value> {
        if value.as_object().is_none() {
            return Ok(value);
        }
        self.object_to_primitive(value, hint)
    }

    fn object_to_primitive(&mut self, value: Value, hint: &str) -> VmResult<Value> {
        let exotic = self.get_by_key(value, Key::Atom(names::TO_PRIMITIVE))?;
        if !exotic.is_nullish() {
            if !self.is_callable(exotic) {
                return Err(
                    self.throw_error(ErrorKind::Type, "Symbol.toPrimitive is not a function")
                );
            }
            let hint_value = self.intern_value(match hint {
                "string" => "string",
                "number" => "number",
                _ => "default",
            })?;
            let result = self.call_value(exotic, value, &[hint_value])?;
            if result.as_object().is_some() {
                return Err(
                    self.throw_error(ErrorKind::Type, "Cannot convert object to primitive value")
                );
            }
            return Ok(result);
        }
        self.ordinary_to_primitive(value, hint == "string")
    }

    /// OrdinaryToPrimitive: `toString` then `valueOf` when `string_first`, else the reverse.
    pub fn ordinary_to_primitive(&mut self, value: Value, string_first: bool) -> VmResult<Value> {
        let order = if string_first {
            [names::TO_STRING, names::VALUE_OF]
        } else {
            [names::VALUE_OF, names::TO_STRING]
        };
        for method in order {
            let function = self.get_named_uncached(value, method)?;
            if self.is_callable(function) {
                let result = self.call_value(function, value, &[])?;
                if result.as_object().is_none() {
                    return Ok(result);
                }
            }
        }
        Err(self.throw_error(ErrorKind::Type, "Cannot convert object to primitive value"))
    }

    pub fn coerce_number(&mut self, value: Value) -> VmResult<f64> {
        if let Some(number) = value.as_number() {
            return Ok(number);
        }
        if let Some(boolean) = value.as_bool() {
            return Ok(if boolean { 1.0 } else { 0.0 });
        }
        if value.is_null() {
            return Ok(0.0);
        }
        if let Some(string) = value.as_string() {
            self.charge_text(self.heap.string_len(string)?)?;
            return Ok(string_to_number(self.heap.flat(string)?));
        }
        if value.as_object().is_some() {
            let primitive = self.coerce_primitive(value, false)?;
            return self.coerce_number(primitive);
        }
        if value.as_symbol().is_some() {
            return Err(
                self.throw_error(ErrorKind::Type, "Cannot convert a Symbol value to a number")
            );
        }
        if value.is_bigint() {
            return Err(
                self.throw_error(ErrorKind::Type, "Cannot convert a BigInt value to a number")
            );
        }
        Ok(f64::NAN)
    }

    /// ToString, returning an owned copy of the result's code units. There is memory for about
    /// [`TEXT_WORK`] bytes more per unit, for what the caller makes of the text.
    pub fn coerce_js_string(&mut self, value: Value) -> VmResult<JsStr> {
        self.coerce_text(value, TEXT_WORK)
    }

    /// As [`Self::coerce_js_string`], with memory for `work` bytes more per unit.
    pub(crate) fn coerce_text(&mut self, value: Value, work: usize) -> VmResult<JsStr> {
        if let Some(string) = value.as_string() {
            self.charge_text(self.heap.string_len(string)?)?;
            let text = self.heap.flat(string)?;
            return crate::string::room_for_work(text.len().saturating_mul(work))
                .and_then(|()| text.try_clone())
                .ok_or(Exn::OUT_OF_MEMORY);
        }
        if let Some(number) = value.as_number() {
            return Ok(JsStr::from_number(number));
        }
        if let Some(boolean) = value.as_bool() {
            return Ok(JsStr::from_str_lossless(if boolean {
                "true"
            } else {
                "false"
            }));
        }
        if value.is_null() {
            return Ok(JsStr::from_str_lossless("null"));
        }
        if let Some(number) = value.as_small_bigint() {
            return Ok(JsStr::Latin1(integer_digits(number, &mut [0; 20]).into()));
        }
        if value.is_bigint() {
            let number = self.read_bigint(value)?;
            return Ok(JsStr::from_str_lossless(
                &number.to_string_radix(10, &mut self.meter())?,
            ));
        }
        if value.as_object().is_some() {
            let primitive = self.coerce_primitive(value, true)?;
            return self.coerce_js_string(primitive);
        }
        if value.as_symbol().is_some() {
            return Err(
                self.throw_error(ErrorKind::Type, "Cannot convert a Symbol value to a string")
            );
        }
        Ok(JsStr::from_str_lossless("undefined"))
    }

    /// ToString, returning a string value without copying existing strings.
    pub fn coerce_string_value(&mut self, value: Value) -> VmResult<Value> {
        if value.as_string().is_some() {
            return Ok(value);
        }
        let string = self.coerce_js_string(value)?;
        self.alloc_string_value(string)
    }

    pub fn type_of(&mut self, value: Value) -> VmResult<Value> {
        let name = if value.is_number() {
            "number"
        } else if value.as_string().is_some() {
            "string"
        } else if value.as_bool().is_some() {
            "boolean"
        } else if value.is_undefined() || value.is_hole() || self.is_html_dda(value) {
            "undefined"
        } else if value.as_symbol().is_some() {
            "symbol"
        } else if value.is_bigint() {
            "bigint"
        } else if self.is_callable(value) {
            "function"
        } else {
            "object"
        };
        self.intern_value(name)
    }

    // ------------------------------------------------------------------ operators

    /// Loose equality of a BigInt with a number or a string. `None` for any other operand, which
    /// the caller converts first.
    fn bigint_equals_other(&mut self, a: Value, b: Value) -> VmResult<Option<bool>> {
        let (big, other) = if a.is_bigint() { (a, b) } else { (b, a) };
        if let Some(number) = other.as_number() {
            let value = self.read_bigint(big)?;
            return Ok(Some(
                value.compare_f64(number).is_some_and(|order| order.is_eq()),
            ));
        }
        if other.as_string().is_some() {
            let text = self.coerce_js_string(other)?;
            let value = self.read_bigint(big)?;
            return Ok(Some(
                parse_bigint_text(&text, &mut self.meter())?
                    .is_some_and(|parsed| parsed.compare(&value).is_eq()),
            ));
        }
        Ok(None)
    }

    pub fn add(&mut self, left: Value, right: Value) -> VmResult<Value> {
        if let (Some(a), Some(b)) = (left.as_string(), right.as_string()) {
            return self.join(a, b);
        }
        if left.is_bigint() && right.is_bigint() {
            return self.numeric_binary(NumericOp::Add, left, right);
        }
        let left = self.convert_to_primitive(left, "default")?;
        let right = self.convert_to_primitive(right, "default")?;
        if left.as_string().is_none() && right.as_string().is_none() {
            return self.numeric_binary(NumericOp::Add, left, right);
        }
        if let Some(joined) = self.join_number(left, right)? {
            return Ok(joined);
        }
        let left = self.coerce_string_value(left)?;
        let right = self.coerce_string_value(right)?;
        let (Some(a), Some(b)) = (left.as_string(), right.as_string()) else {
            return Err(Exn(&Failure::Internal(
                "string concatenation without strings",
            )));
        };
        self.join(a, b)
    }

    /// Joins a short string and a number without making a string of the number first. `None`
    /// for anything else.
    fn join_number(&mut self, left: Value, right: Value) -> VmResult<Option<Value>> {
        let (string, number, before) = match (left.as_string(), right.as_string()) {
            (Some(string), None) => (string, right, false),
            (None, Some(string)) => (string, left, true),
            _ => return Ok(None),
        };
        let Some(number) = number.as_number() else {
            return Ok(None);
        };
        let joined = match as_exact_integer(number) {
            Some(integer) => {
                let mut buffer = [0; 20];
                let digits = integer_digits(integer, &mut buffer);
                self.heap.concat_short_ascii(string, digits, before)?
            }
            None => {
                let text = NumberText::of(number);
                self.heap
                    .concat_short_ascii(string, text.as_bytes(), before)?
            }
        };
        Ok(joined.map(Value::string))
    }

    /// Joins the strings and numbers in the stack from `start` to `end`. A short result is written
    /// at once.
    pub(crate) fn join_template(&mut self, start: usize, end: usize) -> VmResult<Value> {
        const SHORT: usize = 256;
        let part = |vm: &Self, at: usize| {
            vm.stack
                .get(at)
                .copied()
                .ok_or(Exn(&Failure::Internal("template part")))
        };
        let mut most = 0;
        for at in start..end {
            most += match part(self, at)?.as_string() {
                Some(text) => self.heap.string_len(text)?,
                // The longest text of a number is shorter than this.
                None => 26,
            };
        }
        if most <= SHORT {
            let mut bytes = [0; SHORT];
            let mut len = 0;
            let mut push = |text: &[u8]| {
                let end = len + text.len();
                let place = bytes.get_mut(len..end)?;
                place.copy_from_slice(text);
                len = end;
                Some(())
            };
            let mut narrow = true;
            for at in start..end {
                let value = part(self, at)?;
                let pushed = match (value.as_string(), value.as_number()) {
                    (Some(text), _) => match self.heap.flat(text)? {
                        JsStr::Latin1(text) => push(text),
                        JsStr::Utf16(_) => None,
                    },
                    (_, Some(number)) => match as_exact_integer(number) {
                        Some(integer) => push(integer_digits(integer, &mut [0; 20])),
                        None => push(NumberText::of(number).as_bytes()),
                    },
                    _ => return Err(Exn(&Failure::Internal("template part"))),
                };
                if pushed.is_none() {
                    narrow = false;
                    break;
                }
            }
            if narrow {
                return self.alloc_string_value(JsStr::Latin1(bytes[..len].into()));
            }
        }
        let mut joined = part(self, start)?;
        joined = self.coerce_string_value(joined)?;
        for at in start + 1..end {
            joined = self.add(joined, part(self, at)?)?;
        }
        Ok(joined)
    }

    pub(crate) fn join(&mut self, a: StrRef, b: StrRef) -> VmResult<Value> {
        match self.heap.concat(a, b) {
            Ok(joined) => Ok(Value::string(joined)),
            Err(Fault::STRING_TOO_LONG) => {
                Err(self.throw_error(ErrorKind::Range, "Invalid string length"))
            }
            Err(fault) => Err(fault.into()),
        }
    }

    /// Whether two strings have the same code units.
    fn same_text(&mut self, a: StrRef, b: StrRef) -> VmResult<bool> {
        if let (Ok(a), Ok(b)) = (self.heap.string(a), self.heap.string(b)) {
            if a.len() <= LONG_TEXT || a.len() != b.len() {
                return Ok(a.same_units(b));
            }
        }
        Ok(
            self.heap.string_len(a)? == self.heap.string_len(b)?
                && self.string_order(a, b)?.is_eq(),
        )
    }

    /// Flattens both strings and compares their code units.
    fn string_order(&mut self, a: StrRef, b: StrRef) -> VmResult<core::cmp::Ordering> {
        if let (Ok(a), Ok(b)) = (self.heap.string(a), self.heap.string(b)) {
            if a.len().min(b.len()) <= LONG_TEXT {
                return Ok(a.cmp_units(b));
            }
        }
        let len = self.heap.flat(a)?.len().min(self.heap.flat(b)?.len());
        self.charge_text(len)?;
        Ok(self.heap.string(a)?.cmp_units(self.heap.string(b)?))
    }

    /// IsLessThan: `Some(x < y)`, or `None` when the comparison is undefined (NaN).
    pub fn less_than(&mut self, x: Value, y: Value, left_first: bool) -> VmResult<Option<bool>> {
        if let (Some(a), Some(b)) = (x.as_string(), y.as_string()) {
            return Ok(Some(self.string_order(a, b)?.is_lt()));
        }
        let (px, py) = if left_first {
            let px = self.coerce_primitive(x, false)?;
            (px, self.coerce_primitive(y, false)?)
        } else {
            let py = self.coerce_primitive(y, false)?;
            (self.coerce_primitive(x, false)?, py)
        };
        if let (Some(a), Some(b)) = (px.as_string(), py.as_string()) {
            return Ok(Some(self.string_order(a, b)?.is_lt()));
        }
        let Some(a) = self.comparable(px, py)? else {
            return Ok(None);
        };
        let Some(b) = self.comparable(py, px)? else {
            return Ok(None);
        };
        match (a.as_number(), b.as_number()) {
            (Some(x), Some(y)) => {
                if x.is_nan() || y.is_nan() {
                    return Ok(None);
                }
                Ok(Some(x < y))
            }
            _ => self.bigint_less_than(a, b),
        }
    }

    /// The numeric form of `value` for an order against `other`. A string against a BigInt is read
    /// as a BigInt, and `None` means that string is not one.
    fn comparable(&mut self, value: Value, other: Value) -> VmResult<Option<Value>> {
        if value.as_string().is_some() && other.is_bigint() {
            let text = self.coerce_js_string(value)?;
            let number = parse_bigint_text(&text, &mut self.meter())?;
            return Ok(match number {
                Some(number) => Some(self.bigint_value(&number)?),
                None => None,
            });
        }
        Ok(Some(self.coerce_numeric(value)?))
    }

    /// The order of a BigInt against a number or another BigInt. `None` when a NaN is involved.
    fn bigint_less_than(&mut self, a: Value, b: Value) -> VmResult<Option<bool>> {
        if a.is_bigint() && b.is_bigint() {
            return Ok(Some(self.compare_bigints(a, b)?.is_lt()));
        }
        if let (true, Some(y)) = (a.is_bigint(), b.as_number()) {
            let x = self.read_bigint(a)?;
            return Ok(x.compare_f64(y).map(|order| order.is_lt()));
        }
        if let (Some(x), true) = (a.as_number(), b.is_bigint()) {
            let y = self.read_bigint(b)?;
            return Ok(y.compare_f64(x).map(|order| order.is_gt()));
        }
        Ok(None)
    }

    /// `left <op> right` with full abstract-operation semantics.
    pub fn compare(&mut self, op: Compare, left: Value, right: Value) -> VmResult<bool> {
        Ok(match op {
            Compare::Lt => self.less_than(left, right, true)? == Some(true),
            Compare::Gt => self.less_than(right, left, false)? == Some(true),
            Compare::Le => self.less_than(right, left, false)? == Some(false),
            Compare::Ge => self.less_than(left, right, true)? == Some(false),
            Compare::StrictEq => self.strict_equals(left, right)?,
            Compare::StrictNe => !self.strict_equals(left, right)?,
        })
    }

    pub fn strict_equals(&mut self, a: Value, b: Value) -> VmResult<bool> {
        if let (Some(x), Some(y)) = (a.as_number(), b.as_number()) {
            return Ok(x == y);
        }
        if let (Some(x), Some(y)) = (a.as_string(), b.as_string()) {
            if x == y {
                return Ok(true);
            }
            return self.same_text(x, y);
        }
        if a.is_bigint() && b.is_bigint() {
            // A BigInt that has a heap object is no small one.
            if a.as_small_bigint().is_some() || b.as_small_bigint().is_some() {
                return Ok(a == b);
            }
            self.charge_bigints(a, b)?;
            return Ok(self.compare_bigints(a, b)?.is_eq());
        }
        Ok(a == b)
    }

    pub fn loose_equals(&mut self, a: Value, b: Value) -> VmResult<bool> {
        let mut a = a;
        let mut b = b;
        // Each round removes one object or boolean operand, so four rounds always suffice.
        for _ in 0..4 {
            let same_type = (a.is_number() && b.is_number())
                || (a.as_string().is_some() && b.as_string().is_some())
                || (a.as_bool().is_some() && b.as_bool().is_some())
                || (a.as_object().is_some() && b.as_object().is_some())
                || (a.as_symbol().is_some() && b.as_symbol().is_some())
                || (a.is_bigint() && b.is_bigint());
            if same_type {
                return self.strict_equals(a, b);
            }
            if a.is_nullish() || b.is_nullish() {
                // An [[IsHTMLDDA]] object equals null and undefined (Annex B).
                return Ok((a.is_nullish() || self.is_html_dda(a))
                    && (b.is_nullish() || self.is_html_dda(b)));
            }
            // A symbol equals only itself, and it is never converted to a number or string.
            if a.as_symbol().is_some() || b.as_symbol().is_some() {
                if a.as_object().is_some() {
                    a = self.convert_to_primitive(a, "default")?;
                    continue;
                }
                if b.as_object().is_some() {
                    b = self.convert_to_primitive(b, "default")?;
                    continue;
                }
                return Ok(false);
            }
            if a.as_bool().is_some() {
                a = Value::number(self.coerce_number(a)?);
                continue;
            }
            if b.as_bool().is_some() {
                b = Value::number(self.coerce_number(b)?);
                continue;
            }
            if a.is_number() && b.as_string().is_some() {
                b = Value::number(self.coerce_number(b)?);
                continue;
            }
            if a.is_bigint() || b.is_bigint() {
                if let Some(equal) = self.bigint_equals_other(a, b)? {
                    return Ok(equal);
                }
            }
            if a.as_string().is_some() && b.is_number() {
                a = Value::number(self.coerce_number(a)?);
                continue;
            }
            if a.as_object().is_some() {
                a = self.convert_to_primitive(a, "default")?;
                continue;
            }
            if b.as_object().is_some() {
                b = self.convert_to_primitive(b, "default")?;
                continue;
            }
            return Ok(false);
        }
        Ok(false)
    }

    /// InstanceofOperator: the constructor's `Symbol.hasInstance` when it defines one, and
    /// OrdinaryHasInstance otherwise. The intrinsic `Function.prototype[Symbol.hasInstance]` is
    /// taken without the call, since it does the same work.
    pub fn instance_of(&mut self, value: Value, constructor: Value) -> VmResult<Value> {
        if constructor.as_object().is_none() {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Right-hand side of 'instanceof' is not callable",
            ));
        }
        let handler = self.get_named_uncached(constructor, names::HAS_INSTANCE)?;
        if !handler.is_nullish()
            && !crate::builtins::is_native_value(
                self,
                handler,
                crate::builtins::Native::FunctionHasInstance,
            )
        {
            if !self.is_callable(handler) {
                return Err(self.throw_error(ErrorKind::Type, "Symbol.hasInstance is not callable"));
            }
            let result = self.call_value(handler, constructor, &[value])?;
            return Ok(Value::bool(self.to_boolean(result)?));
        }
        if !self.is_callable(constructor) {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Right-hand side of 'instanceof' is not callable",
            ));
        }
        Ok(Value::bool(self.ordinary_has_instance(constructor, value)?))
    }

    /// OrdinaryHasInstance: whether the `prototype` of `constructor` is on the prototype chain of
    /// `value`. A bound function defers to its target.
    pub(crate) fn ordinary_has_instance(
        &mut self,
        constructor: Value,
        value: Value,
    ) -> VmResult<bool> {
        if !self.is_callable(constructor) {
            return Ok(false);
        }
        if let Some(object) = constructor.as_object() {
            if let Kind::Bound { data } = self.heap.object(object)?.kind {
                self.check_native_stack()?;
                let (target, _, _) = self.bound_parts(data)?;
                return Ok(self.instance_of(value, target)? == Value::TRUE);
            }
        }
        // A primitive is never an instance, and `prototype` is not read for it (ECMA-262
        // 7.3.21 step 3).
        let Some(object) = value.as_object() else {
            return Ok(false);
        };
        let proto = self.get_named_uncached(constructor, names::PROTOTYPE)?;
        let Some(proto) = proto.as_object() else {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Function has non-object prototype in instanceof check",
            ));
        };
        // Each step is [[GetPrototypeOf]], so a proxy on the chain answers with its trap.
        let mut current = self.prototype_of_object(object)?;
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(next) = current.as_object() else {
                return Ok(false);
            };
            if next == proto {
                return Ok(true);
            }
            current = self.prototype_of_object(next)?;
        }
        Err(self.native_stack_error())
    }

    pub fn has_property_op(&mut self, key: Value, target: Value) -> VmResult<Value> {
        let Some(object) = target.as_object() else {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot use 'in' operator to search for a key in a non-object",
            ));
        };
        let key = self.lookup_key(key, object)?;
        Ok(Value::bool(self.has_in_chain(object, key)?))
    }

    /// Whether `key` is an own or inherited property of `object`.
    pub fn has_in_chain(&mut self, object: ObjRef, key: Key) -> VmResult<bool> {
        let name = if let Key::Atom(atom) = key {
            if let Some(end) = self.known_end(object, self.heap.object(object)?, atom) {
                return Ok(matches!(end, End::At { .. }));
            }
            Some(atom)
        } else {
            None
        };
        let mut current = Some(object);
        for depth in 0..MAX_PROTO_DEPTH {
            let Some(handle) = current else {
                if let Some(atom) = name {
                    self.remember_end(object, atom, depth, None);
                }
                return Ok(false);
            };
            let record = *self.heap.object(handle)?;
            if matches!(record.kind, Kind::Ordinary | Kind::Closure { .. }) {
                let present = match key {
                    // No object has such a name.
                    Key::Absent => false,
                    Key::Atom(atom) if atom != names::PROTOTYPE => {
                        self.heap.own_slot(&record, atom).is_some()
                    }
                    _ => self.has_own(handle, key)?,
                };
                if present {
                    return Ok(true);
                }
                current = record.proto().as_object();
                continue;
            }
            if self.is_proxy(handle) {
                match crate::proxy::has(self, handle, key)? {
                    ControlFlow::Break(answer) => return Ok(answer),
                    ControlFlow::Continue(target) => {
                        current = Some(target);
                        continue;
                    }
                }
            }
            if let Some(present) = crate::typed_array::has_key(self, handle, key)? {
                return Ok(present);
            }
            if self.has_own(handle, key)? {
                return Ok(true);
            }
            current = record.proto().as_object();
        }
        Err(self.native_stack_error())
    }

    // ------------------------------------------------------------------ property keys

    /// ToPropertyKey as a value: a symbol stays a symbol, and anything else becomes a string.
    pub fn coerce_property_key(&mut self, key: Value) -> VmResult<Value> {
        if key.as_symbol().is_some() || key.as_string().is_some() {
            return Ok(key);
        }
        let primitive = self.coerce_primitive(key, true)?;
        if primitive.as_symbol().is_some() {
            return Ok(primitive);
        }
        self.coerce_string_value(primitive)
    }

    /// ToPropertyKey for a lookup that starts at `object`. A name that no property has stays out of
    /// the atom table, unless a proxy on the prototype chain could receive it, since its traps are
    /// given the name as a string.
    pub(crate) fn lookup_key(&mut self, key: Value, object: ObjRef) -> VmResult<Key> {
        let mut current = Some(object);
        while let Some(handle) = current {
            let record = self.heap.object(handle)?;
            if matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_)) {
                return self.property_key(key, true);
            }
            current = record.proto().as_object();
        }
        self.property_key(key, false)
    }

    /// ToPropertyKey. With `intern`, unseen string keys are added to the atom table.
    pub fn property_key(&mut self, key: Value, intern: bool) -> VmResult<Key> {
        if let Some(symbol) = key.as_symbol() {
            return Ok(Key::Atom(Atom(symbol)));
        }
        if let Some(number) = key.as_number() {
            if let Some(index) = index_of_number(number) {
                return Ok(Key::Index(index));
            }
        }
        if let Some(atom) = self.known_key(key) {
            return Ok(Key::Atom(atom));
        }
        let key = if key.as_string().is_some() {
            key
        } else {
            let primitive = self.coerce_primitive(key, true)?;
            if let Some(symbol) = primitive.as_symbol() {
                return Ok(Key::Atom(Atom(symbol)));
            }
            self.coerce_string_value(primitive)?
        };
        let handle = key
            .as_string()
            .ok_or(Exn(&Failure::Internal("property key is not a string")))?;
        let len = self.heap.flat(handle)?.len();
        self.charge_text(len)?;
        let string = self.heap.string(handle)?;
        if let Some(index) = parse_array_index(string) {
            return Ok(Key::Index(index));
        }
        if let Some(atom) = self.heap.atoms.lookup(string) {
            self.know_key(atom, key);
            return Ok(Key::Atom(atom));
        }
        if !intern {
            return Ok(Key::Absent);
        }
        // Reject before copying: the copy itself is not yet accounted.
        if !self.heap.atom_fits(string) {
            return Err(Exn::OUT_OF_MEMORY);
        }
        let owned = string.try_clone().ok_or(Exn::OUT_OF_MEMORY)?;
        Ok(Key::Atom(self.heap.intern(owned)?))
    }

    /// The property key that `text` spells.
    pub(crate) fn text_key(&mut self, text: JsStr) -> VmResult<Key> {
        if let Some(index) = parse_array_index(&text) {
            return Ok(Key::Index(index));
        }
        Ok(Key::Atom(self.heap.intern(text)?))
    }

    pub(crate) fn index_atom(&mut self, index: u32, intern: bool) -> VmResult<Option<Atom>> {
        if !intern && !self.heap.atoms.has_indices {
            return Ok(None);
        }
        let mut buffer = [0; 20];
        let digits = crate::string::integer_digits(i64::from(index), &mut buffer);
        let known = self.heap.atoms.lookup_ascii(digits);
        if known.is_some() || !intern {
            return Ok(known);
        }
        Ok(Some(self.heap.intern(JsStr::Latin1(digits.into()))?))
    }

    pub fn has_own(&mut self, handle: ObjRef, key: Key) -> VmResult<bool> {
        if let Some(present) = crate::typed_array::has_key(self, handle, key)? {
            return Ok(present);
        }
        let object = *self.heap.object(handle)?;
        if matches!(object.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_)) {
            return Ok(crate::proxy::get_own_property(self, handle, key)?.is_some());
        }
        match key {
            Key::Index(index) => {
                if self.heap.element(&object, index)?.is_some()
                    || self.string_wrapper_unit(&object, index)?.is_some()
                {
                    return Ok(true);
                }
                Ok(match self.index_atom(index, false)? {
                    Some(atom) => self.heap.own_slot(&object, atom).is_some(),
                    None => false,
                })
            }
            Key::Atom(atom) => Ok(self.heap.own_slot(&object, atom).is_some()
                || (atom == names::LENGTH && matches!(object.kind, Kind::Array))
                || (atom == names::PROTOTYPE && self.lazy_prototype_applies(&object))),
            Key::Absent => Ok(false),
        }
    }

    fn lazy_prototype_applies(&self, object: &crate::heap::Object) -> bool {
        match object.kind {
            Kind::Closure { code, .. } => self.codes.get(code as usize).is_some_and(|code| {
                !code.is_arrow
                    && (!code.is_async || code.is_generator)
                    && (!code.is_method || code.is_generator)
            }),
            _ => false,
        }
    }

    /// Creates the `prototype` of a function that has had no use for it yet. That happens before
    /// anything can tell that it is missing: before the function gets another property or loses
    /// one, so that the order of its keys is `length`, `name`, `prototype`, and before its keys
    /// are listed, which freezing it does too.
    pub(crate) fn settle_prototype(&mut self, handle: ObjRef) -> VmResult<()> {
        let record = *self.heap.object(handle)?;
        if matches!(record.kind, Kind::Closure { .. })
            && self.lazy_prototype_applies(&record)
            && self.heap.own_slot(&record, names::PROTOTYPE).is_none()
        {
            self.special_own(handle, names::PROTOTYPE)?;
        }
        Ok(())
    }

    /// Properties that exist without a slot: array `length` and a function's lazily created
    /// `prototype` object.
    pub(crate) fn special_own(&mut self, handle: ObjRef, atom: Atom) -> VmResult<Option<Value>> {
        let object = *self.heap.object(handle)?;
        if atom == names::LENGTH && matches!(object.kind, Kind::Array) {
            return Ok(Some(Value::number(f64::from(
                self.array_length_of(&object),
            ))));
        }
        if atom == names::PROTOTYPE && self.lazy_prototype_applies(&object) {
            // The object belongs to the function's realm, whichever realm reads it first.
            let realm = match object.kind {
                Kind::Closure { code, .. } => self
                    .codes
                    .get(code as usize)
                    .map_or(self.realm_id, |code| code.realm),
                _ => self.realm_id,
            };
            if let Kind::Closure { code, .. } = object.kind {
                if let Some(generator) = self
                    .codes
                    .get(code as usize)
                    .filter(|code| code.is_generator)
                    .map(|code| code.is_async)
                {
                    // An async generator's objects inherit from %AsyncGeneratorPrototype%.
                    let parent = if generator {
                        self.realm.async_generator_proto
                    } else {
                        self.realm.generator_proto
                    };
                    let parent = self.translate_intrinsic(parent, self.realm_id, realm);
                    let proto = self
                        .heap
                        .alloc_object(Value::object(parent), Kind::Ordinary)?;
                    self.heap.add_property_with(
                        handle,
                        names::PROTOTYPE,
                        Value::object(proto),
                        ATTR_WRITABLE,
                    )?;
                    return Ok(Some(Value::object(proto)));
                }
            }
            let object_proto =
                self.translate_intrinsic(self.realm.object_proto, self.realm_id, realm);
            let proto = self
                .heap
                .alloc_object(Value::object(object_proto), Kind::Ordinary)?;
            // A function's `prototype` is writable only, a class's is read-only (ECMA-262
            // 15.7.14 step 16), and its `constructor` is not enumerable.
            let is_class = match object.kind {
                Kind::Closure { code, .. } => self
                    .codes
                    .get(code as usize)
                    .is_some_and(|code| code.is_class_constructor),
                _ => false,
            };
            self.heap.add_property_with(
                proto,
                names::CONSTRUCTOR,
                Value::object(handle),
                ATTR_WRITABLE | ATTR_CONFIGURABLE,
            )?;
            self.heap.add_property_with(
                handle,
                names::PROTOTYPE,
                Value::object(proto),
                if is_class { 0 } else { ATTR_WRITABLE },
            )?;
            return Ok(Some(Value::object(proto)));
        }
        Ok(None)
    }

    pub(crate) fn primitive_proto(
        &mut self,
        target: Value,
        atom: Option<Atom>,
    ) -> VmResult<ObjRef> {
        if target.is_nullish() {
            let property = atom.map(|atom| self.atom_text(atom)).unwrap_or_default();
            let kind = if target.is_null() {
                "null"
            } else {
                "undefined"
            };
            let message = format!("Cannot read properties of {kind} (reading '{property}')");
            return Err(self.throw_error(ErrorKind::Type, &message));
        }
        Ok(if target.as_string().is_some() {
            self.realm.string_proto
        } else if target.as_number().is_some() {
            self.realm.number_proto
        } else if target.as_bool().is_some() {
            self.realm.boolean_proto
        } else if target.as_symbol().is_some() {
            self.realm.symbol_proto
        } else if target.is_bigint() {
            self.realm.bigint_proto
        } else {
            self.realm.object_proto
        })
    }

    // ------------------------------------------------------------------ named get

    /// The value that a cached own property has now. No other kind of hit needs less work, so this
    /// one is inlined in the interpreter. A proxy has no property that could be cached here, so its
    /// kind need not be looked at.
    #[inline(always)]
    pub(crate) fn own_cached(&self, target: Value, site: &Cell<Ic>) -> Option<Value> {
        let record = self.heap.object(target.as_object()?).ok()?;
        let entry = site.get();
        if entry.shape != record.shape || entry.holder != NO_OBJECT {
            return None;
        }
        self.heap.slot_value(record, entry.slot).ok()
    }

    /// Stores to a cached own property; see [`Self::own_cached`].
    #[inline(always)]
    pub(crate) fn set_own_cached(&mut self, target: Value, value: Value, site: &Cell<Ic>) -> bool {
        let Some(object) = target.as_object() else {
            return false;
        };
        let entry = site.get();
        entry.holder == NO_OBJECT
            && self
                .heap
                .object(object)
                .is_ok_and(|record| record.shape == entry.shape)
            && self.heap.set_slot_value(object, entry.slot, value).is_ok()
    }

    /// A named read that [`Self::own_cached`] did not answer.
    #[inline(never)]
    pub(crate) fn get_named_at(
        &mut self,
        target: Value,
        code: &Code,
        name: u16,
        site: &Cell<Ic>,
    ) -> VmResult<Value> {
        if let Some(value) = self.get_named_cached(target, site) {
            return Ok(value);
        }
        if site.get().holder == crate::vm::GETTER_IC {
            if let Some(value) = self.get_through_getter(target, site)? {
                return Ok(value);
            }
        }
        let atom = code.names.get(usize::from(name)).copied();
        let atom = atom.ok_or(Exn(&Failure::Internal("bad name")))?;
        if let Some(start) = target.as_object() {
            let receiver = *self.heap.object(start)?;
            if let Some(end) = self.known_end(start, &receiver, atom) {
                if let Some(value) = self.value_at_end(target, &receiver, atom, end, Some(site))? {
                    return Ok(value);
                }
            }
        } else if target.as_string().is_some() && atom != names::LENGTH {
            let proto = Value::object(self.realm.string_proto);
            if let Some(value) = self.get_named_cached(proto, site) {
                return Ok(value);
            }
        }
        self.get_named(target, atom, site)
    }

    /// The value of the property `atom` that `end` tells of, or `None` if the lookup has to be made
    /// after all. With a site, this is for the running instruction, as in [`Vm::invoke_getter`].
    fn value_at_end(
        &mut self,
        target: Value,
        receiver: &Object,
        atom: Atom,
        end: End,
        site: Option<&Cell<Ic>>,
    ) -> VmResult<Option<Value>> {
        let End::At {
            holder,
            slot,
            accessor,
            level,
        } = end
        else {
            return Ok(Some(Value::UNDEFINED));
        };
        if accessor && holder == self.realm.function_proto {
            return Ok(None);
        }
        let record = *self.heap.object(holder)?;
        let value = self.own_value(holder, &record, slot, atom)?;
        if accessor {
            return match (self.accessor_functions(value)?.0, site) {
                (Some(getter), Some(_)) => self.invoke_getter(getter, target),
                (Some(getter), None) => self.call_value(getter, target, &[]),
                (None, _) => Ok(Value::UNDEFINED),
            }
            .map(Some);
        }
        if let (Some(site), 0 | 1) = (site, level) {
            let (holder, holder_shape) = if level == 0 {
                (NO_OBJECT, u32::MAX)
            } else {
                (holder.0, record.shape)
            };
            site.set(Ic {
                shape: receiver.shape,
                slot,
                holder,
                holder_shape,
            });
        }
        Ok(Some(value))
    }

    /// A named store that [`Self::set_own_cached`] did not make.
    #[inline(never)]
    pub(crate) fn set_named_at(
        &mut self,
        target: Value,
        code: &Code,
        name: u16,
        value: Value,
        site: &Cell<Ic>,
        pc: usize,
    ) -> VmResult<()> {
        let atom = code.names.get(usize::from(name)).copied();
        let atom = atom.ok_or(Exn(&Failure::Internal("bad name")))?;
        if self.set_named_cached(target, atom, value, site) {
            return Ok(());
        }
        if site.get().holder == crate::vm::SETTER_IC
            && self.set_through_setter(target, value, site)?
        {
            return Ok(());
        }
        self.set_named(target, atom, value, site, code.is_strict_at(pc))
    }

    #[inline(always)]
    fn get_named_cached(&self, target: Value, site: &Cell<Ic>) -> Option<Value> {
        let object = target.as_object()?;
        let record = self.heap.object(object).ok()?;
        let entry = site.get();
        // A proxy's reads go through its handler, so no cached slot applies to it.
        if matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_))
            || entry.shape != record.shape
                && !(entry.holder == NO_OBJECT
                    && self.heap.extends_cached_shape(record.shape, entry.shape))
        {
            return None;
        }
        match entry.holder {
            NO_OBJECT => self.heap.slot_value(record, entry.slot).ok(),
            crate::vm::ARRAY_LENGTH_IC => (matches!(record.kind, Kind::Array))
                .then(|| Value::number(f64::from(Heap::element_len(record)))),
            crate::vm::GETTER_IC | crate::vm::SETTER_IC => None,
            crate::vm::TYPED_LENGTH_IC => self.typed_length_cached(record, entry),
            DICTIONARY_IC.. => None,
            holder => {
                if record.proto() != Value::object(ObjRef(holder)) {
                    return None;
                }
                let holder = self.heap.object(ObjRef(holder)).ok()?;
                if holder.shape != entry.holder_shape {
                    return None;
                }
                self.heap.slot_value(holder, entry.slot).ok()
            }
        }
    }

    /// The length of a typed array for which [`Self::cache_typed_length`] filled the cache, if
    /// `length` still is the getter that it was.
    #[inline(never)]
    fn typed_length_cached(&self, record: &crate::heap::Object, entry: Ic) -> Option<Value> {
        let proto = self.heap.object(record.proto().as_object()?).ok()?;
        let holder = self.realm.typed_array_proto;
        if proto.shape != entry.slot || proto.proto() != Value::object(holder) {
            return None;
        }
        let holder = self.heap.object(holder).ok()?;
        let (shape, slot) = self.typed_length_slot?;
        if holder.shape != entry.holder_shape || holder.shape != shape {
            return None;
        }
        let getter = self.heap.slot_value(holder, slot).ok()?;
        let getter = self.accessor_functions(getter).ok()?.0?;
        if !crate::builtins::is_native_value(
            self,
            getter,
            crate::builtins::Native::TypedArrayLength,
        ) {
            return None;
        }
        crate::typed_array::plain_length(self, record)
    }

    /// Fills `site` for the length of `receiver`, whose getter is in `slot` of `holder`.
    fn cache_typed_length(
        &mut self,
        site: &Cell<Ic>,
        receiver: &crate::heap::Object,
        holder: ObjRef,
        slot: u32,
    ) -> VmResult<()> {
        let Some(proto) = receiver.proto().as_object() else {
            return Ok(());
        };
        let proto = self.heap.object(proto)?.shape;
        let holder_shape = self.heap.object(holder)?.shape;
        if holder == self.realm.typed_array_proto
            && matches!(receiver.kind, Kind::TypedArray { .. })
            && [receiver.shape, proto, holder_shape]
                .into_iter()
                .all(Heap::cacheable_shape)
        {
            self.typed_length_slot = Some((holder_shape, slot));
            site.set(Ic {
                shape: receiver.shape,
                slot: proto,
                holder: crate::vm::TYPED_LENGTH_IC,
                holder_shape,
            });
        }
        Ok(())
    }

    /// The value of a global name whose place is cached: a binding of the script scope, or a data
    /// property of the global object that no such binding hides.
    #[inline]
    pub(crate) fn global_cached(&self, atom: Atom, site: &Cell<Ic>) -> Option<Value> {
        let entry = site.get();
        if entry.holder == DICTIONARY_IC {
            if entry.holder_shape as usize != self.global_names.lexicals.len() {
                return None;
            }
            let global = self.heap.object(self.realm.global).ok()?;
            let attrs = self.heap.dictionary_attrs(global, entry.slot, atom)?;
            if attrs & ATTR_ACCESSOR != 0 {
                return None;
            }
            return self.heap.slot_value(global, entry.slot).ok();
        }
        if entry.holder != SCRIPT_BINDING_IC {
            return None;
        }
        let scope = self.heap.object(self.realm.script_scope).ok()?;
        let value = self.heap.slot_value(scope, entry.slot).ok()?;
        (!value.is_hole()).then_some(value)
    }

    /// Stores to a global data property whose place is cached. A binding of the script scope is
    /// never cached by a store, as it may be constant.
    #[inline]
    pub(crate) fn set_global_cached(&mut self, atom: Atom, value: Value, site: &Cell<Ic>) -> bool {
        let entry = site.get();
        if entry.holder != DICTIONARY_IC
            || entry.holder_shape as usize != self.global_names.lexicals.len()
        {
            return false;
        }
        let object = self.realm.global;
        self.heap
            .object(object)
            .ok()
            .and_then(|global| self.heap.dictionary_attrs(global, entry.slot, atom))
            .is_some_and(|attrs| attrs & (ATTR_ACCESSOR | ATTR_WRITABLE) == ATTR_WRITABLE)
            && self.heap.set_slot_value(object, entry.slot, value).is_ok()
    }

    /// Caches where a property of the receiver is.
    fn cache_own(&self, site: &Cell<Ic>, record: &Object, slot: u32) {
        site.set(if Heap::cacheable_shape(record.shape) {
            Ic {
                shape: record.shape,
                slot,
                holder: NO_OBJECT,
                holder_shape: u32::MAX,
            }
        } else {
            Ic {
                shape: u32::MAX,
                slot,
                holder: DICTIONARY_IC,
                holder_shape: self.global_names.lexicals.len() as u32,
            }
        });
    }

    pub fn get_named(&mut self, target: Value, atom: Atom, site: &Cell<Ic>) -> VmResult<Value> {
        self.get_named_with(target, atom, Some(site))
    }

    /// The value in the private slot `name` of `target` itself, or undefined if it has none. A
    /// private slot must never be read as a property, which would also ask the prototypes, and a
    /// proxy among them could answer.
    pub(crate) fn private_slot(&self, target: Value, name: Atom) -> VmResult<Value> {
        debug_assert!(self.heap.atoms.is_private(name));
        let Some(object) = target.as_object() else {
            return Ok(Value::UNDEFINED);
        };
        let record = self.heap.object(object)?;
        match self.heap.own_property(record, name) {
            Some((slot, _)) => Ok(self.heap.slot_value(record, slot)?),
            None => Ok(Value::UNDEFINED),
        }
    }

    pub fn get_named_uncached(&mut self, target: Value, atom: Atom) -> VmResult<Value> {
        // An own value of a plain object needs no walk.
        if let Some(object) = target.as_object() {
            let record = self.heap.object(object)?;
            if matches!(record.kind, Kind::Ordinary) {
                if let Some((slot, attrs)) = self.heap.own_property(record, atom) {
                    let value = self.heap.slot_value(record, slot)?;
                    if attrs & ATTR_ACCESSOR == 0 && !value.is_lazy_native() {
                        return Ok(value);
                    }
                }
            }
        }
        self.get_named_with(target, atom, None)
    }

    fn get_named_with(
        &mut self,
        target: Value,
        atom: Atom,
        site: Option<&Cell<Ic>>,
    ) -> VmResult<Value> {
        // [`Self::private_slot`] reads those.
        debug_assert!(!self.heap.atoms.is_private(atom));
        let start = match target.as_object() {
            Some(object) => object,
            None => {
                if let Some(string) = target.as_string() {
                    if atom == names::LENGTH {
                        let length = self.heap.string_len(string)?;
                        return Ok(Value::number(length as f64));
                    }
                }
                // The walk starts at the primitive's prototype, but an accessor there still
                // receives the primitive as `this`.
                let proto = self.primitive_proto(target, Some(atom))?;
                // The site knows where the prototype has the property.
                if let Some(value) =
                    site.and_then(|site| self.get_named_cached(Value::object(proto), site))
                {
                    return Ok(value);
                }
                return self.get_named_from(target, proto, atom, site);
            }
        };
        self.get_named_from(target, start, atom, site)
    }

    /// The value in `slot` of an object, which is its property `key`. A built-in method that is
    /// read for the first time becomes a function here. What reads slots in another way either
    /// knows that it has been read before or treats [`Value::lazy_native`] as that function.
    #[inline]
    pub(crate) fn own_value(
        &mut self,
        object: ObjRef,
        record: &Object,
        slot: u32,
        key: Atom,
    ) -> VmResult<Value> {
        let value = self.heap.slot_value(record, slot)?;
        if value.is_lazy_native() {
            let made = crate::builtins::make_lazy_native(self, value, key)?;
            self.heap.set_slot_value(object, slot, made)?;
            return Ok(made);
        }
        Ok(value)
    }

    /// The walk behind [[Get]], from `start` through its prototypes. `target` is the receiver that
    /// accessors see.
    pub(crate) fn get_named_from(
        &mut self,
        target: Value,
        start: ObjRef,
        atom: Atom,
        site: Option<&Cell<Ic>>,
    ) -> VmResult<Value> {
        let receiver = *self.heap.object(start)?;
        let mut current = start;
        let mut has_shapes = true;
        for depth in 0..MAX_PROTO_DEPTH {
            // The caller has asked for those with a site. The others are often properties of the
            // object itself, but for this one.
            if site.is_none() && depth == usize::from(atom != names::HAS_INSTANCE) {
                if let Some(end) = self.known_end(start, &receiver, atom) {
                    if let Some(value) = self.value_at_end(target, &receiver, atom, end, None)? {
                        return Ok(value);
                    }
                }
            }
            let record = *self.heap.object(current)?;
            has_shapes &= Heap::cacheable_shape(record.shape);
            if matches!(record.kind, Kind::TypedArray { .. })
                && crate::typed_array::numeric_key(self, Key::Atom(atom)).is_some()
            {
                // An invalid index, which ends the walk.
                return Ok(Value::UNDEFINED);
            }
            if let Kind::Proxy { .. } | Kind::ModuleNamespace(_) = record.kind {
                return crate::proxy::get(self, current, Key::Atom(atom), target);
            }
            // An array's length is virtual, so a stored `length` entry only carries its flags.
            let virtual_length = atom == names::LENGTH && matches!(record.kind, Kind::Array);
            if let Some((slot, attrs)) = self
                .heap
                .own_property(&record, atom)
                .filter(|_| !virtual_length)
            {
                let value = self.own_value(current, &record, slot, atom)?;
                // A site has a place for one of those that are nearer.
                if has_shapes
                    && (depth > 1 || site.map_or(depth == 1, |site| site.get().shape != u32::MAX))
                {
                    self.remember_end(start, atom, depth + 1, Some((slot, attrs)));
                }
                if attrs & ATTR_ACCESSOR != 0 {
                    let Some(getter) = self.accessor_functions(value)?.0 else {
                        return Ok(Value::UNDEFINED);
                    };
                    if current == self.realm.function_proto {
                        if let Some(value) =
                            crate::legacy_function::read(self, target, getter, atom)?
                        {
                            return Ok(value);
                        }
                    }
                    if let (Some(site), 2, names::LENGTH) = (site, depth, atom) {
                        self.cache_typed_length(site, &receiver, current, slot)?;
                    }
                    if let (Some(site), 0 | 1) = (site, depth) {
                        if target == Value::object(start) && current != self.realm.function_proto {
                            let marker = crate::vm::GETTER_IC;
                            cache_accessor(site, marker, &receiver, &record, slot);
                        }
                    }
                    return self.call_value(getter, target, &[]);
                }
                if let Some(site) = site {
                    if depth == 0 {
                        self.cache_own(site, &receiver, slot);
                    } else if depth == 1
                        && Heap::cacheable_shape(receiver.shape)
                        && Heap::cacheable_shape(record.shape)
                    {
                        site.set(Ic {
                            shape: receiver.shape,
                            slot,
                            holder: current.0,
                            holder_shape: record.shape,
                        });
                    }
                }
                return Ok(value);
            }
            if let Some(value) = self.special_own(current, atom)? {
                if depth == 0
                    && atom == names::LENGTH
                    && matches!(receiver.kind, Kind::Array)
                    && self.heap.own_slot(&receiver, names::LENGTH).is_none()
                {
                    if let Some(site) = site {
                        if Heap::cacheable_shape(receiver.shape) {
                            site.set(Ic {
                                shape: receiver.shape,
                                slot: 0,
                                holder: crate::vm::ARRAY_LENGTH_IC,
                                holder_shape: u32::MAX,
                            });
                        }
                    }
                }
                return Ok(value);
            }
            match record.proto().as_object() {
                Some(next) => current = next,
                None => {
                    if has_shapes {
                        self.remember_end(start, atom, depth + 1, None);
                    }
                    return Ok(Value::UNDEFINED);
                }
            }
        }
        Err(self.native_stack_error())
    }

    pub fn get_global(
        &mut self,
        global: ObjRef,
        atom: Atom,
        site: &Cell<Ic>,
    ) -> VmResult<Option<Value>> {
        let target = Value::object(global);
        if let Some(value) = self.get_named_cached(target, site) {
            return Ok(Some(value));
        }
        let mut current = Some(global);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(handle) = current else {
                return Ok(None);
            };
            // A proxy on the chain answers HasProperty with its `has` trap, then the read with
            // its `get` trap and the global object as receiver (ECMA-262 9.1.1.4.1, 9.1.1.4.6).
            if self.is_proxy(handle) {
                let key = Key::Atom(atom);
                if !self.has_in_chain(handle, key)? {
                    return Ok(None);
                }
                return crate::proxy::get(self, handle, key, target).map(Some);
            }
            if self.has_own(handle, Key::Atom(atom))? {
                return self.get_named(target, atom, site).map(Some);
            }
            current = self.heap.object(handle)?.proto().as_object();
        }
        Err(self.native_stack_error())
    }

    // ------------------------------------------------------------------ named set

    /// Whether an object like `record` can be given a property `atom` without a look at its
    /// prototypes: they are ordinary objects, and nowhere is there a setter or a read-only
    /// property of that name.
    #[inline]
    fn adds_plainly(&self, record: &Object, atom: Atom) -> bool {
        if record.non_extensible() || self.heap.atoms.is_restricted(atom) {
            return false;
        }
        // A function's `prototype` may have to be created first, to keep the order of its keys.
        if matches!(record.kind, Kind::Closure { .. }) {
            return false;
        }
        let mut proto = record.proto().as_object();
        for _ in 0..MAX_CACHED_ADD_DEPTH {
            let Some(handle) = proto else {
                return true;
            };
            let Ok(object) = self.heap.object(handle) else {
                return false;
            };
            if !matches!(object.kind, Kind::Ordinary | Kind::Error { .. }) {
                return false;
            }
            proto = object.proto().as_object();
        }
        false
    }

    #[inline]
    pub fn set_named_cached(
        &mut self,
        target: Value,
        atom: Atom,
        value: Value,
        site: &Cell<Ic>,
    ) -> bool {
        let Some(object) = target.as_object() else {
            return false;
        };
        let Ok(record) = self.heap.object(object) else {
            return false;
        };
        // Read the receiver record only once; its kind and shape guard both
        // precede any cached write, just as on the cached read path.
        if matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_)) {
            return false;
        }
        let entry = site.get();
        if entry.shape != record.shape {
            return false;
        }
        match entry.holder {
            NO_OBJECT => self.heap.set_slot_value(object, entry.slot, value).is_ok(),
            ADD_TRANSITION => {
                // Shared shapes do not encode receiver extensibility or
                // inherited setters. The same predicate gates IC publication.
                if !self.adds_plainly(record, atom) {
                    return false;
                }
                self.heap
                    .try_cached_add(object, entry.holder_shape, entry.slot, value)
            }
            _ => false,
        }
    }

    /// A named store from bytecode, with its inline-cache site. A refused write throws a TypeError
    /// in strict code and is ignored otherwise.
    pub fn set_named(
        &mut self,
        target: Value,
        atom: Atom,
        value: Value,
        site: &Cell<Ic>,
        strict: bool,
    ) -> VmResult<()> {
        let stored = self.put_named(target, atom, value, Some(site))?;
        if !stored && strict {
            return Err(self.refused_write());
        }
        Ok(())
    }

    /// A named store from native code, where a refused write is ignored.
    pub fn set_named_with(
        &mut self,
        target: Value,
        atom: Atom,
        value: Value,
        site: Option<&Cell<Ic>>,
    ) -> VmResult<()> {
        self.put_named(target, atom, value, site)?;
        Ok(())
    }

    /// `Set(O, P, V, true)` with a named key from native code: a refused write throws a TypeError.
    pub fn set_named_throwing(&mut self, target: Value, atom: Atom, value: Value) -> VmResult<()> {
        if !self.put_named(target, atom, value, None)? {
            return Err(self.refused_write());
        }
        Ok(())
    }

    /// `Set(O, P, V, true)` with a keyed key from native code: a refused write throws a TypeError.
    pub fn set_keyed_throwing(&mut self, target: Value, key: Value, value: Value) -> VmResult<()> {
        self.set_keyed_checked(target, key, value, true)
    }

    /// As [`Self::set_keyed_throwing`], with a key from [`Self::own_keys`].
    pub(crate) fn set_own_key(&mut self, target: Value, key: Key, value: Value) -> VmResult<()> {
        if let Key::Atom(atom) = key {
            if crate::typed_array::numeric_key(self, key).is_none() {
                return if self.put_named(target, atom, value, None)? {
                    Ok(())
                } else {
                    Err(self.refused_write())
                };
            }
        }
        let name = crate::builtins::key_value(self, key)?;
        self.set_keyed_throwing(target, name, value)
    }

    /// What a listing of properties finds under `key` in `object`: the value of the property if it
    /// is enumerable. The outer `None` leaves the question to the general steps, which can run
    /// script.
    pub(crate) fn plain_listed(
        &mut self,
        object: ObjRef,
        key: Key,
    ) -> VmResult<Option<Option<Value>>> {
        let record = *self.heap.object(object)?;
        let (Kind::Ordinary, Key::Atom(atom)) = (record.kind, key) else {
            return Ok(None);
        };
        match self.heap.own_property(&record, atom) {
            Some((_, attrs)) if attrs & ATTR_ENUMERABLE == 0 => Ok(Some(None)),
            Some((_, attrs)) if attrs & ATTR_ACCESSOR != 0 => Ok(None),
            Some((slot, _)) => Ok(Some(Some(self.own_value(object, &record, slot, atom)?))),
            None => Ok(Some(None)),
        }
    }

    /// CreateDataProperty for a target that is mostly a new object without the property.
    pub(crate) fn create_data(&mut self, target: ObjRef, key: Key, value: Value) -> VmResult<bool> {
        let record = *self.heap.object(target)?;
        if let (Kind::Ordinary, Key::Atom(atom)) = (record.kind, key) {
            if !record.non_extensible() && self.heap.own_slot(&record, atom).is_none() {
                self.heap
                    .add_property_with(target, atom, value, ATTR_DEFAULT)?;
                return Ok(true);
            }
        }
        let desc = crate::builtins::data_descriptor(value, ATTR_DEFAULT);
        self.define_property(target, key, desc)
    }

    /// The TypeError for a write that [[Set]] refuses in strict code.
    fn refused_write(&mut self) -> Exn {
        self.throw_error(ErrorKind::Type, "Cannot assign to read only property")
    }

    /// Stores a named property. The result is `false` when the store was refused.
    fn put_named(
        &mut self,
        target: Value,
        atom: Atom,
        value: Value,
        site: Option<&Cell<Ic>>,
    ) -> VmResult<bool> {
        if let Some(object) = target.as_object() {
            if self.is_proxy(object) {
                return crate::proxy::set(self, object, Key::Atom(atom), value, target);
            }
        }
        let Some(object) = target.as_object() else {
            if target.is_nullish() {
                let kind = if target.is_null() {
                    "null"
                } else {
                    "undefined"
                };
                let message = format!(
                    "Cannot set properties of {kind} (setting '{}')",
                    self.atom_text(atom)
                );
                return Err(self.throw_error(ErrorKind::Type, &message));
            }
            return self.put_primitive(target, Key::Atom(atom), value);
        };
        let mut record = *self.heap.object(object)?;
        // A typed array takes these names for invalid indices, so the caches must not learn them.
        let numeric = matches!(atom, names::NAN | names::INFINITY);
        let site = site.filter(|_| !numeric);
        if numeric {
            if let Some(stored) = crate::typed_array::set_key(self, object, Key::Atom(atom), value)?
            {
                return Ok(stored);
            }
        }
        // An array's length is not a plain slot: assigning it truncates or extends the elements.
        if atom == names::LENGTH && matches!(record.kind, Kind::Array) {
            return self.set_array_length(object, value);
        }
        // A function's `prototype` is an own property before it is first read: create it, so
        // the write neither consults an inherited read-only `prototype` (a generator function
        // inherits one) nor adds an enumerable property.
        if atom == names::PROTOTYPE
            && self.lazy_prototype_applies(&record)
            && self.heap.own_property(&record, atom).is_none()
        {
            self.special_own(object, atom)?;
            record = *self.heap.object(object)?;
        }
        if let Some((slot, attrs)) = self.heap.own_property(&record, atom) {
            if attrs & ATTR_ACCESSOR != 0 {
                let accessor = self.heap.slot_value(&record, slot)?;
                if let Some(site) = site {
                    cache_accessor(site, crate::vm::SETTER_IC, &record, &record, slot);
                }
                return self.call_accessor_setter(target, accessor, value);
            }
            // A read-only property refuses the assignment.
            if attrs & ATTR_WRITABLE == 0 {
                return Ok(false);
            }
            self.heap.set_slot_value(object, slot, value)?;
            if let Some(site) = site {
                self.cache_own(site, &record, slot);
            }
            return Ok(true);
        }
        match self.inherited_property(object, atom)? {
            InheritedProperty::Writable => {}
            InheritedProperty::ReadOnly => return Ok(false),
            InheritedProperty::Accessor(accessor) => {
                if let (Some(site), Some(proto)) = (site, record.proto().as_object()) {
                    let proto = self.heap.object(proto)?;
                    if let Some((slot, _)) = self.heap.own_property(proto, atom) {
                        cache_accessor(site, crate::vm::SETTER_IC, &record, proto, slot);
                    }
                }
                return self.call_accessor_setter(target, accessor, value);
            }
            InheritedProperty::Proxy(proxy) => {
                return crate::proxy::set(self, proxy, Key::Atom(atom), value, target);
            }
            InheritedProperty::TypedArray(ancestor) => {
                return self.set_with_receiver(ancestor, Key::Atom(atom), value, target);
            }
        }
        // A non-extensible object refuses a new property.
        if record.non_extensible() {
            return Ok(false);
        }
        self.settle_prototype(object)?;
        let (old_shape, slot) = self.heap.add_property(object, atom, value)?;
        let new_shape = self.heap.object(object)?.shape;
        if let Some(site) = site {
            if Heap::cacheable_shape(old_shape)
                && Heap::cacheable_shape(new_shape)
                && self.adds_plainly(&record, atom)
            {
                site.set(Ic {
                    shape: old_shape,
                    slot,
                    holder: ADD_TRANSITION,
                    holder_shape: new_shape,
                });
            }
        }
        Ok(true)
    }

    fn set_array_length(&mut self, array: ObjRef, value: Value) -> VmResult<bool> {
        // OrdinarySet refuses to write a read-only own data property before it would call
        // [[DefineOwnProperty]], so the value is not converted at all.
        let record = *self.heap.object(array)?;
        if !self.array_length_writable(&record) {
            return Ok(false);
        }
        let length = self.array_length_value(value)?;
        let record = *self.heap.object(array)?;
        if !self.array_length_writable(&record) {
            // The conversion made the length read-only. ArraySetLength then still accepts the
            // length it already has.
            return Ok(length == self.array_length_of(&record));
        }
        self.store_array_length(array, length)
    }

    /// The target, bound `this` and bound arguments stored in a bound function's data array.
    pub fn bound_parts(&mut self, data: u32) -> VmResult<(Value, Value, Vec<Value>)> {
        let record = *self.heap.object(ObjRef(data))?;
        let length = Heap::element_len(&record);
        let target = self.heap.element(&record, 0)?.unwrap_or(Value::UNDEFINED);
        let bound_this = self.heap.element(&record, 1)?.unwrap_or(Value::UNDEFINED);
        let mut args = Vec::new();
        args.try_reserve_exact(length.saturating_sub(2) as usize)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for index in 2..length {
            args.push(
                self.heap
                    .element(&record, index)?
                    .unwrap_or(Value::UNDEFINED),
            );
        }
        Ok((target, bound_this, args))
    }

    /// The wrapper object of a String, Number or Boolean primitive, with `proto` as its
    /// prototype. A String wrapper's `length` is read-only, like its characters.
    pub fn wrap_primitive(&mut self, proto: ObjRef, value: Value) -> VmResult<ObjRef> {
        let object = self
            .heap
            .alloc_object(Value::object(proto), Kind::wrapper(value))?;
        if let Some(string) = value.as_string() {
            let length = self.heap.string_len(string)?;
            self.heap
                .add_property_with(object, names::LENGTH, Value::number(length as f64), 0)?;
        }
        Ok(object)
    }

    /// The character a String wrapper exposes at `index`, or `None` when `record` is not a String
    /// wrapper or `index` is past the end of its string.
    pub(crate) fn string_wrapper_unit(
        &mut self,
        record: &Object,
        index: u32,
    ) -> VmResult<Option<u16>> {
        let Some(value) = record.kind.wrapped_value() else {
            return Ok(None);
        };
        let Some(string) = value.as_string() else {
            return Ok(None);
        };
        Ok(self.heap.unit_at(string, index as usize)?)
    }

    /// The length of the string a String wrapper exposes, or `None` when `record` is not one.
    fn string_wrapper_length(&self, record: &Object) -> VmResult<Option<usize>> {
        let Some(value) = record.kind.wrapped_value() else {
            return Ok(None);
        };
        let Some(string) = value.as_string() else {
            return Ok(None);
        };
        Ok(Some(self.heap.string_len(string)?))
    }

    /// Whether an array's length may change. A stored `length` entry records that it may not.
    pub(crate) fn array_length_writable(&self, record: &Object) -> bool {
        match self.heap.own_property(record, names::LENGTH) {
            Some((_, attrs)) => attrs & ATTR_WRITABLE != 0,
            None => true,
        }
    }

    /// The index that an atom names, when it is an array index.
    fn array_index_of(&self, atom: Atom) -> Option<u32> {
        parse_array_index(self.heap.atoms.name(atom)?)
    }

    /// Assigns an array's length through [[DefineOwnProperty]]. Shrinking removes configurable
    /// index properties from the end and stops at a non-configurable one, so the length stays
    /// above it and the define reports failure.
    fn array_length_value(&mut self, value: Value) -> VmResult<u32> {
        // ArraySetLength converts the value twice, ToUint32 and then ToNumber, so `valueOf` runs
        // twice, and the two results must agree.
        let first = self.coerce_number(value)?;
        let second = self.coerce_number(value)?;
        let length = if first.is_finite() {
            first.trunc().rem_euclid(4_294_967_296.0)
        } else {
            0.0
        };
        if length != second {
            return Err(self.throw_error(ErrorKind::Range, "Invalid array length"));
        }
        Ok(length as u32)
    }

    /// Sets an array's length to a value already validated by `array_length_value`.
    fn resize_array(&mut self, target: ObjRef, length: u32) -> VmResult<bool> {
        self.store_array_length(target, length)
    }

    /// An array's length: its dense elements, or the length kept in its own `length` slot when
    /// that is larger, which happens for a length the dense store cannot hold.
    pub(crate) fn array_length_of(&self, record: &Object) -> u32 {
        let dense = Heap::element_len(record);
        let kept = self
            .heap
            .own_slot(record, names::LENGTH)
            .and_then(|slot| self.heap.slot_value(record, slot).ok())
            .and_then(|value| value.as_number())
            .map_or(0, |number| number as u32);
        dense.max(kept)
    }

    /// Stores an array's length. Growing extends the dense store when it can and otherwise keeps
    /// the length in the `length` slot. Shrinking removes the elements past the new length, and a
    /// non-configurable element stops it, so the result is false when the length did not reach
    /// the request.
    pub(crate) fn store_array_length(&mut self, array: ObjRef, length: u32) -> VmResult<bool> {
        let record = *self.heap.object(array)?;
        let current = self.array_length_of(&record);
        let mut reached = true;
        let mut target = length;
        if length > current {
            self.heap.set_element(array, length - 1, Value::HOLE)?;
        } else if length < current {
            let named = self.heap.own_named(&record)?;
            let mut blocked: Option<u32> = None;
            for &(atom, attrs) in &named {
                if let Some(index) = self.array_index_of(atom) {
                    if index >= length && attrs & ATTR_CONFIGURABLE == 0 {
                        blocked = Some(blocked.map_or(index, |highest| highest.max(index)));
                    }
                }
            }
            let keep = blocked.map_or(length, |index| index + 1).min(current);
            self.heap.truncate_elements(array, keep)?;
            for &(atom, attrs) in &named {
                if let Some(index) = self.array_index_of(atom) {
                    if index >= keep && attrs & ATTR_CONFIGURABLE != 0 {
                        self.heap.remove_property(array, atom)?;
                    }
                }
            }
            target = keep;
            reached = blocked.is_none();
        }
        if target > Heap::element_len(self.heap.object(array)?) {
            let value = Value::number(f64::from(target));
            match self.heap.own_slot(self.heap.object(array)?, names::LENGTH) {
                Some(slot) => self.heap.set_slot_value(array, slot, value)?,
                None => {
                    self.heap
                        .add_property_with(array, names::LENGTH, value, ATTR_WRITABLE)?;
                }
            }
        } else if let Some(slot) = self.heap.own_slot(self.heap.object(array)?, names::LENGTH) {
            self.heap
                .set_slot_value(array, slot, Value::number(f64::from(target)))?;
        }
        Ok(reached)
    }

    /// Records that `index` was stored in an array, extending the length when it is past the end.
    fn note_array_index(&mut self, array: ObjRef, index: u32) -> VmResult<()> {
        let record = *self.heap.object(array)?;
        if index < self.array_length_of(&record) {
            return Ok(());
        }
        self.store_array_length(array, index + 1)?;
        Ok(())
    }

    /// Moves the indices among the named properties of an array to its elements once these take
    /// less memory, as when an array is filled from its end. A named property takes more than the
    /// eight elements that each of them pays for here.
    fn pack_indices(&mut self, array: ObjRef) -> VmResult<()> {
        const LEAST: usize = 256;
        let record = *self.heap.object(array)?;
        let count = self.heap.dictionary_len(&record);
        // Only at a power of two, so that an array which has to stay as it is costs little.
        if count < LEAST || !count.is_power_of_two() {
            return Ok(());
        }
        let length = self.array_length_of(&record);
        if length as usize > 8 * count {
            return Ok(());
        }
        self.charge_native_work(count as u64)?;
        let mut named = self.heap.own_named(&record)?;
        named.retain(|&(atom, _)| self.array_index_of(atom).is_some());
        if named
            .iter()
            .any(|&(_, attrs)| attrs != crate::heap::ATTR_DEFAULT)
        {
            return Ok(());
        }
        // Without the memory for it, the array stays as it is.
        if self.heap.reserve_element_capacity(array, length).is_err() {
            return Ok(());
        }
        self.heap.append_holes(array, length)?;
        // From the last one, whose place in the dictionary is free at once.
        for &(atom, _) in named.iter().rev() {
            let record = self.heap.object(array)?;
            let (Some(index), Some(slot)) =
                (self.array_index_of(atom), self.heap.own_slot(record, atom))
            else {
                continue;
            };
            let value = self.heap.slot_value(record, slot)?;
            self.heap.set_element(array, index, value)?;
            self.heap.remove_property(array, atom)?;
        }
        Ok(())
    }

    /// [[OwnPropertyKeys]]: element indices ascending, then the string keys in insertion order,
    /// then the symbol keys. An array's `length` is its first string key. A proxy's keys come
    /// from its trap, without any [[GetOwnProperty]] calls.
    pub fn own_keys(&mut self, target: ObjRef) -> VmResult<Vec<Key>> {
        if self.is_proxy(target) {
            return crate::proxy::own_keys(self, target);
        }
        self.settle_prototype(target)?;
        let record = *self.heap.object(target)?;
        let named = self.heap.own_named(&record)?;
        let count = named.len() + Heap::element_len(&record) as usize;
        if count > 64 {
            self.charge_native_work(count as u64 * 8)?;
        }
        // Mostly there are names only, which are in their order already.
        if matches!(record.kind, Kind::Ordinary)
            && Heap::element_len(&record) == 0
            && !named.iter().any(|&(atom, _)| {
                self.heap.atoms.is_symbol(atom) || self.array_index_of(atom).is_some()
            })
        {
            let mut keys = Vec::new();
            keys.try_reserve_exact(named.len())
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            keys.extend(named.iter().map(|&(atom, _)| Key::Atom(atom)));
            return Ok(keys);
        }
        // Indices come first in ascending order, whether they are elements or named properties
        // past the element store.
        let mut indices: Vec<u32> = Vec::new();
        if let Some(typed) = crate::typed_array::own_index_keys(self, target)? {
            for key in typed {
                if let Key::Index(index) = key {
                    indices.push(index);
                }
            }
        }
        indices
            .try_reserve_exact(Heap::element_len(&record) as usize)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for index in 0..Heap::element_len(&record) {
            if self.heap.element(&record, index)?.is_some() {
                indices.push(index);
            }
        }
        // A String wrapper lists its characters as read-only indices.
        let mut sorted = true;
        if let Some(length) = self.string_wrapper_length(&record)? {
            self.charge_text(length)?;
            indices
                .try_reserve(length)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            indices.extend((0..length).map(|index| index as u32));
            sorted = false;
        }
        let is_array = matches!(record.kind, Kind::Array);
        let mut strings: Vec<Key> = Vec::new();
        for &(atom, _) in &named {
            if self.heap.atoms.is_symbol(atom) || is_array && atom == names::LENGTH {
                continue;
            }
            match self.array_index_of(atom) {
                Some(index) => {
                    indices.push(index);
                    sorted = false;
                }
                None => strings.push(Key::Atom(atom)),
            }
        }
        if !sorted {
            indices.sort_unstable();
            indices.dedup();
        }
        let mut keys = Vec::new();
        keys.try_reserve_exact(indices.len() + strings.len() + named.len() + 1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        keys.extend(indices.into_iter().map(Key::Index));
        if is_array {
            keys.push(Key::Atom(names::LENGTH));
        }
        keys.extend(strings);
        keys.extend(
            named
                .iter()
                .filter(|&&(atom, _)| self.heap.atoms.is_public_symbol(atom))
                .map(|&(atom, _)| Key::Atom(atom)),
        );
        Ok(keys)
    }

    /// The getter and setter stored in an accessor pair. `None` stands for undefined.
    pub(crate) fn accessor_functions(
        &self,
        accessor: Value,
    ) -> VmResult<(Option<Value>, Option<Value>)> {
        let Some(pair) = accessor.as_object() else {
            return Ok((None, None));
        };
        let function = |index: u32| (index != NO_OBJECT).then(|| Value::object(ObjRef(index)));
        match self.heap.object(pair)?.kind {
            Kind::Accessor { get, set } => Ok((function(get), function(set))),
            _ => Ok((None, None)),
        }
    }

    fn accessor_pair(&mut self, get: Option<Value>, set: Option<Value>) -> VmResult<ObjRef> {
        let index = |function: Option<Value>| {
            function
                .and_then(|value| value.as_object())
                .map_or(NO_OBJECT, |object| object.0)
        };
        let kind = Kind::Accessor {
            get: index(get),
            set: index(set),
        };
        Ok(self.heap.alloc_object(Value::NULL, kind)?)
    }

    fn call_accessor_getter(&mut self, receiver: Value, accessor: Value) -> VmResult<Value> {
        match self.accessor_functions(accessor)?.0 {
            Some(getter) => self.call_value(getter, receiver, &[]),
            None => Ok(Value::UNDEFINED),
        }
    }

    /// Calls an accessor's setter. An accessor without one refuses the store, so the result is
    /// `false`.
    fn call_accessor_setter(
        &mut self,
        receiver: Value,
        accessor: Value,
        value: Value,
    ) -> VmResult<bool> {
        match self.accessor_functions(accessor)?.1 {
            Some(setter) => {
                self.call_value(setter, receiver, &[value])?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Finds `atom` on the prototypes of `object` for an assignment to an absent own property.
    fn inherited_property(&mut self, object: ObjRef, atom: Atom) -> VmResult<InheritedProperty> {
        let mut current = self.heap.object(object)?.proto().as_object();
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(handle) = current else {
                break;
            };
            let record = *self.heap.object(handle)?;
            if matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_)) {
                return Ok(InheritedProperty::Proxy(handle));
            }
            if matches!(record.kind, Kind::TypedArray { .. })
                && crate::typed_array::numeric_key(self, Key::Atom(atom)).is_some()
            {
                return Ok(InheritedProperty::TypedArray(handle));
            }
            if let Some((slot, attrs)) = self.heap.own_property(&record, atom) {
                if attrs & ATTR_ACCESSOR != 0 {
                    return Ok(InheritedProperty::Accessor(
                        self.heap.slot_value(&record, slot)?,
                    ));
                }
                return Ok(if attrs & ATTR_WRITABLE == 0 {
                    InheritedProperty::ReadOnly
                } else {
                    InheritedProperty::Writable
                });
            }
            current = record.proto().as_object();
        }
        Ok(InheritedProperty::Writable)
    }

    /// The first proxy or integer-indexed exotic ancestor of an indexed store.
    /// An ordinary ancestor with the index as an own element stops traversal.
    fn indexed_exotic_on_chain(
        &mut self,
        object: ObjRef,
        index: u32,
    ) -> VmResult<Option<InheritedProperty>> {
        let mut current = self.heap.object(object)?.proto().as_object();
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(handle) = current else {
                break;
            };
            let record = *self.heap.object(handle)?;
            if matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_)) {
                return Ok(Some(InheritedProperty::Proxy(handle)));
            }
            if matches!(record.kind, Kind::TypedArray { .. }) {
                return Ok(Some(InheritedProperty::TypedArray(handle)));
            }
            if self.heap.element(&record, index)?.is_some() {
                return Ok(None);
            }
            current = record.proto().as_object();
        }
        Ok(None)
    }

    /// [[Get]] of `key` along the prototype chain from `object`, with `receiver` as the `this` of
    /// any getter. A proxy on the chain answers through its own trap. Used when a proxy has no get
    /// trap, so its target is read with the proxy's receiver.
    pub(crate) fn get_with_receiver(
        &mut self,
        object: ObjRef,
        key: Key,
        receiver: Value,
    ) -> VmResult<Value> {
        let mut current = object;
        for _ in 0..MAX_PROTO_DEPTH {
            if self.is_proxy(current) {
                return crate::proxy::get(self, current, key, receiver);
            }
            if let Some(value) = crate::typed_array::get_key(self, current, key)? {
                return Ok(value);
            }
            if let Some(desc) = crate::builtins::own_descriptor(self, current, key)? {
                if desc.is_accessor() {
                    let getter = desc.get.unwrap_or(Value::UNDEFINED);
                    if getter.is_undefined() {
                        return Ok(Value::UNDEFINED);
                    }
                    return self.call_value(getter, receiver, &[]);
                }
                return Ok(desc.value.unwrap_or(Value::UNDEFINED));
            }
            match self.prototype_of_object(current)?.as_object() {
                Some(parent) => current = parent,
                None => return Ok(Value::UNDEFINED),
            }
        }
        Err(self.throw_error(ErrorKind::Range, "Maximum prototype chain depth exceeded"))
    }

    /// SameValue: `NaN` equals `NaN`, and `+0` differs from `-0`.
    pub fn same_value(&mut self, left: Value, right: Value) -> VmResult<bool> {
        if let (Some(x), Some(y)) = (left.as_number(), right.as_number()) {
            return Ok(if x.is_nan() {
                y.is_nan()
            } else {
                x == y && x.is_sign_negative() == y.is_sign_negative()
            });
        }
        self.strict_equals(left, right)
    }

    /// ValidateAndApplyPropertyDescriptor for a named key on an ordinary object. Returns false
    /// when a non-configurable property refuses the change.
    /// Defines a property of an object literal, or a field of a class, as an ordinary data
    /// property. The site keeps the shapes before and after a new one. A field can be defined on
    /// any object, since a base class can return one, such as a proxy.
    pub(crate) fn define_literal(
        &mut self,
        target: Value,
        atom: Atom,
        value: Value,
        site: &Cell<Ic>,
    ) -> VmResult<()> {
        let object = target
            .as_object()
            .ok_or(Exn(&Failure::Internal("literal target")))?;
        let record = *self.heap.object(object)?;
        let entry = site.get();
        let plain = record.kind == Kind::Ordinary;
        if entry.shape == record.shape
            && entry.holder == ADD_TRANSITION
            && plain
            && !record.non_extensible()
            && self
                .heap
                .try_cached_add(object, entry.holder_shape, entry.slot, value)
        {
            return Ok(());
        }
        let desc = PropertyDescriptor {
            value: Some(value),
            writable: Some(true),
            enumerable: Some(true),
            configurable: Some(true),
            ..PropertyDescriptor::default()
        };
        let defined = if plain {
            self.define_named(object, atom, desc)?
        } else {
            self.define_property(object, Key::Atom(atom), desc)?
        };
        if !defined {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot define a property on an object that refuses it",
            ));
        }
        if !plain {
            return Ok(());
        }
        let now = self.heap.object(object)?;
        if Heap::cacheable_shape(record.shape)
            && Heap::cacheable_shape(now.shape)
            && now.shape != record.shape
        {
            if let Some(slot) = self.heap.own_slot(now, atom) {
                site.set(Ic {
                    shape: record.shape,
                    slot,
                    holder: ADD_TRANSITION,
                    holder_shape: now.shape,
                });
            }
        }
        Ok(())
    }

    pub fn define_named(
        &mut self,
        target: ObjRef,
        key: Atom,
        desc: PropertyDescriptor,
    ) -> VmResult<bool> {
        // A function's `prototype` exists before it is first read, so the definition is checked
        // against it rather than against nothing.
        self.settle_prototype(target)?;
        let record = *self.heap.object(target)?;
        let Some((slot, attrs)) = self.heap.own_property(&record, key) else {
            if record.non_extensible() {
                return Ok(false);
            }
            let mut flags = 0;
            if desc.enumerable == Some(true) {
                flags |= ATTR_ENUMERABLE;
            }
            if desc.configurable == Some(true) {
                flags |= ATTR_CONFIGURABLE;
            }
            let value = if desc.is_accessor() {
                flags |= ATTR_ACCESSOR;
                Value::object(self.accessor_pair(desc.get, desc.set)?)
            } else {
                if desc.writable == Some(true) {
                    flags |= ATTR_WRITABLE;
                }
                desc.value.unwrap_or(Value::UNDEFINED)
            };
            self.heap.add_property_with(target, key, value, flags)?;
            return Ok(true);
        };
        let current = self.own_value(target, &record, slot, key)?;
        let current_accessor = attrs & ATTR_ACCESSOR != 0;
        let enumerable = attrs & ATTR_ENUMERABLE != 0;
        let configurable = attrs & ATTR_CONFIGURABLE != 0;
        if !configurable {
            let kind_change =
                (desc.is_accessor() && !current_accessor) || (desc.is_data() && current_accessor);
            if desc.configurable == Some(true)
                || kind_change
                || desc.enumerable.is_some_and(|flag| flag != enumerable)
            {
                return Ok(false);
            }
            if current_accessor {
                let (get, set) = self.accessor_functions(current)?;
                let undefined = Value::UNDEFINED;
                if let Some(wanted) = desc.get {
                    if !self.same_value(wanted, get.unwrap_or(undefined))? {
                        return Ok(false);
                    }
                }
                if let Some(wanted) = desc.set {
                    if !self.same_value(wanted, set.unwrap_or(undefined))? {
                        return Ok(false);
                    }
                }
            } else if attrs & ATTR_WRITABLE == 0 {
                if desc.writable == Some(true) {
                    return Ok(false);
                }
                if let Some(wanted) = desc.value {
                    if !self.same_value(wanted, current)? {
                        return Ok(false);
                    }
                }
            }
        }
        let enumerable = desc.enumerable.unwrap_or(enumerable);
        let configurable = desc.configurable.unwrap_or(configurable);
        let mut flags = 0;
        if enumerable {
            flags |= ATTR_ENUMERABLE;
        }
        if configurable {
            flags |= ATTR_CONFIGURABLE;
        }
        let value = if desc.is_accessor() || (current_accessor && !desc.is_data()) {
            flags |= ATTR_ACCESSOR;
            let (get, set) = self.accessor_functions(current)?;
            Value::object(self.accessor_pair(desc.get.or(get), desc.set.or(set))?)
        } else {
            let writable = desc
                .writable
                .unwrap_or(!current_accessor && attrs & ATTR_WRITABLE != 0);
            if writable {
                flags |= ATTR_WRITABLE;
            }
            match desc.value {
                Some(value) => value,
                None if current_accessor => Value::UNDEFINED,
                None => current,
            }
        };
        if flags != attrs {
            self.heap.set_attributes(target, key, flags)?;
        }
        self.heap.set_slot_value(target, slot, value)?;
        Ok(true)
    }

    /// [[DefineOwnProperty]] for any property key. A plain writable, enumerable, configurable
    /// data index stays in the element store; any other index becomes a named property.
    pub fn define_property(
        &mut self,
        target: ObjRef,
        key: Key,
        desc: PropertyDescriptor,
    ) -> VmResult<bool> {
        if let Some(defined) = crate::typed_array::define_key(self, target, key, desc)? {
            return Ok(defined);
        }
        if self.is_proxy(target) {
            return crate::proxy::define_property(self, target, key, desc);
        }
        match key {
            Key::Index(index) => {
                let record = *self.heap.object(target)?;
                // A read-only array length refuses a new index at or beyond it.
                if matches!(record.kind, Kind::Array)
                    && index >= self.array_length_of(&record)
                    && !self.array_length_writable(&record)
                {
                    return Ok(false);
                }
                let element = self.heap.element(&record, index)?;
                let named = match self.index_atom(index, false)? {
                    Some(atom) => self.heap.own_property(&record, atom).is_some(),
                    None => false,
                };
                // A String wrapper's character is a fixed, read-only property, so a definition
                // is only checked against it.
                if element.is_none() && !named {
                    if let Some(unit) = self.string_wrapper_unit(&record, index)? {
                        let value = self.unit_string(unit)?;
                        let current = PropertyDescriptor {
                            value: Some(value),
                            writable: Some(false),
                            enumerable: Some(true),
                            configurable: Some(false),
                            ..PropertyDescriptor::default()
                        };
                        return self.is_compatible_descriptor(false, &desc, Some(&current));
                    }
                }
                if record.non_extensible() && element.is_none() && !named {
                    return Ok(false);
                }
                // Changing an index's enumerability or configurability does not sever its
                // parameter mapping. Only an accessor descriptor or writable: false does.
                let mapping = self.heap.mapped_argument(&record, index)?;
                let mut defined_desc = desc;
                if let Some((env, slot)) = mapping {
                    if desc.writable == Some(false) && desc.value.is_none() {
                        // Capture the live parameter value before breaking the mapping.
                        defined_desc.value = Some(self.heap.env_get(env, slot)?);
                    }
                    if element.is_some()
                        && !named
                        && !desc.is_accessor()
                        && desc.writable != Some(false)
                        && desc.enumerable.is_none()
                        && desc.configurable.is_none()
                    {
                        if let Some(value) = desc.value {
                            self.heap.set_element(target, index, value)?;
                        }
                        return Ok(true);
                    }
                }
                let plain = !desc.is_accessor()
                    && desc.writable == Some(true)
                    && desc.enumerable == Some(true)
                    && desc.configurable == Some(true);
                if plain && !named {
                    let value = desc.value.or(element).unwrap_or(Value::UNDEFINED);
                    if self.heap.set_element(target, index, value)? {
                        return Ok(true);
                    }
                }
                let atom = self
                    .index_atom(index, true)?
                    .ok_or(Exn(&Failure::Internal("index atom")))?;
                if let Some(value) = element {
                    // The element moves to a named property with the default attributes an
                    // element has, and the descriptor then applies to it. Moving it first keeps
                    // the object's extensibility out of a change to a property it already has.
                    // Allocate the named property first; a failed allocation must not
                    // destroy the dense slot. Raw store avoids writing HOLE to a parameter.
                    self.heap
                        .add_property_with(target, atom, value, ATTR_DEFAULT)?;
                    self.heap.store_element(target, index, Value::HOLE)?;
                }
                let defined = self.define_named(target, atom, defined_desc)?;
                if defined {
                    if let Some((env, slot)) = mapping {
                        if let Some(value) = desc.value {
                            self.heap.env_set(env, slot, value)?;
                        }
                        if desc.is_accessor() || desc.writable == Some(false) {
                            self.heap.unmap_argument(target, index)?;
                        }
                    }
                }
                if defined && matches!(record.kind, Kind::Array) {
                    // A named index beyond the element store still extends the array's length.
                    self.note_array_index(target, index)?;
                }
                Ok(defined)
            }
            Key::Atom(atom) => {
                let record = *self.heap.object(target)?;
                if atom == names::LENGTH && matches!(record.kind, Kind::Array) {
                    // ArraySetLength validates the value before the descriptor's own flags.
                    let new_length = match desc.value {
                        Some(value) => Some(self.array_length_value(value)?),
                        None => None,
                    };
                    // An array's length is neither enumerable nor configurable.
                    if desc.configurable == Some(true)
                        || desc.enumerable == Some(true)
                        || desc.is_accessor()
                    {
                        return Ok(false);
                    }
                    // The conversion above may have changed the length's attributes, so the
                    // record is read again.
                    let record = *self.heap.object(target)?;
                    let writable = self.array_length_writable(&record);
                    let current = self.array_length_of(&record);
                    if !writable
                        && (desc.writable == Some(true)
                            || new_length.is_some_and(|length| length != current))
                    {
                        return Ok(false);
                    }
                    let resized = match new_length {
                        Some(length) => self.resize_array(target, length)?,
                        None => true,
                    };
                    if desc.writable == Some(false) && writable {
                        // Stored only when the length is read-only, so the common case has none.
                        match self.heap.own_property(&record, atom) {
                            Some(_) => self.heap.set_attributes(target, atom, 0)?,
                            None => {
                                self.heap
                                    .add_property_with(target, atom, Value::UNDEFINED, 0)?;
                            }
                        }
                    }
                    return Ok(resized);
                }
                self.define_named(target, atom, desc)
            }
            Key::Absent => Err(Exn(&Failure::Internal("interned key reported absent"))),
        }
    }

    /// [[Delete]] for a named key. A non-configurable property is kept and reports false.
    pub fn delete_named(&mut self, target: ObjRef, key: Atom) -> VmResult<bool> {
        let record = *self.heap.object(target)?;
        if matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_)) {
            return crate::proxy::delete(self, target, Key::Atom(key));
        }
        self.settle_prototype(target)?;
        let record = *self.heap.object(target)?;
        match self.heap.own_property(&record, key) {
            // A property without a slot is an array's `length` or a function's `prototype`, which
            // are both non-configurable, so the delete is refused.
            None => Ok(self.special_own(target, key)?.is_none()),
            Some((_, attrs)) if attrs & ATTR_CONFIGURABLE == 0 => Ok(false),
            Some(_) => Ok(self.heap.remove_property(target, key)?),
        }
    }

    /// The `delete` operator on a property reference. Primitives have no own properties here.
    pub fn delete_property(&mut self, target: Value, key: Value) -> VmResult<bool> {
        let Some(object) = target.as_object() else {
            // ToObject(primitive).[[Delete]]: only a String wrapper has own properties, its
            // non-configurable characters and length. The key is still converted once.
            let key = self.property_key(key, false)?;
            let Some(string) = target.as_string() else {
                return Ok(true);
            };
            return Ok(match key {
                Key::Index(index) => self.heap.flat(string)?.unit(index as usize).is_none(),
                Key::Atom(atom) => atom != names::LENGTH,
                Key::Absent => true,
            });
        };
        let key = if crate::typed_array::view(self, object)?.is_some() {
            // Convert the key once: the ordinary path below reuses it when the key is not a
            // canonical numeric string.
            let key = self.property_key(key, true)?;
            if let Some(deleted) = crate::typed_array::delete_key(self, object, key)? {
                return Ok(deleted);
            }
            key
        } else {
            let intern = self.is_proxy(object);
            self.property_key(key, intern)?
        };
        if self.is_proxy(object) {
            return crate::proxy::delete(self, object, key);
        }
        match key {
            Key::Index(index) => {
                let record = *self.heap.object(object)?;
                if self.string_wrapper_unit(&record, index)?.is_some() {
                    // A String wrapper's characters are non-configurable.
                    return Ok(false);
                }
                if self.heap.element(&record, index)?.is_some() {
                    // Deleting an element leaves a hole, so the length does not change.
                    self.heap.unmap_argument(object, index)?;
                    self.heap.set_element(object, index, Value::HOLE)?;
                    return Ok(true);
                }
                match self.index_atom(index, false)? {
                    Some(atom) => {
                        let deleted = self.delete_named(object, atom)?;
                        if deleted {
                            self.heap.unmap_argument(object, index)?;
                        }
                        Ok(deleted)
                    }
                    None => Ok(true),
                }
            }
            Key::Atom(atom) => {
                let record = *self.heap.object(object)?;
                if atom == names::LENGTH && matches!(record.kind, Kind::Array) {
                    return Ok(false);
                }
                self.delete_named(object, atom)
            }
            Key::Absent => Ok(true),
        }
    }

    /// Builds the state of a `for`-`in` loop over `object`: the object at index 0, then its
    /// enumerable string keys in reverse order, so that removing the last element yields the
    /// next key. A key that an own property shadows is skipped on the prototypes, whether or not
    /// the shadowing property is enumerable.
    /// GetIterator: calls the iterable's `Symbol.iterator` method.
    /// The private member of `target` keyed by the private name `key`. Its absence is an error.
    pub(crate) fn get_private(&mut self, target: Value, key: Value) -> VmResult<Value> {
        let (object, atom) = self.private_target(target, key, "read")?;
        let record = *self.heap.object(object)?;
        let Some((slot, attrs)) = self.heap.own_property(&record, atom) else {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot read a private member from an object whose class did not declare it",
            ));
        };
        let value = self.heap.slot_value(&record, slot)?;
        if attrs & ATTR_ACCESSOR != 0 {
            if self.accessor_functions(value)?.0.is_none() {
                return Err(self.throw_error(
                    ErrorKind::Type,
                    "Cannot read a private accessor that has no getter",
                ));
            }
            return self.call_accessor_getter(target, value);
        }
        Ok(value)
    }

    /// Writes the private member of `target` keyed by `key`, which must already exist.
    pub(crate) fn set_private(&mut self, target: Value, key: Value, value: Value) -> VmResult<()> {
        let (object, atom) = self.private_target(target, key, "write")?;
        let record = *self.heap.object(object)?;
        let Some((slot, attrs)) = self.heap.own_property(&record, atom) else {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot write a private member to an object whose class did not declare it",
            ));
        };
        if attrs & ATTR_ACCESSOR != 0 {
            let accessor = self.heap.slot_value(&record, slot)?;
            if self.accessor_functions(accessor)?.1.is_none() {
                return Err(self.throw_error(
                    ErrorKind::Type,
                    "Cannot write a private accessor that has no setter",
                ));
            }
            self.call_accessor_setter(target, accessor, value)?;
            return Ok(());
        }
        if attrs & ATTR_WRITABLE == 0 {
            return Err(self.throw_error(ErrorKind::Type, "Cannot assign to a private method"));
        }
        Ok(self.heap.set_slot_value(object, slot, value)?)
    }

    /// Defines the private member of `target` keyed by `key`, which an object takes only once.
    pub(crate) fn define_private(
        &mut self,
        target: Value,
        key: Value,
        value: Value,
    ) -> VmResult<()> {
        let (object, atom) = self.private_target(target, key, "define")?;
        self.settle_prototype(object)?;
        let record = *self.heap.object(object)?;
        if self.heap.own_slot(&record, atom).is_some() {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot initialize a private member twice on the same object",
            ));
        }
        self.check_private_extensible(&record)?;
        self.heap
            .add_property_with(object, atom, value, ATTR_WRITABLE)?;
        Ok(())
    }

    /// Defines the private method of `target` keyed by `key`. The method is read-only.
    pub(crate) fn define_private_method(
        &mut self,
        target: Value,
        key: Value,
        method: Value,
    ) -> VmResult<()> {
        let (object, atom) = self.private_target(target, key, "define")?;
        self.settle_prototype(object)?;
        let record = *self.heap.object(object)?;
        if self.heap.own_property(&record, atom).is_some() {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot initialize a private member twice on the same object",
            ));
        }
        self.check_private_extensible(&record)?;
        self.heap.add_property_with(object, atom, method, 0)?;
        Ok(())
    }

    /// Adds the getter, or the setter when `setter` is set, of the private accessor of `target`
    /// keyed by `key`. An existing accessor keeps its other half.
    pub(crate) fn define_private_accessor(
        &mut self,
        target: Value,
        key: Value,
        function: Value,
        setter: bool,
    ) -> VmResult<()> {
        let (object, atom) = self.private_target(target, key, "define")?;
        self.settle_prototype(object)?;
        let record = *self.heap.object(object)?;
        let existing = self.heap.own_property(&record, atom);
        let (get, set) = match existing {
            Some((slot, _)) => {
                let accessor = self.heap.slot_value(&record, slot)?;
                self.accessor_functions(accessor)?
            }
            None => {
                self.check_private_extensible(&record)?;
                (None, None)
            }
        };
        // A class installs each half once per object, so a half already present means the
        // object was initialized by this class before, as by a returned override.
        if (setter && set.is_some()) || (!setter && get.is_some()) {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot initialize a private member twice on the same object",
            ));
        }
        let pair = if setter {
            self.accessor_pair(get, Some(function))?
        } else {
            self.accessor_pair(Some(function), set)?
        };
        match existing {
            Some((slot, _)) => self
                .heap
                .set_slot_value(object, slot, Value::object(pair))?,
            None => {
                self.heap
                    .add_property_with(object, atom, Value::object(pair), ATTR_ACCESSOR)?;
            }
        }
        Ok(())
    }

    /// SetFunctionName (ECMA-262 10.2.9): defines the `name` of `function` from the property key
    /// `key`. A symbol names it `[description]`, or the empty string without a description;
    /// `prefix` 1 or 2 puts `get ` or `set ` before an accessor's name.
    pub(crate) fn set_function_name(
        &mut self,
        function: Value,
        key: Value,
        prefix: u8,
    ) -> VmResult<()> {
        let Some(object) = function.as_object() else {
            return Ok(());
        };
        let mut units: Vec<u16> = match prefix {
            1 => "get ".encode_utf16().collect(),
            2 => "set ".encode_utf16().collect(),
            _ => Vec::new(),
        };
        if let Some(symbol) = key.as_symbol() {
            if let Some(text) = self.heap.atoms.description(Atom(symbol)) {
                units.push(u16::from(b'['));
                text.push_units_to(&mut units);
                units.push(u16::from(b']'));
            }
        } else {
            let text = self.coerce_string_value(key)?;
            if let Some(text) = text.as_string() {
                self.heap.string(text)?.push_units_to(&mut units);
            }
        }
        let value = self.units_value(&units)?;
        let desc = PropertyDescriptor {
            value: Some(value),
            writable: Some(false),
            enumerable: Some(false),
            configurable: Some(true),
            ..PropertyDescriptor::default()
        };
        self.define_property(object, Key::Atom(names::NAME), desc)?;
        Ok(())
    }

    /// A non-extensible object takes no new private member (PrivateFieldAdd and
    /// PrivateMethodOrAccessorAdd, ECMA-262 7.3.31-32). The object's own flag is read, so a
    /// proxy's handler is not consulted.
    fn check_private_extensible(&mut self, record: &crate::heap::Object) -> VmResult<()> {
        if record.non_extensible() {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot add a private member to a non-extensible object",
            ));
        }
        Ok(())
    }

    /// Whether `target` has the private member keyed by `key`, for `#name in target`.
    pub(crate) fn private_in(&mut self, target: Value, key: Value) -> VmResult<bool> {
        let Some(object) = target.as_object() else {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Cannot use 'in' to test a private member of a non-object",
            ));
        };
        let atom = Self::private_key(key)?;
        let record = *self.heap.object(object)?;
        Ok(self.heap.own_slot(&record, atom).is_some())
    }

    fn private_key(key: Value) -> VmResult<Atom> {
        key.as_symbol()
            .map(Atom)
            .ok_or(Exn(&Failure::Internal("private key")))
    }

    /// The object and the private name of an access to `target`, which must be an object.
    fn private_target(
        &mut self,
        target: Value,
        key: Value,
        action: &str,
    ) -> VmResult<(ObjRef, Atom)> {
        let atom = Self::private_key(key)?;
        match target.as_object() {
            Some(object) => Ok((object, atom)),
            None => {
                let message = format!("Cannot {action} a private member of a non-object");
                Err(self.throw_error(ErrorKind::Type, &message))
            }
        }
    }

    /// Whether the object of a `with` statement provides `atom` to a lookup: the object has the
    /// property, and its `@@unscopables` does not hide it.
    pub(crate) fn with_binding_visible(&mut self, object: Value, atom: Atom) -> VmResult<bool> {
        let Some(record) = object.as_object() else {
            return Ok(false);
        };
        if !self.has_in_chain(record, Key::Atom(atom))? {
            return Ok(false);
        }
        let unscopables = self.get_by_key(object, Key::Atom(names::UNSCOPABLES))?;
        if unscopables.as_object().is_none() {
            return Ok(true);
        }
        let blocked = self.get_by_key(unscopables, Key::Atom(atom))?;
        Ok(!self.to_boolean(blocked)?)
    }

    pub fn get_iterator(&mut self, iterable: Value) -> VmResult<Value> {
        if self.is_iterated_as_array(iterable) {
            return crate::builtins::array_iterator(self, iterable, 0);
        }
        let method = if iterable.is_nullish() {
            Value::UNDEFINED
        } else {
            self.get_by_key(iterable, Key::Atom(names::ITERATOR))?
        };
        self.iterator_from_method(iterable, method)
    }

    /// Whether `iterable` is an array without named properties that inherits the original
    /// `Symbol.iterator` method of this realm.
    fn is_iterated_as_array(&self, iterable: Value) -> bool {
        let proto = self.realm.array_proto;
        let Some(Ok(array)) = iterable.as_object().map(|array| self.heap.object(array)) else {
            return false;
        };
        if !matches!(array.kind, Kind::Array)
            || array.shape != crate::heap::ROOT_SHAPE
            || array.proto() != Value::object(proto)
        {
            return false;
        }
        let Ok(proto) = self.heap.object(proto) else {
            return false;
        };
        let own = self.heap.own_property(proto, names::ITERATOR);
        let Some((slot, _)) = own.filter(|(_, attrs)| attrs & ATTR_ACCESSOR == 0) else {
            return false;
        };
        let method = self.heap.slot_value(proto, slot).ok();
        let method = method.and_then(Value::as_object);
        matches!(
            method.and_then(|method| self.heap.object(method).ok()).map(|method| method.kind),
            Some(Kind::Native(id, realm)) if realm == self.realm_id
                && crate::builtins::is_native(id, crate::builtins::Native::ArrayValues)
        )
    }

    /// Whether `iterator` is an original iterator over an array and nothing gives it a `return`
    /// method.
    fn has_no_return(&mut self, iterator: Value) -> bool {
        let chain = [
            self.realm.array_iterator_proto,
            self.realm.iterator_proto,
            self.realm.object_proto,
        ];
        let Some(Ok(record)) = iterator.as_object().map(|object| self.heap.object(object)) else {
            return false;
        };
        if Some(record.shape) != self.iterator_shape {
            return false;
        }
        let mut proto = record.proto();
        let mut shapes = [0; 3];
        for (object, shape) in chain.into_iter().zip(&mut shapes) {
            let Ok(record) = self.heap.object(object) else {
                return false;
            };
            if proto != Value::object(object) {
                return false;
            }
            (proto, *shape) = (record.proto(), record.shape);
        }
        if self.shapes_without_return == Some(shapes) {
            return true;
        }
        let absent = proto.is_nullish()
            && shapes.iter().all(|&shape| Heap::cacheable_shape(shape))
            && chain.iter().all(|&object| {
                self.heap
                    .object(object)
                    .is_ok_and(|record| self.heap.own_property(record, names::RETURN).is_none())
            });
        if absent {
            self.shapes_without_return = Some(shapes);
        }
        absent
    }

    /// Calls `method`, the `Symbol.iterator` of `iterable`, and checks that it returns an object.
    pub fn iterator_from_method(&mut self, iterable: Value, method: Value) -> VmResult<Value> {
        if !self.is_callable(method) {
            return Err(self.throw_error(ErrorKind::Type, "value is not iterable"));
        }
        let iterator = self.call_value(method, iterable, &[])?;
        if iterator.as_object().is_none() {
            return Err(self.throw_error(
                ErrorKind::Type,
                "Result of the Symbol.iterator method is not an object",
            ));
        }
        Ok(iterator)
    }

    /// The `next` method of an iterator, read once when the iterator is opened, as
    /// GetIteratorFromMethod records it (ECMA-262 7.4.2). It is checked when it is called.
    pub fn iterator_next_method(&mut self, iterator: Value) -> VmResult<Value> {
        let next_name = crate::heap::names::NEXT;
        self.get_named_uncached(iterator, next_name)
    }

    /// IteratorClose for a throw completion. A user-defined `return` getter/call may
    /// throw, allocate, trigger a moving collection, or reenter IteratorClose. In the
    /// first two cases the *original* thrown value still wins. Keep it and the
    /// iterator receiver as independently traced, reentrant roots until cleanup ends.
    pub fn close_iterator_on_error(&mut self, iterator: Value, error: Exn) -> Exn {
        let thrown = matches!(error, Exn::THROWN);
        let base = self.native_roots.len();
        let count = if thrown { 2 } else { 1 };
        if self.native_roots.try_reserve(count).is_err() {
            return Exn::OUT_OF_MEMORY;
        }
        self.native_roots.push(iterator);
        if thrown {
            self.native_roots.push(self.exception);
        }

        let cleanup = (|| {
            let name = crate::heap::names::RETURN;
            let receiver = self.native_roots[base];
            let method = self.get_named_uncached(receiver, name)?;
            if self.is_callable(method) {
                // Read the receiver again: property lookup can invoke JS and move it.
                let receiver = self.native_roots[base];
                self.call_value(method, receiver, &[])?;
            }
            Ok(())
        })();

        let original = if thrown {
            self.native_roots[base + 1]
        } else {
            Value::UNDEFINED
        };
        self.native_roots.truncate(base);
        match cleanup {
            Err(stop @ Exn(Failure::Interrupted(_) | Failure::OutOfMemory)) => stop,
            _ => {
                if thrown {
                    self.exception = original;
                }
                error
            }
        }
    }

    /// One step of an iterator: its next value, or `None` once it reports done. `next` is the
    /// iterator's `next` method, read once by [`Self::iterator_next_method`] when
    /// the iterator was opened (ECMA-262 7.4.2, 7.4.8).
    pub fn iterator_step(&mut self, iterator: Value, next: Value) -> VmResult<Option<Value>> {
        let mut call = [iterator, next];
        self.collect_before(&mut call);
        let [iterator, next] = call;
        // The caller may be native code in a loop, and an array can have 2^32 - 1 holes.
        self.charge_ticks(1)?;
        if let Some(step) = self.built_in_iterator_step(iterator, next) {
            return step;
        }
        if !self.is_callable(next) {
            return Err(self.throw_error(ErrorKind::Type, "iterator.next is not a function"));
        }
        let result = self.call_unheld(next, iterator, &[])?;
        self.iterator_result(result)
    }

    /// [`Self::iterator_step`] for a `next` method that is built in. Such iterators give their next
    /// value without an object around it, which nothing could see.
    pub(crate) fn built_in_iterator_step(
        &mut self,
        iterator: Value,
        next: Value,
    ) -> Option<VmResult<Option<Value>>> {
        match self.heap.object(next.as_object()?).ok()?.kind {
            Kind::Native(id, realm) if realm == self.realm_id => {
                crate::builtins::step_built_in(self, id, iterator)
            }
            _ => None,
        }
    }

    /// The `return` method of an iterator, if it has one.
    pub fn iterator_return_method(&mut self, iterator: Value) -> VmResult<Option<Value>> {
        let return_name = crate::heap::names::RETURN;
        let method = self.get_named_uncached(iterator, return_name)?;
        if method.is_nullish() {
            return Ok(None);
        }
        if !self.is_callable(method) {
            return Err(self.throw_error(ErrorKind::Type, "iterator.return is not a function"));
        }
        Ok(Some(method))
    }

    /// IteratorClose for a normal completion: calls the iterator's `return` method when it has one,
    /// and requires the result to be an object.
    pub fn iterator_close(&mut self, iterator: Value) -> VmResult<()> {
        if self.has_no_return(iterator) {
            return Ok(());
        }
        let Some(method) = self.iterator_return_method(iterator)? else {
            return Ok(());
        };
        let result = self.call_value(method, iterator, &[])?;
        if result.as_object().is_none() {
            return Err(self.throw_error(ErrorKind::Type, "Iterator result is not an object"));
        }
        Ok(())
    }

    /// IteratorClose for a throw completion: any error from `return` is dropped, so the exception
    /// that began the close is the one that propagates.
    pub fn iterator_close_quietly(&mut self, iterator: Value) -> VmResult<()> {
        match self.iterator_close(iterator) {
            Err(Exn::THROWN) => Ok(()),
            other => other,
        }
    }

    /// The value of an iterator result, or `None` once the result is done.
    pub fn iterator_result(&mut self, result: Value) -> VmResult<Option<Value>> {
        if result.as_object().is_none() {
            return Err(self.throw_error(ErrorKind::Type, "Iterator result is not an object"));
        }
        let done = self.get_named_uncached(result, names::DONE)?;
        if self.to_boolean(done)? {
            return Ok(None);
        }
        Ok(Some(self.get_named_uncached(result, names::VALUE)?))
    }

    pub fn for_in_start(&mut self, object: Value) -> VmResult<Value> {
        // A primitive other than null or undefined enumerates its wrapper object's keys, such as
        // a string's indices (ECMA-262 14.7.5.6 ForIn/OfHeadEvaluation step 6.b).
        let object = if object.is_nullish() || object.as_object().is_some() {
            object
        } else {
            crate::builtins::to_object_value(self, object)?
        };
        let proto = Value::object(self.realm.array_proto);
        let state = self.heap.alloc_object(proto, Kind::Array)?;
        self.heap
            .save_elements(state, &[object, Value::UNDEFINED], &[], 0)?;
        if let Some(start) = object.as_object() {
            if self.plain_for_in(start, state)? {
                return Ok(Value::object(state));
            }
        }
        let mut keys: Vec<Value> = Vec::new();
        let mut seen: IdMap<Atom, ()> = IdMap::default();
        let mut current = object.as_object();
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(handle) = current else {
                break;
            };
            for key in self.own_keys(handle)? {
                self.tick()?;
                let atom = match key {
                    Key::Atom(atom) if self.heap.atoms.is_symbol(atom) => continue,
                    Key::Atom(atom) => atom,
                    Key::Index(index) => self
                        .index_atom(index, true)?
                        .ok_or(Exn(&Failure::Internal("index atom")))?,
                    Key::Absent => continue,
                };
                if seen.contains_key(&atom) {
                    continue;
                }
                seen.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
                seen.insert(atom, ());
                let enumerable = crate::builtins::own_descriptor(self, handle, key)?
                    .is_some_and(|desc| desc.enumerable == Some(true));
                if !enumerable {
                    continue;
                }
                let value = self.name_value(atom)?;
                keys.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
                keys.push(value);
            }
            // A proxy says what its prototype is.
            current = self.prototype_of_object(handle)?.as_object();
        }
        for (offset, key) in keys.into_iter().rev().enumerate() {
            let index = u32::try_from(offset + 2).map_err(|_| Exn::OUT_OF_MEMORY)?;
            if !self.heap.set_element(state, index, key)? {
                return Err(Exn::OUT_OF_MEMORY);
            }
        }
        Ok(Value::object(state))
    }

    /// Lists the keys for `for-in` in `state` if the object and its prototypes are of the usual
    /// kinds and only the object itself has enumerable properties. The state then has the shape of
    /// the object, and the keys as numbers and atoms, whose strings are made in their turn.
    fn plain_for_in(&mut self, object: ObjRef, state: ObjRef) -> VmResult<bool> {
        let record = *self.heap.object(object)?;
        if !matches!(record.kind, Kind::Ordinary | Kind::Array) {
            return Ok(false);
        }
        let mut proto = record.proto().as_object();
        for _ in 0..MAX_CACHED_ADD_DEPTH {
            let Some(handle) = proto else {
                break;
            };
            let record = self.heap.object(handle)?;
            if !matches!(
                record.kind,
                Kind::Ordinary | Kind::Array | Kind::Error { .. }
            ) || self.heap.may_enumerate(record)
            {
                return Ok(false);
            }
            proto = record.proto().as_object();
        }
        if proto.is_some() {
            return Ok(false);
        }
        let named = self.heap.own_named(&record)?;
        let elements = Heap::element_len(&record);
        let mut keys = Vec::new();
        keys.try_reserve_exact(named.len() + elements as usize)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for &(atom, attrs) in named.iter().rev() {
            if self.heap.atoms.is_symbol(atom)
                || record.kind == Kind::Array && atom == names::LENGTH
            {
                continue;
            }
            if self.array_index_of(atom).is_some() {
                return Ok(false);
            }
            if attrs & ATTR_ENUMERABLE != 0 {
                keys.push(Value::symbol(atom.0));
            }
        }
        for index in (0..elements).rev() {
            if self.heap.element(&record, index)?.is_some() {
                keys.push(Value::number(f64::from(index)));
            }
        }
        let shape = if Heap::cacheable_shape(record.shape) {
            Value::number(f64::from(record.shape))
        } else {
            Value::UNDEFINED
        };
        let head = [Value::object(object), shape];
        self.heap.save_elements(state, &head, &keys, keys.len())?;
        Ok(true)
    }

    /// The next key of a `for`-`in` state whose object still has that property, or `None` when
    /// no key remains. A key deleted before its turn is skipped.
    pub fn for_in_next(&mut self, state: Value) -> VmResult<Option<Value>> {
        let Some(array) = state.as_object() else {
            return Ok(None);
        };
        loop {
            let record = *self.heap.object(array)?;
            let length = Heap::element_len(&record);
            if length <= 2 {
                return Ok(None);
            }
            let key = self
                .heap
                .element(&record, length - 1)?
                .unwrap_or(Value::UNDEFINED);
            let object = self.heap.element(&record, 0)?.unwrap_or(Value::UNDEFINED);
            self.heap.truncate_elements(array, length - 1)?;
            let mut present = false;
            let key = if let Some(atom) = key.as_symbol().map(Atom) {
                if let Some(object) = object.as_object() {
                    let now = self.heap.object(object)?;
                    let shape = self.heap.element(&record, 1)?.and_then(Value::as_number);
                    present = shape == Some(f64::from(now.shape))
                        || self.heap.own_slot(now, atom).is_some();
                }
                self.cached_name(atom)?
            } else if let Some(index) = key.as_number() {
                if let Some(object) = object.as_object() {
                    let now = self.heap.object(object)?;
                    present = self.heap.element(now, index as u32)?.is_some();
                }
                self.coerce_string_value(key)?
            } else {
                key
            };
            if present {
                return Ok(Some(key));
            }
            if self.for_in_present(key, object)? {
                return Ok(Some(key));
            }
        }
    }

    /// Whether `object` or a prototype still has the property `key`. A proxy is asked for the
    /// property itself, as it was when the keys were listed: without a `has` trap, `in` would ask
    /// its target, which need not have a name that the other traps report.
    fn for_in_present(&mut self, key: Value, object: Value) -> VmResult<bool> {
        let Some(object) = object.as_object() else {
            return Ok(false);
        };
        let key = self.lookup_key(key, object)?;
        let mut current = Some(object);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(handle) = current else {
                return Ok(false);
            };
            let present = if self.is_proxy(handle) {
                crate::builtins::own_descriptor(self, handle, key)?.is_some()
            } else if let Some(present) = crate::typed_array::has_key(self, handle, key)? {
                return Ok(present);
            } else {
                self.has_own(handle, key)?
            };
            if present {
                return Ok(true);
            }
            current = self.prototype_of_object(handle)?.as_object();
        }
        Err(self.native_stack_error())
    }

    // ------------------------------------------------------------------ keyed access

    #[inline(never)]
    pub fn get_keyed(&mut self, target: Value, key: Value) -> VmResult<Value> {
        // A separate function, so that the common cases need no large stack frame.
        match self.get_element(target, key)? {
            value if value.is_hole() => {}
            value => return Ok(value),
        }
        if let (Some(string), Some(number)) = (target.as_string(), key.as_number()) {
            if let Some(index) = index_of_number(number) {
                if let Some(unit) = self.heap.unit_at(string, index as usize)? {
                    return self.unit_string(unit);
                }
            }
        }
        self.get_property_keyed(target, key)
    }

    /// The own element `key` of `target`, or a hole if there is none that is simply read.
    #[inline]
    fn get_element(&self, target: Value, key: Value) -> VmResult<Value> {
        if let (Some(object), Some(number)) = (target.as_object(), key.as_number()) {
            if let Some(index) = index_of_number(number) {
                let record = self.heap.object(object)?;
                if let Kind::TypedArray { .. } = record.kind {
                    return Ok(crate::typed_array::plain_get(self, record, index));
                }
                return Ok(self.heap.element(record, index)?.unwrap_or(Value::HOLE));
            }
        }
        Ok(Value::HOLE)
    }

    #[inline(never)]
    fn get_property_keyed(&mut self, target: Value, key: Value) -> VmResult<Value> {
        let key = match target.as_object() {
            Some(object) => self.lookup_key(key, object)?,
            None if target.is_nullish() => {
                // ToObject fails on a nullish base before the key is converted, so the key's
                // conversion never runs.
                let kind = if target.is_null() {
                    "null"
                } else {
                    "undefined"
                };
                let message = format!("Cannot read properties of {kind}");
                return Err(self.throw_error(ErrorKind::Type, &message));
            }
            None => {
                let proto = self.primitive_proto(target, None)?;
                self.lookup_key(key, proto)?
            }
        };
        self.get_by_key(target, key)
    }

    pub fn get_by_key(&mut self, target: Value, key: Key) -> VmResult<Value> {
        if let (Some(object), false) = (target.as_object(), matches!(key, Key::Absent)) {
            if self.is_proxy(object) {
                return crate::proxy::get(self, object, key, target);
            }
            if matches!(self.heap.object(object)?.kind, Kind::TypedArray { .. }) {
                if let Some(value) = crate::typed_array::get_key(self, object, key)? {
                    return Ok(value);
                }
            }
        }
        match key {
            Key::Atom(atom) => self.get_named_uncached(target, atom),
            Key::Absent => {
                if target.as_object().is_none() {
                    self.primitive_proto(target, None)?;
                }
                Ok(Value::UNDEFINED)
            }
            Key::Index(index) => {
                if let Some(string) = target.as_string() {
                    // Past the end, the prototype can have the property.
                    if let Some(unit) = self.heap.unit_at(string, index as usize)? {
                        return self.unit_string(unit);
                    }
                }
                let start = match target.as_object() {
                    Some(object) => object,
                    None => self.primitive_proto(target, None)?,
                };
                let atom = self.index_atom(index, false)?;
                let mut current = Some(start);
                for _ in 0..MAX_PROTO_DEPTH {
                    let Some(handle) = current else {
                        return Ok(Value::UNDEFINED);
                    };
                    let record = *self.heap.object(handle)?;
                    if matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_)) {
                        // A proxy on the chain answers the read with the original receiver.
                        return crate::proxy::get(self, handle, key, target);
                    }
                    if let Some(value) = crate::typed_array::get_key(self, handle, key)? {
                        // A typed array has no other indices, and its answer ends the walk.
                        return Ok(value);
                    }
                    if let Some(value) = self.heap.element(&record, index)? {
                        return Ok(value);
                    }
                    if let Some(unit) = self.string_wrapper_unit(&record, index)? {
                        return self.unit_string(unit);
                    }
                    if let Some(atom) = atom {
                        if let Some((slot, attrs)) = self.heap.own_property(&record, atom) {
                            let value = self.heap.slot_value(&record, slot)?;
                            if attrs & ATTR_ACCESSOR != 0 {
                                return self.call_accessor_getter(target, value);
                            }
                            if let Some((env, slot)) = self.heap.mapped_argument(&record, index)? {
                                return Ok(self.heap.env_get(env, slot)?);
                            }
                            return Ok(value);
                        }
                    }
                    current = record.proto().as_object();
                }
                Err(self.native_stack_error())
            }
        }
    }

    /// A keyed store from bytecode. A refused write throws a TypeError in strict code.
    pub fn set_keyed_checked(
        &mut self,
        target: Value,
        key: Value,
        value: Value,
        strict: bool,
    ) -> VmResult<()> {
        let stored = self.put_keyed(target, key, value)?;
        if !stored && strict {
            return Err(self.refused_write());
        }
        Ok(())
    }

    /// [[Set]] on a primitive base, which PutValue makes through its wrapper with the primitive
    /// as the receiver (ECMA-262 6.2.5.6 step 3.c). A String's own indices and `length` are
    /// read-only; past them only an inherited setter or a proxy on the prototype chain can
    /// accept the write, since a data property cannot be created on a primitive.
    fn put_primitive(&mut self, target: Value, key: Key, value: Value) -> VmResult<bool> {
        if let Some(string) = target.as_string() {
            let own = match key {
                Key::Atom(atom) => atom == names::LENGTH,
                Key::Index(index) => (index as usize) < self.heap.string_len(string)?,
                _ => false,
            };
            if own {
                return Ok(false);
            }
        }
        let proto = self.primitive_proto(target, None)?;
        self.set_with_receiver(proto, key, value, target)
    }

    /// Stores a keyed property. The result is `false` when the store was refused.
    fn put_keyed(&mut self, target: Value, key: Value, value: Value) -> VmResult<bool> {
        if let Some(object) = target.as_object() {
            if let Kind::TypedArray { .. } = self.heap.object(object)?.kind {
                if let (Some(number), Some(value)) = (key.as_number(), value.as_number()) {
                    if index_of_number(number).is_some_and(|index| {
                        crate::typed_array::plain_set(self, object, index, value)
                    }) {
                        return Ok(true);
                    }
                }
                let key = self.property_key(key, true)?;
                if let Some(stored) = crate::typed_array::set_key(self, object, key, value)? {
                    return Ok(stored);
                }
            }
        }
        if target.is_nullish() {
            let kind = if target.is_null() {
                "null"
            } else {
                "undefined"
            };
            let message = format!("Cannot set properties of {kind}");
            return Err(self.throw_error(ErrorKind::Type, &message));
        }
        if self.try_store_plain(target, key, value)? {
            return Ok(true);
        }
        let key = self.property_key(key, true)?;
        let Some(object) = target.as_object() else {
            return self.put_primitive(target, key, value);
        };
        if self.is_proxy(object) {
            return crate::proxy::set(self, object, key, value, target);
        }
        match key {
            Key::Index(index) => {
                let record = *self.heap.object(object)?;
                if self.string_wrapper_unit(&record, index)?.is_some() {
                    // A String wrapper's characters are read-only.
                    return Ok(false);
                }
                // An index that has a named property keeps that property's attributes, so the
                // write goes through the named path rather than shadowing it with an element.
                if let Some(atom) = self.index_atom(index, false)? {
                    if self.heap.own_property(&record, atom).is_some() {
                        // A mapped arguments index whose attributes moved it out of the
                        // dense elements still aliases its parameter (ECMA-262 10.4.4.4).
                        if let Some((env, slot)) = self.heap.mapped_argument(&record, index)? {
                            self.heap.env_set(env, slot, value)?;
                        }
                        return self.put_named(target, atom, value, None);
                    }
                }
                // An absent own element goes through an inherited setter, or is refused by an
                // inherited read-only property, before extensibility is considered. A proxy on the
                // chain answers the store itself.
                let inherits_none = matches!(record.kind, Kind::Array)
                    && record.proto() == Value::object(self.realm.array_proto)
                    && self.no_inherited_indices()?;
                if !inherits_none && self.heap.element(&record, index)?.is_none() {
                    match self.index_atom(index, false)? {
                        Some(atom) => match self.inherited_property(object, atom)? {
                            InheritedProperty::Writable => {}
                            InheritedProperty::ReadOnly => return Ok(false),
                            InheritedProperty::Accessor(accessor) => {
                                return self.call_accessor_setter(target, accessor, value);
                            }
                            InheritedProperty::Proxy(proxy) => {
                                return crate::proxy::set(
                                    self,
                                    proxy,
                                    Key::Index(index),
                                    value,
                                    target,
                                );
                            }
                            InheritedProperty::TypedArray(ancestor) => {
                                return self.set_with_receiver(
                                    ancestor,
                                    Key::Index(index),
                                    value,
                                    target,
                                );
                            }
                        },
                        None => match self.indexed_exotic_on_chain(object, index)? {
                            Some(InheritedProperty::Proxy(proxy)) => {
                                return crate::proxy::set(
                                    self,
                                    proxy,
                                    Key::Index(index),
                                    value,
                                    target,
                                );
                            }
                            Some(InheritedProperty::TypedArray(ancestor)) => {
                                return self.set_with_receiver(
                                    ancestor,
                                    Key::Index(index),
                                    value,
                                    target,
                                );
                            }
                            _ => {}
                        },
                    }
                }
                if matches!(record.kind, Kind::Array)
                    && index >= self.array_length_of(&record)
                    && !self.array_length_writable(&record)
                {
                    // A read-only length refuses growth.
                    return Ok(false);
                }
                if record.non_extensible() && self.heap.element(&record, index)?.is_none() {
                    // A non-extensible object refuses a new element.
                    return Ok(false);
                }
                if !self.heap.set_element(object, index, value)? {
                    // Too sparse for dense elements: keep it as a named property.
                    let atom = self
                        .index_atom(index, true)?
                        .ok_or(Exn(&Failure::Internal("index atom")))?;
                    let stored = self.put_named(target, atom, value, None)?;
                    if stored && matches!(record.kind, Kind::Array) {
                        self.note_array_index(object, index)?;
                        self.pack_indices(object)?;
                    }
                    return Ok(stored);
                }
                Ok(true)
            }
            Key::Atom(atom) => self.put_named(target, atom, value, None),
            Key::Absent => Err(Exn(&Failure::Internal("interned key reported absent"))),
        }
    }
}

#[cfg(test)]
mod indexed_number_regressions {
    use super::index_of_number;

    #[test]
    fn cached_named_add_respects_changed_or_custom_prototype_setters() {
        let mut runtime = crate::Runtime::new(crate::Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "let hits = 0; \
                 function assignB(o) { o.b = 9; } \
                 let first = { a: 1 }; assignB(first); \
                 let proto = {}; \
                 Object.defineProperty(proto, 'b', { set: function(v) { hits += v; } }); \
                 let second = Object.create(proto); second.a = 1; assignB(second); \
                 let customOk = hits === 9 && !second.hasOwnProperty('b'); \
                 function assignC(o) { o.c = 7; } \
                 let third = { a: 1 }; assignC(third); \
                 Object.defineProperty(Object.prototype, 'c', { \
                   configurable: true, set: function(v) { hits += v; } }); \
                 let fourth = { a: 1 }; assignC(fourth); \
                 let changedOk = hits === 16 && !fourth.hasOwnProperty('c'); \
                 delete Object.prototype.c; customOk && changedOk",
            )
            .expect("prototype-sensitive cached additions");
        assert_eq!(result, crate::Completion::Bool(true));
    }

    #[test]
    fn cached_named_add_respects_nonextensible_object_with_same_shape() {
        let mut runtime = crate::Runtime::new(crate::Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "function add(o) { o.b = 2; } \
                 let first = { a: 1 }; add(first); \
                 let second = { a: 1 }; Object.preventExtensions(second); add(second); \
                 first.b === 2 && !second.hasOwnProperty('b') && second.a === 1",
            )
            .expect("non-extensible cached transition");
        assert_eq!(result, crate::Completion::Bool(true));
    }

    #[test]
    fn integer_index_classifier_preserves_ecmascript_boundaries() {
        for (number, expected) in [
            (-1.0, None),
            (-0.5, None),
            (-0.0, Some(0)),
            (0.0, Some(0)),
            (0.5, None),
            (1.0, Some(1)),
            (1.25, None),
            (4_294_967_294.0, Some(4_294_967_294)),
            (4_294_967_295.0, None),
            (4_294_967_296.0, None),
            (f64::INFINITY, None),
            (f64::NEG_INFINITY, None),
            (f64::NAN, None),
        ] {
            assert_eq!(index_of_number(number), expected, "index {number}");
        }
    }
}
