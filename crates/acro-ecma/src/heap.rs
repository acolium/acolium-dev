//! Data-oriented heap: compact object records, shared hidden-class shapes, contiguous slot and
//! element slabs, and an exact, compacting mark-compact collector.
//!
//! Handles are 32-bit indices. Objects never own individual allocations: their properties live
//! in runs of one slot slab and their indexed elements in runs of one element slab. A run that
//! outgrows its capacity is copied to the slab end; the collector reclaims abandoned runs.

use std::rc::Rc;

use crate::string::{FastMap, JsStr};
use crate::value::{ObjRef, StrRef, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Atom(pub u32);

/// Property names interned at runtime creation, in this order.
pub mod names {
    use super::Atom;
    pub const LENGTH: Atom = Atom(0);
    pub const PROTOTYPE: Atom = Atom(1);
    pub const CONSTRUCTOR: Atom = Atom(2);
    pub const MESSAGE: Atom = Atom(3);
    pub const NAME: Atom = Atom(4);
    pub const VALUE_OF: Atom = Atom(5);
    pub const TO_STRING: Atom = Atom(6);
    pub const PREDEFINED: [&str; 7] = [
        "length",
        "prototype",
        "constructor",
        "message",
        "name",
        "valueOf",
        "toString",
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    OutOfMemory,
    /// A string would exceed the maximum length; script sees a `RangeError`.
    StringTooLong,
    Internal(&'static str),
}

/// Maximum string length in UTF-16 code units (2^30 - 1, as in common engines).
pub const MAX_STRING_UNITS: usize = (1 << 30) - 1;
/// Concatenations shorter than this are copied; longer ones become rope nodes.
const MIN_ROPE_UNITS: usize = 64;
/// Accounted size of a rope node's payload.
const ROPE_NODE_BYTES: usize = 16;

enum StrEntry {
    Flat(JsStr),
    Rope {
        left: StrRef,
        right: StrRef,
        len: u32,
        latin1: bool,
    },
}

impl StrEntry {
    fn payload_bytes(&self) -> usize {
        match self {
            Self::Flat(string) => string.payload_bytes(),
            Self::Rope { .. } => ROPE_NODE_BYTES,
        }
    }

    fn is_latin1(&self) -> bool {
        match self {
            Self::Flat(string) => matches!(string, JsStr::Latin1(_)),
            Self::Rope { latin1, .. } => *latin1,
        }
    }
}

pub type HeapResult<T> = Result<T, Fault>;

/// Accounted per-atom cost beyond the name payload.
const ATOM_OVERHEAD_BYTES: usize = 48;

pub struct AtomTable {
    names: Vec<Rc<JsStr>>,
    map: FastMap<Rc<JsStr>, Atom>,
    bytes: usize,
}

impl AtomTable {
    fn new() -> Self {
        let mut table = Self {
            names: Vec::new(),
            map: FastMap::default(),
            bytes: 0,
        };
        for name in names::PREDEFINED {
            // The predefined names are a few hundred bytes, charged before any limit applies.
            let _ = table.intern_within(JsStr::from_str_lossless(name), usize::MAX);
        }
        table
    }

    /// Accounted cost of one atom: its payload plus the name vector, `Rc` header and map
    /// entry, estimated as 48 bytes.
    fn cost(name: &JsStr) -> usize {
        name.payload_bytes().saturating_add(ATOM_OVERHEAD_BYTES)
    }

    /// Interns `name` if its accounted cost fits in `available` bytes. Existing names are
    /// free. Nothing is recorded when the name does not fit.
    pub fn intern_within(&mut self, name: JsStr, available: usize) -> HeapResult<Atom> {
        if let Some(&atom) = self.map.get(&name) {
            return Ok(atom);
        }
        let cost = Self::cost(&name);
        if cost > available {
            return Err(Fault::OutOfMemory);
        }
        let atom = Atom(u32::try_from(self.names.len()).map_err(|_| Fault::OutOfMemory)?);
        self.names.try_reserve(1).map_err(|_| Fault::OutOfMemory)?;
        self.map.try_reserve(1).map_err(|_| Fault::OutOfMemory)?;
        self.bytes += cost;
        let name = Rc::new(name);
        self.names.push(Rc::clone(&name));
        self.map.insert(name, atom);
        Ok(atom)
    }

    /// Accounted bytes of all interned names.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    #[must_use]
    pub fn lookup(&self, name: &JsStr) -> Option<Atom> {
        self.map.get(name).copied()
    }

    #[must_use]
    pub fn name(&self, atom: Atom) -> Option<&JsStr> {
        self.names.get(atom.0 as usize).map(|name| &**name)
    }
}

pub const NO_OBJECT: u32 = u32::MAX;
const DICT_FLAG: u32 = 1 << 31;
const ROOT_SHAPE: u32 = 0;
/// Objects with more named properties switch to a per-object dictionary.
const DICTIONARY_THRESHOLD: u32 = 64;
const MIN_GC_THRESHOLD: usize = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ordinary,
    Array,
    Closure { code: u32, env: u32 },
    Native(u16),
    Env { parent: u32 },
}

#[derive(Clone, Copy, Debug)]
pub struct Object {
    pub proto: Value,
    pub shape: u32,
    pub kind: Kind,
    slots: u32,
    slot_cap: u32,
    elems: u32,
    elem_len: u32,
    elem_cap: u32,
}

const _: () = assert!(core::mem::size_of::<Object>() <= 48);

enum Transitions {
    None,
    One(Atom, u32),
    Many(Box<FastMap<Atom, u32>>),
}

struct Shape {
    parent: u32,
    key: Atom,
    count: u32,
    transitions: Transitions,
}

struct Dict {
    keys: Vec<Atom>,
    index: FastMap<Atom, u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapStats {
    pub used_bytes: usize,
    pub limit_bytes: usize,
    pub objects: usize,
    pub strings: usize,
    pub shapes: usize,
    pub collections: u64,
}

/// Visits every root slot so the collector can mark and then forward it.
pub trait Roots {
    fn visit(&mut self, visitor: &mut dyn FnMut(&mut Value));

    /// Called once object marking is complete, with the code index of every live closure, and
    /// again when forwarding. The implementation decides which compiled code stays alive and
    /// visits its constants. Constants must not refer to objects: object marking is finished.
    fn visit_code(&mut self, _closure_codes: &[u32], _visitor: &mut dyn FnMut(&mut Value)) {}
}

pub struct Heap {
    objects: Vec<Object>,
    slots: Vec<Value>,
    elems: Vec<Value>,
    strings: Vec<StrEntry>,
    string_bytes: usize,
    shapes: Vec<Shape>,
    dicts: Vec<Dict>,
    dict_bytes: usize,
    pub atoms: AtomTable,
    limit: usize,
    gc_threshold: usize,
    collections: u64,
    /// Set by allocation paths; lets non-allocating loops skip the threshold check.
    allocated: bool,
    /// Running total of [`Heap::recount`], updated at every capacity or payload change.
    accounted: usize,
}

/// Accounted per-shape cost of transition tables beyond the `Shape` record itself.
const SHAPE_EXTRA_BYTES: usize = 16;
/// Accounted cost of one dictionary entry: its key in the ordered list and its index entry.
const DICT_ENTRY_BYTES: usize = 16;

fn vec_bytes<T>(vec: &Vec<T>) -> usize {
    vec.capacity() * core::mem::size_of::<T>()
}

/// Grows `vec` for `additional` items without exceeding the heap limit, returning the bytes of
/// capacity added so the caller can keep the running total exact.
fn reserve<T>(vec: &mut Vec<T>, additional: usize, used: usize, limit: usize) -> HeapResult<usize> {
    let needed = vec
        .len()
        .checked_add(additional)
        .ok_or(Fault::OutOfMemory)?;
    if needed <= vec.capacity() {
        return Ok(0);
    }
    let size = core::mem::size_of::<T>();
    let before = vec.capacity();
    let mut target = needed.max(before + before / 2).max(8);
    if used + (target - before) * size > limit {
        target = needed;
        if used + (target - before) * size > limit {
            return Err(Fault::OutOfMemory);
        }
    }
    vec.try_reserve_exact(target - vec.len())
        .map_err(|_| Fault::OutOfMemory)?;
    Ok((vec.capacity() - before) * size)
}

impl Heap {
    #[must_use]
    pub fn new(limit: usize) -> Self {
        let mut heap = Self {
            accounted: 0,
            objects: Vec::new(),
            slots: Vec::new(),
            elems: Vec::new(),
            strings: Vec::new(),
            string_bytes: 0,
            shapes: vec![Shape {
                parent: ROOT_SHAPE,
                key: Atom(u32::MAX),
                count: 0,
                transitions: Transitions::None,
            }],
            dicts: Vec::new(),
            dict_bytes: 0,
            atoms: AtomTable::new(),
            limit,
            gc_threshold: MIN_GC_THRESHOLD.min(limit),
            collections: 0,
            allocated: false,
        };
        heap.accounted = heap.recount();
        heap
    }

    /// Engine heap bytes: arena capacities, string and dictionary payloads, shapes and atoms.
    /// Maintained incrementally; [`Self::recount`] is the reference definition.
    #[inline]
    #[must_use]
    pub fn used_bytes(&self) -> usize {
        self.accounted + self.atoms.bytes
    }

    /// Recomputes `accounted` from scratch (everything in `used_bytes` except atoms).
    fn recount(&self) -> usize {
        vec_bytes(&self.objects)
            + vec_bytes(&self.slots)
            + vec_bytes(&self.elems)
            + vec_bytes(&self.strings)
            + self.string_bytes
            + vec_bytes(&self.shapes)
            + self.shapes.len() * SHAPE_EXTRA_BYTES
            + vec_bytes(&self.dicts)
            + self.dict_bytes
    }

    #[must_use]
    pub fn stats(&self) -> HeapStats {
        HeapStats {
            used_bytes: self.used_bytes(),
            limit_bytes: self.limit,
            objects: self.objects.len(),
            strings: self.strings.len(),
            shapes: self.shapes.len(),
            collections: self.collections,
        }
    }

    /// Collection trigger heuristic, recomputed only after an allocation. The hard limit is
    /// enforced separately and exactly at allocation time.
    #[inline]
    pub fn should_collect(&mut self) -> bool {
        if !self.allocated {
            return false;
        }
        self.allocated = false;
        self.used_bytes() > self.gc_threshold
    }

    /// Bytes that may still be allocated before the hard limit.
    #[must_use]
    pub fn available_bytes(&self) -> usize {
        self.limit.saturating_sub(self.used_bytes())
    }

    /// Interns a property name, charged against the heap limit.
    pub fn intern(&mut self, name: JsStr) -> HeapResult<Atom> {
        let available = self.available_bytes();
        self.atoms.intern_within(name, available)
    }

    /// Whether interning `name` as a new atom would fit within the limit.
    #[must_use]
    pub fn atom_fits(&self, name: &JsStr) -> bool {
        AtomTable::cost(name) <= self.available_bytes()
    }

    pub fn intern_str(&mut self, name: &str) -> HeapResult<Atom> {
        self.intern(JsStr::from_str_lossless(name))
    }

    /// Usage after charging `extra` bytes, or out-of-memory if that exceeds the limit. Pass the
    /// result to `reserve` so arena growth and the extra are checked as one delta.
    fn charged_total(&self, extra: usize) -> HeapResult<usize> {
        self.used_bytes()
            .checked_add(extra)
            .filter(|&total| total <= self.limit)
            .ok_or(Fault::OutOfMemory)
    }

    fn charge(&self, extra: usize) -> HeapResult<()> {
        if self.used_bytes().saturating_add(extra) > self.limit {
            Err(Fault::OutOfMemory)
        } else {
            Ok(())
        }
    }

    // ------------------------------------------------------------------ strings

    fn push_string(&mut self, entry: StrEntry) -> HeapResult<StrRef> {
        self.allocated = true;
        let bytes = entry.payload_bytes();
        // The payload and any string-table growth are one transaction: the table may only
        // grow into headroom that remains after the payload is charged.
        let used_with_payload = self
            .used_bytes()
            .checked_add(bytes)
            .ok_or(Fault::OutOfMemory)?;
        if used_with_payload > self.limit {
            return Err(Fault::OutOfMemory);
        }
        self.accounted += reserve(&mut self.strings, 1, used_with_payload, self.limit)?;
        if self.strings.len() >= u32::MAX as usize {
            return Err(Fault::OutOfMemory);
        }
        let handle = StrRef(self.strings.len() as u32);
        self.string_bytes += bytes;
        self.accounted += bytes;
        self.strings.push(entry);
        Ok(handle)
    }

    pub fn alloc_string(&mut self, string: JsStr) -> HeapResult<StrRef> {
        self.push_string(StrEntry::Flat(string))
    }

    fn entry(&self, handle: StrRef) -> HeapResult<&StrEntry> {
        self.strings
            .get(handle.0 as usize)
            .ok_or(Fault::Internal("dangling string handle"))
    }

    /// Contents of a flat string. Callers flatten ropes first with [`Self::flat`].
    pub fn string(&self, handle: StrRef) -> HeapResult<&JsStr> {
        match self.entry(handle)? {
            StrEntry::Flat(string) => Ok(string),
            StrEntry::Rope { .. } => Err(Fault::Internal("string read without flattening")),
        }
    }

    /// Length in UTF-16 code units, without flattening.
    pub fn string_len(&self, handle: StrRef) -> HeapResult<usize> {
        Ok(match self.entry(handle)? {
            StrEntry::Flat(string) => string.len(),
            StrEntry::Rope { len, .. } => *len as usize,
        })
    }

    /// Contents of any string, flattening a rope in place first.
    pub fn flat(&mut self, handle: StrRef) -> HeapResult<&JsStr> {
        self.flatten(handle)?;
        self.string(handle)
    }

    /// Joins two strings. Long results become O(1) rope nodes, flattened on first read.
    pub fn concat(&mut self, left: StrRef, right: StrRef) -> HeapResult<StrRef> {
        let left_len = self.string_len(left)?;
        let right_len = self.string_len(right)?;
        let len = left_len
            .checked_add(right_len)
            .filter(|&len| len <= MAX_STRING_UNITS)
            .ok_or(Fault::StringTooLong)?;
        if right_len == 0 {
            return Ok(left);
        }
        if left_len == 0 {
            return Ok(right);
        }
        if len < MIN_ROPE_UNITS {
            let joined = self.flat(left)?.clone().concat(self.flat(right)?);
            return self.alloc_string(joined);
        }
        let latin1 = self.entry(left)?.is_latin1() && self.entry(right)?.is_latin1();
        self.push_string(StrEntry::Rope {
            left,
            right,
            len: len as u32,
            latin1,
        })
    }

    /// Replaces a rope with its flat contents. Traversal uses an explicit stack, so deep
    /// left-leaning ropes from repeated appends cannot exhaust the native stack.
    fn flatten(&mut self, handle: StrRef) -> HeapResult<()> {
        let &StrEntry::Rope { len, latin1, .. } = self.entry(handle)? else {
            return Ok(());
        };
        let len = len as usize;
        let payload = if latin1 { len } else { len * 2 };
        self.charge(payload)?;
        let mut latin1_units: Vec<u8> = Vec::new();
        let mut utf16_units: Vec<u16> = Vec::new();
        if latin1 {
            latin1_units
                .try_reserve_exact(len)
                .map_err(|_| Fault::OutOfMemory)?;
        } else {
            utf16_units
                .try_reserve_exact(len)
                .map_err(|_| Fault::OutOfMemory)?;
        }
        let mut pending = vec![handle];
        while let Some(next) = pending.pop() {
            match self.entry(next)? {
                StrEntry::Rope { left, right, .. } => {
                    pending.push(*right);
                    pending.push(*left);
                }
                StrEntry::Flat(JsStr::Latin1(bytes)) => {
                    if latin1 {
                        latin1_units.extend_from_slice(bytes);
                    } else {
                        utf16_units.extend(bytes.iter().map(|&byte| u16::from(byte)));
                    }
                }
                StrEntry::Flat(JsStr::Utf16(units)) => {
                    if latin1 {
                        return Err(Fault::Internal("rope Latin-1 flag is wrong"));
                    }
                    utf16_units.extend_from_slice(units);
                }
            }
        }
        let flat = if latin1 {
            JsStr::Latin1(latin1_units.into())
        } else {
            JsStr::Utf16(utf16_units.into())
        };
        if flat.len() != len {
            return Err(Fault::Internal("rope length mismatch"));
        }
        let entry = self
            .strings
            .get_mut(handle.0 as usize)
            .ok_or(Fault::Internal("dangling string handle"))?;
        let old_bytes = entry.payload_bytes();
        *entry = StrEntry::Flat(flat);
        self.string_bytes = self.string_bytes - old_bytes + payload;
        self.accounted = self.accounted - old_bytes + payload;
        Ok(())
    }

    // ------------------------------------------------------------------ objects

    pub fn alloc_object(&mut self, proto: Value, kind: Kind) -> HeapResult<ObjRef> {
        self.allocated = true;
        let used = self.used_bytes();
        self.accounted += reserve(&mut self.objects, 1, used, self.limit)?;
        if self.objects.len() >= NO_OBJECT as usize {
            return Err(Fault::OutOfMemory);
        }
        let handle = ObjRef(self.objects.len() as u32);
        self.objects.push(Object {
            proto,
            shape: ROOT_SHAPE,
            kind,
            slots: 0,
            slot_cap: 0,
            elems: 0,
            elem_len: 0,
            elem_cap: 0,
        });
        Ok(handle)
    }

    /// Allocates a declarative environment with `size` slots initialised to `undefined`.
    pub fn alloc_env(&mut self, parent: u32, size: u16) -> HeapResult<ObjRef> {
        let env = self.alloc_object(Value::NULL, Kind::Env { parent })?;
        if size > 0 {
            let start = self.alloc_run(usize::from(size), true)?;
            let object = self.object_mut(env)?;
            object.slots = start;
            object.slot_cap = u32::from(size);
        }
        Ok(env)
    }

    /// Copies an environment (per-iteration `let` bindings).
    pub fn clone_env(&mut self, env: ObjRef) -> HeapResult<ObjRef> {
        let source = *self.object(env)?;
        let Kind::Env { parent } = source.kind else {
            return Err(Fault::Internal("clone of non-environment"));
        };
        let size = source.slot_cap as usize;
        let copy = self.alloc_object(Value::NULL, Kind::Env { parent })?;
        if size > 0 {
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.slots, size, used, self.limit)?;
            let start = self.slots.len();
            let from = source.slots as usize;
            self.slots.extend_from_within(from..from + size);
            let object = self.object_mut(copy)?;
            object.slots = start as u32;
            object.slot_cap = size as u32;
        }
        Ok(copy)
    }

    #[inline]
    pub fn object(&self, handle: ObjRef) -> HeapResult<&Object> {
        self.objects
            .get(handle.0 as usize)
            .ok_or(Fault::Internal("dangling object handle"))
    }

    #[inline]
    pub fn object_mut(&mut self, handle: ObjRef) -> HeapResult<&mut Object> {
        self.objects
            .get_mut(handle.0 as usize)
            .ok_or(Fault::Internal("dangling object handle"))
    }

    fn alloc_run(&mut self, size: usize, slots: bool) -> HeapResult<u32> {
        self.allocated = true;
        let used = self.used_bytes();
        let slab = if slots {
            &mut self.slots
        } else {
            &mut self.elems
        };
        self.accounted += reserve(slab, size, used, self.limit)?;
        let start = slab.len();
        if start + size > u32::MAX as usize {
            return Err(Fault::OutOfMemory);
        }
        slab.resize(start + size, Value::UNDEFINED);
        Ok(start as u32)
    }

    #[inline]
    pub fn env_get(&self, env: ObjRef, slot: u16) -> HeapResult<Value> {
        let object = self.object(env)?;
        if u32::from(slot) >= object.slot_cap {
            return Err(Fault::Internal("environment slot out of range"));
        }
        self.slots
            .get(object.slots as usize + usize::from(slot))
            .copied()
            .ok_or(Fault::Internal("environment slot out of range"))
    }

    #[inline]
    pub fn env_set(&mut self, env: ObjRef, slot: u16, value: Value) -> HeapResult<()> {
        let object = *self.object(env)?;
        if u32::from(slot) >= object.slot_cap {
            return Err(Fault::Internal("environment slot out of range"));
        }
        let cell = self
            .slots
            .get_mut(object.slots as usize + usize::from(slot))
            .ok_or(Fault::Internal("environment slot out of range"))?;
        *cell = value;
        Ok(())
    }

    pub fn env_parent(&self, env: ObjRef) -> HeapResult<u32> {
        match self.object(env)?.kind {
            Kind::Env { parent } => Ok(parent),
            _ => Err(Fault::Internal("environment chain is corrupt")),
        }
    }

    // ------------------------------------------------------------------ named properties

    fn shape_lookup(&self, mut shape: u32, key: Atom) -> Option<u32> {
        while shape != ROOT_SHAPE {
            let node = self.shapes.get(shape as usize)?;
            if node.key == key {
                return Some(node.count - 1);
            }
            shape = node.parent;
        }
        None
    }

    fn shape_transition(&mut self, shape: u32, key: Atom) -> HeapResult<u32> {
        let existing = match &self
            .shapes
            .get(shape as usize)
            .ok_or(Fault::Internal("bad shape"))?
            .transitions
        {
            Transitions::None => None,
            Transitions::One(atom, next) => (*atom == key).then_some(*next),
            Transitions::Many(map) => map.get(&key).copied(),
        };
        if let Some(next) = existing {
            return Ok(next);
        }
        // The shape record and its accounted transition-table extra are one allocation: the
        // vector may only grow into headroom left after the extra is charged.
        let used_with_extra = self.charged_total(SHAPE_EXTRA_BYTES)?;
        self.accounted += reserve(&mut self.shapes, 1, used_with_extra, self.limit)?;
        let next = u32::try_from(self.shapes.len()).map_err(|_| Fault::OutOfMemory)?;
        let count = self.shapes.get(shape as usize).map_or(0, |node| node.count) + 1;
        self.shapes.push(Shape {
            parent: shape,
            key,
            count,
            transitions: Transitions::None,
        });
        self.accounted += SHAPE_EXTRA_BYTES;
        let node = self
            .shapes
            .get_mut(shape as usize)
            .ok_or(Fault::Internal("bad shape"))?;
        node.transitions = match core::mem::replace(&mut node.transitions, Transitions::None) {
            Transitions::None => Transitions::One(key, next),
            Transitions::One(atom, other) => {
                let mut map = FastMap::default();
                map.insert(atom, other);
                map.insert(key, next);
                Transitions::Many(Box::new(map))
            }
            Transitions::Many(mut map) => {
                map.insert(key, next);
                Transitions::Many(map)
            }
        };
        Ok(next)
    }

    /// Own-property slot index for `key`, if present.
    #[inline]
    pub fn own_slot(&self, object: &Object, key: Atom) -> Option<u32> {
        if object.shape & DICT_FLAG != 0 {
            let dict = self.dicts.get((object.shape & !DICT_FLAG) as usize)?;
            dict.index.get(&key).copied()
        } else {
            self.shape_lookup(object.shape, key)
        }
    }

    #[inline]
    pub fn slot_value(&self, object: &Object, slot: u32) -> HeapResult<Value> {
        self.slots
            .get((object.slots + slot) as usize)
            .copied()
            .ok_or(Fault::Internal("property slot out of range"))
    }

    #[inline]
    pub fn set_slot_value(&mut self, handle: ObjRef, slot: u32, value: Value) -> HeapResult<()> {
        let start = self.object(handle)?.slots;
        let cell = self
            .slots
            .get_mut((start + slot) as usize)
            .ok_or(Fault::Internal("property slot out of range"))?;
        *cell = value;
        Ok(())
    }

    pub fn get_own(&self, handle: ObjRef, key: Atom) -> HeapResult<Option<Value>> {
        let object = self.object(handle)?;
        match self.own_slot(object, key) {
            Some(slot) => self.slot_value(object, slot).map(Some),
            None => Ok(None),
        }
    }

    /// Whether this object's shape may be cached by inline caches.
    #[inline]
    #[must_use]
    pub fn cacheable_shape(shape: u32) -> bool {
        shape & DICT_FLAG == 0
    }

    fn property_count(&self, object: &Object) -> u32 {
        if object.shape & DICT_FLAG != 0 {
            self.dicts
                .get((object.shape & !DICT_FLAG) as usize)
                .map_or(0, |dict| dict.keys.len() as u32)
        } else {
            self.shapes
                .get(object.shape as usize)
                .map_or(0, |shape| shape.count)
        }
    }

    fn ensure_slot_capacity(&mut self, handle: ObjRef, needed: u32) -> HeapResult<()> {
        let object = *self.object(handle)?;
        if needed <= object.slot_cap {
            return Ok(());
        }
        self.allocated = true;
        let new_cap = needed.max(object.slot_cap * 2).max(4);
        let used = self.used_bytes();
        self.accounted += reserve(&mut self.slots, new_cap as usize, used, self.limit)?;
        let start = self.slots.len();
        let live = self.property_count(&object) as usize;
        let from = object.slots as usize;
        self.slots.extend_from_within(from..from + live);
        self.slots
            .resize(start + new_cap as usize, Value::UNDEFINED);
        let object = self.object_mut(handle)?;
        object.slots = start as u32;
        object.slot_cap = new_cap;
        Ok(())
    }

    /// Adds a new own property. The caller has established that `key` is not present.
    /// Returns the previous shape and the slot, for inline-cache updates.
    pub fn add_property(
        &mut self,
        handle: ObjRef,
        key: Atom,
        value: Value,
    ) -> HeapResult<(u32, u32)> {
        self.allocated = true;
        let object = *self.object(handle)?;
        let count = self.property_count(&object);
        if object.shape & DICT_FLAG == 0 && count >= DICTIONARY_THRESHOLD {
            self.convert_to_dictionary(handle)?;
        }
        let object = *self.object(handle)?;
        self.ensure_slot_capacity(handle, count + 1)?;
        if object.shape & DICT_FLAG != 0 {
            let index = (object.shape & !DICT_FLAG) as usize;
            self.charge(DICT_ENTRY_BYTES)?;
            let dict = self
                .dicts
                .get_mut(index)
                .ok_or(Fault::Internal("bad dictionary"))?;
            dict.keys.push(key);
            dict.index.insert(key, count);
            self.dict_bytes += DICT_ENTRY_BYTES;
            self.accounted += DICT_ENTRY_BYTES;
        } else {
            let next = self.shape_transition(object.shape, key)?;
            self.object_mut(handle)?.shape = next;
        }
        self.set_slot_value(handle, count, value)?;
        Ok((object.shape, count))
    }

    /// Applies a cached add-property transition when the slot run already has room.
    #[inline]
    pub fn try_cached_add(
        &mut self,
        handle: ObjRef,
        new_shape: u32,
        slot: u32,
        value: Value,
    ) -> bool {
        let Some(object) = self.objects.get_mut(handle.0 as usize) else {
            return false;
        };
        if slot >= object.slot_cap {
            return false;
        }
        let Some(cell) = self.slots.get_mut((object.slots + slot) as usize) else {
            return false;
        };
        *cell = value;
        object.shape = new_shape;
        true
    }

    fn convert_to_dictionary(&mut self, handle: ObjRef) -> HeapResult<()> {
        let object = *self.object(handle)?;
        let count = self.property_count(&object) as usize;
        // The dictionary payload and any growth of the dictionary list are one allocation.
        // Check before building the key table, so a failing conversion allocates nothing.
        let bytes = count
            .checked_mul(DICT_ENTRY_BYTES)
            .ok_or(Fault::OutOfMemory)?;
        let used_with_payload = self.charged_total(bytes)?;
        let mut keys = vec![Atom(0); count];
        let mut shape = object.shape;
        while shape != ROOT_SHAPE {
            let node = self
                .shapes
                .get(shape as usize)
                .ok_or(Fault::Internal("bad shape"))?;
            if let Some(key) = keys.get_mut(node.count as usize - 1) {
                *key = node.key;
            }
            shape = node.parent;
        }
        let index: FastMap<Atom, u32> = keys
            .iter()
            .enumerate()
            .map(|(slot, &key)| (key, slot as u32))
            .collect();
        self.accounted += reserve(&mut self.dicts, 1, used_with_payload, self.limit)?;
        self.dict_bytes += bytes;
        self.accounted += bytes;
        let dict_index = u32::try_from(self.dicts.len()).map_err(|_| Fault::OutOfMemory)?;
        self.dicts.push(Dict { keys, index });
        self.object_mut(handle)?.shape = DICT_FLAG | dict_index;
        Ok(())
    }

    // ------------------------------------------------------------------ elements

    #[must_use]
    pub fn element_len(object: &Object) -> u32 {
        object.elem_len
    }

    pub fn element(&self, object: &Object, index: u32) -> HeapResult<Option<Value>> {
        if index >= object.elem_len {
            return Ok(None);
        }
        let value = self
            .elems
            .get((object.elems + index) as usize)
            .copied()
            .ok_or(Fault::Internal("element out of range"))?;
        Ok((!value.is_hole()).then_some(value))
    }

    /// Writes an element, growing densely. Returns `false` when the index is too sparse for the
    /// dense representation.
    pub fn set_element(&mut self, handle: ObjRef, index: u32, value: Value) -> HeapResult<bool> {
        let object = *self.object(handle)?;
        if index < object.elem_len {
            let cell = self
                .elems
                .get_mut((object.elems + index) as usize)
                .ok_or(Fault::Internal("element out of range"))?;
            *cell = value;
            return Ok(true);
        }
        if index > object.elem_len.saturating_mul(2).saturating_add(1024) {
            return Ok(false);
        }
        let new_len = index + 1;
        if new_len > object.elem_cap {
            self.allocated = true;
            let new_cap = new_len.max(object.elem_cap.saturating_mul(2)).max(4);
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.elems, new_cap as usize, used, self.limit)?;
            let start = self.elems.len();
            let from = object.elems as usize;
            self.elems
                .extend_from_within(from..from + object.elem_len as usize);
            self.elems.resize(start + new_cap as usize, Value::HOLE);
            let record = self.object_mut(handle)?;
            record.elems = start as u32;
            record.elem_cap = new_cap;
        }
        let record = *self.object(handle)?;
        for slot in record.elem_len..index {
            if let Some(cell) = self.elems.get_mut((record.elems + slot) as usize) {
                *cell = Value::HOLE;
            }
        }
        let cell = self
            .elems
            .get_mut((record.elems + index) as usize)
            .ok_or(Fault::Internal("element out of range"))?;
        *cell = value;
        self.object_mut(handle)?.elem_len = new_len;
        Ok(true)
    }

    pub fn truncate_elements(&mut self, handle: ObjRef, len: u32) -> HeapResult<()> {
        let object = self.object_mut(handle)?;
        object.elem_len = object.elem_len.min(len);
        Ok(())
    }

    // ------------------------------------------------------------------ collection

    /// Marks from `roots`, compacts every arena and rewrites all handles.
    pub fn collect(&mut self, roots: &mut dyn Roots) {
        debug_assert_eq!(self.accounted, self.recount(), "heap accounting drifted");
        let object_count = self.objects.len();
        let mut object_live = vec![false; object_count];
        let mut string_live = vec![false; self.strings.len()];
        let mut stack: Vec<u32> = Vec::new();

        let mark = |value: Value,
                    stack: &mut Vec<u32>,
                    object_live: &mut [bool],
                    string_live: &mut [bool]| {
            if let Some(object) = value.as_object() {
                if let Some(live) = object_live.get_mut(object.0 as usize) {
                    if !*live {
                        *live = true;
                        stack.push(object.0);
                    }
                }
            } else if let Some(string) = value.as_string() {
                if let Some(live) = string_live.get_mut(string.0 as usize) {
                    *live = true;
                }
            }
        };
        roots.visit(&mut |value| mark(*value, &mut stack, &mut object_live, &mut string_live));
        while let Some(index) = stack.pop() {
            let Some(object) = self.objects.get(index as usize).copied() else {
                continue;
            };
            mark(object.proto, &mut stack, &mut object_live, &mut string_live);
            match object.kind {
                Kind::Closure { env, .. } | Kind::Env { parent: env } if env != NO_OBJECT => {
                    mark(
                        Value::object(ObjRef(env)),
                        &mut stack,
                        &mut object_live,
                        &mut string_live,
                    );
                }
                _ => {}
            }
            let slot_count = match object.kind {
                Kind::Env { .. } => object.slot_cap,
                _ => self.property_count(&object),
            } as usize;
            let start = object.slots as usize;
            if let Some(slots) = self.slots.get(start..start + slot_count) {
                for &value in slots {
                    mark(value, &mut stack, &mut object_live, &mut string_live);
                }
            }
            let start = object.elems as usize;
            if let Some(elems) = self.elems.get(start..start + object.elem_len as usize) {
                for &value in elems {
                    mark(value, &mut stack, &mut object_live, &mut string_live);
                }
            }
        }
        // Many closures usually share a few code indices; report each once.
        let mut closure_codes: Vec<u32> = Vec::new();
        let mut code_seen: Vec<bool> = Vec::new();
        for (object, &live) in self.objects.iter().zip(&object_live) {
            if let (Kind::Closure { code, .. }, true) = (object.kind, live) {
                let index = code as usize;
                if index >= code_seen.len() {
                    code_seen.resize(index + 1, false);
                }
                if let Some(seen) = code_seen.get_mut(index) {
                    if !*seen {
                        *seen = true;
                        closure_codes.push(code);
                    }
                }
            }
        }
        roots.visit_code(&closure_codes, &mut |value| {
            mark(*value, &mut stack, &mut object_live, &mut string_live);
        });
        debug_assert!(stack.is_empty(), "code constants must not refer to objects");
        // Strings reference only strings (rope children), so they are traced after objects.
        let mut pending: Vec<u32> = string_live
            .iter()
            .enumerate()
            .filter(|&(index, &live)| {
                live && matches!(self.strings.get(index), Some(StrEntry::Rope { .. }))
            })
            .map(|(index, _)| index as u32)
            .collect();
        while let Some(index) = pending.pop() {
            if let Some(&StrEntry::Rope { left, right, .. }) = self.strings.get(index as usize) {
                for child in [left, right] {
                    if let Some(live) = string_live.get_mut(child.0 as usize) {
                        if !*live {
                            *live = true;
                            pending.push(child.0);
                        }
                    }
                }
            }
        }

        let mut object_map = vec![NO_OBJECT; object_count];
        let mut next = 0_u32;
        for (index, live) in object_live.iter().enumerate() {
            if *live {
                object_map[index] = next;
                next += 1;
            }
        }
        let mut string_map = vec![u32::MAX; self.strings.len()];
        let mut next = 0_u32;
        for (index, live) in string_live.iter().enumerate() {
            if *live {
                string_map[index] = next;
                next += 1;
            }
        }

        let live_objects = object_live.iter().filter(|&&live| live).count();
        let mut objects = Vec::with_capacity(live_objects);
        let mut slots = Vec::new();
        let mut elems = Vec::new();
        let mut dicts = Vec::new();
        let mut old_dicts: Vec<Option<Dict>> = core::mem::take(&mut self.dicts)
            .into_iter()
            .map(Some)
            .collect();
        let forward_object = |handle: u32| -> u32 {
            if handle == NO_OBJECT {
                NO_OBJECT
            } else {
                object_map
                    .get(handle as usize)
                    .copied()
                    .unwrap_or(NO_OBJECT)
            }
        };
        for (index, object) in self.objects.iter().enumerate() {
            if !object_live[index] {
                continue;
            }
            let mut moved = *object;
            moved.proto = object.proto.forwarded(&object_map, &string_map);
            moved.kind = match object.kind {
                Kind::Closure { code, env } => Kind::Closure {
                    code,
                    env: forward_object(env),
                },
                Kind::Env { parent } => Kind::Env {
                    parent: forward_object(parent),
                },
                other => other,
            };
            let slot_count = if object.shape & DICT_FLAG != 0 {
                let dict_index = (object.shape & !DICT_FLAG) as usize;
                let dict = old_dicts.get_mut(dict_index).and_then(Option::take);
                let count = dict.as_ref().map_or(0, |dict| dict.keys.len());
                if let Some(dict) = dict {
                    moved.shape = DICT_FLAG | dicts.len() as u32;
                    dicts.push(dict);
                }
                count
            } else if matches!(object.kind, Kind::Env { .. }) {
                object.slot_cap as usize
            } else {
                self.shapes
                    .get(object.shape as usize)
                    .map_or(0, |shape| shape.count as usize)
            };
            let start = object.slots as usize;
            moved.slots = slots.len() as u32;
            let count = slot_count as u32;
            moved.slot_cap = if matches!(object.kind, Kind::Env { .. }) {
                count
            } else {
                object
                    .slot_cap
                    .min(count.saturating_add(count / 2))
                    .max(count)
            };
            if let Some(run) = self.slots.get(start..start + slot_count) {
                slots.extend(
                    run.iter()
                        .map(|value| value.forwarded(&object_map, &string_map)),
                );
            }
            slots.resize(
                moved.slots as usize + moved.slot_cap as usize,
                Value::UNDEFINED,
            );
            let start = object.elems as usize;
            moved.elems = elems.len() as u32;
            // Keep bounded growth headroom: shrinking a growing array to its exact length would
            // make the next append copy the whole run, and repeated collections quadratic.
            let headroom = object.elem_len / 2;
            moved.elem_cap = object
                .elem_cap
                .min(object.elem_len.saturating_add(headroom))
                .max(object.elem_len);
            if let Some(run) = self.elems.get(start..start + object.elem_len as usize) {
                elems.extend(
                    run.iter()
                        .map(|value| value.forwarded(&object_map, &string_map)),
                );
            }
            elems.resize(moved.elems as usize + moved.elem_cap as usize, Value::HOLE);
            objects.push(moved);
        }
        let mut string_index = 0;
        self.strings.retain(|_| {
            let live = string_live.get(string_index).copied().unwrap_or(false);
            string_index += 1;
            live
        });
        self.strings.shrink_to_fit();
        let forward_string = |handle: StrRef| {
            StrRef(
                string_map
                    .get(handle.0 as usize)
                    .copied()
                    .unwrap_or(u32::MAX),
            )
        };
        for entry in &mut self.strings {
            if let StrEntry::Rope { left, right, .. } = entry {
                *left = forward_string(*left);
                *right = forward_string(*right);
            }
        }
        self.string_bytes = self.strings.iter().map(StrEntry::payload_bytes).sum();
        self.dict_bytes = dicts
            .iter()
            .map(|dict: &Dict| dict.keys.len() * DICT_ENTRY_BYTES)
            .sum();
        self.objects = objects;
        self.slots = slots;
        self.elems = elems;
        self.dicts = dicts;
        self.accounted = self.recount();
        roots.visit(&mut |value| *value = value.forwarded(&object_map, &string_map));
        roots.visit_code(&closure_codes, &mut |value| {
            *value = value.forwarded(&object_map, &string_map);
        });
        self.collections += 1;
        let used = self.used_bytes();
        self.gc_threshold = used.saturating_mul(2).max(MIN_GC_THRESHOLD).min(self.limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct VecRoots(Vec<Value>);

    impl Roots for VecRoots {
        fn visit(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
            for value in &mut self.0 {
                visitor(value);
            }
        }
    }

    #[test]
    fn shapes_are_shared_between_objects_with_the_same_layout() {
        let mut heap = Heap::new(1 << 20);
        let x = heap.intern_str("x").expect("intern");
        let y = heap.intern_str("y").expect("intern");
        let a = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("alloc");
        let b = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("alloc");
        for object in [a, b] {
            heap.add_property(object, x, Value::number(1.0)).expect("x");
            heap.add_property(object, y, Value::number(2.0)).expect("y");
        }
        let shape_a = heap.object(a).expect("a").shape;
        assert_eq!(shape_a, heap.object(b).expect("b").shape);
        assert_eq!(heap.shapes.len(), 3);
        assert_eq!(heap.get_own(b, y).expect("get"), Some(Value::number(2.0)));
    }

    #[test]
    fn many_properties_switch_to_a_dictionary() {
        let mut heap = Heap::new(1 << 22);
        let object = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("alloc");
        for index in 0..200 {
            let key = heap.intern_str(&format!("k{index}")).expect("intern");
            heap.add_property(object, key, Value::number(f64::from(index)))
                .expect("add");
        }
        assert!(!Heap::cacheable_shape(
            heap.object(object).expect("o").shape
        ));
        let key = heap.intern_str("k150").expect("intern");
        assert_eq!(
            heap.get_own(object, key).expect("get"),
            Some(Value::number(150.0))
        );
    }

    #[test]
    fn collection_compacts_and_rewrites_handles() {
        let mut heap = Heap::new(1 << 22);
        let key = heap.intern_str("next").expect("intern");
        let mut kept = Vec::new();
        for index in 0..1000 {
            let object = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("alloc");
            let text = heap
                .alloc_string(JsStr::from_str_lossless(&format!("s{index}")))
                .expect("string");
            heap.add_property(object, key, Value::string(text))
                .expect("add");
            if index % 10 == 0 {
                kept.push(Value::object(object));
            }
        }
        let before = heap.stats();
        let mut roots = VecRoots(kept);
        heap.collect(&mut roots);
        let after = heap.stats();
        assert_eq!(after.objects, 100);
        assert_eq!(after.strings, 100);
        assert!(after.used_bytes < before.used_bytes);
        for (position, value) in roots.0.iter().enumerate() {
            let object = value.as_object().expect("object root");
            assert_eq!(object.0 as usize, position);
            let text = heap.get_own(object, key).expect("get").expect("present");
            let text = heap
                .string(text.as_string().expect("string"))
                .expect("live");
            assert_eq!(text.to_rust_string(), format!("s{}", position * 10));
        }
    }

    #[test]
    fn deep_ropes_flatten_iteratively_and_mix_encodings() {
        let mut heap = Heap::new(64 << 20);
        let piece = heap
            .alloc_string(JsStr::from_str_lossless(&"a".repeat(70)))
            .expect("piece");
        let mut rope = piece;
        for _ in 0..100_000 {
            rope = heap.concat(rope, piece).expect("append");
        }
        assert_eq!(heap.string_len(rope).expect("len"), 70 * 100_001);
        assert!(
            heap.string(rope).is_err(),
            "unflattened rope reads fail loudly"
        );
        assert_eq!(heap.flat(rope).expect("flat").len(), 70 * 100_001);
        let euro = heap
            .alloc_string(JsStr::from_str_lossless(&"€".repeat(40)))
            .expect("euro");
        let mixed = heap.concat(piece, euro).expect("mixed");
        let text = heap.flat(mixed).expect("flat").to_rust_string();
        assert_eq!(text, format!("{}{}", "a".repeat(70), "€".repeat(40)));
    }

    #[test]
    fn collection_keeps_rope_children_and_rewrites_them() {
        let mut heap = Heap::new(16 << 20);
        let left = heap
            .alloc_string(JsStr::from_str_lossless(&"x".repeat(50)))
            .expect("left");
        for _ in 0..100 {
            heap.alloc_string(JsStr::from_str_lossless("garbage"))
                .expect("garbage");
        }
        let right = heap
            .alloc_string(JsStr::from_str_lossless(&"y".repeat(50)))
            .expect("right");
        let rope = heap.concat(left, right).expect("rope");
        let mut roots = VecRoots(vec![Value::string(rope)]);
        heap.collect(&mut roots);
        assert_eq!(heap.stats().strings, 3);
        let rope = roots.0[0].as_string().expect("string root");
        let text = heap.flat(rope).expect("flat").to_rust_string();
        assert_eq!(text, format!("{}{}", "x".repeat(50), "y".repeat(50)));
    }

    #[test]
    fn incremental_accounting_matches_a_full_recount() {
        let mut heap = Heap::new(64 << 20);
        let mut roots = Vec::new();
        for index in 0..3000_u32 {
            let object = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("object");
            let key = heap
                .intern_str(&format!("p{}", index % 90))
                .expect("intern");
            heap.add_property(object, key, Value::number(f64::from(index)))
                .expect("property");
            heap.set_element(object, index % 50, Value::TRUE)
                .expect("element");
            let text = heap
                .alloc_string(JsStr::from_str_lossless(&"s".repeat(index as usize % 100)))
                .expect("string");
            let rope = heap.concat(text, text).expect("concat");
            if index % 7 == 0 {
                heap.flat(rope).expect("flatten");
                roots.push(Value::object(object));
            }
            let env = heap.alloc_env(NO_OBJECT, 3).expect("env");
            heap.clone_env(env).expect("clone");
            assert_eq!(heap.accounted, heap.recount(), "after allocation {index}");
        }
        let dictionary = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("dict");
        for index in 0..200 {
            let key = heap.intern_str(&format!("d{index}")).expect("intern");
            heap.add_property(dictionary, key, Value::NULL)
                .expect("dict add");
        }
        assert_eq!(heap.accounted, heap.recount());
        heap.collect(&mut VecRoots(roots));
        assert_eq!(heap.accounted, heap.recount());
    }

    /// Runs `op` on a freshly prepared heap at every limit from 0 to 8 KiB above its current
    /// usage, asserting that usage never exceeds the limit, whether `op` succeeds or fails.
    fn limit_always_holds<T>(
        label: &str,
        setup: impl Fn(&mut Heap) -> T,
        op: impl Fn(&mut Heap, &T) -> HeapResult<()>,
    ) {
        let mut succeeded_at = None;
        for extra in (0..=8192).step_by(4) {
            let mut heap = Heap::new(64 << 20);
            let state = setup(&mut heap);
            heap.limit = heap.used_bytes() + extra;
            let result = op(&mut heap, &state);
            assert!(
                heap.used_bytes() <= heap.limit,
                "{label}: used {} > limit {} (headroom {extra}, result {result:?})",
                heap.used_bytes(),
                heap.limit
            );
            if result.is_ok() && succeeded_at.is_none() {
                succeeded_at = Some(extra);
            }
        }
        assert!(
            succeeded_at.is_some(),
            "{label}: never succeeded within 8 KiB"
        );
    }

    #[test]
    fn every_allocation_kind_respects_the_limit_at_every_headroom() {
        let fresh_object = |heap: &mut Heap| {
            let key = heap.intern_str("added").expect("intern");
            let object = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("object");
            (object, key)
        };
        let object_with = |count: u32| {
            move |heap: &mut Heap| {
                let object = heap
                    .alloc_object(Value::NULL, Kind::Ordinary)
                    .expect("object");
                for index in 0..count {
                    let key = heap.intern_str(&format!("p{index}")).expect("intern");
                    heap.add_property(object, key, Value::NULL)
                        .expect("property");
                }
                let key = heap.intern_str("added").expect("intern");
                (object, key)
            }
        };
        let add = |heap: &mut Heap, &(object, key): &(ObjRef, Atom)| {
            heap.add_property(object, key, Value::TRUE).map(|_| ())
        };
        limit_always_holds("new shape transition", fresh_object, add);
        limit_always_holds("dictionary conversion", object_with(64), add);
        limit_always_holds("dictionary insertion", object_with(70), add);
        limit_always_holds(
            "string",
            |_| (),
            |heap, ()| {
                heap.alloc_string(JsStr::from_str_lossless(&"s".repeat(300)))
                    .map(|_| ())
            },
        );
        limit_always_holds(
            "rope and flatten",
            |heap| {
                heap.alloc_string(JsStr::from_str_lossless(&"r".repeat(400)))
                    .expect("string")
            },
            |heap, &piece| {
                let rope = heap.concat(piece, piece)?;
                heap.flat(rope).map(|_| ())
            },
        );
        limit_always_holds(
            "element growth",
            |heap| {
                let array = heap.alloc_object(Value::NULL, Kind::Array).expect("array");
                for index in 0..16 {
                    heap.set_element(array, index, Value::TRUE)
                        .expect("element");
                }
                array
            },
            |heap, &array| heap.set_element(array, 16, Value::TRUE).map(|_| ()),
        );
        limit_always_holds(
            "environment and clone",
            |_| (),
            |heap, ()| {
                let env = heap.alloc_env(NO_OBJECT, 12)?;
                heap.clone_env(env).map(|_| ())
            },
        );
        limit_always_holds(
            "atom",
            |_| (),
            |heap, ()| heap.intern_str(&"a".repeat(200)).map(|_| ()),
        );
    }

    #[test]
    fn interning_is_charged_and_stops_exactly_at_the_limit() {
        let mut heap = Heap::new(1 << 20);
        let name = JsStr::from_str_lossless("fits");
        heap.limit = heap.used_bytes() + AtomTable::cost(&name);
        let atom = heap.intern(name).expect("exact fit is accepted");
        assert_eq!(heap.used_bytes(), heap.limit);
        let before = heap.used_bytes();
        assert_eq!(heap.intern_str("x"), Err(Fault::OutOfMemory));
        assert_eq!(heap.used_bytes(), before, "a rejected name records nothing");
        assert_eq!(heap.atoms.lookup(&JsStr::from_str_lossless("x")), None);
        assert_eq!(
            heap.intern_str("fits"),
            Ok(atom),
            "existing names cost nothing"
        );
    }

    #[test]
    fn string_payload_and_table_capacity_share_one_heap_limit() {
        let mut heap = Heap::new(1 << 20);
        let used = heap.used_bytes();
        let entry = StrEntry::Flat(JsStr::from_str_lossless(&"a".repeat(256)));
        let payload = entry.payload_bytes();
        assert!(payload >= core::mem::size_of::<StrEntry>());
        heap.limit = used + payload;
        assert!(matches!(heap.push_string(entry), Err(Fault::OutOfMemory)));
        assert_eq!(heap.used_bytes(), used);
        assert!(heap.used_bytes() <= heap.limit);
    }

    #[test]
    fn allocation_respects_the_heap_limit() {
        let mut heap = Heap::new(64 * 1024);
        let mut failed = false;
        for _ in 0..100_000 {
            if heap.alloc_object(Value::NULL, Kind::Ordinary).is_err() {
                failed = true;
                break;
            }
        }
        assert!(failed);
        assert!(heap.used_bytes() <= 64 * 1024);
    }
}
