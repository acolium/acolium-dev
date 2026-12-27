//! RegExp objects and the built-in methods that use them, including the String methods that
//! dispatch to a pattern's Symbol methods.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use crate::builtins::{
    arg, data_descriptor, find_text, flat_text, iter_result, new_array, store_element,
    substring_value,
};
use crate::heap::{ATTR_DEFAULT, ATTR_WRITABLE, Atom, Kind, MAX_STRING_UNITS, names};
use crate::ops::Key;
use crate::regexp::{self, Captures, Compiled, Flags};
use crate::string::{FastHasher, JsStr, TextBuilder, to_uint32};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// A compiled pattern, shared by every RegExp object made from the same source and flags.
pub struct RegExpEntry {
    pub source: Vec<u16>,
    pub flags: Vec<u16>,
    pub compiled: Rc<Compiled>,
    /// Bytes charged to Heap::external for this entry's owned native payload.
    pub charged_bytes: usize,
    /// Index of the previous entry with the same fingerprint. Full UTF-16
    /// comparisons below still resolve collisions without changing semantics.
    pub next_same_hash: Option<u32>,
}

/// Hash a pair without copying either UTF-16 buffer. The cache always
/// checks both complete strings, so even an adversarial collision is safe.
pub(crate) fn pattern_hash(source: &[u16], flags: &[u16]) -> u64 {
    let mut hasher = FastHasher::default();
    source.hash(&mut hasher);
    flags.hash(&mut hasher);
    hasher.finish()
}

/// The largest index a string can have, 2^53 - 1.
const MAX_INDEX: f64 = 9_007_199_254_740_991.0;

fn units_of(vm: &mut Vm, value: Value) -> VmResult<Vec<u16>> {
    // A RegExp receives string primitives on its hot path. Read their
    // flattened UTF-16 units directly: coerce_js_string would first clone
    // the entire boxed string, only for us to allocate and copy it again.
    // Flattening is still charged by Heap, and no borrowed string survives
    // a subsequent VM allocation or user-observable coercion.
    if let Some(handle) = value.as_string() {
        let text = vm.heap.flat(handle)?;
        return copy_units(text);
    }
    let text = vm.coerce_js_string(value)?;
    copy_units(&text)
}

fn copy_units(text: &JsStr) -> VmResult<Vec<u16>> {
    let mut units = Vec::new();
    copy_units_to(text, &mut units)?;
    Ok(units)
}

/// `value` converted to a string, and the length of that.
fn text_len(vm: &mut Vm, value: Value) -> VmResult<(Value, usize)> {
    let text = vm.coerce_string_value(value)?;
    let string = text.as_string().ok_or(Exn::Internal("string conversion"))?;
    Ok((text, vm.heap.string_len(string)?))
}

/// Replaces `units` with those of a string.
fn copy_units_to(text: &JsStr, units: &mut Vec<u16>) -> VmResult<()> {
    units.clear();
    // Preserve a checked, fallible reservation for attacker-controlled input,
    // including widening Latin-1 to UTF-16 code units.
    units
        .try_reserve_exact(text.len())
        .map_err(|_| Exn::OutOfMemory)?;
    text.push_units_to(units);
    Ok(())
}

/// Clone script-controlled UTF-16 data without an infallible Vec allocation.
fn clone_units(units: &[u16]) -> VmResult<Vec<u16>> {
    let mut copy = Vec::new();
    copy.try_reserve_exact(units.len())
        .map_err(|_| Exn::OutOfMemory)?;
    copy.extend_from_slice(units);
    Ok(copy)
}

fn string_of(vm: &mut Vm, units: &[u16]) -> VmResult<Value> {
    vm.alloc_string_value(JsStr::from_units(units))
}

fn text_of(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// Whether a value is a RegExp object.
/// IsRegExp. A `Symbol.match` property that is not undefined decides by its truthiness, and a
/// RegExp object without one is a RegExp. The property is read with a full Get, so a getter's
/// error propagates.
pub fn is_regexp(vm: &mut Vm, value: Value) -> VmResult<bool> {
    if value.as_object().is_none() {
        return Ok(false);
    }
    let matcher = vm.get_by_key(value, Key::Atom(names::MATCH))?;
    if !matcher.is_undefined() {
        return vm.to_boolean(matcher);
    }
    Ok(entry_of(vm, value)?.is_some())
}

/// A capture range of [`RegExpStatics`] that holds no match, read as the empty string.
const NO_RANGE: (u32, u32) = (u32::MAX, u32::MAX);

/// The legacy static properties of a realm's %RegExp% (Annex B, RegExp legacy features): the
/// last match of a RegExp with legacy features enabled. The match is kept as its subject and code
/// unit ranges, so a match allocates nothing more; a getter slices its string when it is read.
#[derive(Clone, Copy, Debug)]
pub struct RegExpStatics {
    /// [[RegExpInput]]: a string, or undefined for the initial empty string.
    pub input: Value,
    /// The string of the last match, or undefined before any.
    pub subject: Value,
    /// Whether [[RegExpInput]] holds a value. InvalidateLegacyRegExpStaticProperties empties
    /// every slot, and a getter of an empty slot throws.
    input_valid: bool,
    /// Whether the slots other than [[RegExpInput]] hold values.
    match_valid: bool,
    /// The range of the whole match.
    matched: (u32, u32),
    /// The ranges of groups 1 to 9.
    parens: [(u32, u32); 9],
    /// The range of the last group.
    last_paren: (u32, u32),
}

impl RegExpStatics {
    /// Every slot holds the empty string.
    pub const INITIAL: Self = Self {
        input: Value::UNDEFINED,
        subject: Value::UNDEFINED,
        input_valid: true,
        match_valid: true,
        matched: (0, 0),
        parens: [NO_RANGE; 9],
        last_paren: NO_RANGE,
    };
}

/// A legacy static property of %RegExp%.
#[derive(Clone, Copy, Debug)]
pub enum LegacySlot {
    Input,
    LastMatch,
    LastParen,
    LeftContext,
    RightContext,
    /// `$1` to `$9`, counted from zero.
    Paren(u8),
}

fn range_of(capture: Option<(usize, usize)>) -> (u32, u32) {
    match capture {
        Some((start, end)) => match (u32::try_from(start), u32::try_from(end)) {
            (Ok(start), Ok(end)) => (start, end),
            _ => NO_RANGE,
        },
        None => NO_RANGE,
    }
}

/// The realm of a RegExp object, and whether its legacy features are enabled.
fn legacy_realm(vm: &Vm, object: ObjRef) -> VmResult<Option<(u16, bool)>> {
    Ok(match vm.heap.object(object)?.kind {
        Kind::RegExp { realm, legacy, .. } => Some((realm, legacy)),
        _ => None,
    })
}

/// Clears [[LegacyFeaturesEnabled]] of a RegExp that a constructor other than %RegExp% of the
/// running realm allocated.
pub(crate) fn disable_legacy_features(vm: &mut Vm, regexp: Value) -> VmResult<()> {
    let Some(object) = regexp.as_object() else {
        return Ok(());
    };
    let record = vm.heap.object_mut(object)?;
    if let Kind::RegExp { index, realm, .. } = record.kind {
        record.kind = Kind::RegExp {
            index,
            realm,
            legacy: false,
        };
    }
    Ok(())
}

/// The tail of RegExpBuiltinExec after a match: UpdateLegacyRegExpStaticProperties when the RegExp
/// belongs to the running realm and has legacy features, else InvalidateLegacyRegExpStaticProperties
/// in that realm. A RegExp of another realm leaves the statics alone. `subject` is the matched
/// string as a value, or undefined when the caller has only its code units.
fn record_legacy_match(
    vm: &mut Vm,
    object: ObjRef,
    subject: Value,
    input: &[u16],
    captures: &Captures,
) -> VmResult<()> {
    let Some((realm, legacy)) = legacy_realm(vm, object)? else {
        return Ok(());
    };
    if realm != vm.realm_id {
        return Ok(());
    }
    if !legacy {
        let statics = &mut vm.realm.regexp_statics;
        statics.input_valid = false;
        statics.match_valid = false;
        return Ok(());
    }
    let subject = if subject.as_string().is_some() {
        subject
    } else {
        string_of(vm, input)?
    };
    let mut parens = [NO_RANGE; 9];
    for (slot, capture) in parens.iter_mut().zip(captures.iter().skip(1)) {
        *slot = range_of(*capture);
    }
    let last_paren = match captures.len() {
        0 | 1 => NO_RANGE,
        count => range_of(captures[count - 1]),
    };
    vm.realm.regexp_statics = RegExpStatics {
        input: subject,
        subject,
        input_valid: true,
        match_valid: true,
        matched: range_of(captures[0]),
        parens,
        last_paren,
    };
    Ok(())
}

/// The TypeError of a legacy static property used with a receiver other than %RegExp% of the
/// accessor's realm, such as a subclass or another realm's %RegExp%.
fn check_legacy_receiver(vm: &mut Vm, this: Value) -> VmResult<()> {
    if this == Value::object(vm.realm.regexp_ctor) {
        Ok(())
    } else {
        Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp legacy static properties are only available on RegExp itself",
        ))
    }
}

