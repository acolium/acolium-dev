//! RegExp objects and the built-in methods that use them, including the String methods that
//! dispatch to a pattern's Symbol methods.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use crate::builtins::{
    Native, arg, data_descriptor, find_text, flat_text, is_native_value, iter_result, new_array,
    store_element, substring_value,
};
use crate::heap::{ATTR_DEFAULT, ATTR_WRITABLE, Atom, Kind, MAX_STRING_UNITS, Object, names};
use crate::ops::Key;
use crate::regexp::{self, Captures, Compiled, Flags, Ranges};
use crate::string::{FastHasher, JsStr, TextBuilder, to_uint32};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::{ObjRef, StrRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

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

/// A pattern's tree and its program take at most about this many bytes for each of its units.
const PATTERN_WORK: usize = 256;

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
    let string = text
        .as_string()
        .ok_or(Exn(&Failure::Internal("string conversion")))?;
    Ok((text, vm.heap.string_len(string)?))
}

/// Replaces `units` with those of a string.
fn copy_units_to(text: &JsStr, units: &mut Vec<u16>) -> VmResult<()> {
    units.clear();
    // Preserve a checked, fallible reservation for attacker-controlled input,
    // including widening Latin-1 to UTF-16 code units.
    units
        .try_reserve_exact(text.len())
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    text.push_units_to(units);
    Ok(())
}

/// Clone script-controlled UTF-16 data without an infallible Vec allocation.
fn clone_units(units: &[u16]) -> VmResult<Vec<u16>> {
    let mut copy = Vec::new();
    copy.try_reserve_exact(units.len())
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    copy.extend_from_slice(units);
    Ok(copy)
}

