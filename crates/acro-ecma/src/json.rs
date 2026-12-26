//! The JSON object: `JSON.parse` and `JSON.stringify` over the engine's values.

use crate::heap::{Atom, Kind, names};
use crate::ops::{Key, PropertyDescriptor};
use crate::string::{JsStr, number_to_string};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// A data property that CreateDataProperty defines.
fn data(value: Value) -> PropertyDescriptor {
    PropertyDescriptor {
        value: Some(value),
        writable: Some(true),
        enumerable: Some(true),
        configurable: Some(true),
        ..PropertyDescriptor::default()
    }
}

/// The name of `key` as UTF-16 units. Atom names must not be passed through
/// Rust UTF-8 strings, since an atom can contain an unpaired UTF-16 surrogate.
fn key_units(vm: &Vm, key: Key) -> VmResult<Vec<u16>> {
    match key {
        Key::Index(index) => Ok(index.to_string().encode_utf16().collect()),
        Key::Atom(atom) => {
            let name = vm
                .heap
                .atoms
                .name(atom)
                .ok_or(Exn::Internal("missing JSON key atom"))?;
            let mut units = Vec::new();
            units
                .try_reserve_exact(name.len())
                .map_err(|_| Exn::OutOfMemory)?;
            name.push_units_to(&mut units);
            Ok(units)
        }
        Key::Absent => Err(Exn::Internal("absent JSON key")),
    }
}

/// The name of `key` as a string value. Clone the atom's native string
/// representation directly, avoiding UTF-16 scratch and re-encoding.
fn key_value(vm: &mut Vm, key: Key) -> VmResult<Value> {
    let name = match key {
        Key::Index(index) => JsStr::from_str_lossless(&index.to_string()),
        Key::Atom(atom) => vm
            .heap
            .atoms
            .name(atom)
            .ok_or(Exn::Internal("missing JSON key atom"))?
            .clone(),
        Key::Absent => return Err(Exn::Internal("absent JSON key")),
    };
    vm.alloc_string_value(name)
}