/// GetLegacyRegExpStaticProperty: the getter of `RegExp.input`, `RegExp.lastMatch`, `RegExp.$1`
/// and the other legacy static properties.
pub fn legacy_get(vm: &mut Vm, this: Value, slot: LegacySlot) -> VmResult<Value> {
    check_legacy_receiver(vm, this)?;
    let statics = vm.realm.regexp_statics;
    let valid = match slot {
        LegacySlot::Input => statics.input_valid,
        _ => statics.match_valid,
    };
    if !valid {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp legacy static properties were invalidated by a RegExp without legacy features",
        ));
    }
    let (start, end) = match slot {
        LegacySlot::Input => {
            return if statics.input.is_undefined() {
                string_of(vm, &[])
            } else {
                Ok(statics.input)
            };
        }
        LegacySlot::LastMatch => statics.matched,
        LegacySlot::LastParen => statics.last_paren,
        LegacySlot::LeftContext => (0, statics.matched.0),
        LegacySlot::RightContext => (statics.matched.1, u32::MAX - 1),
        LegacySlot::Paren(index) => statics
            .parens
            .get(usize::from(index))
            .copied()
            .unwrap_or(NO_RANGE),
    };
    if (start, end) == NO_RANGE || statics.subject.is_undefined() {
        return string_of(vm, &[]);
    }
    let units = units_of(vm, statics.subject)?;
    let end = (end as usize).min(units.len());
    let start = (start as usize).min(end);
    string_of(vm, &units[start..end])
}

/// SetLegacyRegExpStaticProperty: the setter of `RegExp.input` and `RegExp.$_`.
pub fn legacy_input_set(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    check_legacy_receiver(vm, this)?;
    let value = vm.coerce_string_value(arg(args, 0))?;
    let statics = &mut vm.realm.regexp_statics;
    statics.input = value;
    statics.input_valid = true;
    Ok(Value::UNDEFINED)
}

/// The entry index of a RegExp object, or `None` for any other value.
fn entry_of(vm: &Vm, value: Value) -> VmResult<Option<usize>> {
    let Some(object) = value.as_object() else {
        return Ok(None);
    };
    Ok(match vm.heap.object(object)?.kind {
        Kind::RegExp { index, .. } => Some(index as usize),
        _ => None,
    })
}

/// The entry index of a RegExp receiver, or the TypeError a RegExp method throws for another one.
fn receiver_entry(vm: &mut Vm, this: Value, method: &str) -> VmResult<usize> {
    match entry_of(vm, this)? {
        Some(index) => Ok(index),
        None => {
            let message = format!("RegExp.prototype.{method} called on incompatible receiver");
            Err(vm.throw_error(ErrorKind::Type, &message))
        }
    }
}

/// Materialize another RegExp referencing an already compiled cache entry.
/// Its own lastIndex is freshly initialized; the compiled program is immutable.
fn instantiate(vm: &mut Vm, index: u32, proto: ObjRef) -> VmResult<ObjRef> {
    let object = vm.heap.alloc_object(
        Value::object(proto),
        Kind::RegExp {
            index,
            realm: vm.realm_id,
            legacy: true,
        },
    )?;
    let last_index = vm.regexp_last_index_atom()?;
    vm.heap
        .add_property_with(object, last_index, Value::number(0.0), ATTR_WRITABLE)?;
    Ok(object)
}

/// Creates a RegExp object from a pattern and flags, both given as values. Equal sources and
/// flags share one compiled pattern.
pub fn create(vm: &mut Vm, pattern: Value, flags: Value, proto: ObjRef) -> VmResult<Value> {
    let source = if pattern.is_undefined() {
        Vec::new()
    } else {
        units_of(vm, pattern)?
    };
    let flag_units = if flags.is_undefined() {
        Vec::new()
    } else {
        units_of(vm, flags)?
    };
    create_units(vm, source, flag_units, proto)
}

/// Once source and flags have been converted to UTF-16, keep them in native
/// buffers through compilation. RegExp-from-RegExp with explicit flags can
/// reuse this path without allocating two temporary heap strings.
fn create_units(
    vm: &mut Vm,
    source: Vec<u16>,
    flag_units: Vec<u16>,
    proto: ObjRef,
) -> VmResult<Value> {
    let Some(parsed) = Flags::parse(&flag_units) else {
        let message = format!(
            "Invalid flags supplied to RegExp constructor '{}'",
            text_of(&flag_units)
        );
        return Err(vm.throw_error(ErrorKind::Syntax, &message));
    };
    // A hash-only index avoids retaining a second copy of every source and
    // flags buffer, and avoids allocating lookup keys on repeated RegExp calls.
    // Hash collisions form short chains; equality always checks both strings.
    let fingerprint = pattern_hash(&source, &flag_units);
    let mut candidate = vm.regexp_lookup.get(&fingerprint).copied();
    let mut found = None;
    while let Some(index) = candidate {
        let entry = vm
            .regexp_entries
            .get(index as usize)
            .ok_or(Exn::Internal("bad regexp cache chain"))?;
        if entry.source == source && entry.flags == flag_units {
            found = Some(index);
            break;
        }
        candidate = entry.next_same_hash;
    }
    let (index, new_entry) = match found {
        Some(index) => (index, None),
        None => {
            // Groups are parsed by recursion, up to a depth of its own.
            vm.check_native_stack_half()?;
            let compiled = match regexp::compile(&source, parsed) {
                Ok(compiled) => compiled,
                Err(message) => {
                    let text = format!(
                        "Invalid regular expression: /{}/{}: {message}",
                        text_of(&source),
                        text_of(&flag_units)
                    );
                    return Err(vm.throw_error(ErrorKind::Syntax, &text));
                }
            };
            let index = u32::try_from(vm.regexp_entries.len()).map_err(|_| Exn::OutOfMemory)?;
            // Reserve both native tables before publishing an index. A failed
            // growth must not leave a dangling lookup, and script-controlled
            // pattern churn must report VM OOM instead of an allocator panic.
            vm.regexp_entries
                .try_reserve(1)
                .map_err(|_| Exn::OutOfMemory)?;
            vm.regexp_lookup
                .try_reserve(1)
                .map_err(|_| Exn::OutOfMemory)?;
            let compiled = Rc::new(compiled);
            let charged_bytes = compiled
                .native_payload_bytes()
                .and_then(|bytes| {
                    bytes.checked_add(source.capacity().checked_mul(core::mem::size_of::<u16>())?)
                })
                .and_then(|bytes| {
                    bytes.checked_add(
                        flag_units
                            .capacity()
                            .checked_mul(core::mem::size_of::<u16>())?,
                    )
                })
                .and_then(|bytes| bytes.checked_add(core::mem::size_of::<RegExpEntry>()))
                .ok_or(Exn::OutOfMemory)?;
            // Charge the native allocation before publishing its cache index.
            // Unsuccessful object/lastIndex initialization releases the charge.
            vm.heap.charge_external(charged_bytes)?;
            (
                index,
                Some(RegExpEntry {
                    source,
                    flags: flag_units,
                    compiled,
                    charged_bytes,
                    next_same_hash: vm.regexp_lookup.get(&fingerprint).copied(),
                }),
            )
        }
    };
    let initialized = instantiate(vm, index, proto);
    let object = match initialized {
        Ok(object) => object,
        Err(error) => {
            if let Some(entry) = &new_entry {
                vm.heap.release_external(entry.charged_bytes);
            }
            return Err(error);
        }
    };
    if let Some(entry) = new_entry {
        // Both tables were reserved before object allocation. No fallible
        // operation remains between publishing the index and returning it.
        vm.regexp_entries.push(entry);
        vm.regexp_lookup.insert(fingerprint, index);
    }
    Ok(Value::object(object))
}