fn string_of(vm: &mut Vm, units: &[u16]) -> VmResult<Value> {
    vm.units_value(units)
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
/// in that realm. A RegExp of another realm leaves the statics alone.
fn record_legacy_match(
    vm: &mut Vm,
    object: ObjRef,
    text: StrRef,
    captures: Ranges<'_>,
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
    let subject = Value::string(text);
    let mut parens = [NO_RANGE; 9];
    for (slot, capture) in parens.iter_mut().zip(captures.iter().skip(1)) {
        *slot = range_of(capture);
    }
    let last_paren = match captures.count() {
        0 | 1 => NO_RANGE,
        count => range_of(captures.get(count - 1)),
    };
    vm.realm.regexp_statics = RegExpStatics {
        input: subject,
        subject,
        input_valid: true,
        match_valid: true,
        matched: range_of(captures.get(0)),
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
            .ok_or(Exn(&Failure::Internal("bad regexp cache chain")))?;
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
            vm.need(source.len().saturating_mul(PATTERN_WORK))?;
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
            let index = u32::try_from(vm.regexp_entries.len()).map_err(|_| Exn::OUT_OF_MEMORY)?;
            // Reserve both native tables before publishing an index. A failed
            // growth must not leave a dangling lookup, and script-controlled
            // pattern churn must report VM OOM instead of an allocator panic.
            vm.regexp_entries
                .try_reserve(1)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            vm.regexp_lookup
                .try_reserve(1)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            let compiled = Rc::new(compiled);
            let charged_bytes = compiled.native_payload_bytes()
                + (source.capacity() + flag_units.capacity()) * core::mem::size_of::<u16>()
                + core::mem::size_of::<RegExpEntry>();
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
                return Err(Exn(&Failure::Internal("bad regexp entry")));
            }
            let index =
                u32::try_from(index).map_err(|_| Exn(&Failure::Internal("bad regexp entry")))?;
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
    let object = this
        .as_object()
        .ok_or(Exn(&Failure::Internal("regexp receiver")))?;
    let (realm, legacy) =
        legacy_realm(vm, object)?.ok_or(Exn(&Failure::Internal("regexp receiver")))?;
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
            .ok_or(Exn(&Failure::Internal("bad regexp entry")))?;
        let (source, flag_units) = (clone_units(&entry.source)?, clone_units(&entry.flags)?);
        create_units(vm, source, flag_units, proto)?
    } else {
        create(vm, pattern, flags, proto)?
    };
    let index = match entry_of(vm, compiled)? {
        Some(index) => {
            u32::try_from(index).map_err(|_| Exn(&Failure::Internal("bad regexp entry")))?
        }
        None => return Err(Exn(&Failure::Internal("compiled regexp"))),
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

/// Runs a compiled pattern on a flat string, from `start` on or only there. When the matcher
/// cannot decide the answer, the result is a RangeError rather than a wrong match.
fn run_exec(
    vm: &mut Vm,
    compiled: &Compiled,
    text: StrRef,
    start: usize,
    sticky: bool,
) -> VmResult<Option<Captures>> {
    // Nothing reads the string or collects garbage until it is back in its place.
    let input = vm.heap.take_flat(text)?;
    let mut scratch = core::mem::take(&mut vm.regexp_scratch);
    let mut interrupted = None;
    let result = compiled.exec(&input, start, sticky, &mut scratch, &mut |steps| {
        // A step takes about as long as a call of a function, which is one tick. Without a deadline
        // the budget is all that ends an exponential pattern.
        interrupted = vm.charge_ticks(steps).err();
        interrupted.is_none()
    });
    vm.regexp_scratch = scratch;
    vm.heap.restore_flat(text, input);
    if let Some(error) = interrupted {
        return Err(error);
    }
    result.map_err(|_| vm.throw_error(ErrorKind::Range, "Regular expression is too complex"))
}

/// Whether the units before and at `at` are the halves of a surrogate pair.
fn inside_pair(text: &JsStr, at: usize) -> bool {
    let JsStr::Utf16(units) = text else {
        return false;
    };
    at > 0
        && units.get(at).is_some_and(|unit| unit & 0xFC00 == 0xDC00)
        && units[at - 1] & 0xFC00 == 0xD800
}

/// RegExpBuiltinExec up to its result: the match in a flat string, with lastIndex read and updated
/// as the specification requires.
fn exec_captures(
    vm: &mut Vm,
    object: ObjRef,
    text: StrRef,
) -> VmResult<Option<(Captures, Rc<Compiled>)>> {
    // lastIndex is read first: its conversion may run `compile`, which replaces the pattern and
    // flags the match then uses.
    let raw = last_index(vm, object)?;
    let index =
        entry_of(vm, Value::object(object))?.ok_or(Exn(&Failure::Internal("regexp receiver")))?;
    let compiled = Rc::clone(&vm.regexp_entries[index].compiled);
    let flags = compiled.flags;
    let tracks_index = flags.global || flags.sticky;
    let mut start = if tracks_index { raw } else { 0 };
    let input = vm.heap.flat(text)?;
    // An index inside a surrogate pair is an index of the character that the pair is.
    if flags.full_unicode() && inside_pair(input, start) {
        start -= 1;
    }
    let found = if start > input.len() {
        None
    } else {
        run_exec(vm, &compiled, text, start, flags.sticky)?
    };
    let Some(captures) = found else {
        if tracks_index {
            set_last_index(vm, object, 0)?;
        }
        return Ok(None);
    };
    if tracks_index {
        let end = captures.ranges().get(0).map_or(start, |(_, end)| end);
        set_last_index(vm, object, end)?;
    }
    record_legacy_match(vm, object, text, captures.ranges())?;
    Ok(Some((captures, compiled)))
}

/// The slots of %RegExp.prototype% that hold `exec` and the getters of the flags, for the shape
/// that it had when they were looked up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ProtoSlots {
    shape: u32,
    slots: [u32; PROTO_NATIVES.len()],
}

/// What a RegExp method reads from %RegExp.prototype%.
const PROTO_NATIVES: [(&str, Native); 10] = [
    ("exec", Native::RegExpExec),
    ("flags", Native::RegExpGetFlags),
    ("global", Native::RegExpGetGlobal),
    ("ignoreCase", Native::RegExpGetIgnoreCase),
    ("multiline", Native::RegExpGetMultiline),
    ("dotAll", Native::RegExpGetDotAll),
    ("unicode", Native::RegExpGetUnicode),
    ("unicodeSets", Native::RegExpGetUnicodeSets),
    ("sticky", Native::RegExpGetSticky),
    ("hasIndices", Native::RegExpGetHasIndices),
];

/// Whether `value` is the function of a built-in, or an accessor that has it as its getter.
fn is_native_or_getter(vm: &Vm, value: Value, native: Native) -> bool {
    let kind = value.as_object().map(|object| vm.heap.object(object));
    if let Some(Ok(Object {
        kind: Kind::Accessor { get, .. },
        ..
    })) = kind
    {
        return is_native_value(vm, Value::object(ObjRef(*get)), native);
    }
    is_native_value(vm, value, native)
}

/// The compiled pattern of a RegExp for which script cannot tell whether a method reads `exec`,
/// `flags` and `lastIndex` as the specification says or knows what they are: it has no property
/// of its own but `lastIndex`, an index that can be written, and its prototype is the
/// %RegExp.prototype% of the realm with these properties as they were at first.
fn plain_regexp(vm: &mut Vm, value: Value) -> VmResult<Option<(ObjRef, Rc<Compiled>)>> {
    let Some(object) = value.as_object() else {
        return Ok(None);
    };
    let record = vm.heap.object(object)?;
    let Kind::RegExp { index, realm, .. } = record.kind else {
        return Ok(None);
    };
    let proto = vm.realm.regexp_proto;
    if realm != vm.realm_id
        || record.proto() != Value::object(proto)
        || vm.heap.shape_len(record) != Some(1)
        || !vm
            .heap
            .slot_value(record, 0)?
            .as_number()
            .is_some_and(|index| (0.0..=MAX_INDEX).contains(&index) && index.fract() == 0.0)
    {
        return Ok(None);
    }
    let record = *vm.heap.object(proto)?;
    let known = vm
        .regexp_proto_slots
        .filter(|known| known.shape == record.shape);
    let known = match known {
        Some(known) => known,
        None => {
            // A dictionary has had a property deleted or redefined.
            if vm.heap.shape_len(&record).is_none() {
                return Ok(None);
            }
            let mut slots = [0; PROTO_NATIVES.len()];
            for (slot, (name, _)) in slots.iter_mut().zip(PROTO_NATIVES) {
                let atom = vm.heap.intern_str(name)?;
                match vm.heap.own_slot(&record, atom) {
                    Some(at) => *slot = at,
                    None => return Ok(None),
                }
            }
            let known = ProtoSlots {
                shape: record.shape,
                slots,
            };
            vm.regexp_proto_slots = Some(known);
            known
        }
    };
    for (slot, (_, native)) in known.slots.into_iter().zip(PROTO_NATIVES) {
        let value = vm.heap.slot_value(&record, slot)?;
        if !is_native_or_getter(vm, value, native) {
            return Ok(None);
        }
    }
    let compiled = Rc::clone(&vm.regexp_entries[index as usize].compiled);
    Ok(Some((object, compiled)))
}

/// As [`plain_regexp`], for a method that also makes a RegExp with the constructor that SpeciesConstructor
/// finds: that has to be %RegExp%.
fn plain_regexp_and_species(vm: &mut Vm, value: Value) -> VmResult<Option<(ObjRef, Rc<Compiled>)>> {
    let Some(found) = plain_regexp(vm, value)? else {
        return Ok(None);
    };
    let constructor = vm.realm.regexp_ctor;
    let constructor_atom = vm.heap.intern_str("constructor")?;
    let own = vm.heap.get_own(vm.realm.regexp_proto, constructor_atom)?;
    let species = vm.heap.get_own(constructor, names::SPECIES)?;
    let plain = own == Some(Value::object(constructor))
        && species.is_some_and(|species| is_native_or_getter(vm, species, Native::ArrayGetSpecies));
    Ok(plain.then_some(found))
}

fn set_data(vm: &mut Vm, target: ObjRef, name: &str, value: Value) -> VmResult<()> {
    let name = vm.text_value(name)?;
    let key = vm.property_key(name, true)?;
    vm.define_property(target, key, data_descriptor(value, ATTR_DEFAULT))?;
    Ok(())
}

/// The string of a capture in a flat string, or undefined.
fn capture_value(vm: &mut Vm, text: StrRef, capture: Option<(usize, usize)>) -> VmResult<Value> {
    match capture {
        Some((start, end)) => substring_value(vm, text, start, end),
        None => Ok(Value::UNDEFINED),
    }
}

/// The `groups` object of a match, or undefined when the pattern names no group.
fn groups_object(
    vm: &mut Vm,
    compiled: &Compiled,
    captures: Ranges<'_>,
    text: StrRef,
) -> VmResult<Value> {
    if compiled.names.is_empty() {
        return Ok(Value::UNDEFINED);
    }
    let groups = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    for (name, indices) in &compiled.names {
        let capture = indices.iter().find_map(|&group| captures.get(group));
        let value = capture_value(vm, text, capture)?;
        set_data(vm, groups, name, value)?;
    }
    Ok(Value::object(groups))
}

/// The array RegExpBuiltinExec returns for a match.
fn match_result(
    vm: &mut Vm,
    compiled: &Compiled,
    captures: Ranges<'_>,
    text: StrRef,
) -> VmResult<Value> {
    let array = new_array(vm)?;
    for (group, capture) in captures.iter().enumerate() {
        let value = capture_value(vm, text, capture)?;
        store_element(vm, array, group as u32, value)?;
    }
    let index = captures.get(0).map_or(0, |(start, _)| start);
    let groups = groups_object(vm, compiled, captures, text)?;
    // The array is new, so nothing is there to be redefined.
    for (name, value) in [
        (names::INDEX, Value::number(index as f64)),
        (names::INPUT, Value::string(text)),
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
fn indices_array(vm: &mut Vm, compiled: &Compiled, captures: Ranges<'_>) -> VmResult<Value> {
    let array = new_array(vm)?;
    for (group, capture) in captures.iter().enumerate() {
        let pair = index_pair(vm, capture)?;
        store_element(vm, array, group as u32, pair)?;
    }
    let groups = if compiled.names.is_empty() {
        Value::UNDEFINED
    } else {
        let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
        for (name, indices) in &compiled.names {
            let capture = indices.iter().find_map(|&group| captures.get(group));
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
    let object = this
        .as_object()
        .ok_or(Exn(&Failure::Internal("regexp receiver")))?;
    // The result's `input` is the converted string, not the argument, which may be an object.
    let text = flat_text(vm, arg(args, 0))?;
    let Some((captures, compiled)) = exec_captures(vm, object, text)? else {
        return Ok(Value::NULL);
    };
    let result = match_result(vm, &compiled, captures.ranges(), text);
    vm.regexp_scratch.recycle(captures);
    result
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
    if entry_of(vm, this)?.is_some() && is_native_value(vm, method, Native::RegExpExec) {
        let text = flat_text(vm, input_value)?;
        let found = exec_captures(vm, object, text)?;
        let matched = found.is_some();
        if let Some((captures, _)) = found {
            vm.regexp_scratch.recycle(captures);
        }
        return Ok(Value::bool(matched));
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
    vm.text_value(&text)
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

/// AdvanceStringIndex: the position after the character at `index`.
fn advance(input: &JsStr, index: usize, unicode: bool) -> usize {
    index + 1 + usize::from(unicode && inside_pair(input, index.saturating_add(1)))
}

/// The most code units of a string that is built from parts: the longest that the heap could hold.
fn text_limit(vm: &Vm) -> usize {
    MAX_STRING_UNITS.min(vm.heap.stats().limit_bytes / 2)
}

/// A part of a replacement template.
enum Piece {
    /// These units of the template.
    Text(core::ops::Range<usize>),
    /// The match, and what is before and after it.
    Match,
    Before,
    After,
    Group(usize),
    /// The group whose name is these units of the template.
    Name(core::ops::Range<usize>),
}

/// Splits a template at the `$` patterns that GetSubstitution expands, for a match with `groups`
/// groups. Names count only if the match has a `groups` object.
fn template_pieces(template: &JsStr, groups: usize, named: bool) -> Vec<Piece> {
    let unit = |at: usize| template.unit(at).and_then(|unit| u8::try_from(unit).ok());
    let digit = |at: usize| {
        unit(at)
            .filter(u8::is_ascii_digit)
            .map(|digit| usize::from(digit - b'0'))
    };
    let mut pieces = Vec::new();
    let mut from = 0;
    let mut index = 0;
    while index + 1 < template.len() {
        if unit(index) != Some(b'$') {
            index += 1;
            continue;
        }
        let (piece, width) = match unit(index + 1) {
            Some(b'$') => (Piece::Text(index + 1..index + 2), 2),
            Some(b'&') => (Piece::Match, 2),
            Some(b'`') => (Piece::Before, 2),
            Some(b'\'') => (Piece::After, 2),
            Some(b'0'..=b'9') => {
                let first = digit(index + 1).unwrap_or(0);
                let both = digit(index + 2).map_or(0, |second| first * 10 + second);
                if (1..=groups).contains(&both) {
                    (Piece::Group(both), 3)
                } else if (1..=groups).contains(&first) {
                    (Piece::Group(first), 2)
                } else {
                    index += 1;
                    continue;
                }
            }
            Some(b'<') if named => {
                match (index + 2..template.len()).find(|&at| unit(at) == Some(b'>')) {
                    Some(close) => (Piece::Name(index + 2..close), close + 1 - index),
                    None => {
                        index += 1;
                        continue;
                    }
                }
            }
            _ => {
                index += 1;
                continue;
            }
        };
        if from < index {
            pieces.push(Piece::Text(from..index));
        }
        pieces.push(piece);
        index += width;
        from = index;
    }
    if from < template.len() {
        pieces.push(Piece::Text(from..template.len()));
    }
    pieces
}

/// The text of the units `range` of a flat string.
fn name_at(vm: &Vm, template: StrRef, range: &core::ops::Range<usize>) -> VmResult<String> {
    let name = vm.heap.string(template)?.slice(range.start, range.end);
    Ok(name.ok_or(Exn::OUT_OF_MEMORY)?.to_rust_string())
}

/// The matches of a pattern in a string, all in one list.
struct Matches {
    registers: Vec<u32>,
    /// The registers of one match.
    each: usize,
}

impl Matches {
    fn iter(&self) -> impl Iterator<Item = Ranges<'_>> {
        self.registers.chunks_exact(self.each.max(1)).map(Ranges)
    }
}

/// The matches of a plain RegExp in `text`: one, or every one with the flag `g`. They are all
/// found before anything is done with the first, which may run script.
fn all_matches(
    vm: &mut Vm,
    object: ObjRef,
    compiled: &Compiled,
    text: StrRef,
) -> VmResult<Matches> {
    let mut matches = Matches {
        registers: Vec::new(),
        each: 0,
    };
    if !compiled.flags.global {
        if let Some((captures, _)) = exec_captures(vm, object, text)? {
            matches.each = captures.ranges().0.len();
            matches.registers.extend_from_slice(captures.ranges().0);
            vm.regexp_scratch.recycle(captures);
        }
        return Ok(matches);
    }
    set_last_index(vm, object, 0)?;
    let length = vm.heap.string_len(text)?;
    let mut start = 0;
    while start <= length {
        let found = run_exec(vm, compiled, text, start, compiled.flags.sticky);
        if found.is_err() {
            set_last_index(vm, object, start)?;
        }
        let Some(captures) = found? else {
            break;
        };
        let ranges = captures.ranges();
        let (from, to) = ranges.get(0).unwrap_or((start, start));
        start = if from == to {
            advance(vm.heap.string(text)?, to, compiled.flags.full_unicode())
        } else {
            to
        };
        matches.each = ranges.0.len();
        matches
            .registers
            .try_reserve(matches.each)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        matches.registers.extend_from_slice(ranges.0);
        vm.regexp_scratch.recycle(captures);
    }
    if let Some(last) = matches.iter().last() {
        record_legacy_match(vm, object, text, last)?;
    }
    Ok(matches)
}

/// [`symbol_replace`] for a plain RegExp. `template` is the replacement if it is no function.
fn replace_plain(
    vm: &mut Vm,
    (object, compiled): (ObjRef, Rc<Compiled>),
    text: StrRef,
    replace_value: Value,
    template: Option<StrRef>,
) -> VmResult<Value> {
    let matches = all_matches(vm, object, &compiled, text)?;
    let Some(first) = matches.iter().next() else {
        return Ok(Value::string(text));
    };
    let groups = first.count() - 1;
    let pieces = match template {
        Some(template) => {
            let template = vm.heap.string(template)?;
            template_pieces(template, groups, !compiled.names.is_empty())
        }
        None => Vec::new(),
    };
    let limit = text_limit(vm);
    let template = template.map_or(Value::UNDEFINED, Value::string);
    vm.with_roots(&[replace_value, Value::string(text), template], |vm, at| {
        let mut out = TextBuilder::new();
        let length = {
            let text = vm.native_roots[at + 1];
            let text = text
                .as_string()
                .ok_or(Exn(&Failure::Internal("replaced string")))?;
            let text = vm.heap.string(text)?;
            out.reserve_like(text, text.len())
                .ok_or(Exn::OUT_OF_MEMORY)?;
            text.len()
        };
        let mut next = 0;
        let mut args: Vec<Value> = Vec::new();
        for captures in matches.iter() {
            let (start, end) = captures.get(0).unwrap_or((next, next));
            let text = vm.native_roots[at + 1];
            append_part(vm, &mut out, text, next..start, limit)?;
            next = end;
            if template.is_undefined() {
                let string = text
                    .as_string()
                    .ok_or(Exn(&Failure::Internal("replaced string")))?;
                args.clear();
                for capture in captures.iter() {
                    args.push(capture_value(vm, string, capture)?);
                }
                args.extend([Value::number(start as f64), text]);
                if !compiled.names.is_empty() {
                    args.push(groups_object(vm, &compiled, captures, string)?);
                }
                let function = vm.native_roots[at];
                let result = vm.call_unheld(function, Value::UNDEFINED, &args)?;
                let piece = flat_text(vm, result)?;
                let count = vm.heap.string(piece)?.len();
                append_part(vm, &mut out, Value::string(piece), 0..count, limit)?;
                continue;
            }
            let template = vm.native_roots[at + 2];
            for piece in &pieces {
                let part = match piece {
                    Piece::Text(range) => {
                        append_part(vm, &mut out, template, range.clone(), limit)?;
                        continue;
                    }
                    Piece::Match => start..end,
                    Piece::Before => 0..start,
                    Piece::After => end..length,
                    Piece::Group(group) => match captures.get(*group) {
                        Some((start, end)) => start..end,
                        None => continue,
                    },
                    Piece::Name(range) => {
                        let template = template
                            .as_string()
                            .ok_or(Exn(&Failure::Internal("template")))?;
                        let name = name_at(vm, template, range)?;
                        let named = compiled.names.iter().find(|(known, _)| *known == name);
                        match named.and_then(|(_, groups)| {
                            groups.iter().find_map(|&group| captures.get(group))
                        }) {
                            Some((start, end)) => start..end,
                            None => continue,
                        }
                    }
                };
                append_part(vm, &mut out, text, part, limit)?;
            }
        }
        append_part(vm, &mut out, vm.native_roots[at + 1], next..length, limit)?;
        vm.built_value(out)
    })
}

/// RegExp.prototype[Symbol.replace].
pub fn symbol_replace(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let Some(object) = this.as_object() else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "RegExp.prototype[Symbol.replace] called on a non-object",
        ));
    };
    let text = flat_text(vm, arg(args, 0))?;
    let input_string = Value::string(text);
    let length = vm.heap.string(text)?.len();
    let replace_value = arg(args, 1);
    let functional = vm.is_callable(replace_value);
    let template = if functional {
        None
    } else {
        Some(flat_text(vm, replace_value)?)
    };
    if let Some(plain) = plain_regexp(vm, this)? {
        return replace_plain(vm, plain, text, replace_value, template);
    }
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
        vm.push_within(&mut results, result)?;
        if !global {
            break;
        }
        let matched = vm.get_by_key(result, Key::Index(0))?;
        if text_len(vm, matched)?.1 == 0 {
            let this_index = last_index(vm, object)?;
            let next = advance(vm.heap.string(text)?, this_index, unicode);
            vm.set_named_throwing(this, last_index_atom, Value::number(next as f64))?;
        }
    }
    let matches = results.len();
    let template = template.map_or(Value::UNDEFINED, Value::string);
    results.extend_from_slice(&[replace_value, input_string, template]);
    let limit = text_limit(vm);
    vm.with_roots(&results, |vm, at| {
        let mut out = TextBuilder::new();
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
                index_number.trunc().clamp(0.0, length as f64) as usize
            };
            let mut captures: Vec<Value> = Vec::new();
            for number in 1..=captures_count {
                let capture = vm.get_by_key(result, Key::Index(number as u32))?;
                captures.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
                captures.push(if capture.is_undefined() {
                    capture
                } else {
                    vm.coerce_string_value(capture)?
                });
            }
            let groups = vm.get_named_uncached(result, names::GROUPS)?;
            // What was matched before is not replaced again, but its replacement is computed.
            let skipped = position < next_position;
            if !skipped {
                append_part(vm, &mut out, input_string, next_position..position, limit)?;
                next_position = position + matched_len;
            }
            if functional {
                let mut call_args = vec![matched_value];
                call_args.append(&mut captures);
                call_args.push(Value::number(position as f64));
                call_args.push(input_string);
                if !groups.is_undefined() {
                    call_args.push(groups);
                }
                let value = vm.call_unheld(replace_value, Value::UNDEFINED, &call_args)?;
                let piece = flat_text(vm, value)?;
                let count = vm.heap.string(piece)?.len();
                if !skipped {
                    append_part(vm, &mut out, Value::string(piece), 0..count, limit)?;
                }
                continue;
            }
            if groups == Value::NULL {
                return Err(vm.throw_error(ErrorKind::Type, "RegExp named captures are null"));
            }
            let template_value = vm.native_roots[at + matches + 2];
            let template = template_value
                .as_string()
                .ok_or(Exn(&Failure::Internal("template")))?;
            let pieces = template_pieces(
                vm.heap.string(template)?,
                captures.len(),
                !groups.is_undefined(),
            );
            for piece in pieces {
                let (value, part) = match piece {
                    Piece::Text(range) => (template_value, range),
                    Piece::Match => (matched_value, 0..matched_len),
                    Piece::Before => (input_string, 0..position),
                    Piece::After => {
                        let from = position.saturating_add(matched_len).min(length);
                        (input_string, from..length)
                    }
                    Piece::Group(group) => {
                        let capture = captures[group - 1];
                        if capture.is_undefined() {
                            continue;
                        }
                        let (capture, count) = text_len(vm, capture)?;
                        (capture, 0..count)
                    }
                    Piece::Name(range) => {
                        let name = name_at(vm, template, &range)?;
                        let atom = vm.heap.intern_str(&name)?;
                        let value = vm.get_named_uncached(groups, atom)?;
                        if value.is_undefined() {
                            continue;
                        }
                        let (value, count) = text_len(vm, value)?;
                        (value, 0..count)
                    }
                };
                if !skipped {
                    let string = value
                        .as_string()
                        .ok_or(Exn(&Failure::Internal("string part")))?;
                    vm.heap.flat(string)?;
                    append_part(vm, &mut out, value, part, limit)?;
                }
            }
        }
        if next_position < length {
            let input_string = vm.native_roots[at + matches + 1];
            append_part(vm, &mut out, input_string, next_position..length, limit)?;
        }
        vm.built_value(out)
    })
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
    let text = flat_text(vm, arg(args, 0))?;
    let input = Value::string(text);
    if let Some((object, compiled)) = plain_regexp(vm, this)? {
        if !compiled.flags.global {
            return exec(vm, this, &[input]);
        }
        let matches = all_matches(vm, object, &compiled, text)?;
        if matches.registers.is_empty() {
            return Ok(Value::NULL);
        }
        let array = new_array(vm)?;
        for (index, captures) in matches.iter().enumerate() {
            let matched = capture_value(vm, text, captures.get(0))?;
            store_element(vm, array, index as u32, matched)?;
        }
        return Ok(Value::object(array));
    }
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
            let next = advance(vm.heap.flat(text)?, this_index, unicode);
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
    if !vm.is_callable(method) || is_own_exec(vm, rx, method)? {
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

/// Whether `method` is the running realm's own `exec` and `rx` a RegExp, so that a call has no
/// other effect than running it.
fn is_own_exec(vm: &Vm, rx: Value, method: Value) -> VmResult<bool> {
    let own = match method.as_object() {
        Some(method) => match vm.heap.object(method)?.kind {
            Kind::Native(_, realm) => realm == vm.realm_id,
            _ => false,
        },
        None => false,
    };
    Ok(own && is_native_value(vm, method, Native::RegExpExec) && entry_of(vm, rx)?.is_some())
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
    let input = flat_text(vm, arg(args, 0))?;
    let text = Value::string(input);
    if arg(args, 1).is_undefined() || arg(args, 1).as_number().is_some() {
        if let Some((object, compiled)) = plain_regexp_and_species(vm, this)? {
            return split_plain(vm, object, &compiled, input, arg(args, 1));
        }
    }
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
    let size = vm.heap.string(input)?.len();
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
            q = advance(vm.heap.flat(input)?, q, unicode);
            continue;
        }
        let end = last_index(vm, splitter_object)?.min(size);
        if end == position {
            q = advance(vm.heap.flat(input)?, q, unicode);
            continue;
        }
        let piece = substring_value(vm, input, position, q)?;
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
    let tail = substring_value(vm, input, position, size)?;
    store_element(vm, array, count, tail)?;
    Ok(Value::object(array))
}

/// [`symbol_split`] for a plain RegExp. The splitter is never seen, so it is not made: the first
/// match at or after a position is the one that it finds position by position.
fn split_plain(
    vm: &mut Vm,
    object: ObjRef,
    compiled: &Compiled,
    text: StrRef,
    limit: Value,
) -> VmResult<Value> {
    let limit = limit.as_number().map_or(u32::MAX, to_uint32);
    let array = new_array(vm)?;
    if limit == 0 {
        return Ok(Value::object(array));
    }
    let size = vm.heap.string(text)?.len();
    let mut last = None;
    let mut count = 0u32;
    let mut position = 0;
    let mut from = 0;
    while from < size || size == 0 {
        let Some(captures) = run_exec(vm, compiled, text, from, size == 0)? else {
            break;
        };
        let (start, end) = captures.ranges().get(0).unwrap_or((size, size));
        if size == 0 {
            record_legacy_match(vm, object, text, captures.ranges())?;
            return Ok(Value::object(array));
        }
        if start >= size {
            break;
        }
        if end == position {
            from = advance(vm.heap.string(text)?, start, compiled.flags.full_unicode());
            if let Some(previous) = last.replace(captures) {
                vm.regexp_scratch.recycle(previous);
            }
            continue;
        }
        let piece = substring_value(vm, text, position, start)?;
        store_element(vm, array, count, piece)?;
        count += 1;
        for group in 1..captures.ranges().count() {
            if count == limit {
                break;
            }
            let capture = capture_value(vm, text, captures.ranges().get(group))?;
            store_element(vm, array, count, capture)?;
            count += 1;
        }
        (position, from) = (end, end);
        if let Some(previous) = last.replace(captures) {
            vm.regexp_scratch.recycle(previous);
        }
        if count == limit {
            break;
        }
    }
    if let Some(captures) = last {
        record_legacy_match(vm, object, text, captures.ranges())?;
        vm.regexp_scratch.recycle(captures);
    }
    if count < limit {
        let tail = substring_value(vm, text, position, size)?;
        store_element(vm, array, count, tail)?;
    }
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
            vm.tick()?;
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
        vm.push_within(&mut positions, found)?;
        if !all {
            break;
        }
        from = found + needle_length.max(1);
        if from > length {
            break;
        }
    }
    let pieces = if functional {
        Vec::new()
    } else {
        template_pieces(vm.heap.string(template)?, 0, false)
    };
    let roots = [
        replace_value,
        Value::string(text),
        Value::string(needle),
        Value::string(template),
    ];
    let limit = text_limit(vm);
    vm.with_roots(&roots, |vm, at| {
        let mut out = TextBuilder::new();
        let mut next = 0;
        for position in positions {
            append_part(vm, &mut out, vm.native_roots[at + 1], next..position, limit)?;
            next = position + needle_length;
            if functional {
                let (function, text) = (vm.native_roots[at], vm.native_roots[at + 1]);
                let args = [
                    vm.native_roots[at + 2],
                    Value::number(position as f64),
                    text,
                ];
                let result = vm.call_unheld(function, Value::UNDEFINED, &args)?;
                let piece = flat_text(vm, result)?;
                let count = vm.heap.string(piece)?.len();
                append_part(vm, &mut out, Value::string(piece), 0..count, limit)?;
            }
            for piece in &pieces {
                let (value, part) = match piece {
                    Piece::Text(range) => (at + 3, range.clone()),
                    Piece::Match => (at + 2, 0..needle_length),
                    Piece::Before => (at + 1, 0..position),
                    Piece::After => (at + 1, next..length),
                    Piece::Group(_) | Piece::Name(_) => continue,
                };
                append_part(vm, &mut out, vm.native_roots[value], part, limit)?;
            }
        }
        append_part(vm, &mut out, vm.native_roots[at + 1], next..length, limit)?;
        vm.built_value(out)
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
    let text = text
        .as_string()
        .ok_or(Exn(&Failure::Internal("string part")))?;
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
    if let Some((object, compiled)) = plain_regexp_and_species(vm, this)? {
        // The copy that the constructor would make.
        let index = entry_of(vm, this)?.ok_or(Exn(&Failure::Internal("regexp receiver")))?;
        let copy = instantiate(vm, index as u32, vm.realm.regexp_proto)?;
        let last = last_index(vm, object)?;
        set_last_index(vm, copy, last)?;
        let flags = compiled.flags;
        let bits = (u32::from(flags.global) * ITERATOR_GLOBAL)
            | (u32::from(flags.full_unicode()) * ITERATOR_UNICODE);
        return match_iterator(vm, Value::object(copy), input_value, bits);
    }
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
    match_iterator(vm, matcher, input_value, bits)
}

/// A %RegExpStringIteratorPrototype% object.
fn match_iterator(vm: &mut Vm, matcher: Value, input_value: Value, bits: u32) -> VmResult<Value> {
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
    let flags = vm.private_slot(this, names::REGEXP_ITERATOR_FLAGS)?;
    let Some(bits) = flags.as_number().map(|number| number as u32) else {
        return Err(vm.throw_error(ErrorKind::Type, "not a RegExp string iterator"));
    };
    if bits & ITERATOR_DONE != 0 {
        return iter_result(vm, Value::UNDEFINED, true);
    }
    let matcher = vm.private_slot(this, names::ITER_TARGET)?;
    let input_value = vm.private_slot(this, names::REGEXP_ITERATOR_STRING)?;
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
            .ok_or(Exn(&Failure::Internal("regexp iterator matcher")))?;
        let this_index = last_index(vm, matcher_object)?;
        let text = flat_text(vm, input_value)?;
        let unicode = bits & ITERATOR_UNICODE != 0;
        let next = advance(vm.heap.string(text)?, this_index, unicode);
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
    let len = vm.heap.flat(text)?.len();
    vm.charge_native_work(len as u64 * 8)?;
    // The units, and up to six for each.
    vm.need(len.saturating_mul(2 + 12 * 3))?;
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