/// The own enumerable string-keyed properties of `object`, in property order.
fn enumerable_keys(vm: &mut Vm, object: ObjRef) -> VmResult<Vec<Key>> {
    let mut keys = Vec::new();
    for key in vm.own_keys(object)? {
        if matches!(key, Key::Atom(atom) if vm.heap.atoms.is_symbol(atom)) {
            continue;
        }
        let enumerable = crate::builtins::own_descriptor(vm, object, key)?
            .is_some_and(|desc| desc.enumerable == Some(true));
        if enumerable {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// LengthOfArrayLike for the array-like `target`, limited to what the element store addresses.
fn length_of(vm: &mut Vm, target: Value) -> VmResult<u32> {
    let length = vm.get_named_uncached(target, names::LENGTH)?;
    let number = vm.coerce_number(length)?;
    Ok(if number.is_finite() && number > 0.0 {
        number.min(f64::from(u32::MAX - 1)) as u32
    } else {
        0
    })
}

/// Get(target, name) for a name spelled in Rust.
fn get_named(vm: &mut Vm, target: Value, name: &str) -> VmResult<Value> {
    let atom = vm.heap.intern_str(name)?;
    vm.get_by_key(target, Key::Atom(atom))
}

/// What JSON.parse's reviver context reads about one parsed value. It is built only when a reviver
/// is present. A primitive keeps its value and the span of its source text. A container keeps its
/// identity and its members, so that a member is matched to its source only while the container
/// is still the one that was parsed. The values themselves are in a list, at `place`, which becomes
/// a list of roots while the reviver runs.
pub(crate) enum Source {
    None,
    Primitive {
        place: usize,
        start: usize,
        end: usize,
    },
    Array {
        place: usize,
        items: Vec<Source>,
    },
    Object {
        place: usize,
        members: Vec<(Vec<u16>, Source)>,
    },
}

/// A parser for the JSON grammar over UTF-16 units.
struct Parser<'a> {
    units: &'a [u16],
    pos: usize,
    /// The values that a `Source` describes, when sources are recorded.
    places: Option<Vec<Value>>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u16> {
        self.units.get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(0x20 | 0x09 | 0x0A | 0x0D)) {
            self.pos += 1;
        }
    }

    fn error(&self, vm: &mut Vm) -> Exn {
        vm.throw_error(ErrorKind::Syntax, "Unexpected token in JSON")
    }

    /// Consumes `unit` after any whitespace, or fails.
    fn expect(&mut self, vm: &mut Vm, unit: u8) -> VmResult<()> {
        self.skip_space();
        if self.peek() == Some(u16::from(unit)) {
            self.pos += 1;
            return Ok(());
        }
        Err(self.error(vm))
    }

    fn value(&mut self, vm: &mut Vm) -> VmResult<(Value, Source)> {
        self.skip_space();
        let start = self.pos;
        let value = match self.peek() {
            Some(0x7B) => return self.object(vm),
            Some(0x5B) => return self.array(vm),
            Some(0x22) => {
                let units = self.string(vm)?;
                vm.alloc_string_value(JsStr::from_units(&units))?
            }
            Some(0x2D | 0x30..=0x39) => self.number(vm)?,
            _ => self.literal(vm)?,
        };
        let source = if let Some(place) = self.place(value)? {
            Source::Primitive {
                place,
                start,
                end: self.pos,
            }
        } else {
            Source::None
        };
        Ok((value, source))
    }

    /// Records `value` when sources are recorded, and gives its place in the list.
    fn place(&mut self, value: Value) -> VmResult<Option<usize>> {
        let Some(places) = &mut self.places else {
            return Ok(None);
        };
        places.try_reserve(1).map_err(|_| Exn::OutOfMemory)?;
        places.push(value);
        Ok(Some(places.len() - 1))
    }

    fn literal(&mut self, vm: &mut Vm) -> VmResult<Value> {
        for (word, value) in [
            ("true", Value::bool(true)),
            ("false", Value::bool(false)),
            ("null", Value::NULL),
        ] {
            let units: Vec<u16> = word.encode_utf16().collect();
            if self.units[self.pos..].starts_with(&units) {
                self.pos += units.len();
                return Ok(value);
            }
        }
        Err(self.error(vm))
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while matches!(self.peek(), Some(0x30..=0x39)) {
            self.pos += 1;
        }
        self.pos - start
    }

    fn number(&mut self, vm: &mut Vm) -> VmResult<Value> {
        let start = self.pos;
        if self.peek() == Some(0x2D) {
            self.pos += 1;
        }
        match self.peek() {
            Some(0x30) => self.pos += 1,
            Some(0x31..=0x39) => {
                self.digits();
            }
            _ => return Err(self.error(vm)),
        }
        if self.peek() == Some(0x2E) {
            self.pos += 1;
            if self.digits() == 0 {
                return Err(self.error(vm));
            }
        }
        if matches!(self.peek(), Some(0x45 | 0x65)) {
            self.pos += 1;
            if matches!(self.peek(), Some(0x2B | 0x2D)) {
                self.pos += 1;
            }
            if self.digits() == 0 {
                return Err(self.error(vm));
            }
        }
        // Every unit here is ASCII, so the conversion keeps the characters.
        let text: String = self.units[start..self.pos]
            .iter()
            .map(|&unit| char::from(unit as u8))
            .collect();
        match text.parse::<f64>() {
            Ok(number) => Ok(Value::number(number)),
            Err(_) => Err(self.error(vm)),
        }
    }

    /// Parses a string literal, returning its units with escapes resolved.
    fn string(&mut self, vm: &mut Vm) -> VmResult<Vec<u16>> {
        self.pos += 1;
        let mut out = Vec::new();
        loop {
            let Some(unit) = self.peek() else {
                return Err(self.error(vm));
            };
            self.pos += 1;
            match unit {
                0x22 => return Ok(out),
                0x00..=0x1F => return Err(self.error(vm)),
                0x5C => {
                    let Some(escape) = self.peek() else {
                        return Err(self.error(vm));
                    };
                    self.pos += 1;
                    let resolved = match escape {
                        0x22 | 0x5C | 0x2F => escape,
                        0x62 => 0x08,
                        0x66 => 0x0C,
                        0x6E => 0x0A,
                        0x72 => 0x0D,
                        0x74 => 0x09,
                        0x75 => {
                            let mut code = 0u16;
                            for _ in 0..4 {
                                let digit = self
                                    .peek()
                                    .and_then(|unit| char::from_u32(u32::from(unit)))
                                    .and_then(|unit| unit.to_digit(16));
                                let Some(digit) = digit else {
                                    return Err(self.error(vm));
                                };
                                code = code * 16 + digit as u16;
                                self.pos += 1;
                            }
                            code
                        }
                        _ => return Err(self.error(vm)),
                    };
                    out.push(resolved);
                }
                _ => out.push(unit),
            }
        }
    }

    fn array(&mut self, vm: &mut Vm) -> VmResult<(Value, Source)> {
        self.pos += 1;
        let array = vm
            .heap
            .alloc_object(Value::object(vm.realm.array_proto), Kind::Array)?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(0x5D) {
            self.pos += 1;
        } else {
            let mut index = 0u32;
            loop {
                let (value, source) = self.value(vm)?;
                vm.set_keyed(Value::object(array), Value::number(f64::from(index)), value)?;
                if self.places.is_some() {
                    items.push(source);
                }
                index += 1;
                self.skip_space();
                match self.peek() {
                    Some(0x2C) => self.pos += 1,
                    Some(0x5D) => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err(self.error(vm)),
                }
            }
        }
        let source = if let Some(place) = self.place(Value::object(array))? {
            Source::Array { place, items }
        } else {
            Source::None
        };
        Ok((Value::object(array), source))
    }

    fn object(&mut self, vm: &mut Vm) -> VmResult<(Value, Source)> {
        self.pos += 1;
        let object = vm
            .heap
            .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
        let mut members = Vec::new();
        self.skip_space();
        if self.peek() == Some(0x7D) {
            self.pos += 1;
        } else {
            loop {
                self.skip_space();
                if self.peek() != Some(0x22) {
                    return Err(self.error(vm));
                }
                let name = self.string(vm)?;
                let key_name = vm.alloc_string_value(JsStr::from_units(&name))?;
                let key = vm.property_key(key_name, true)?;
                self.expect(vm, b':')?;
                let (value, source) = self.value(vm)?;
                vm.define_property(object, key, data(value))?;
                if self.places.is_some() {
                    members.push((name, source));
                }
                self.skip_space();
                match self.peek() {
                    Some(0x2C) => self.pos += 1,
                    Some(0x7D) => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err(self.error(vm)),
                }
            }
        }
        let source = if let Some(place) = self.place(Value::object(object))? {
            Source::Object { place, members }
        } else {
            Source::None
        };
        Ok((Value::object(object), source))
    }
}

/// JSON.parse for the text in `units`.
pub(crate) fn parse(vm: &mut Vm, units: &[u16]) -> VmResult<Value> {
    Ok(parse_with_places(vm, units, None)?.0)
}

/// JSON.parse for the text in `units`. The source of the parsed value is recorded when there is a
/// list for the values it describes.
fn parse_with_places(
    vm: &mut Vm,
    units: &[u16],
    places: Option<Vec<Value>>,
) -> VmResult<(Value, Source, Vec<Value>)> {
    let mut parser = Parser {
        units,
        pos: 0,
        places,
    };
    let (value, source) = parser.value(vm)?;
    parser.skip_space();
    if parser.pos != units.len() {
        return Err(parser.error(vm));
    }
    Ok((value, source, parser.places.unwrap_or_default()))
}

/// The source of `holder`'s member `key`, when `source` describes `holder` as it was parsed. The
/// parsed values are the roots from `places`.
fn member_source<'s>(
    vm: &Vm,
    source: Option<&'s Source>,
    places: usize,
    holder: Value,
    key: Key,
) -> VmResult<Option<&'s Source>> {
    match (source, key) {
        (Some(Source::Array { place, items }), Key::Index(index))
            if vm.native_roots[places + place] == holder =>
        {
            Ok(items.get(index as usize))
        }
        (Some(Source::Object { place, members }), _)
            if vm.native_roots[places + place] == holder =>
        {
            let name = key_units(vm, key)?;
            Ok(members
                .iter()
                .rev()
                .find(|(member, _)| *member == name)
                .map(|(_, source)| source))
        }
        _ => Ok(None),
    }
}