/// The RegExp constructor, which also accepts a RegExp as its pattern. Called as a function, a
/// pattern that is a RegExp with %RegExp% as its `constructor` is returned as it is.
pub fn constructor(vm: &mut Vm, args: &[Value], proto: ObjRef, construct: bool) -> VmResult<Value> {
    let pattern = arg(args, 0);
    let flags = arg(args, 1);
    let pattern_is_regexp = is_regexp(vm, pattern)?;
    if !construct && flags.is_undefined() && pattern_is_regexp {
        let constructor_atom = vm.heap.intern_str("constructor")?;
        let pattern_constructor = vm.get_named_uncached(pattern, constructor_atom)?;
        if pattern_constructor == Value::object(vm.realm.regexp_ctor) {
            return Ok(pattern);
        }
    }
    if let Some(index) = entry_of(vm, pattern)? {
        if flags.is_undefined() {
            // Copying an existing RegExp with unchanged flags must not clone
            // source/flags into temporary strings and rehash/recompile them.
            // is_regexp above already performed the observable @@match Get.
            if vm.regexp_entries.get(index).is_none() {
                return Err(Exn::Internal("bad regexp entry"));
            }
            let index = u32::try_from(index).map_err(|_| Exn::Internal("bad regexp entry"))?;
            let proto = prototype_from_new_target(vm, proto)?;
            return Ok(Value::object(instantiate(vm, index, proto)?));
        }
        let source = clone_units(&vm.regexp_entries[index].source)?;
        let proto = prototype_from_new_target(vm, proto)?;
        let flag_units = units_of(vm, flags)?;
        return create_units(vm, source, flag_units, proto);
    }
    if pattern_is_regexp {
        // A RegExp-like object supplies its `source`, and its `flags` when none are passed.
        let source_atom = vm.heap.intern_str("source")?;
        let source = vm.get_named_uncached(pattern, source_atom)?;
        let flags = if flags.is_undefined() {
            vm.get_named_uncached(pattern, names::FLAGS)?
        } else {
            flags
        };
        let proto = prototype_from_new_target(vm, proto)?;
        return create(vm, source, flags, proto);
    }
    // RegExpAlloc reads the prototype before the pattern and flags become strings.
    let proto = prototype_from_new_target(vm, proto)?;
    create(vm, pattern, flags, proto)
}

/// The Annex B `RegExp.prototype.compile`: reinitializes a RegExp object in place with a new
/// pattern and flags, or with those of another RegExp (B.2.4.1).
pub fn compile(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    receiver_entry(vm, this, "compile")?;
    let object = this.as_object().ok_or(Exn::Internal("regexp receiver"))?;
    let (realm, legacy) = legacy_realm(vm, object)?.ok_or(Exn::Internal("regexp receiver"))?;
    if realm != vm.realm_id {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype.compile called on a RegExp of another realm",
        ));
    }
    if !legacy {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype.compile called on a RegExp without legacy features",
        ));
    }
    let pattern = arg(args, 0);
    let flags = arg(args, 1);
    let proto = vm.realm.regexp_proto;
    // RegExpInitialize compiles the new pattern before it changes the object, so a SyntaxError
    // leaves the object as it was.
    let compiled = if let Some(index) = entry_of(vm, pattern)? {
        if !flags.is_undefined() {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "RegExp.prototype.compile: flags must be undefined for a RegExp pattern",
            ));
        }
        let entry = vm
            .regexp_entries
            .get(index)
            .ok_or(Exn::Internal("bad regexp entry"))?;
        let (source, flag_units) = (clone_units(&entry.source)?, clone_units(&entry.flags)?);
        create_units(vm, source, flag_units, proto)?
    } else {
        create(vm, pattern, flags, proto)?
    };
    let index = match entry_of(vm, compiled)? {
        Some(index) => u32::try_from(index).map_err(|_| Exn::Internal("bad regexp entry"))?,
        None => return Err(Exn::Internal("compiled regexp")),
    };
    vm.heap.object_mut(object)?.kind = Kind::RegExp {
        index,
        realm,
        legacy,
    };
    set_last_index(vm, object, 0)?;
    Ok(this)
}

/// ToLength(Get(R, "lastIndex")).
fn last_index(vm: &mut Vm, object: ObjRef) -> VmResult<usize> {
    let atom = vm.regexp_last_index_atom()?;
    let value = vm.get_named_uncached(Value::object(object), atom)?;
    to_length_value(vm, value)
}

/// Set(R, "lastIndex", value, true): a read-only lastIndex refuses the write, which throws.
fn set_last_index(vm: &mut Vm, object: ObjRef, value: usize) -> VmResult<()> {
    let atom = vm.regexp_last_index_atom()?;
    vm.set_named_throwing(Value::object(object), atom, Value::number(value as f64))
}

/// The match RegExpBuiltinExec finds, with lastIndex read and updated as the spec requires.
/// Runs a compiled pattern. When the matcher cannot decide the answer, the result is a RangeError
/// rather than a wrong match.
fn run_exec(
    vm: &mut Vm,
    compiled: &Compiled,
    input: &[u16],
    start: usize,
    sticky: bool,
) -> VmResult<Option<Captures>> {
    let mut interrupted = None;
    let result = compiled.exec(
        input,
        start,
        sticky,
        &mut |units| match vm.charge_native_work(units) {
            Ok(()) => true,
            Err(error) => {
                interrupted = Some(error);
                false
            }
        },
    );
    if let Some(error) = interrupted {
        return Err(error);
    }
    result.map_err(|_| vm.throw_error(ErrorKind::Range, "Regular expression is too complex"))
}

/// RegExpBuiltinExec up to its result. `subject` is the input as a string value when the caller
/// has one, else undefined.
fn exec_captures(
    vm: &mut Vm,
    object: ObjRef,
    input: &[u16],
    subject: Value,
) -> VmResult<Option<(Captures, Rc<Compiled>)>> {
    // lastIndex is read first: its conversion may run `compile`, which replaces the pattern and
    // flags the match then uses.
    let raw = last_index(vm, object)?;
    let index = entry_of(vm, Value::object(object))?.ok_or(Exn::Internal("regexp receiver"))?;
    let compiled = Rc::clone(&vm.regexp_entries[index].compiled);
    let flags = compiled.flags;
    let tracks_index = flags.global || flags.sticky;
    let mut start = if tracks_index { raw } else { 0 };
    // An index inside a surrogate pair is an index of the character that the pair is.
    let is_pair = |at: usize| {
        input.get(at).is_some_and(|unit| unit & 0xFC00 == 0xDC00)
            && input[at - 1] & 0xFC00 == 0xD800
    };
    if flags.full_unicode() && start > 0 && is_pair(start) {
        start -= 1;
    }
    let found = if start > input.len() {
        None
    } else {
        run_exec(vm, &compiled, input, start, flags.sticky)?
    };
    match found {
        Some(captures) => {
            if tracks_index {
                let end = captures[0].map_or(start, |(_, end)| end);
                set_last_index(vm, object, end)?;
            }
            record_legacy_match(vm, object, subject, input, &captures)?;
            Ok(Some((captures, compiled)))
        }
        None => {
            if tracks_index {
                set_last_index(vm, object, 0)?;
            }
            Ok(None)
        }
    }
}

fn set_data(vm: &mut Vm, target: ObjRef, name: &str, value: Value) -> VmResult<()> {
    let name = vm.alloc_string_value(JsStr::from_str_lossless(name))?;
    let key = vm.property_key(name, true)?;
    vm.define_property(target, key, data_descriptor(value, ATTR_DEFAULT))?;
    Ok(())
}

/// The string of a capture in `input`, whose string value is `text`, or undefined.
fn capture_value(
    vm: &mut Vm,
    text: Value,
    input: &[u16],
    capture: Option<(usize, usize)>,
) -> VmResult<Value> {
    match (capture, text.as_string()) {
        (Some((start, end)), Some(text)) => {
            vm.heap.flat(text)?;
            substring_value(vm, text, start, end)
        }
        (Some((start, end)), None) => string_of(vm, &input[start..end]),
        (None, _) => Ok(Value::UNDEFINED),
    }
}

/// The `groups` object of a match, or undefined when the pattern names no group.
fn groups_object(
    vm: &mut Vm,
    compiled: &Compiled,
    captures: &Captures,
    input_value: Value,
    input: &[u16],
) -> VmResult<Value> {
    if compiled.names.is_empty() {
        return Ok(Value::UNDEFINED);
    }
    let groups = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    for (name, indices) in &compiled.names {
        let capture = indices.iter().find_map(|&group| captures[group]);
        let value = capture_value(vm, input_value, input, capture)?;
        set_data(vm, groups, name, value)?;
    }
    Ok(Value::object(groups))
}

/// The array RegExpBuiltinExec returns for a match.
fn match_result(
    vm: &mut Vm,
    compiled: &Compiled,
    captures: &Captures,
    input_value: Value,
    input: &[u16],
) -> VmResult<Value> {
    let array = new_array(vm)?;
    for (group, capture) in captures.iter().enumerate() {
        let value = capture_value(vm, input_value, input, *capture)?;
        store_element(vm, array, group as u32, value)?;
    }
    let index = captures[0].map_or(0, |(start, _)| start);
    let groups = groups_object(vm, compiled, captures, input_value, input)?;
    // The array is new, so nothing is there to be redefined.
    for (name, value) in [
        (names::INDEX, Value::number(index as f64)),
        (names::INPUT, input_value),
        (names::GROUPS, groups),
    ] {
        vm.heap.add_property(array, name, value)?;
    }
    if compiled.flags.has_indices {
        let indices = indices_array(vm, compiled, captures)?;
        set_data(vm, array, "indices", indices)?;
    }
    Ok(Value::object(array))
}

