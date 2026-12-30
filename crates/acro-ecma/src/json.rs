//! The JSON object: `JSON.parse` and `JSON.stringify` over the engine's values.

use crate::heap::{Atom, Kind, names};
use crate::ops::{Key, PropertyDescriptor};
use crate::string::{JsStr, TextBuilder};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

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

/// The name of `key`. It is not made from a Rust string, as an atom can have an unpaired surrogate.
fn key_text(vm: &Vm, key: Key) -> VmResult<JsStr> {
    match key {
        Key::Index(index) => Ok(JsStr::from_number(f64::from(index))),
        Key::Atom(atom) => {
            let name = vm.heap.atoms.name(atom);
            name.ok_or(Exn(&Failure::Internal("missing JSON key atom")))?
                .try_clone()
                .ok_or(Exn::OUT_OF_MEMORY)
        }
        Key::Absent => Err(Exn(&Failure::Internal("absent JSON key"))),
    }
}

/// The name of `key` as a string value.
fn key_value(vm: &mut Vm, key: Key) -> VmResult<Value> {
    let name = key_text(vm, key)?;
    vm.alloc_string_value(name)
}

/// The own enumerable string-keyed properties of `object`, in property order.
fn enumerable_keys(vm: &mut Vm, object: ObjRef) -> VmResult<Vec<Key>> {
    let mut keys = Vec::new();
    for key in vm.own_keys(object)? {
        vm.tick()?;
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
/// a list of roots while the reviver runs. The members are a range of `Sources::members`.
#[derive(Clone, Copy)]
enum Source {
    Primitive {
        place: usize,
        start: usize,
        end: usize,
    },
    Array {
        place: usize,
        first: usize,
        count: usize,
    },
    Object {
        place: usize,
        first: usize,
        count: usize,
    },
}

/// The sources of one text, in lists without nesting, so that text of any depth is recorded and
/// freed without recursion.
#[derive(Default)]
struct Sources {
    /// The parsed values.
    places: Vec<Value>,
    /// The members of the containers, with their names in objects.
    members: Vec<(Option<JsStr>, Source)>,
    /// The members of the containers that are still open.
    pending: Vec<(Option<JsStr>, Source)>,
}

impl Sources {
    fn place(&mut self, value: Value) -> VmResult<usize> {
        self.places.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.places.push(value);
        Ok(self.places.len() - 1)
    }

    /// Moves the members from `start` of the pending ones, whose container closes, to the others,
    /// and gives their range.
    fn close(&mut self, start: usize) -> VmResult<(usize, usize)> {
        let count = self.pending.len() - start;
        self.members
            .try_reserve(count)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        let first = self.members.len();
        self.members.extend(self.pending.drain(start..));
        Ok((first, count))
    }
}

/// A container that the parser is inside of.
enum Open {
    Array {
        /// Where its elements start in the parser's values.
        start: usize,
        /// Where its members start in the pending sources.
        sources: usize,
    },
    Object {
        object: ObjRef,
        /// The key of the member being parsed, and its name if sources are recorded.
        key: Key,
        name: Option<JsStr>,
        sources: usize,
    },
}

/// The units that a text is stored as, which the parser reads without a copy.
trait Unit: Copy + Into<u16> {
    fn text(units: &[Self]) -> JsStr;
}

impl Unit for u8 {
    fn text(units: &[Self]) -> JsStr {
        JsStr::Latin1(units.into())
    }
}

impl Unit for u16 {
    fn text(units: &[Self]) -> JsStr {
        JsStr::from_units(units)
    }
}

/// A parser for the JSON grammar.
struct Parser<'a, U> {
    units: &'a [U],
    pos: usize,
    /// The sources, when they are recorded.
    sources: Option<Sources>,
    /// The elements of the arrays that are still open.
    values: Vec<Value>,
    /// The containers around the value being parsed. This is a list instead of recursion, so that
    /// the nesting of a text is limited by memory only.
    open: Vec<Open>,
}

impl<U: Unit> Parser<'_, U> {
    fn peek(&self) -> Option<u16> {
        self.units.get(self.pos).map(|&unit| unit.into())
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(0x20 | 0x09 | 0x0A | 0x0D)) {
            self.pos += 1;
        }
    }

    fn error(&self, vm: &mut Vm) -> Exn {
        let thrown = vm.throw_error(ErrorKind::Syntax, "Unexpected token in JSON");
        let read = &self.units[..self.pos.min(self.units.len())];
        let ends = |unit: &&U| -> bool { (**unit).into() == 0x0A };
        let line = read.iter().filter(ends).count();
        let column = read.iter().rev().take_while(|unit| !ends(unit)).count();
        vm.trace_text_error(line as u32 + 1, column as u32 + 1);
        thrown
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

    /// Parses one value with everything in it.
    fn value(&mut self, vm: &mut Vm) -> VmResult<(Value, Option<Source>)> {
        loop {
            let Some(mut parsed) = self.start(vm)? else {
                // The first member of a container comes next.
                continue;
            };
            // Adds the value to its container, which can be the end of that one too.
            loop {
                let Some(open) = self.open.last_mut() else {
                    return Ok(parsed);
                };
                let (value, source) = parsed;
                let name = match open {
                    Open::Array { .. } => {
                        self.values.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
                        self.values.push(value);
                        None
                    }
                    Open::Object {
                        object, key, name, ..
                    } => {
                        vm.define_property(*object, *key, data(value))?;
                        name.take()
                    }
                };
                if let (Some(sources), Some(source)) = (&mut self.sources, source) {
                    sources
                        .pending
                        .try_reserve(1)
                        .map_err(|_| Exn::OUT_OF_MEMORY)?;
                    sources.pending.push((name, source));
                }
                self.skip_space();
                let next = self.peek();
                self.pos += 1;
                match (next, self.open.last()) {
                    (Some(0x2C), Some(Open::Array { .. })) => break,
                    (Some(0x2C), Some(Open::Object { .. })) => {
                        let (next_key, next_name) = self.key(vm)?;
                        if let Some(Open::Object { key, name, .. }) = self.open.last_mut() {
                            (*key, *name) = (next_key, next_name);
                        }
                        break;
                    }
                    (Some(0x5D), Some(Open::Array { .. }))
                    | (Some(0x7D), Some(Open::Object { .. })) => parsed = self.close(vm)?,
                    _ => return Err(self.error(vm)),
                }
            }
        }
    }

    /// Parses a primitive or an empty container, or opens a container and gives `None`.
    fn start(&mut self, vm: &mut Vm) -> VmResult<Option<(Value, Option<Source>)>> {
        vm.tick()?;
        self.skip_space();
        let start = self.pos;
        let sources = self.sources.as_ref().map_or(0, |all| all.pending.len());
        let value = match self.peek() {
            Some(0x7B) => {
                self.pos += 1;
                let object = vm
                    .heap
                    .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
                self.skip_space();
                let empty = self.peek() == Some(0x7D);
                let (key, name) = if empty {
                    (Key::Absent, None)
                } else {
                    self.key(vm)?
                };
                self.open.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
                self.open.push(Open::Object {
                    object,
                    key,
                    name,
                    sources,
                });
                if empty {
                    self.pos += 1;
                    return self.close(vm).map(Some);
                }
                return Ok(None);
            }
            Some(0x5B) => {
                self.pos += 1;
                self.open.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
                self.open.push(Open::Array {
                    start: self.values.len(),
                    sources,
                });
                self.skip_space();
                if self.peek() == Some(0x5D) {
                    self.pos += 1;
                    return self.close(vm).map(Some);
                }
                return Ok(None);
            }
            Some(0x22) => {
                let text = self.string(vm)?;
                vm.alloc_string_value(text)?
            }
            Some(0x2D | 0x30..=0x39) => self.number(vm)?,
            _ => self.literal(vm)?,
        };
        let source = match &mut self.sources {
            Some(sources) => Some(Source::Primitive {
                place: sources.place(value)?,
                start,
                end: self.pos,
            }),
            None => None,
        };
        Ok(Some((value, source)))
    }

    /// Parses the name of a member and the colon after it. The name itself is kept if sources are
    /// recorded.
    fn key(&mut self, vm: &mut Vm) -> VmResult<(Key, Option<JsStr>)> {
        self.skip_space();
        if self.peek() != Some(0x22) {
            return Err(self.error(vm));
        }
        let name = self.string(vm)?;
        let kept = match self.sources {
            Some(_) => Some(name.try_clone().ok_or(Exn::OUT_OF_MEMORY)?),
            None => None,
        };
        let key = vm.text_key(name)?;
        self.expect(vm, b':')?;
        Ok((key, kept))
    }

    /// Finishes the innermost container.
    fn close(&mut self, vm: &mut Vm) -> VmResult<(Value, Option<Source>)> {
        match self.open.pop() {
            Some(Open::Array { start, sources }) => {
                // The elements are known now, so the array gets its exact size.
                let array = vm
                    .heap
                    .alloc_object(Value::object(vm.realm.array_proto), Kind::Array)?;
                if self.values.len() > start {
                    vm.heap
                        .save_elements(array, &self.values[start..], &[], 0)?;
                    self.values.truncate(start);
                }
                let array = Value::object(array);
                let source = match &mut self.sources {
                    Some(all) => {
                        let place = all.place(array)?;
                        let (first, count) = all.close(sources)?;
                        Some(Source::Array {
                            place,
                            first,
                            count,
                        })
                    }
                    None => None,
                };
                Ok((array, source))
            }
            Some(Open::Object {
                object, sources, ..
            }) => {
                let object = Value::object(object);
                let source = match &mut self.sources {
                    Some(all) => {
                        let place = all.place(object)?;
                        let (first, count) = all.close(sources)?;
                        Some(Source::Object {
                            place,
                            first,
                            count,
                        })
                    }
                    None => None,
                };
                Ok((object, source))
            }
            None => Err(Exn(&Failure::Internal("no open JSON container"))),
        }
    }

    fn literal(&mut self, vm: &mut Vm) -> VmResult<Value> {
        for (word, value) in [
            ("true", Value::bool(true)),
            ("false", Value::bool(false)),
            ("null", Value::NULL),
        ] {
            let rest = self.units[self.pos..].iter().map(|&unit| unit.into());
            if rest.take(word.len()).eq(word.bytes().map(u16::from)) {
                self.pos += word.len();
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
            .map(|&unit| char::from(unit.into() as u8))
            .collect();
        match text.parse::<f64>() {
            Ok(number) => Ok(Value::number(number)),
            Err(_) => Err(self.error(vm)),
        }
    }

    /// Parses a string literal, returning its text with escapes resolved.
    fn string(&mut self, vm: &mut Vm) -> VmResult<JsStr> {
        self.pos += 1;
        let rest = &self.units[self.pos..];
        let plain = rest
            .iter()
            .position(|&unit| matches!(unit.into(), 0x00..=0x1F | 0x22 | 0x5C))
            .unwrap_or(rest.len());
        self.pos += plain;
        if self.peek() == Some(0x22) {
            self.pos += 1;
            return Ok(U::text(&rest[..plain]));
        }
        let mut out = TextBuilder::new();
        append(&U::text(&rest[..plain]), &mut out)?;
        loop {
            let Some(unit) = self.peek() else {
                return Err(self.error(vm));
            };
            self.pos += 1;
            match unit {
                0x22 => return out.finish().ok_or(Exn::OUT_OF_MEMORY),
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
                    out.push_unit(resolved).ok_or(Exn::OUT_OF_MEMORY)?;
                }
                _ => out.push_unit(unit).ok_or(Exn::OUT_OF_MEMORY)?,
            }
        }
    }
}

/// JSON.parse for `text`.
pub(crate) fn parse(vm: &mut Vm, text: &JsStr) -> VmResult<Value> {
    Ok(parse_with_sources(vm, text, None)?.0)
}

/// JSON.parse for `text`. The source of the parsed value is recorded in `sources` when there is one.
fn parse_with_sources(
    vm: &mut Vm,
    text: &JsStr,
    sources: Option<Sources>,
) -> VmResult<(Value, Option<Source>, Sources)> {
    match text {
        JsStr::Latin1(bytes) => parse_units(vm, bytes, sources),
        JsStr::Utf16(units) => parse_units(vm, units, sources),
    }
}

fn parse_units<U: Unit>(
    vm: &mut Vm,
    units: &[U],
    sources: Option<Sources>,
) -> VmResult<(Value, Option<Source>, Sources)> {
    let mut parser = Parser {
        units,
        pos: 0,
        sources,
        values: Vec::new(),
        open: Vec::new(),
    };
    let (value, source) = parser.value(vm)?;
    parser.skip_space();
    if parser.pos != units.len() {
        return Err(parser.error(vm));
    }
    Ok((value, source, parser.sources.unwrap_or_default()))
}

/// The source of `holder`'s member `key`, when `source` describes `holder` as it was parsed. The
/// parsed values are the roots from `places`.
fn member_source(
    vm: &Vm,
    source: Option<Source>,
    all: &Sources,
    places: usize,
    holder: Value,
    key: Key,
) -> VmResult<Option<Source>> {
    let members = |first: usize, count: usize| all.members.get(first..first + count);
    match (source, key) {
        (
            Some(Source::Array {
                place,
                first,
                count,
            }),
            Key::Index(index),
        ) if vm.native_roots[places + place] == holder => Ok(members(first, count)
            .and_then(|members| members.get(index as usize))
            .map(|member| member.1)),
        (
            Some(Source::Object {
                place,
                first,
                count,
            }),
            _,
        ) if vm.native_roots[places + place] == holder => {
            let name = key_text(vm, key)?;
            let mut members = members(first, count).unwrap_or_default().iter().rev();
            let found = members.find(|(member, _)| member.as_ref() == Some(&name));
            Ok(found.map(|member| member.1))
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
    text: &JsStr,
    source: Option<Source>,
    all: &Sources,
) -> VmResult<Value> {
    vm.check_native_stack()?;
    vm.collect_between();
    let value = vm.get_by_key(vm.native_roots[holder], key)?;
    let mut unchanged = None;
    if let Some(Source::Primitive { place, start, end }) = source {
        if vm.same_value(value, vm.native_roots[at + 1 + place])? {
            unchanged = Some(start..end);
        }
    }
    let place = vm.native_roots.len();
    vm.native_roots
        .try_reserve(1)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    vm.native_roots.push(value);
    if let Some(object) = value.as_object() {
        let keys: Vec<Key> = if crate::builtins::is_array_value(vm, value)? {
            (0..length_of(vm, value)?).map(Key::Index).collect()
        } else {
            enumerable_keys(vm, object)?
        };
        vm.root_keys(&keys)?;
        for child in keys {
            vm.tick()?;
            let child_source =
                member_source(vm, source, all, at + 1, vm.native_roots[place], child)?;
            let revived = internalize(vm, at, place, child, text, child_source, all)?;
            let value = vm.native_roots[place];
            let object = value
                .as_object()
                .ok_or(Exn(&Failure::Internal("JSON holder")))?;
            if revived.is_undefined() {
                let name = key_value(vm, child)?;
                vm.delete_property(value, name)?;
            } else {
                vm.define_property(object, child, data(revived))?;
            }
        }
        vm.native_roots.truncate(place + 1);
    }
    let context = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    if let Some(span) = unchanged {
        let source_name = vm.alloc_string_value(JsStr::from_str_lossless("source"))?;
        let source_key = vm.property_key(source_name, true)?;
        let source_text = text.slice(span.start, span.end).ok_or(Exn::OUT_OF_MEMORY)?;
        let source_text = vm.alloc_string_value(source_text)?;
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
    // The values that it makes are part of the heap, which checks for itself.
    let text = vm.coerce_text(args.first().copied().unwrap_or(Value::UNDEFINED), 0)?;
    let reviver = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !vm.is_callable(reviver) {
        return parse(vm, &text);
    }
    let (value, source, mut all) = parse_with_sources(vm, &text, Some(Sources::default()))?;
    let holder = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let empty = vm.alloc_string_value(JsStr::from_str_lossless(""))?;
    let key = vm.property_key(empty, true)?;
    vm.define_property(holder, key, data(value))?;
    let mut roots = vec![reviver];
    roots.append(&mut all.places);
    roots.push(Value::object(holder));
    vm.with_roots_and_names(&roots, |vm, at| {
        let holder = at + roots.len() - 1;
        internalize(vm, at, holder, key, &text, source, &all)
    })
}

fn append_unicode_escape(unit: u16, out: &mut TextBuilder) -> Option<()> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digit = |shift: u16| HEX[usize::from(unit >> shift & 15)];
    out.push_bytes(&[b'\\', b'u', digit(12), digit(8), digit(4), digit(0)])
}

/// Appends a unit that a JSON string literal cannot have as it is.
fn append_escape(unit: u16, out: &mut TextBuilder) -> Option<()> {
    let short = match unit {
        0x22 => b'"',
        0x5C => b'\\',
        0x08 => b'b',
        0x0C => b'f',
        0x0A => b'n',
        0x0D => b'r',
        0x09 => b't',
        _ => return append_unicode_escape(unit, out),
    };
    out.push_bytes(&[b'\\', short])
}

/// Appends `text` as a JSON string literal. Lone surrogates are escaped, as the well-formed
/// JSON.stringify asks.
fn append_quoted(text: &JsStr, out: &mut TextBuilder) -> Option<()> {
    out.push_bytes(b"\"")?;
    match text {
        JsStr::Latin1(bytes) => {
            let mut rest: &[u8] = bytes;
            while let Some(at) = rest
                .iter()
                .position(|&byte| byte < 0x20 || byte == b'"' || byte == b'\\')
            {
                out.push_bytes(&rest[..at])?;
                append_escape(u16::from(rest[at]), out)?;
                rest = &rest[at + 1..];
            }
            out.push_bytes(rest)?;
        }
        JsStr::Utf16(units) => {
            let mut index = 0;
            while let Some(&unit) = units.get(index) {
                index += 1;
                match (unit, units.get(index)) {
                    (0x00..=0x1F | 0x22 | 0x5C, _) => append_escape(unit, out)?,
                    (0xD800..=0xDBFF, Some(&low @ 0xDC00..=0xDFFF)) => {
                        out.push_unit(unit)?;
                        out.push_unit(low)?;
                        index += 1;
                    }
                    (0xD800..=0xDFFF, _) => append_unicode_escape(unit, out)?,
                    _ => out.push_unit(unit)?,
                }
            }
        }
    }
    out.push_bytes(b"\"")
}

/// Appends ASCII text.
fn append_ascii(text: &[u8], out: &mut TextBuilder) -> VmResult<()> {
    out.push_bytes(text).ok_or(Exn::OUT_OF_MEMORY)
}

/// Appends `text` as it is.
fn append(text: &JsStr, out: &mut TextBuilder) -> VmResult<()> {
    out.push(text).ok_or(Exn::OUT_OF_MEMORY)
}

/// The state of one JSON.stringify call.
struct Serializer {
    /// The place in the roots of the replacer, which is undefined when there is none.
    replacer: usize,
    /// The places in the roots of the objects being serialized. Their keys follow them there.
    open: Vec<usize>,
    property_list: Option<Vec<Key>>,
    gap: JsStr,
    /// How many times the gap comes before a member.
    depth: usize,
    /// The key `toJSON`.
    to_json: Atom,
}

impl Serializer {
    /// SerializeJSONProperty: writes `holder[key]` to `out`. Returns false when the value has no
    /// JSON form, such as undefined or a function.
    fn property(
        &mut self,
        vm: &mut Vm,
        holder: Value,
        key: Key,
        out: &mut TextBuilder,
    ) -> VmResult<bool> {
        vm.check_native_stack()?;
        let mut value = vm.get_by_key(holder, key)?;
        if value.as_object().is_some() || value.is_bigint() {
            let to_json = vm.get_by_key(value, Key::Atom(self.to_json))?;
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
                append(&text, out)?;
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
            append_ascii(b"null", out)?;
            return Ok(true);
        }
        if let Some(flag) = value.as_bool() {
            append_ascii(if flag { b"true" } else { b"false" }, out)?;
            return Ok(true);
        }
        if let Some(text) = value.as_string() {
            append_quoted(vm.heap.flat(text)?, out).ok_or(Exn::OUT_OF_MEMORY)?;
            return Ok(true);
        }
        if value.is_bigint() {
            return Err(vm.throw_error(
                crate::vm::ErrorKind::Type,
                "Do not know how to serialize a BigInt",
            ));
        }
        if let Some(number) = value.as_number() {
            if number.is_finite() {
                append(&JsStr::from_number(number), out)?;
            } else {
                append_ascii(b"null", out)?;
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
        let mut open = self.open.iter();
        if open.any(|&place| vm.native_roots[place] == object) {
            return Err(vm.throw_error(ErrorKind::Type, "Converting circular structure to JSON"));
        }
        vm.native_roots
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        let place = vm.native_roots.len();
        vm.native_roots.push(object);
        self.open.push(place);
        Ok(place)
    }

    /// Prefix one emitted member. No per-member output buffers are retained.
    fn member_prefix(&self, wrote_any: bool, out: &mut TextBuilder) -> VmResult<()> {
        if wrote_any {
            append_ascii(b",", out)?;
        }
        if !self.gap.is_empty() {
            append_ascii(b"\n", out)?;
            self.indent(out)?;
        }
        Ok(())
    }

    fn indent(&self, out: &mut TextBuilder) -> VmResult<()> {
        (0..self.depth).try_for_each(|_| append(&self.gap, out))
    }

    /// Closes a container and goes back to the indentation outside it.
    fn finish(
        &mut self,
        vm: &mut Vm,
        wrote_any: bool,
        close: u8,
        out: &mut TextBuilder,
    ) -> VmResult<()> {
        self.depth -= 1;
        if wrote_any && !self.gap.is_empty() {
            append_ascii(b"\n", out)?;
            self.indent(out)?;
        }
        append_ascii(&[close], out)?;
        if let Some(place) = self.open.pop() {
            vm.native_roots.truncate(place);
        }
        Ok(())
    }

    fn object(&mut self, vm: &mut Vm, object: ObjRef, out: &mut TextBuilder) -> VmResult<()> {
        let place = self.enter(vm, Value::object(object))?;
        self.depth += 1;
        let keys = match &self.property_list {
            Some(list) => list.clone(),
            None => enumerable_keys(vm, object)?,
        };
        if self.property_list.is_none() {
            vm.root_keys(&keys)?;
        }
        append_ascii(b"{", out)?;
        let mut wrote_any = false;
        for key in keys {
            vm.collect_between();
            vm.charge_native_work(1)?;
            vm.check_text(out)?;
            let object = vm.native_roots[place];
            // The name is taken back when the value has no JSON form.
            let start = out.len();
            self.member_prefix(wrote_any, out)?;
            match key {
                Key::Atom(atom) => {
                    let name = vm.heap.atoms.name(atom);
                    append_quoted(
                        name.ok_or(Exn(&Failure::Internal("missing JSON key atom")))?,
                        out,
                    )
                }
                key => append_quoted(&key_text(vm, key)?, out),
            }
            .ok_or(Exn::OUT_OF_MEMORY)?;
            append_ascii(if self.gap.is_empty() { b":" } else { b": " }, out)?;
            if self.property(vm, object, key, out)? {
                wrote_any = true;
            } else {
                out.truncate(start);
            }
        }
        self.finish(vm, wrote_any, b'}', out)
    }

    fn array(&mut self, vm: &mut Vm, array: Value, out: &mut TextBuilder) -> VmResult<()> {
        let place = self.enter(vm, array)?;
        self.depth += 1;
        let length = length_of(vm, array)?;
        append_ascii(b"[", out)?;
        for index in 0..length {
            self.member_prefix(index != 0, out)?;
            // Array elements are always represented; undefined and functions
            // become null, so no temporary member Vec is needed.
            vm.collect_between();
            vm.charge_native_work(1)?;
            vm.check_text(out)?;
            let array = vm.native_roots[place];
            if !self.property(vm, array, Key::Index(index), out)? {
                append_ascii(b"null", out)?;
            }
        }
        self.finish(vm, length != 0, b']', out)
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
    let is_space = |unit: Option<u16>| matches!(unit, None | Some(0x09 | 0x0A | 0x0D | 0x20));
    if is_space(text.unit(0)) || is_space(text.unit(text.len() - 1)) {
        return Err(vm.throw_error(
            ErrorKind::Syntax,
            "JSON.rawJSON text must not be empty or start or end with whitespace",
        ));
    }
    if matches!(text.unit(0), Some(0x7B | 0x5B)) {
        return Err(vm.throw_error(
            ErrorKind::Syntax,
            "JSON.rawJSON text must be a JSON primitive",
        ));
    }
    parse(vm, &text)?;
    let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    let raw = vm.alloc_string_value(text)?;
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
        open: Vec::new(),
        property_list: None,
        gap: JsStr::Latin1(Default::default()),
        depth: 0,
        to_json: vm.heap.intern_str("toJSON")?,
    };
    if !vm.is_callable(replacer) && crate::builtins::is_array_value(vm, replacer)? {
        let mut keys: Vec<Key> = Vec::new();
        for index in 0..length_of(vm, replacer)? {
            vm.charge_native_work(1 + keys.len() as u64)?;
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
            let key = vm.text_key(text)?;
            if !keys.contains(&key) {
                vm.push_within(&mut keys, key)?;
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
            serializer.gap = JsStr::Latin1([b' '; 10][..count as usize].into());
        }
    } else if space.as_string().is_some() {
        let text = vm.coerce_js_string(space)?;
        let gap = text.slice(0, text.len().min(10));
        serializer.gap = gap.ok_or(Exn::OUT_OF_MEMORY)?;
    }
    let holder = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let empty = vm.alloc_string_value(JsStr::from_str_lossless(""))?;
    let key = vm.property_key(empty, true)?;
    vm.define_property(holder, key, data(value))?;
    vm.with_roots_and_names(&[replacer], |vm, at| {
        serializer.replacer = at;
        let mut out = TextBuilder::new();
        if serializer.property(vm, Value::object(holder), key, &mut out)? {
            vm.built_value(out)
        } else {
            Ok(Value::UNDEFINED)
        }
    })
}

#[cfg(test)]
mod quoted_string_regressions {
    use super::*;

    #[test]
    fn quoting_escapes_what_it_must() {
        let cases = [
            (
                JsStr::Latin1(vec![0x61, 0x0A, 0x22, 0x5C, 0xE9, 0x01].into()),
                "\"a\\n\\\"\\\\\u{e9}\\u0001\"",
            ),
            (
                JsStr::Utf16(vec![0xD83D, 0xDE00, 0xD800, 0x0061, 0x09, 0xDC00].into()),
                "\"\u{1F600}\\ud800a\\t\\udc00\"",
            ),
        ];
        for (text, expected) in cases {
            let mut out = TextBuilder::new();
            append_quoted(&text, &mut out);
            assert_eq!(out.finish(), Some(JsStr::from_str_lossless(expected)));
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
        let mut out = TextBuilder::new();
        append_unicode_escape(0x0D8A, &mut out);
        assert_eq!(out.finish(), Some(JsStr::from_str_lossless("\\u0d8a")));
    }
}