/// InternalizeJSONProperty: applies the reviver bottom-up to `holder[key]`. The context the reviver
/// receives has a `source` property when the value is a primitive that is still the one parsed.
/// The roots from `at` are the reviver and then the parsed values, and `holder` is the place of
/// the holder in the roots.
fn internalize(
    vm: &mut Vm,
    at: usize,
    holder: usize,
    key: Key,
    text: &[u16],
    source: Option<&Source>,
) -> VmResult<Value> {
    vm.collect_between();
    let value = vm.get_by_key(vm.native_roots[holder], key)?;
    let mut unchanged = None;
    if let Some(Source::Primitive { place, start, end }) = source {
        if vm.same_value(value, vm.native_roots[at + 1 + place])? {
            unchanged = Some(*start..*end);
        }
    }
    let place = vm.native_roots.len();
    vm.native_roots
        .try_reserve(1)
        .map_err(|_| Exn::OutOfMemory)?;
    vm.native_roots.push(value);
    if let Some(object) = value.as_object() {
        let keys: Vec<Key> = if crate::builtins::is_array_value(vm, value)? {
            (0..length_of(vm, value)?).map(Key::Index).collect()
        } else {
            enumerable_keys(vm, object)?
        };
        for child in keys {
            let child_source = member_source(vm, source, at + 1, vm.native_roots[place], child)?;
            let revived = internalize(vm, at, place, child, text, child_source)?;
            let value = vm.native_roots[place];
            let object = value.as_object().ok_or(Exn::Internal("JSON holder"))?;
            if revived.is_undefined() {
                let name = key_value(vm, child)?;
                vm.delete_property(value, name)?;
            } else {
                vm.define_property(object, child, data(revived))?;
            }
        }
    }
    let context = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    if let Some(span) = unchanged {
        let source_name = vm.alloc_string_value(JsStr::from_str_lossless("source"))?;
        let source_key = vm.property_key(source_name, true)?;
        let source_text = vm.alloc_string_value(JsStr::from_units(&text[span]))?;
        vm.define_property(context, source_key, data(source_text))?;
    }
    let name = key_value(vm, key)?;
    let value = vm.native_roots.pop().unwrap_or(value);
    vm.call_unheld(
        vm.native_roots[at],
        vm.native_roots[holder],
        &[name, value, Value::object(context)],
    )
}