/// The `indices` array of a match under the `d` flag: each group's start and end, or undefined.
fn indices_array(vm: &mut Vm, compiled: &Compiled, captures: &Captures) -> VmResult<Value> {
    let array = new_array(vm)?;
    for (group, capture) in captures.iter().enumerate() {
        let pair = index_pair(vm, *capture)?;
        store_element(vm, array, group as u32, pair)?;
    }
    let groups = if compiled.names.is_empty() {
        Value::UNDEFINED
    } else {
        let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
        for (name, indices) in &compiled.names {
            let capture = indices.iter().find_map(|&group| captures[group]);
            let pair = index_pair(vm, capture)?;
            set_data(vm, object, name, pair)?;
        }
        Value::object(object)
    };
    set_data(vm, array, "groups", groups)?;
    Ok(Value::object(array))
}

/// The `[start, end]` pair of a capture, in code units, or undefined when the group did not match.
fn index_pair(vm: &mut Vm, capture: Option<(usize, usize)>) -> VmResult<Value> {
    let Some((start, end)) = capture else {
        return Ok(Value::UNDEFINED);
    };
    let pair = new_array(vm)?;
    store_element(vm, pair, 0, Value::number(start as f64))?;
    store_element(vm, pair, 1, Value::number(end as f64))?;
    Ok(Value::object(pair))
}

/// RegExp.prototype.exec.
pub fn exec(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    receiver_entry(vm, this, "exec")?;
    let object = this.as_object().ok_or(Exn::Internal("regexp receiver"))?;
    let argument = arg(args, 0);
    let input_value = vm.coerce_string_value(argument)?;
    let input = take_subject(vm, input_value)?;
    let result = match exec_captures(vm, object, &input, input_value) {
        // The result's `input` is the converted string, not the argument, which may be an object.
        Ok(Some((captures, compiled))) => {
            let more = compiled.flags.global || compiled.flags.sticky;
            let result = match_result(vm, &compiled, &captures, input_value, &input);
            keep_subject(vm, input_value, input, more);
            return result;
        }
        Ok(None) => Ok(Value::NULL),
        Err(error) => Err(error),
    };
    keep_subject(vm, input_value, input, false);
    result
}

/// The most code units of a buffer that is kept for any later match.
const MAX_KEPT_INPUT: usize = 1024;

/// The units of `subject`, a string. The buffer is out of the VM until [`keep_subject`], as
/// reading `lastIndex` may run a script that matches.
fn take_subject(vm: &mut Vm, subject: Value) -> VmResult<Vec<u16>> {
    let Some(string) = subject.as_string() else {
        return Err(Exn::Internal("a subject that is not a string"));
    };
    let mut input = core::mem::take(&mut vm.regexp_input);
    let known = core::mem::replace(&mut vm.regexp_subject, Value::UNDEFINED);
    if known != subject {
        copy_units_to(vm.heap.flat(string)?, &mut input)?;
    }
    Ok(input)
}

/// Keeps the units of `subject` for the next match in the same string, which is likely if `more`
/// is set. Otherwise only a small buffer stays.
fn keep_subject(vm: &mut Vm, subject: Value, input: Vec<u16>, more: bool) {
    if more || input.capacity() <= MAX_KEPT_INPUT {
        vm.regexp_input = input;
        vm.regexp_subject = subject;
    }
}

/// Forgets the string of the last match, which a collection may free or move.
pub(crate) fn forget_subject(vm: &mut Vm) {
    vm.regexp_subject = Value::UNDEFINED;
    if vm.regexp_input.capacity() > MAX_KEPT_INPUT {
        vm.regexp_input = Vec::new();
    }
}

/// RegExp.prototype.test: RegExpExec, through the receiver's own `exec`. A RegExp whose `exec` is
/// the original one is matched without building the result array.
pub fn test(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype.test called on a non-object",
        ));
    };
    let argument = arg(args, 0);
    let input_value = vm.coerce_string_value(argument)?;
    let method = vm.get_named_uncached(this, names::EXEC)?;
    if entry_of(vm, this)?.is_some()
        && crate::builtins::is_native_value(vm, method, crate::builtins::Native::RegExpExec)
    {
        let input = take_subject(vm, input_value)?;
        let found = exec_captures(vm, object, &input, input_value);
        let more = matches!(&found, Ok(Some((_, compiled)))
            if compiled.flags.global || compiled.flags.sticky);
        keep_subject(vm, input_value, input, more);
        return Ok(Value::bool(found?.is_some()));
    }
    let result = regexp_exec_with(vm, this, input_value, method)?;
    Ok(Value::bool(result != Value::NULL))
}

/// RegExp.prototype.toString.
/// RegExp.prototype.toString, which works on any object through its `source` and `flags`.
pub fn to_string(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype.toString called on a non-object",
        ));
    }
    let source_atom = vm.heap.intern_str("source")?;
    let source = vm.get_named_uncached(this, source_atom)?;
    let source = units_of(vm, source)?;
    let flags = vm.get_named_uncached(this, names::FLAGS)?;
    let flags = units_of(vm, flags)?;
    let mut text: Vec<u16> = Vec::with_capacity(source.len() + flags.len() + 2);
    text.push(u16::from(b'/'));
    text.extend_from_slice(&source);
    text.push(u16::from(b'/'));
    text.extend_from_slice(&flags);
    string_of(vm, &text)
}

/// EscapeRegExpPattern: the source as `source` shows it, with `/` and line terminators escaped.
/// A `/` in a character class does not end a literal, so it stays as it is.
fn escaped_source(source: &[u16]) -> Vec<u16> {
    if source.is_empty() {
        return "(?:)".encode_utf16().collect();
    }
    let mut out = Vec::new();
    let backslash = u16::from(b'\\');
    // Whether the previous unit is an unpaired backslash, which is already in the output.
    let mut escaped = false;
    let mut in_class = false;
    for &unit in source {
        let line_terminator = match unit {
            0x0A => Some("n"),
            0x0D => Some("r"),
            0x2028 => Some("u2028"),
            0x2029 => Some("u2029"),
            _ => None,
        };
        if !escaped {
            match unit {
                0x5B => in_class = true,
                0x5D => in_class = false,
                _ => {}
            }
            if line_terminator.is_some() || (unit == 0x2F && !in_class) {
                out.push(backslash);
            }
        }
        match line_terminator {
            Some(escape) => out.extend(escape.encode_utf16()),
            None => out.push(unit),
        }
        escaped = !escaped && unit == backslash;
    }
    out
}

/// The `source` getter.
pub fn source(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let index = match entry_of(vm, this)? {
        Some(index) => index,
        None if this == Value::object(vm.realm.regexp_proto) => {
            return string_of(vm, &"(?:)".encode_utf16().collect::<Vec<_>>());
        }
        None => {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "RegExp.prototype.source getter called on incompatible receiver",
            ));
        }
    };
    let escaped = escaped_source(&vm.regexp_entries[index].source);
    string_of(vm, &escaped)
}

/// The `flags` getter, which reads each flag in the order the spec lists them.
pub fn flags_getter(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype.flags getter called on non-object",
        ));
    };
    let mut text = String::new();
    for (letter, name) in [
        ('d', "hasIndices"),
        ('g', "global"),
        ('i', "ignoreCase"),
        ('m', "multiline"),
        ('s', "dotAll"),
        ('u', "unicode"),
        ('v', "unicodeSets"),
        ('y', "sticky"),
    ] {
        let atom = vm.heap.intern_str(name)?;
        let value = vm.get_named_uncached(Value::object(object), atom)?;
        if vm.to_boolean(value)? {
            text.push(letter);
        }
    }
    vm.alloc_string_value(JsStr::from_str_lossless(&text))
}

/// Each flag a getter reports.
#[derive(Clone, Copy)]
pub enum FlagName {
    Global,
    IgnoreCase,
    Multiline,
    DotAll,
    Unicode,
    UnicodeSets,
    Sticky,
    HasIndices,
}

/// The value of a flag getter: a boolean for a RegExp, undefined for the prototype itself, and a
/// TypeError for anything else.
fn flag_of(vm: &mut Vm, object: ObjRef, flag: FlagName) -> VmResult<Option<bool>> {
    let Some(index) = entry_of(vm, Value::object(object))? else {
        return Ok(None);
    };
    let flags = vm.regexp_entries[index].compiled.flags;
    Ok(Some(match flag {
        FlagName::Global => flags.global,
        FlagName::IgnoreCase => flags.ignore_case,
        FlagName::Multiline => flags.multiline,
        FlagName::DotAll => flags.dot_all,
        FlagName::Unicode => flags.unicode,
        FlagName::UnicodeSets => flags.unicode_sets,
        FlagName::Sticky => flags.sticky,
        FlagName::HasIndices => flags.has_indices,
    }))
}