/// JSON.parse(text, reviver).
pub(crate) fn parse_args(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let text = vm.coerce_js_string(args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let mut units = Vec::new();
    text.push_units_to(&mut units);
    let reviver = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !vm.is_callable(reviver) {
        return parse(vm, &units);
    }
    let (value, source, places) = parse_with_places(vm, &units, Some(Vec::new()))?;
    let holder = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let empty = vm.alloc_string_value(JsStr::from_str_lossless(""))?;
    let key = vm.property_key(empty, true)?;
    vm.define_property(holder, key, data(value))?;
    let mut roots = vec![reviver];
    roots.extend_from_slice(&places);
    roots.push(Value::object(holder));
    drop(places);
    vm.with_roots_and_names(&roots, |vm, at| {
        let holder = at + roots.len() - 1;
        internalize(vm, at, holder, key, &units, Some(&source))
    })
}

/// Emit a six-unit JSON Unicode escape without allocating a formatted String.
/// Each digit matches four-place lowercase hexadecimal formatting.
#[inline]
fn append_unicode_escape(unit: u16, out: &mut Vec<u16>) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.extend([
        0x5C,
        0x75,
        u16::from(HEX[((unit >> 12) & 0xF) as usize]),
        u16::from(HEX[((unit >> 8) & 0xF) as usize]),
        u16::from(HEX[((unit >> 4) & 0xF) as usize]),
        u16::from(HEX[(unit & 0xF) as usize]),
    ]);
}