/// A flag getter such as `global`.
pub fn flag_getter(vm: &mut Vm, this: Value, flag: FlagName, name: &str) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        let message = format!("RegExp.prototype.{name} getter called on non-object");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    };
    match flag_of(vm, object, flag)? {
        Some(value) => Ok(Value::bool(value)),
        None if object == vm.realm.regexp_proto => Ok(Value::UNDEFINED),
        None => {
            let message = format!("RegExp.prototype.{name} getter called on incompatible receiver");
            Err(vm.throw_error(ErrorKind::Type, &message))
        }
    }
}

/// [`advance`] in a string value.
fn advance_in(vm: &mut Vm, input: Value, index: usize, unicode: bool) -> VmResult<usize> {
    let text = flat_text(vm, input)?;
    let text = vm.heap.string(text)?;
    let pair = [text.unit(index), text.unit(index + 1)];
    Ok(match pair {
        [Some(first), Some(second)] => index + advance(&[first, second], 0, unicode),
        _ => index + 1,
    })
}

/// AdvanceStringIndex: the position after the character at `index`.
fn advance(input: &[u16], index: usize, unicode: bool) -> usize {
    if !unicode || index + 1 >= input.len() {
        return index + 1;
    }
    let first = input[index];
    let second = input[index + 1];
    if (0xD800..0xDC00).contains(&first) && (0xDC00..0xE000).contains(&second) {
        index + 2
    } else {
        index + 1
    }
}

/// A string being built from code units, bounded by the longest string the heap could hold. A
/// growth past the bound, or one the allocator refuses, marks it overflowed instead of aborting
/// the process; the builder then throws a RangeError.
struct BoundedUnits {
    units: Vec<u16>,
    limit: usize,
    overflowed: bool,
}

impl BoundedUnits {
    fn new(vm: &Vm) -> Self {
        Self {
            units: Vec::new(),
            limit: MAX_STRING_UNITS.min(vm.heap.stats().limit_bytes / 2),
            overflowed: false,
        }
    }

    fn extend(&mut self, more: &[u16]) {
        if self.overflowed {
            return;
        }
        let fits = self
            .units
            .len()
            .checked_add(more.len())
            .is_some_and(|len| len <= self.limit);
        if !fits || self.units.try_reserve(more.len()).is_err() {
            self.overflowed = true;
            self.units = Vec::new();
            return;
        }
        self.units.extend_from_slice(more);
    }

    /// The string built, or the RangeError of one too long.
    fn finish(self, vm: &mut Vm) -> VmResult<Value> {
        if self.overflowed {
            return Err(vm.throw_error(ErrorKind::Range, "Invalid string length"));
        }
        string_of(vm, &self.units)
    }
}

/// GetSubstitution: expands `$` patterns in a replacement template.
fn substitute(
    template: &[u16],
    matched: &[u16],
    input: &[u16],
    position: usize,
    captures: &[Option<Vec<u16>>],
    names: &[(String, Option<Vec<u16>>)],
    out: &mut BoundedUnits,
) {
    let mut index = 0;
    let dollar = u16::from(b'$');
    while index < template.len() {
        let unit = template[index];
        if unit != dollar || index + 1 >= template.len() {
            out.extend(&[unit]);
            index += 1;
            continue;
        }
        let next = template[index + 1];
        match next {
            0x24 => {
                out.extend(&[dollar]);
                index += 2;
            }
            0x26 => {
                out.extend(matched);
                index += 2;
            }
            0x60 => {
                out.extend(&input[..position.min(input.len())]);
                index += 2;
            }
            0x27 => {
                let tail = (position + matched.len()).min(input.len());
                out.extend(&input[tail..]);
                index += 2;
            }
            0x30..=0x39 => {
                let first = usize::from(next - 0x30);
                let two_digits = template
                    .get(index + 2)
                    .filter(|&&digit| (0x30..=0x39).contains(&digit))
                    .map(|&digit| first * 10 + usize::from(digit - 0x30));
                if let Some(number) = two_digits.filter(|&n| n >= 1 && n <= captures.len()) {
                    if let Some(capture) = &captures[number - 1] {
                        out.extend(capture);
                    }
                    index += 3;
                } else if first >= 1 && first <= captures.len() {
                    if let Some(capture) = &captures[first - 1] {
                        out.extend(capture);
                    }
                    index += 2;
                } else {
                    out.extend(&[dollar]);
                    index += 1;
                }
            }
            0x3C => {
                let close = template[index + 2..].iter().position(|&unit| unit == 0x3E);
                match (names.is_empty(), close) {
                    (true, _) | (_, None) => {
                        out.extend(&[dollar]);
                        index += 1;
                    }
                    (false, Some(offset)) => {
                        let name = text_of(&template[index + 2..index + 2 + offset]);
                        if let Some((_, Some(value))) =
                            names.iter().find(|(known, _)| *known == name)
                        {
                            out.extend(value);
                        }
                        index += 2 + offset + 1;
                    }
                }
            }
            _ => {
                out.extend(&[dollar]);
                index += 1;
            }
        }
    }
}

/// RegExp.prototype[Symbol.replace].
pub fn symbol_replace(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype[Symbol.replace] called on a non-object",
        ));
    };
    let input_string = vm.coerce_string_value(arg(args, 0))?;
    let input = units_of(vm, input_string)?;
    let replace_value = arg(args, 1);
    let functional = vm.is_callable(replace_value);
    let template = if functional {
        Vec::new()
    } else {
        units_of(vm, replace_value)?
    };
    let flags_value = vm.get_named_uncached(this, names::FLAGS)?;
    let flags = vm.coerce_js_string(flags_value)?;
    let mut flag_units = Vec::new();
    flags.push_units_to(&mut flag_units);
    let global = flag_units.contains(&u16::from(b'g'));
    let unicode = flag_units
        .iter()
        .any(|&unit| unit == u16::from(b'u') || unit == u16::from(b'v'));
    let last_index_atom = vm.regexp_last_index_atom()?;
    if global {
        vm.set_named_throwing(this, last_index_atom, Value::number(0.0))?;
    }
    // Every match is found before any replacement is computed, as the specification orders them.
    let mut results = Vec::new();
    loop {
        let result = regexp_exec(vm, this, input_string)?;
        if result == Value::NULL {
            break;
        }
        results.push(result);
        if !global {
            break;
        }
        let matched = vm.get_by_key(result, Key::Index(0))?;
        if text_len(vm, matched)?.1 == 0 {
            let this_index = last_index(vm, object)?;
            let next = advance(&input, this_index, unicode);
            vm.set_named_throwing(this, last_index_atom, Value::number(next as f64))?;
        }
    }
    let matches = results.len();
    results.extend_from_slice(&[replace_value, input_string]);
    vm.with_roots(&results, |vm, at| {
        let mut accumulated = BoundedUnits::new(vm);
        let mut next_position = 0;
        for index in 0..matches {
            // A result is not needed again after its turn.
            let result = core::mem::replace(&mut vm.native_roots[at + index], Value::UNDEFINED);
            let (replace_value, input_string) = (
                vm.native_roots[at + matches],
                vm.native_roots[at + matches + 1],
            );
            let length_atom = vm.heap.intern_str("length")?;
            let length_value = vm.get_named_uncached(result, length_atom)?;
            let captures_count = to_length_value(vm, length_value)?.saturating_sub(1);
            let matched_value = vm.get_by_key(result, Key::Index(0))?;
            let (matched_value, matched_len) = text_len(vm, matched_value)?;
            let index_value = vm.get_named_uncached(result, names::INDEX)?;
            let index_number = vm.coerce_number(index_value)?;
            let position = if index_number.is_nan() {
                0
            } else {
                index_number.trunc().clamp(0.0, input.len() as f64) as usize
            };
            let mut captures: Vec<Value> = Vec::new();
            for number in 1..=captures_count {
                let capture = vm.get_by_key(result, Key::Index(number as u32))?;
                captures.try_reserve(1).map_err(|_| Exn::OutOfMemory)?;
                captures.push(if capture.is_undefined() {
                    capture
                } else {
                    vm.coerce_string_value(capture)?
                });
            }
            let groups = vm.get_named_uncached(result, names::GROUPS)?;
            let replacement = if functional {
                let mut call_args = vec![matched_value];
                call_args.append(&mut captures);
                call_args.push(Value::number(position as f64));
                call_args.push(input_string);
                if !groups.is_undefined() {
                    call_args.push(groups);
                }
                let value = vm.call_unheld(replace_value, Value::UNDEFINED, &call_args)?;
                units_of(vm, value)?
            } else {
                let names = if groups.is_undefined() {
                    Vec::new()
                } else {
                    if groups == Value::NULL {
                        return Err(
                            vm.throw_error(ErrorKind::Type, "RegExp named captures are null")
                        );
                    }
                    template_names(vm, &template, groups)?
                };
                let matched = units_of(vm, matched_value)?;
                let captures = captures
                    .iter()
                    .map(|&capture| {
                        let text = (!capture.is_undefined()).then(|| units_of(vm, capture));
                        text.transpose()
                    })
                    .collect::<VmResult<Vec<_>>>()?;
                let mut out = BoundedUnits::new(vm);
                substitute(
                    &template, &matched, &input, position, &captures, &names, &mut out,
                );
                if out.overflowed {
                    return out.finish(vm);
                }
                out.units
            };
            if position >= next_position {
                accumulated.extend(&input[next_position..position]);
                accumulated.extend(&replacement);
                next_position = position + matched_len;
            }
        }
        if next_position < input.len() {
            accumulated.extend(&input[next_position..]);
        }
        accumulated.finish(vm)
    })
}

/// The group names that a replacement template refers to with `$<name>`, each with its value in
/// the result's `groups` object, read as the specification reads it.
fn template_names(
    vm: &mut Vm,
    template: &[u16],
    groups: Value,
) -> VmResult<Vec<(String, Option<Vec<u16>>)>> {
    let mut names: Vec<(String, Option<Vec<u16>>)> = Vec::new();
    let mut index = 0;
    while index + 1 < template.len() {
        if template[index] == u16::from(b'$') && template[index + 1] == u16::from(b'<') {
            if let Some(offset) = template[index + 2..]
                .iter()
                .position(|&unit| unit == u16::from(b'>'))
            {
                let name = text_of(&template[index + 2..index + 2 + offset]);
                if !names.iter().any(|(known, _)| *known == name) {
                    let atom = vm.heap.intern_str(&name)?;
                    let value = vm.get_named_uncached(groups, atom)?;
                    let text = if value.is_undefined() {
                        None
                    } else {
                        Some(units_of(vm, value)?)
                    };
                    names.push((name, text));
                }
                index += 2 + offset + 1;
                continue;
            }
        }
        index += 1;
    }
    Ok(names)
}

/// RegExp.prototype[Symbol.match], in the order the specification gives. Without `g` the result is
/// RegExpExec's. With `g`, each matched string is collected, and an empty match advances `lastIndex`.
pub fn symbol_match(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype[Symbol.match] called on a non-object",
        ));
    };
    let input = vm.coerce_string_value(arg(args, 0))?;
    let flags_value = vm.get_named_uncached(this, names::FLAGS)?;
    let flags = vm.coerce_js_string(flags_value)?;
    let mut flag_units = Vec::new();
    flags.push_units_to(&mut flag_units);
    if !flag_units.contains(&u16::from(b'g')) {
        return regexp_exec(vm, this, input);
    }
    let unicode = flag_units
        .iter()
        .any(|&unit| unit == u16::from(b'u') || unit == u16::from(b'v'));
    let last_index_atom = vm.regexp_last_index_atom()?;
    vm.set_named_throwing(this, last_index_atom, Value::number(0.0))?;
    let array = new_array(vm)?;
    let mut count = 0u32;
    loop {
        let result = regexp_exec(vm, this, input)?;
        if result == Value::NULL {
            return Ok(if count == 0 {
                Value::NULL
            } else {
                Value::object(array)
            });
        }
        let matched = vm.get_by_key(result, Key::Index(0))?;
        let (matched_value, length) = text_len(vm, matched)?;
        store_element(vm, array, count, matched_value)?;
        count += 1;
        if length == 0 {
            let this_index = last_index(vm, object)?;
            let next = advance_in(vm, input, this_index, unicode)?;
            vm.set_named_throwing(this, last_index_atom, Value::number(next as f64))?;
        }
    }
}

/// RegExp.prototype[Symbol.search], in the order the specification gives. `lastIndex` is read as
/// a value, reset only when it is not +0, and restored only when RegExpExec changed it.
pub fn symbol_search(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype[Symbol.search] called on a non-object",
        ));
    }
    let input = vm.coerce_string_value(arg(args, 0))?;
    let atom = vm.regexp_last_index_atom()?;
    let previous = vm.get_named_uncached(this, atom)?;
    if !vm.same_value(previous, Value::number(0.0))? {
        vm.set_named_throwing(this, atom, Value::number(0.0))?;
    }
    let result = regexp_exec(vm, this, input)?;
    let current = vm.get_named_uncached(this, atom)?;
    if !vm.same_value(current, previous)? {
        vm.set_named_throwing(this, atom, previous)?;
    }
    if result == Value::NULL {
        return Ok(Value::number(-1.0));
    }
    vm.get_named_uncached(result, names::INDEX)
}

/// SpeciesConstructor(object, %RegExp%): the constructor that `object.constructor[@@species]`
/// names, or %RegExp% when there is none.
fn species_regexp(vm: &mut Vm, object: Value) -> VmResult<Value> {
    let default = Value::object(vm.realm.regexp_ctor);
    let constructor_atom = vm.heap.intern_str("constructor")?;
    let constructor = vm.get_named_uncached(object, constructor_atom)?;
    if constructor.is_undefined() {
        return Ok(default);
    }
    if constructor.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "RegExp constructor is not an object"));
    }
    let species = vm.get_by_key(constructor, Key::Atom(names::SPECIES))?;
    if species.is_nullish() {
        return Ok(default);
    }
    if vm.is_constructor(species) {
        return Ok(species);
    }
    Err(vm.throw_error(ErrorKind::Type, "RegExp species is not a constructor"))
}

/// RegExpExec(R, S): the result of a callable `exec` of R, or else the built-in match.
fn regexp_exec(vm: &mut Vm, rx: Value, input: Value) -> VmResult<Value> {
    let method = vm.get_named_uncached(rx, names::EXEC)?;
    regexp_exec_with(vm, rx, input, method)
}

/// RegExpExec once `exec` has been read as `method`.
fn regexp_exec_with(vm: &mut Vm, rx: Value, input: Value, method: Value) -> VmResult<Value> {
    if !vm.is_callable(method) {
        return exec(vm, rx, &[input]);
    }
    let result = vm.call_value(method, rx, &[input])?;
    if result.as_object().is_none() && result != Value::NULL {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp exec result is not an object or null",
        ));
    }
    Ok(result)
}

/// ToLength(value): a value clamped to the range of an index.
fn to_length_value(vm: &mut Vm, value: Value) -> VmResult<usize> {
    let number = vm.coerce_number(value)?;
    Ok(if number.is_nan() || number <= 0.0 {
        0
    } else {
        number.min(MAX_INDEX) as usize
    })
}

/// RegExp.prototype[Symbol.split], in the order the specification gives: the splitter is built with
/// the `y` flag, and each position is tried through RegExpExec, so a user `exec` and the reads of
/// `constructor`, `flags`, `lastIndex` and the result's `length` and captures are observed in order.
pub fn symbol_split(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype[Symbol.split] called on a non-object",
        ));
    }
    let input = units_of(vm, arg(args, 0))?;
    let constructor = species_regexp(vm, this)?;
    let flags_value = vm.get_named_uncached(this, names::FLAGS)?;
    let flags = vm.coerce_js_string(flags_value)?;
    let mut new_flags = Vec::new();
    flags.push_units_to(&mut new_flags);
    let unicode = new_flags
        .iter()
        .any(|&unit| unit == u16::from(b'u') || unit == u16::from(b'v'));
    if !new_flags.contains(&u16::from(b'y')) {
        new_flags.push(u16::from(b'y'));
    }
    let new_flags = string_of(vm, &new_flags)?;
    let splitter = vm.construct_value(constructor, &[this, new_flags])?;
    let Some(splitter_object) = splitter.as_object() else {
        return Err(vm.throw_error(ErrorKind::Type, "RegExp splitter is not an object"));
    };
    let limit_value = arg(args, 1);
    let limit = if limit_value.is_undefined() {
        u32::MAX
    } else {
        to_uint32(vm.coerce_number(limit_value)?)
    };
    let array = new_array(vm)?;
    if limit == 0 {
        return Ok(Value::object(array));
    }
    let text = string_of(vm, &input)?;
    let size = input.len();
    if size == 0 {
        if regexp_exec(vm, splitter, text)? == Value::NULL {
            store_element(vm, array, 0, text)?;
        }
        return Ok(Value::object(array));
    }
    let mut count = 0u32;
    let mut position = 0;
    let mut q = 0;
    while q < size {
        set_last_index(vm, splitter_object, q)?;
        let result = regexp_exec(vm, splitter, text)?;
        if result == Value::NULL {
            q = advance(&input, q, unicode);
            continue;
        }
        let end = last_index(vm, splitter_object)?.min(size);
        if end == position {
            q = advance(&input, q, unicode);
            continue;
        }
        let piece = string_of(vm, &input[position..q])?;
        store_element(vm, array, count, piece)?;
        count += 1;
        if count == limit {
            return Ok(Value::object(array));
        }
        position = end;
        let length_atom = vm.heap.intern_str("length")?;
        let length_value = vm.get_named_uncached(result, length_atom)?;
        let captures = to_length_value(vm, length_value)?.saturating_sub(1);
        for index in 1..=captures {
            let capture = vm.get_by_key(result, Key::Index(index as u32))?;
            store_element(vm, array, count, capture)?;
            count += 1;
            if count == limit {
                return Ok(Value::object(array));
            }
        }
        q = position;
    }
    let tail = string_of(vm, &input[position..])?;
    store_element(vm, array, count, tail)?;
    Ok(Value::object(array))
}