/// Appends `units` as a JSON string literal. Lone surrogates are escaped, as the well-formed
/// JSON.stringify requires.
fn append_quoted_from(len: usize, unit_at: impl Fn(usize) -> u16, out: &mut Vec<u16>) {
    out.push(u16::from(b'"'));
    let mut index = 0;
    while index < len {
        let unit = unit_at(index);
        match unit {
            0x22 => out.extend([0x5C, 0x22]),
            0x5C => out.extend([0x5C, 0x5C]),
            0x08 => out.extend([0x5C, u16::from(b'b')]),
            0x0C => out.extend([0x5C, u16::from(b'f')]),
            0x0A => out.extend([0x5C, u16::from(b'n')]),
            0x0D => out.extend([0x5C, u16::from(b'r')]),
            0x09 => out.extend([0x5C, u16::from(b't')]),
            0x00..=0x1F => append_unicode_escape(unit, out),
            0xD800..=0xDBFF
                if index + 1 < len && (0xDC00..=0xDFFF).contains(&unit_at(index + 1)) =>
            {
                out.push(unit);
                out.push(unit_at(index + 1));
                index += 1;
            }
            0xD800..=0xDFFF => append_unicode_escape(unit, out),
            _ => out.push(unit),
        }
        index += 1;
    }
    out.push(u16::from(b'"'));
}

/// Quote an existing UTF-16 slice without making another copy.
fn append_quoted(units: &[u16], out: &mut Vec<u16>) {
    append_quoted_from(units.len(), |index| units[index], out);
}

/// Quote Latin-1 or UTF-16 heap strings directly, avoiding the intermediate
/// UTF-16 Vec previously allocated for every JSON string value.
fn append_quoted_jsstr(text: &JsStr, out: &mut Vec<u16>) {
    match text {
        JsStr::Latin1(bytes) => {
            append_quoted_from(bytes.len(), |index| u16::from(bytes[index]), out);
        }
        JsStr::Utf16(units) => append_quoted(units, out),
    }
}

/// Quote an object member's property key without allocating a temporary
/// UTF-16 copy (and without changing lone-surrogate code units).
fn append_quoted_key(vm: &Vm, key: Key, out: &mut Vec<u16>) -> VmResult<()> {
    match key {
        Key::Index(index) => {
            let digits = index.to_string();
            append_quoted_from(digits.len(), |i| u16::from(digits.as_bytes()[i]), out);
        }
        Key::Atom(atom) => {
            let name = vm
                .heap
                .atoms
                .name(atom)
                .ok_or(Exn::Internal("missing JSON key atom"))?;
            append_quoted_jsstr(name, out);
        }
        Key::Absent => return Err(Exn::Internal("absent JSON key")),
    }
    Ok(())
}

/// The state of one JSON.stringify call.
struct Serializer {
    /// The place in the roots of the replacer, which is undefined when there is none. The objects
    /// being serialized follow it.
    replacer: usize,
    property_list: Option<Vec<Key>>,
    gap: Vec<u16>,
    indent: Vec<u16>,
    /// Atom names survive collection; reuse the same immutable toJSON key for
    /// every nested object rather than allocating a new JS string each time.
    to_json_atom: Option<Atom>,
}

impl Serializer {
    fn get_to_json(&mut self, vm: &mut Vm, receiver: Value) -> VmResult<Value> {
        let atom = match self.to_json_atom {
            Some(atom) => atom,
            None => {
                let atom = vm.heap.intern_str("toJSON")?;
                self.to_json_atom = Some(atom);
                atom
            }
        };
        vm.get_by_key(receiver, Key::Atom(atom))
    }