/// GetMethod(value, symbol): the callable method under a symbol key, or `None` when it is absent.
fn get_method(vm: &mut Vm, value: Value, symbol: Atom) -> VmResult<Option<Value>> {
    if value.is_nullish() {
        return Ok(None);
    }
    // GetMethod boxes primitives for property lookup. A symbol method on, for example,
    // String.prototype must be observable when the pattern is a primitive string.
    let method = vm.get_by_key(value, Key::Atom(symbol))?;
    if method.is_nullish() {
        return Ok(None);
    }
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "Symbol method is not a function"));
    }
    Ok(Some(method))
}

/// String.prototype.match, String.prototype.search: dispatch to the pattern's symbol method,
/// creating a RegExp from a pattern that has none.
pub fn string_match_like(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    symbol: Atom,
    method: &str,
) -> VmResult<Value> {
    if this.is_nullish() {
        let message = format!("String.prototype.{method} called on null or undefined");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let pattern = arg(args, 0);
    if pattern.as_object().is_some() {
        if let Some(function) = get_method(vm, pattern, symbol)? {
            return vm.tail_call(function, pattern, &[this]);
        }
    }
    // The receiver is converted to a string before the RegExp is created and used.
    let string = vm.coerce_string_value(this)?;
    let proto = vm.realm.regexp_proto;
    let regexp = create(vm, pattern, Value::UNDEFINED, proto)?;
    let Some(function) = get_method(vm, regexp, symbol)? else {
        return Err(vm.throw_error(ErrorKind::Type, "RegExp symbol method is not a function"));
    };
    vm.call_value(function, regexp, &[string])
}

/// String.prototype.split.
pub fn string_split(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "String.prototype.split called on null or undefined",
        ));
    }
    let separator = arg(args, 0);
    let limit = arg(args, 1);
    if separator.as_object().is_some() {
        if let Some(function) = get_method(vm, separator, names::SPLIT)? {
            return vm.tail_call(function, separator, &[this, limit]);
        }
    }
    let input = flat_text(vm, this)?;
    let max = if limit.is_undefined() {
        u32::MAX
    } else {
        to_uint32(vm.coerce_number(limit)?)
    };
    // The separator is converted even when the limit is zero, as the spec orders it.
    let needle = flat_text(vm, separator)?;
    let array = new_array(vm)?;
    if max == 0 {
        return Ok(Value::object(array));
    }
    if separator.is_undefined() {
        store_element(vm, array, 0, Value::string(input))?;
        return Ok(Value::object(array));
    }
    let mut count = 0u32;
    let length = vm.heap.string(input)?.len();
    let step = vm.heap.string(needle)?.len();
    if step == 0 {
        for index in 0..length.min(max as usize) {
            let piece = substring_value(vm, input, index, index + 1)?;
            store_element(vm, array, count, piece)?;
            count += 1;
        }
        return Ok(Value::object(array));
    }
    let mut start = 0;
    while let Some(found) = find_text(vm, input, needle, start)? {
        let piece = substring_value(vm, input, start, found)?;
        store_element(vm, array, count, piece)?;
        count += 1;
        if count == max {
            return Ok(Value::object(array));
        }
        start = found + step;
    }
    let tail = substring_value(vm, input, start, length)?;
    store_element(vm, array, count, tail)?;
    Ok(Value::object(array))
}

/// String.prototype.replace and String.prototype.replaceAll. The `all` form replaces every
/// occurrence of a string pattern.
pub fn string_replace(vm: &mut Vm, this: Value, args: &[Value], all: bool) -> VmResult<Value> {
    let method = if all { "replaceAll" } else { "replace" };
    if this.is_nullish() {
        let message = format!("String.prototype.{method} called on null or undefined");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let search = arg(args, 0);
    let replace_value = arg(args, 1);
    if search.as_object().is_some() {
        if all && is_regexp(vm, search)? {
            let flags_name = names::FLAGS;
            let flags = vm.get_named_uncached(search, flags_name)?;
            if flags.is_nullish() {
                return Err(vm.throw_error(ErrorKind::Type, "RegExp flags are null or undefined"));
            }
            let flags = vm.coerce_js_string(flags)?;
            if !flags.to_rust_string().contains('g') {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "replaceAll must be called with a global RegExp",
                ));
            }
        }
        if let Some(function) = get_method(vm, search, names::REPLACE)? {
            return vm.tail_call(function, search, &[this, replace_value]);
        }
    }
    let text = flat_text(vm, this)?;
    let needle = flat_text(vm, search)?;
    let functional = vm.is_callable(replace_value);
    let template = if functional {
        needle
    } else {
        flat_text(vm, replace_value)?
    };
    let length = vm.heap.string(text)?.len();
    let needle_length = vm.heap.string(needle)?.len();
    // Matches are found from the start, advancing by the needle's length (or one for an empty
    // needle), so an empty needle matches at every position up to and including the end.
    let mut positions = Vec::new();
    let mut from = 0;
    while let Some(found) = find_text(vm, text, needle, from)? {
        positions.push(found);
        if !all {
            break;
        }
        from = found + needle_length.max(1);
        if from > length {
            break;
        }
    }
    let string = vm.heap.string(template)?;
    let expands = (0..string.len()).any(|at| string.unit(at) == Some(u16::from(b'$')));
    if expands && !functional {
        let input = copy_units(vm.heap.string(text)?)?;
        let needle = copy_units(vm.heap.string(needle)?)?;
        let template = copy_units(vm.heap.string(template)?)?;
        let mut out = BoundedUnits::new(vm);
        let mut next = 0;
        for position in positions {
            out.extend(&input[next..position]);
            substitute(&template, &needle, &input, position, &[], &[], &mut out);
            if out.overflowed {
                break;
            }
            next = position + needle.len();
        }
        out.extend(&input[next..]);
        return out.finish(vm);
    }
    let roots = [replace_value, Value::string(text), Value::string(needle)];
    let limit = BoundedUnits::new(vm).limit;
    vm.with_roots(&roots, |vm, at| {
        let mut out = TextBuilder::new();
        let mut next = 0;
        for position in positions {
            append_part(vm, &mut out, vm.native_roots[at + 1], next..position, limit)?;
            let piece = if functional {
                let (function, text) = (vm.native_roots[at], vm.native_roots[at + 1]);
                let args = [
                    vm.native_roots[at + 2],
                    Value::number(position as f64),
                    text,
                ];
                let result = vm.call_unheld(function, Value::UNDEFINED, &args)?;
                flat_text(vm, result)?
            } else {
                template
            };
            let count = vm.heap.string(piece)?.len();
            append_part(vm, &mut out, Value::string(piece), 0..count, limit)?;
            next = position + needle_length;
        }
        append_part(vm, &mut out, vm.native_roots[at + 1], next..length, limit)?;
        vm.alloc_string_value(out.finish())
    })
}

/// Appends a part of the flat string `text` to a result of at most `limit` units.
fn append_part(
    vm: &mut Vm,
    out: &mut TextBuilder,
    text: Value,
    part: core::ops::Range<usize>,
    limit: usize,
) -> VmResult<()> {
    let text = text.as_string().ok_or(Exn::Internal("string part"))?;
    if out.len() + part.len() <= limit
        && out
            .push_range(vm.heap.string(text)?, part.start, part.end)
            .is_some()
    {
        return Ok(());
    }
    Err(vm.throw_error(ErrorKind::Range, "Invalid string length"))
}

/// Bits of the flags slot of a RegExp string iterator.
const ITERATOR_GLOBAL: u32 = 1;
const ITERATOR_UNICODE: u32 = 2;
const ITERATOR_DONE: u32 = 4;

/// String.prototype.matchAll. A non-global RegExp is rejected; any other pattern goes through its
/// own @@matchAll, and a string is compiled as a global RegExp first.
pub fn string_match_all(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.is_nullish() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "String.prototype.matchAll called on null or undefined",
        ));
    }
    let pattern = arg(args, 0);
    if pattern.as_object().is_some() {
        if is_regexp(vm, pattern)? {
            let flags_name = names::FLAGS;
            let flags = vm.get_named_uncached(pattern, flags_name)?;
            if flags.is_nullish() {
                return Err(vm.throw_error(ErrorKind::Type, "RegExp flags are null or undefined"));
            }
            let flags = vm.coerce_js_string(flags)?;
            if !flags.to_rust_string().contains('g') {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "String.prototype.matchAll called with a non-global RegExp",
                ));
            }
        }
        if let Some(function) = get_method(vm, pattern, names::MATCH_ALL)? {
            return vm.tail_call(function, pattern, &[this]);
        }
    }
    let string = vm.coerce_string_value(this)?;
    let proto = vm.realm.regexp_proto;
    let global = vm.alloc_string_value(JsStr::from_str_lossless("g"))?;
    let regexp = create(vm, pattern, global, proto)?;
    let Some(function) = get_method(vm, regexp, names::MATCH_ALL)? else {
        return Err(vm.throw_error(ErrorKind::Type, "RegExp symbol method is not a function"));
    };
    vm.call_value(function, regexp, &[string])
}

/// RegExp.prototype[Symbol.matchAll]: an iterator over the matches of a copy of this regexp, which
/// starts at this regexp's lastIndex.
pub fn symbol_match_all(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype[Symbol.matchAll] called on a non-object",
        ));
    };
    let input_value = Value::string(flat_text(vm, arg(args, 0))?);
    let constructor = species_regexp(vm, this)?;
    let flags_value = vm.get_named_uncached(this, names::FLAGS)?;
    let flags = vm.coerce_js_string(flags_value)?;
    let mut flag_units = Vec::new();
    flags.push_units_to(&mut flag_units);
    let flags_string = string_of(vm, &flag_units)?;
    let matcher = vm.construct_value(constructor, &[this, flags_string])?;
    let Some(matcher_object) = matcher.as_object() else {
        return Err(vm.throw_error(ErrorKind::Type, "RegExp matcher is not an object"));
    };
    let last = last_index(vm, object)?;
    set_last_index(vm, matcher_object, last)?;
    let mut bits = 0;
    if flag_units.contains(&u16::from(b'g')) {
        bits |= ITERATOR_GLOBAL;
    }
    if flag_units
        .iter()
        .any(|&unit| unit == u16::from(b'u') || unit == u16::from(b'v'))
    {
        bits |= ITERATOR_UNICODE;
    }
    let iterator_proto = vm.realm.regexp_string_iterator_proto;
    let iterator = vm
        .heap
        .alloc_object(Value::object(iterator_proto), Kind::Ordinary)?;
    vm.heap
        .add_property_with(iterator, names::ITER_TARGET, matcher, ATTR_WRITABLE)?;
    vm.heap.add_property_with(
        iterator,
        names::REGEXP_ITERATOR_STRING,
        input_value,
        ATTR_WRITABLE,
    )?;
    vm.heap.add_property_with(
        iterator,
        names::REGEXP_ITERATOR_FLAGS,
        Value::number(f64::from(bits)),
        ATTR_WRITABLE,
    )?;
    Ok(Value::object(iterator))
}

/// %RegExpStringIteratorPrototype%.next: the next match, advancing past an empty match when the
/// regexp is global.
pub fn string_iterator_next(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if !crate::builtins::has_own_slot(vm, this, names::REGEXP_ITERATOR_FLAGS)? {
        return Err(vm.throw_error(ErrorKind::Type, "not a RegExp string iterator"));
    }
    let flags = vm.get_named_uncached(this, names::REGEXP_ITERATOR_FLAGS)?;
    let Some(bits) = flags.as_number().map(|number| number as u32) else {
        return Err(vm.throw_error(ErrorKind::Type, "not a RegExp string iterator"));
    };
    if bits & ITERATOR_DONE != 0 {
        return iter_result(vm, Value::UNDEFINED, true);
    }
    let matcher = vm.get_named_uncached(this, names::ITER_TARGET)?;
    let input_value = vm.get_named_uncached(this, names::REGEXP_ITERATOR_STRING)?;
    let result = regexp_exec(vm, matcher, input_value)?;
    if result == Value::NULL {
        vm.set_named_with(
            this,
            names::REGEXP_ITERATOR_FLAGS,
            Value::number(f64::from(bits | ITERATOR_DONE)),
            None,
        )?;
        return iter_result(vm, Value::UNDEFINED, true);
    }
    if bits & ITERATOR_GLOBAL == 0 {
        vm.set_named_with(
            this,
            names::REGEXP_ITERATOR_FLAGS,
            Value::number(f64::from(bits | ITERATOR_DONE)),
            None,
        )?;
        return iter_result(vm, result, false);
    }
    let matched = vm.get_by_key(result, Key::Index(0))?;
    if text_len(vm, matched)?.1 == 0 {
        let matcher_object = matcher
            .as_object()
            .ok_or(Exn::Internal("regexp iterator matcher"))?;
        let this_index = last_index(vm, matcher_object)?;
        let next = advance_in(vm, input_value, this_index, bits & ITERATOR_UNICODE != 0)?;
        set_last_index(vm, matcher_object, next)?;
    }
    iter_result(vm, result, false)
}

/// `RegExp.escape(string)`. The result matches the input text exactly: syntax characters, control
/// characters, the punctuators and whitespace that a pattern would not take literally, and a
/// leading letter or digit are escaped.
pub fn escape(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let Some(text) = arg(args, 0).as_string() else {
        return Err(vm.throw_error(ErrorKind::Type, "RegExp.escape requires a string"));
    };
    vm.heap.flat(text)?;
    let mut units = Vec::new();
    vm.heap.string(text)?.push_units_to(&mut units);
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let first = units[index];
        // A surrogate pair is one code point, and a lone surrogate is escaped on its own.
        let (code, width) = match units.get(index + 1) {
            Some(&low) if (0xD800..0xDC00).contains(&first) && (0xDC00..0xE000).contains(&low) => (
                0x10000 + ((u32::from(first) - 0xD800) << 10) + (u32::from(low) - 0xDC00),
                2,
            ),
            _ => (u32::from(first), 1),
        };
        let start = out.is_empty();
        push_escaped(&mut out, code, start, &units[index..index + width]);
        index += width;
    }
    string_of(vm, &out)
}

/// Appends the escape of one code point of `RegExp.escape`. `start` is whether it is the first
/// code point of the result, and `raw` is its code units, copied when no escape applies.
fn push_escaped(out: &mut Vec<u16>, code: u32, start: bool, raw: &[u16]) {
    const BACKSLASH: u16 = b'\\' as u16;
    let control = match code {
        0x09 => Some(b't'),
        0x0A => Some(b'n'),
        0x0B => Some(b'v'),
        0x0C => Some(b'f'),
        0x0D => Some(b'r'),
        _ => None,
    };
    if let Some(letter) = control {
        out.extend_from_slice(&[BACKSLASH, u16::from(letter)]);
    } else if matches!(
        code,
        0x5E | 0x24
            | 0x5C
            | 0x2E
            | 0x2A
            | 0x2B
            | 0x3F
            | 0x28
            | 0x29
            | 0x5B
            | 0x5D
            | 0x7B
            | 0x7D
            | 0x7C
            | 0x2F
    ) {
        out.extend_from_slice(&[BACKSLASH, code as u16]);
    } else if (start && code < 0x80 && char::from(code as u8).is_ascii_alphanumeric())
        || matches!(
            code,
            0x2C | 0x2D
                | 0x3D
                | 0x3C
                | 0x3E
                | 0x23
                | 0x26
                | 0x21
                | 0x25
                | 0x3A
                | 0x3B
                | 0x40
                | 0x7E
                | 0x27
                | 0x60
                | 0x22
                | 0x20
                | 0xA0
        )
    {
        push_hex_escape(out, code, false);
    } else if matches!(
        code,
        0xFEFF | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F
            | 0x3000 | 0xD800..=0xDFFF
    ) {
        push_hex_escape(out, code, true);
    } else {
        out.extend_from_slice(raw);
    }
}

/// Writes an ASCII \xNN or \uNNNN escape directly, without allocating a temporary String
/// for each escaped input character.
fn push_hex_escape(out: &mut Vec<u16>, code: u32, wide: bool) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    out.extend_from_slice(&[u16::from(b'\\'), u16::from(if wide { b'u' } else { b'x' })]);
    let digits = if wide { 4 } else { 2 };
    for index in (0..digits).rev() {
        let nibble = ((code >> (index * 4)) & 0xF) as usize;
        out.push(u16::from(DIGITS[nibble]));
    }
}