    /// SerializeJSONProperty: writes `holder[key]` to `out`. Returns false when the value has no
    /// JSON form, such as undefined or a function.
    fn property(
        &mut self,
        vm: &mut Vm,
        holder: Value,
        key: Key,
        out: &mut Vec<u16>,
    ) -> VmResult<bool> {
        let mut value = vm.get_by_key(holder, key)?;
        if value.as_object().is_some() || value.as_bigint().is_some() {
            let to_json = self.get_to_json(vm, value)?;
            if vm.is_callable(to_json) {
                let name = key_value(vm, key)?;
                value = vm.call_value(to_json, value, &[name])?;
            }
        }
        let replacer = vm.native_roots[self.replacer];
        if vm.is_callable(replacer) {
            let name = key_value(vm, key)?;
            value = vm.call_value(replacer, holder, &[name, value])?;
        }
        if let Some(object) = value.as_object() {
            if is_raw_json_object(vm, object)? {
                let raw = get_named(vm, value, "rawJSON")?;
                let text = vm.coerce_js_string(raw)?;
                let mut units = Vec::new();
                text.push_units_to(&mut units);
                out.extend_from_slice(&units);
                return Ok(true);
            }
            let wrapped = vm.heap.object(object)?.kind.wrapped_value();
            if let Some(primitive) = wrapped {
                value = if primitive.as_number().is_some() {
                    Value::number(vm.coerce_number(value)?)
                } else if primitive.as_string().is_some() {
                    vm.coerce_string_value(value)?
                } else {
                    primitive
                };
            }
        }
        if value.is_null() {
            out.extend("null".encode_utf16());
            return Ok(true);
        }
        if let Some(flag) = value.as_bool() {
            out.extend(if flag { "true" } else { "false" }.encode_utf16());
            return Ok(true);
        }
        if value.as_string().is_some() {
            let text = vm.coerce_js_string(value)?;
            append_quoted_jsstr(&text, out);
            return Ok(true);
        }
        if value.as_bigint().is_some() {
            return Err(vm.throw_error(
                crate::vm::ErrorKind::Type,
                "Do not know how to serialize a BigInt",
            ));
        }
        if let Some(number) = value.as_number() {
            if number.is_finite() {
                out.extend(number_to_string(number).encode_utf16());
            } else {
                out.extend("null".encode_utf16());
            }
            return Ok(true);
        }
        if let Some(object) = value.as_object() {
            if !vm.is_callable(value) {
                if crate::builtins::is_array_value(vm, value)? {
                    self.array(vm, value, out)?;
                } else {
                    self.object(vm, object, out)?;
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Records `object` as being serialized, which a cycle would otherwise repeat forever, and
    /// gives its place in the roots.
    fn enter(&mut self, vm: &mut Vm, object: Value) -> VmResult<usize> {
        if vm.native_roots[self.replacer + 1..].contains(&object) {
            return Err(vm.throw_error(ErrorKind::Type, "Converting circular structure to JSON"));
        }
        vm.native_roots
            .try_reserve(1)
            .map_err(|_| Exn::OutOfMemory)?;
        vm.native_roots.push(object);
        Ok(vm.native_roots.len() - 1)
    }

    /// Prefix one emitted member. No per-member output buffers are retained.
    fn member_prefix(&self, wrote_any: bool, out: &mut Vec<u16>) {
        if wrote_any {
            out.push(u16::from(b','));
        }
        if !self.gap.is_empty() {
            out.push(0x0A);
            out.extend_from_slice(&self.indent);
        }
    }

    /// Finish a container and restore indentation using its previous length,
    /// avoiding a growing indent clone at every nesting level.
    fn finish(
        &mut self,
        vm: &mut Vm,
        wrote_any: bool,
        stepback_len: usize,
        close: u8,
        out: &mut Vec<u16>,
    ) {
        if wrote_any && !self.gap.is_empty() {
            out.push(0x0A);
            out.extend_from_slice(&self.indent[..stepback_len]);
        }
        out.push(u16::from(close));
        vm.native_roots.pop();
        self.indent.truncate(stepback_len);
    }

    fn object(&mut self, vm: &mut Vm, object: ObjRef, out: &mut Vec<u16>) -> VmResult<()> {
        let place = self.enter(vm, Value::object(object))?;
        let stepback_len = self.indent.len();
        self.indent.extend_from_slice(&self.gap);
        let keys = match &self.property_list {
            Some(list) => list.clone(),
            None => enumerable_keys(vm, object)?,
        };
        out.push(u16::from(b'{'));
        let mut wrote_any = false;
        for key in keys {
            let mut value = Vec::new();
            // The value must be resolved before emitting the key: the replacer
            // may omit it, and user callbacks keep their original evaluation order.
            vm.collect_between();
            let object = vm.native_roots[place];
            if self.property(vm, object, key, &mut value)? {
                self.member_prefix(wrote_any, out);
                append_quoted_key(vm, key, out)?;
                out.push(u16::from(b':'));
                if !self.gap.is_empty() {
                    out.push(u16::from(b' '));
                }
                out.extend(value);
                wrote_any = true;
            }
        }
        self.finish(vm, wrote_any, stepback_len, b'}', out);
        Ok(())
    }

    fn array(&mut self, vm: &mut Vm, array: Value, out: &mut Vec<u16>) -> VmResult<()> {
        let place = self.enter(vm, array)?;
        let stepback_len = self.indent.len();
        self.indent.extend_from_slice(&self.gap);
        let length = length_of(vm, array)?;
        out.push(u16::from(b'['));
        for index in 0..length {
            self.member_prefix(index != 0, out);
            // Array elements are always represented; undefined and functions
            // become null, so no temporary member Vec is needed.
            vm.collect_between();
            let array = vm.native_roots[place];
            if !self.property(vm, array, Key::Index(index), out)? {
                out.extend("null".encode_utf16());
            }
        }
        self.finish(vm, length != 0, stepback_len, b']', out);
        Ok(())
    }
}

/// Whether `object` has the `[[IsRawJSON]]` slot that JSON.rawJSON gives its result.
fn is_raw_json_object(vm: &mut Vm, object: ObjRef) -> VmResult<bool> {
    let record = *vm.heap.object(object)?;
    Ok(vm.heap.own_property(&record, names::IS_RAW_JSON).is_some())
}

/// JSON.rawJSON(text): a frozen object with a null prototype, whose `rawJSON` is the JSON primitive
/// text. JSON.stringify writes that text unchanged.
pub(crate) fn raw_json(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let text = vm.coerce_js_string(args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let mut units = Vec::new();
    text.push_units_to(&mut units);
    let is_space = |unit: Option<&u16>| matches!(unit, Some(0x09 | 0x0A | 0x0D | 0x20));
    if units.is_empty() || is_space(units.first()) || is_space(units.last()) {
        return Err(vm.throw_error(
            ErrorKind::Syntax,
            "JSON.rawJSON text must not be empty or start or end with whitespace",
        ));
    }
    if matches!(units.first(), Some(0x7B | 0x5B)) {
        return Err(vm.throw_error(
            ErrorKind::Syntax,
            "JSON.rawJSON text must be a JSON primitive",
        ));
    }
    parse(vm, &units)?;
    let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    let raw = vm.alloc_string_value(JsStr::from_units(&units))?;
    let name = vm.alloc_string_value(JsStr::from_str_lossless("rawJSON"))?;
    let key = vm.property_key(name, true)?;
    vm.define_property(
        object,
        key,
        PropertyDescriptor {
            value: Some(raw),
            writable: Some(false),
            enumerable: Some(true),
            configurable: Some(false),
            ..PropertyDescriptor::default()
        },
    )?;
    vm.heap
        .add_property_with(object, names::IS_RAW_JSON, Value::TRUE, 0)?;
    crate::builtins::set_integrity_level(vm, object, true)?;
    Ok(Value::object(object))
}

/// JSON.isRawJSON(O): whether `O` is an object that JSON.rawJSON made.
pub(crate) fn is_raw_json(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let Some(object) = args.first().and_then(|value| value.as_object()) else {
        return Ok(Value::FALSE);
    };
    Ok(Value::bool(is_raw_json_object(vm, object)?))
}

/// JSON.stringify(value, replacer, space).
pub(crate) fn stringify_args(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let value = args.first().copied().unwrap_or(Value::UNDEFINED);
    let replacer = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut serializer = Serializer {
        replacer: 0,
        property_list: None,
        gap: Vec::new(),
        indent: Vec::new(),
        to_json_atom: None,
    };
    if !vm.is_callable(replacer) && crate::builtins::is_array_value(vm, replacer)? {
        let mut keys: Vec<Key> = Vec::new();
        for index in 0..length_of(vm, replacer)? {
            let item = vm.get_by_key(replacer, Key::Index(index))?;
            let is_name = item.as_string().is_some()
                || item.as_number().is_some()
                || item.as_object().is_some_and(|object| {
                    vm.heap
                        .object(object)
                        .is_ok_and(|record| matches!(record.kind, Kind::Wrapper { .. }))
                });
            if !is_name {
                continue;
            }
            let text = vm.coerce_js_string(item)?;
            let mut units = Vec::new();
            text.push_units_to(&mut units);
            let name = vm.alloc_string_value(JsStr::from_units(&units))?;
            let key = vm.property_key(name, true)?;
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        serializer.property_list = Some(keys);
    }
    let mut space = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    if let Some(object) = space.as_object() {
        let wrapped = vm.heap.object(object)?.kind.wrapped_value();
        if let Some(primitive) = wrapped {
            space = if primitive.as_number().is_some() {
                Value::number(vm.coerce_number(space)?)
            } else if primitive.as_string().is_some() {
                vm.coerce_string_value(space)?
            } else {
                space
            };
        }
    }
    if let Some(number) = space.as_number() {
        let count = number.trunc().clamp(0.0, 10.0);
        if count >= 1.0 {
            serializer.gap = vec![u16::from(b' '); count as usize];
        }
    } else if space.as_string().is_some() {
        let text = vm.coerce_js_string(space)?;
        let mut units = Vec::new();
        text.push_units_to(&mut units);
        units.truncate(10);
        serializer.gap = units;
    }
    let holder = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let empty = vm.alloc_string_value(JsStr::from_str_lossless(""))?;
    let key = vm.property_key(empty, true)?;
    vm.define_property(holder, key, data(value))?;
    vm.with_roots_and_names(&[replacer], |vm, at| {
        serializer.replacer = at;
        let mut out = Vec::new();
        if serializer.property(vm, Value::object(holder), key, &mut out)? {
            vm.alloc_string_value(JsStr::from_units(&out))
        } else {
            Ok(Value::UNDEFINED)
        }
    })
}

#[cfg(test)]
mod quoted_string_regressions {
    use super::*;

    #[test]
    fn direct_json_quoting_preserves_latin1_and_surrogate_sequences() {
        let cases = [
            JsStr::Latin1(vec![0x61, 0x0A, 0x22, 0x5C, 0xE9].into()),
            JsStr::Utf16(vec![0xD83D, 0xDE00, 0xD800, 0x0061, 0xDC00].into()),
        ];
        for text in cases {
            let mut units = Vec::new();
            text.push_units_to(&mut units);
            let mut expected = Vec::new();
            append_quoted(&units, &mut expected);
            let mut actual = Vec::new();
            append_quoted_jsstr(&text, &mut actual);
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn json_object_key_keeps_lone_surrogate_code_units() {
        let mut runtime = crate::Runtime::new(crate::Limits::default()).expect("realm");
        let result = runtime
            .eval(
                r#"let key = String.fromCharCode(0xD800);
                   let value = {};
                   value[key] = 42;
                   JSON.stringify(value) === '{"\\ud800":42}'"#,
            )
            .expect("JSON key UTF-16 preservation");
        assert_eq!(result, crate::Completion::Bool(true));
    }

    #[test]
    fn streaming_stringify_preserves_omissions_arrays_and_pretty_printing() {
        let mut runtime = crate::Runtime::new(crate::Limits::default()).expect("realm");
        let result = runtime
            .eval(
                r#"let obj = { x: 1, skip: undefined, nested: [1, undefined, null], y: 2 };
                   JSON.stringify(obj) === '{"x":1,"nested":[1,null,null],"y":2}' &&
                   JSON.stringify(obj, null, 2) ===
                     '{\n  "x": 1,\n  "nested": [\n    1,\n    null,\n    null\n  ],\n  "y": 2\n}'"#,
            )
            .expect("JSON streaming serialization");
        assert_eq!(result, crate::Completion::Bool(true));
    }

    #[test]
    fn unicode_escape_is_lowercase_and_four_digits() {
        let mut out = Vec::new();
        append_unicode_escape(0x0D8A, &mut out);
        assert_eq!(out, vec![0x5C, 0x75, 0x30, 0x64, 0x38, 0x61]);
    }
}
