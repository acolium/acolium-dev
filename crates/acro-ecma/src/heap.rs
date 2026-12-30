//! Data-oriented heap: compact object records, shared hidden-class shapes, contiguous slot and
//! element slabs, and an exact, compacting mark-compact collector.
//!
//! Handles are 32-bit indices. Objects never own individual allocations: their properties live
//! in runs of one slot slab and their indexed elements in runs of one element slab. A run that
//! outgrows its capacity is copied to the slab end; the collector reclaims abandoned runs.

use crate::blocks::{BLOCK_BYTES, Blocks};
use crate::known_names;
use crate::string::{FastMap, JsStr, Text};
use crate::typed_array::Element;
use crate::value::{ObjRef, StrRef, Value};
use crate::vm::Failure;
use core::cell::Cell;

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
    /// Well-known symbols, created right after the predefined names, in this order.
    pub const WELL_KNOWN_SYMBOLS: [&str; 13] = [
        "Symbol.asyncIterator",
        "Symbol.hasInstance",
        "Symbol.isConcatSpreadable",
        "Symbol.iterator",
        "Symbol.match",
        "Symbol.matchAll",
        "Symbol.replace",
        "Symbol.search",
        "Symbol.species",
        "Symbol.split",
        "Symbol.toPrimitive",
        "Symbol.toStringTag",
        "Symbol.unscopables",
    ];
    pub const ASYNC_ITERATOR: Atom = Atom(7);
    pub const HAS_INSTANCE: Atom = Atom(8);
    pub const IS_CONCAT_SPREADABLE: Atom = Atom(9);
    pub const ITERATOR: Atom = Atom(10);
    pub const MATCH: Atom = Atom(11);
    pub const MATCH_ALL: Atom = Atom(12);
    pub const REPLACE: Atom = Atom(13);
    pub const SEARCH: Atom = Atom(14);
    pub const SPECIES: Atom = Atom(15);
    pub const SPLIT: Atom = Atom(16);
    pub const TO_PRIMITIVE: Atom = Atom(17);
    pub const TO_STRING_TAG: Atom = Atom(18);
    pub const UNSCOPABLES: Atom = Atom(19);
    /// Engine-internal slots of array iterators: the iterated object, the next index, and the
    /// kind (0 values, 1 keys, 2 entries).
    pub const ITER_TARGET: Atom = Atom(20);
    pub const ITER_INDEX: Atom = Atom(21);
    pub const ITER_KIND: Atom = Atom(22);
    /// The time value of a Date object.
    pub const DATE_VALUE: Atom = Atom(23);
    /// The record holding a suspended generator's frame.
    pub const GENERATOR_RECORD: Atom = Atom(24);
    /// The result of a settled promise.
    pub const PROMISE_RESULT: Atom = Atom(25);
    /// The reactions a pending promise runs when it is fulfilled.
    pub const PROMISE_FULFILL: Atom = Atom(26);
    /// The reactions a pending promise runs when it is rejected.
    pub const PROMISE_REJECT: Atom = Atom(27);
    /// The promise an async body's result settles.
    pub const ASYNC_PROMISE: Atom = Atom(28);
    /// The string a RegExp string iterator matches against.
    pub const REGEXP_ITERATOR_STRING: Atom = Atom(29);
    /// The flags of a RegExp string iterator: global, unicode, and done.
    pub const REGEXP_ITERATOR_FLAGS: Atom = Atom(30);
    /// The store of a Map, Set, WeakMap or WeakSet.
    pub const COLLECTION: Atom = Atom(31);
    /// The identity number of an object used as a collection key.
    pub const OBJECT_HASH: Atom = Atom(32);
    /// The `maxByteLength` of a resizable ArrayBuffer.
    pub const BUFFER_MAX: Atom = Atom(33);
    /// The byte offset of a typed array's window.
    pub const TA_OFFSET: Atom = Atom(34);
    /// The element count of a typed array's window, undefined when it tracks a resizable buffer.
    pub const TA_LENGTH: Atom = Atom(35);
    /// The home object of a method, which the `super` forms of its body search from.
    pub const HOME_OBJECT: Atom = Atom(36);
    /// What a CallSite object, which `Error.prepareStackTrace` is given, tells of its call.
    pub const CALL_SITE: Atom = Atom(37);
    /// The flat array of target, held value and token triples a FinalizationRegistry holds.
    pub const REGISTRY_CELLS: Atom = Atom(38);
    /// The buffer a DataView views.
    pub const DV_BUFFER: Atom = Atom(39);
    /// The byte offset of a DataView.
    pub const DV_OFFSET: Atom = Atom(40);
    /// The byte length of a DataView, undefined when it tracks a resizable buffer.
    pub const DV_LENGTH: Atom = Atom(41);
    /// The queue of requests an async generator has not yet completed, an array of request records.
    pub const ASYNC_GENERATOR_QUEUE: Atom = Atom(42);
    /// The record of a DisposableStack or AsyncDisposableStack: its state and its resources.
    pub const DISPOSABLE_STACK: Atom = Atom(43);
    /// The `[[IsRawJSON]]` slot of an object that JSON.rawJSON made.
    pub const IS_RAW_JSON: Atom = Atom(44);
    /// `Symbol.dispose` and `Symbol.asyncDispose`, created after the private names.
    pub const DISPOSE: Atom = Atom(45);
    pub const ASYNC_DISPOSE: Atom = Atom(46);
    /// The `[[ModuleSourceClassName]]` slot of a module source object.
    pub const MODULE_SOURCE_CLASS: Atom = Atom(47);
    /// More names, which are created last.
    pub const LAST: [&str; 28] = [
        "NaN",
        "Infinity",
        "exec",
        "value",
        "done",
        "next",
        "return",
        "index",
        "input",
        "groups",
        "flags",
        "get",
        "set",
        "has",
        "deleteProperty",
        "ownKeys",
        "getOwnPropertyDescriptor",
        "defineProperty",
        "getPrototypeOf",
        "setPrototypeOf",
        "isExtensible",
        "preventExtensions",
        "apply",
        "construct",
        "callee",
        "enumerable",
        "configurable",
        "writable",
    ];
    /// The two identifiers that are canonical numeric strings, which a typed array never has as
    /// properties.
    pub const NAN: Atom = Atom(48);
    pub const INFINITY: Atom = Atom(49);
    /// The method that the RegExp methods look up for each match.
    pub const EXEC: Atom = Atom(50);
    /// The names of the iteration protocol.
    pub const VALUE: Atom = Atom(51);
    pub const DONE: Atom = Atom(52);
    pub const NEXT: Atom = Atom(53);
    pub const RETURN: Atom = Atom(54);
    /// The names of the result of a RegExp match, and of the flags read before one.
    pub const INDEX: Atom = Atom(55);
    pub const INPUT: Atom = Atom(56);
    pub const GROUPS: Atom = Atom(57);
    pub const FLAGS: Atom = Atom(58);
    /// The traps of a proxy's handler.
    pub const GET: Atom = Atom(59);
    pub const SET: Atom = Atom(60);
    pub const HAS: Atom = Atom(61);
    pub const DELETE_PROPERTY: Atom = Atom(62);
    pub const OWN_KEYS: Atom = Atom(63);
    pub const GET_OWN_PROPERTY_DESCRIPTOR: Atom = Atom(64);
    pub const DEFINE_PROPERTY: Atom = Atom(65);
    pub const GET_PROTOTYPE_OF: Atom = Atom(66);
    pub const SET_PROTOTYPE_OF: Atom = Atom(67);
    pub const IS_EXTENSIBLE: Atom = Atom(68);
    pub const PREVENT_EXTENSIONS: Atom = Atom(69);
    pub const APPLY: Atom = Atom(70);
    pub const CONSTRUCT: Atom = Atom(71);
    /// The function that an arguments object is of.
    pub const CALLEE: Atom = Atom(72);
    /// The names of a property descriptor that no other list has.
    pub const ENUMERABLE: Atom = Atom(73);
    pub const CONFIGURABLE: Atom = Atom(74);
    pub const WRITABLE: Atom = Atom(75);
}

/// The failure of an operation of the heap: `OutOfMemory`, `StringTooLong` or `Internal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault(pub &'static Failure);

impl Fault {
    pub const OUT_OF_MEMORY: Self = Self(&Failure::OutOfMemory);
    pub const STRING_TOO_LONG: Self = Self(&Failure::StringTooLong);
}

/// Maximum string length in UTF-16 code units (2^30 - 1, as in common engines).
pub const MAX_STRING_UNITS: usize = (1 << 30) - 1;
/// Concatenations shorter than this are copied; longer ones become rope nodes.
const MIN_ROPE_UNITS: usize = 64;
/// Accounted size of a rope node's payload.
const ROPE_NODE_BYTES: usize = 16;
/// A rope may be this deep before it is flattened when built. Deeper chains keep every node live,
/// so a long run of appends would otherwise cost one node per append.
const MIN_ROPE_DEPTH: usize = 512;
/// The depth limit grows with the string: one node per this many units is allowed.
const ROPE_DEPTH_DIVISOR: usize = 32;

enum StrEntry {
    Flat(JsStr),
    Rope {
        left: StrRef,
        right: StrRef,
        len: u32,
        latin1: bool,
        depth: u32,
    },
    /// The `len` units from `start` of `parent`, which is flat and Latin-1. It is at least half of
    /// it, so that it does not keep more than its own size from being freed.
    Slice {
        parent: StrRef,
        start: u32,
        len: u32,
    },
}

/// The shortest text that is a slice of another one rather than a copy.
const MIN_SLICE_UNITS: usize = 512;
/// How many nodes of ropes a read of one unit passes before it makes the string flat.
const MAX_UNIT_STEPS: usize = 32;

impl StrEntry {
    fn payload_bytes(&self) -> usize {
        match self {
            Self::Flat(string) => string.payload_bytes(),
            Self::Rope { .. } | Self::Slice { .. } => ROPE_NODE_BYTES,
        }
    }

    fn is_latin1(&self) -> bool {
        match self {
            Self::Flat(string) => matches!(string, JsStr::Latin1(_)),
            Self::Rope { latin1, .. } => *latin1,
            Self::Slice { .. } => true,
        }
    }
}

pub type HeapResult<T> = Result<T, Fault>;

/// Bytes of one atom in the lists of names and kinds.
const ATOM_SLOT_BYTES: usize = core::mem::size_of::<JsStr>() + 1;
/// Bytes of one registered symbol.
const REGISTRY_ENTRY_BYTES: usize = core::mem::size_of::<(JsStr, Atom)>();

/// Finds the atom of a name: a hash table with open addressing of nothing but the places of names in
/// [`AtomTable::names`]. Names are only removed by filling it again.
#[derive(Default)]
struct NameIndex {
    /// A power of two of places, at most three quarters of them in use, or none.
    places: Vec<u32>,
    len: usize,
}

const NO_ATOM: u32 = u32::MAX;

impl NameIndex {
    /// The number of places for `len` names.
    fn places_for(len: usize) -> usize {
        (len + len / 3 + 1).next_power_of_two().max(16)
    }

    /// The places after adding a name.
    fn places_for_one(&self) -> usize {
        Self::places_for(self.len + 1).max(self.places.len())
    }

    fn find(&self, names: &[JsStr], text: Text) -> Option<usize> {
        let mask = self.places.len().wrapping_sub(1);
        let mut place = text.hash() as usize & mask;
        loop {
            let index = *self.places.get(place)? as usize;
            if names.get(index)?.text() == text {
                return Some(index);
            }
            place = (place + 1) & mask;
        }
    }

    /// Adds the name at `index`, which is not here yet. There is room for it.
    fn insert(&mut self, name: &JsStr, index: usize) {
        let mask = self.places.len().wrapping_sub(1);
        let mut place = name.text().hash() as usize & mask;
        while let Some(slot) = self.places.get_mut(place) {
            if *slot == NO_ATOM {
                *slot = index as u32;
                self.len += 1;
                return;
            }
            place = (place + 1) & mask;
        }
    }
}

/// The names of all properties and symbols. The first atoms are those of [`known_names`], and only
/// the others are here.
pub struct AtomTable {
    /// The names of the atoms from [`KNOWN`] on.
    names: Vec<JsStr>,
    index: NameIndex,
    /// What each atom is, parallel to `names`: `TEXT`, or for a symbol `PUBLIC_SYMBOL` without a
    /// description, `DESCRIBED_SYMBOL`, or `PRIVATE_SYMBOL` for engine-internal slots that script
    /// can never name. A symbol's name is its description. Symbols are never entered in `index`, so
    /// no string key can name one.
    kinds: Vec<u8>,
    /// Symbols created by `Symbol.for`, by key.
    registry: FastMap<JsStr, Atom>,
    bytes: usize,
    /// Atoms whose names were freed, for new names.
    free: Vec<Atom>,
    /// Whether new names take new atoms, so that `forget_from` finds them all at the end.
    appending: bool,
    /// One bit for each atom that is or was the key of a read-only property or an accessor, other
    /// than one of a function.
    restricted: Vec<u64>,
    /// Whether there was no memory for `restricted`, so that every atom counts as such a key.
    all_restricted: bool,
    /// Whether the name of some atom may be an array index. While there is none, no object has a
    /// named property for an index.
    pub(crate) has_indices: bool,
}

/// The number of atoms that the engine itself knows, which are never freed.
const KNOWN: usize = known_names::COUNT;

impl AtomTable {
    fn new() -> Self {
        Self {
            names: Vec::new(),
            index: NameIndex::default(),
            kinds: Vec::new(),
            registry: FastMap::default(),
            bytes: 0,
            free: Vec::new(),
            appending: false,
            restricted: Vec::new(),
            all_restricted: false,
            has_indices: false,
        }
    }

    /// The number of atoms so far, of which some may be free.
    fn count(&self) -> usize {
        KNOWN + self.names.len()
    }

    /// The number of atoms that are only of this table.
    #[cfg(test)]
    pub(crate) fn own_names(&self) -> usize {
        self.names.len()
    }

    /// Bytes of the lists and indices.
    fn table_bytes(&self) -> usize {
        vec_bytes(&self.names)
            + vec_bytes(&self.kinds)
            + vec_bytes(&self.free)
            + vec_bytes(&self.restricted)
            + vec_bytes(&self.index.places)
            + table_bytes(self.registry.capacity(), REGISTRY_ENTRY_BYTES)
    }

    /// Makes room for one new atom, given the capacity that [`Self::capacity_for_one`] chose.
    fn reserve_atom(&mut self, capacity: usize) -> HeapResult<()> {
        u32::try_from(self.count()).map_err(|_| Fault::OUT_OF_MEMORY)?;
        self.names
            .try_reserve_exact(capacity.saturating_sub(self.names.len()))
            .map_err(|_| Fault::OUT_OF_MEMORY)?;
        self.kinds
            .try_reserve_exact(capacity.saturating_sub(self.kinds.len()))
            .map_err(|_| Fault::OUT_OF_MEMORY)
    }

    /// The capacity of the lists after adding an atom, and the bytes this adds. They grow by a
    /// quarter, or near the limit by what half of the `available` bytes hold.
    fn capacity_for_one(&self, available: usize) -> (usize, usize) {
        let capacity = self.names.capacity();
        if self.names.len() < capacity || !self.free.is_empty() && !self.appending {
            return (capacity, 0);
        }
        let more = (capacity / 4).min(available / 2 / ATOM_SLOT_BYTES).max(8);
        let bytes = (capacity + more) * ATOM_SLOT_BYTES;
        (
            capacity + more,
            bytes.saturating_sub(vec_bytes(&self.names) + vec_bytes(&self.kinds)),
        )
    }

    /// Bytes of the lists that hold no name.
    fn spare_bytes(&self) -> usize {
        (self.names.capacity() - self.live_count()) * ATOM_SLOT_BYTES + vec_bytes(&self.free)
    }

    /// The atoms in use, without the known ones.
    fn live_count(&self) -> usize {
        self.names.len() - self.free.len()
    }

    fn restrict(&mut self, atom: Atom) {
        let word = atom.0 as usize / 64;
        if self.restricted.len() <= word {
            let missing = word + 1 - self.restricted.len();
            let before = vec_bytes(&self.restricted);
            if self.restricted.try_reserve(missing).is_err() {
                self.all_restricted = true;
                return;
            }
            self.bytes -= before;
            self.restricted.resize(word + 1, 0);
            self.bytes += vec_bytes(&self.restricted);
        }
        self.restricted[word] |= 1 << (atom.0 % 64);
    }

    /// Whether an object may have an accessor or a read-only property with this key.
    #[inline]
    pub(crate) fn is_restricted(&self, atom: Atom) -> bool {
        let word = self.restricted.get(atom.0 as usize / 64).copied();
        word.unwrap_or(0) >> (atom.0 % 64) & 1 != 0 || self.all_restricted
    }

    /// Stores `name` for a new atom. The caller has reserved room for it.
    fn store_name(&mut self, name: JsStr, kind: u8) -> Atom {
        self.has_indices |= kind == TEXT && crate::string::parse_array_index(&name).is_some();
        let reused = if self.appending {
            None
        } else {
            self.free.pop()
        };
        if let Some((atom, slot)) =
            reused.and_then(|atom| Some((atom, self.names.get_mut(atom.0 as usize - KNOWN)?)))
        {
            *slot = name;
            if let Some(slot) = self.kinds.get_mut(atom.0 as usize - KNOWN) {
                *slot = kind;
            }
            return atom;
        }
        self.names.push(name);
        self.kinds.push(kind);
        Atom(self.count() as u32 - 1)
    }

    /// How many atoms a sweep adds to `free`, or fewer.
    fn count_dead(&self, live: &[bool]) -> usize {
        let dead = live.iter().skip(KNOWN).filter(|live| !**live);
        dead.count()
    }

    /// Frees every name whose atom is not in `live`, given room for all of them in `free`.
    fn sweep(&mut self, live: &[bool]) {
        while !self.names.is_empty() && live.get(self.count() - 1) == Some(&false) {
            self.names.pop();
            self.kinds.pop();
        }
        self.free.clear();
        for (index, (name, kind)) in (KNOWN..).zip(self.names.iter_mut().zip(&mut self.kinds)) {
            if live.get(index) == Some(&false) {
                *name = JsStr::default();
                *kind = FREE;
                self.free.push(Atom(index as u32));
                if let Some(word) = self.restricted.get_mut(index / 64) {
                    *word &= !(1 << (index % 64));
                }
            }
        }
        // New names take the lowest places first, so that the end of the lists empties.
        self.free.reverse();
        if self.free.capacity() / 2 > self.free.len() + 64 {
            self.free.shrink_to_fit();
        }
        if self.names.capacity() / 2 > self.names.len() + 64 {
            let keep = self.names.len() + self.names.len() / 4;
            self.names.shrink_to(keep);
            self.kinds.shrink_to(keep);
        }
        let texts = self.kinds.iter().filter(|kind| **kind == TEXT).count();
        let places = NameIndex::places_for(texts + texts / 8);
        if places < self.index.places.len() {
            self.index.places.truncate(places);
            self.index.places.shrink_to_fit();
        }
        self.rebuild_index();
        self.bytes = self.table_bytes()
            + self.names.iter().map(JsStr::payload_bytes).sum::<usize>()
            + self.registry_bytes();
    }

    /// Bytes of the keys of registered symbols.
    fn registry_bytes(&self) -> usize {
        self.registry.keys().map(JsStr::payload_bytes).sum()
    }

    /// Fills the index again, which has room for all names.
    fn rebuild_index(&mut self) {
        self.index.places.fill(NO_ATOM);
        self.index.len = 0;
        self.has_indices = self.has_indices
            && self.names.iter().zip(&self.kinds).any(|(name, &kind)| {
                kind == TEXT && crate::string::parse_array_index(name).is_some()
            });
        for (index, (name, &kind)) in self.names.iter().zip(&self.kinds).enumerate() {
            if kind == TEXT {
                self.index.insert(name, index);
            }
        }
    }

    /// Accounted cost of interning `name` as a new atom: its payload, plus any
    /// growth of the name list and index that adding it causes.
    fn cost(&self, name: &JsStr, available: usize) -> usize {
        let places = self.index.places_for_one() - self.index.places.len();
        name.payload_bytes()
            .saturating_add(places * core::mem::size_of::<u32>())
            .saturating_add(self.capacity_for_one(available).1)
    }

    /// Interns `name` if its accounted cost fits in `available` bytes. Existing names are
    /// free. Nothing is recorded when the name does not fit.
    pub fn intern_within(&mut self, name: JsStr, available: usize) -> HeapResult<Atom> {
        if let Some(atom) = self.lookup(&name) {
            return Ok(atom);
        }
        let cost = self.cost(&name, available);
        if cost > available {
            return Err(Fault::OUT_OF_MEMORY);
        }
        let before = self.table_bytes();
        self.reserve_atom(self.capacity_for_one(available).0)?;
        let places = self.index.places_for_one();
        if places > self.index.places.len() {
            let mut larger = Vec::new();
            larger
                .try_reserve_exact(places)
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
            larger.resize(places, NO_ATOM);
            self.index.places = larger;
            self.rebuild_index();
        }
        let payload = name.payload_bytes();
        let atom = self.store_name(name, TEXT);
        let index = atom.0 as usize - KNOWN;
        if let Some(name) = self.names.get(index) {
            self.index.insert(name, index);
        }
        let charged = payload + self.table_bytes() - before;
        debug_assert!(charged <= cost, "atom table outgrew its charge");
        self.bytes += charged;
        Ok(atom)
    }

    /// The number of atoms so far, for [`Self::forget_from`]. New names go to the end until
    /// [`Self::end_unit`].
    #[must_use]
    pub(crate) fn begin_unit(&mut self) -> usize {
        self.appending = true;
        self.count()
    }

    pub(crate) fn end_unit(&mut self) {
        self.appending = false;
    }

    /// Forgets every name interned since `begin_unit` returned `len`. The caller holds the only
    /// uses of them, none of which is a symbol.
    pub(crate) fn forget_from(&mut self, len: usize) {
        let len = len.saturating_sub(KNOWN);
        if self.names.len() <= len {
            return;
        }
        self.kinds.truncate(len);
        for name in self.names.drain(len..) {
            self.bytes -= name.payload_bytes();
        }
        self.rebuild_index();
    }

    /// Accounted bytes of all interned names.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    #[must_use]
    /// The atom of an ASCII name, for which no string is made.
    pub(crate) fn lookup_ascii(&self, name: &[u8]) -> Option<Atom> {
        self.find(Text::Latin1(name))
    }

    pub fn lookup(&self, name: &JsStr) -> Option<Atom> {
        self.find(name.text())
    }

    #[inline]
    fn find(&self, text: Text) -> Option<Atom> {
        if let Text::Latin1(name) = text {
            if let Some(atom) = known_names::find(name) {
                return Some(atom);
            }
        }
        let index = self.index.find(&self.names, text)?;
        Some(Atom((KNOWN + index) as u32))
    }

    #[must_use]
    pub fn name(&self, atom: Atom) -> Option<&JsStr> {
        known_names::name(atom).or_else(|| self.names.get(atom.0 as usize - KNOWN))
    }

    /// Creates a symbol with the given description, or none. The result is not text, so no
    /// string key can reach it.
    pub fn new_symbol(&mut self, description: Option<JsStr>, available: usize) -> HeapResult<Atom> {
        let kind = if description.is_some() {
            DESCRIBED_SYMBOL
        } else {
            PUBLIC_SYMBOL
        };
        self.add_symbol(description, kind, available)
    }

    fn add_symbol(
        &mut self,
        description: Option<JsStr>,
        kind: u8,
        available: usize,
    ) -> HeapResult<Atom> {
        let (capacity, growth) = self.capacity_for_one(available);
        let cost = description
            .as_ref()
            .map_or(0, JsStr::payload_bytes)
            .saturating_add(growth);
        if cost > available {
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.reserve_atom(capacity)?;
        let name = description.unwrap_or_default();
        let atom = self.store_name(name, kind);
        self.bytes += cost;
        Ok(atom)
    }

    #[inline]
    fn kind(&self, atom: Atom) -> u8 {
        known_names::kind(atom)
            .or_else(|| self.kinds.get(atom.0 as usize - KNOWN).copied())
            .unwrap_or(FREE)
    }

    #[must_use]
    pub fn is_symbol(&self, atom: Atom) -> bool {
        self.kind(atom) < TEXT
    }

    /// Whether `atom` is a symbol script can see, rather than an engine-internal slot.
    #[must_use]
    pub fn is_public_symbol(&self, atom: Atom) -> bool {
        matches!(self.kind(atom), PUBLIC_SYMBOL | DESCRIBED_SYMBOL)
    }

    /// Whether `atom` names an engine-internal slot or a private member of a class.
    pub(crate) fn is_private(&self, atom: Atom) -> bool {
        self.kind(atom) == PRIVATE_SYMBOL
    }

    /// Creates an engine-internal symbol, which no script can name.
    pub(crate) fn new_private_symbol(&mut self, available: usize) -> HeapResult<Atom> {
        self.add_symbol(None, PRIVATE_SYMBOL, available)
    }

    /// The description of a symbol, or `None` for a symbol without one and for a string atom.
    #[must_use]
    pub fn description(&self, atom: Atom) -> Option<&JsStr> {
        match self.kind(atom) {
            DESCRIBED_SYMBOL => self.name(atom),
            _ => None,
        }
    }

    #[must_use]
    pub fn registered_symbol(&self, key: &JsStr) -> Option<Atom> {
        self.registry.get(key).copied()
    }

    /// Whether `atom` is the symbol that `Symbol.for` returns for its own description.
    #[must_use]
    pub fn is_registered(&self, atom: Atom) -> bool {
        self.description(atom)
            .is_some_and(|key| self.registered_symbol(key) == Some(atom))
    }

    /// Records a symbol as the one `Symbol.for(key)` returns. Registered symbols are never
    /// collected.
    pub fn register_symbol(&mut self, key: JsStr, atom: Atom, available: usize) -> HeapResult<()> {
        let before = self.table_bytes();
        let (len, capacity) = (self.registry.len(), self.registry.capacity());
        let growth = table_bytes_after_insert(len, capacity, REGISTRY_ENTRY_BYTES)
            - table_bytes(capacity, REGISTRY_ENTRY_BYTES);
        if key.payload_bytes() + growth > available {
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.registry
            .try_reserve(1)
            .map_err(|_| Fault::OUT_OF_MEMORY)?;
        let payload = key.payload_bytes();
        self.registry.insert(key, atom);
        self.bytes += payload + self.table_bytes() - before;
        Ok(())
    }
}

pub const NO_OBJECT: u32 = u32::MAX;

/// The values of `AtomTable::kinds`. Symbols come first.
const PUBLIC_SYMBOL: u8 = 0;
pub(crate) const DESCRIBED_SYMBOL: u8 = 1;
pub(crate) const PRIVATE_SYMBOL: u8 = 2;
pub(crate) const TEXT: u8 = 3;
const FREE: u8 = 4;

/// Property attribute bits. Shapes only hold properties with `ATTR_DEFAULT`; any other
/// attributes live in a dictionary, which is where non-default properties are stored.
pub const ATTR_WRITABLE: u8 = 1;
pub const ATTR_ENUMERABLE: u8 = 2;
pub const ATTR_CONFIGURABLE: u8 = 4;
/// The slot holds an accessor pair object (`Kind::Accessor`) rather than a data value.
pub const ATTR_ACCESSOR: u8 = 8;
pub const ATTR_DEFAULT: u8 = ATTR_WRITABLE | ATTR_ENUMERABLE | ATTR_CONFIGURABLE;

const DICT_FLAG: u32 = 1 << 31;
pub(crate) const ROOT_SHAPE: u32 = 0;
/// Objects with more named properties switch to a per-object dictionary.
const DICTIONARY_THRESHOLD: u32 = 64;

/// The most properties of an object that keeps a shape when it loses one of them.
const REMOVAL_SLOTS: usize = 8;
/// With so many shapes from removals since the last collection, objects become dictionaries again.
/// Script that uses small objects as tables would make new shapes for each of its keys.
const REMOVAL_SHAPES: u32 = 1024;
const DENSE_HOLE_LIMIT: u32 = 1 << 20;
/// The bytes in use below which only young collections run.
const MIN_MAJOR_THRESHOLD: usize = 160 * 1024;

/// A script can allocate at least this part of the heap's limit between two collections.
const LEAST_ROOM_SHARE: usize = 128;
/// The least by which the bytes in use grow between two full collections.
const MIN_MAJOR_GROWTH: usize = 96 * 1024;
/// The least that is allocated between two collections.
const MIN_YOUNG_BYTES: usize = 64 * 1024;
/// The part of the live bytes that is allocated between two collections, if that is more.
const YOUNG_SHARE: usize = 3;
/// The size from which on a heap in which little dies may double before the next full collection.
const GROWING_BYTES: usize = 1024 * 1024;
/// The size from which on an arena grows in steps of a quarter rather than half of it.
const LARGE_ARENA_BYTES: usize = 128 * 1024;
/// Buffers keep this much of their arena over a collection.
const KEPT_BUFFER_BYTES: usize = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ordinary,
    Array,
    /// Target is a weak edge: it must not be visited by the strong tracer.
    WeakRef {
        low: u32,
        high: u32,
    },
    /// The cleanup callback is a strong edge, unlike the registry's targets.
    FinalizationRegistry {
        low: u32,
        high: u32,
    },
    /// Private arrays with a selective tracing policy; never exposed to script.
    RegistryCells,
    WeakMapEntries,
    WeakSetEntries,
    Closure {
        code: u32,
        env: u32,
    },
    /// A built-in function: its `builtins::Native` index, then the realm it belongs to.
    Native(u16, u16),
    /// The getter and setter of an accessor property; `NO_OBJECT` stands for undefined.
    Accessor {
        get: u32,
        set: u32,
    },
    /// A bound function. `data` is an internal array holding the target, the bound `this` and
    /// the bound arguments, in that order.
    Bound {
        data: u32,
    },
    /// A wrapped function exotic object (ShadowRealm): calls cross from realm `realm` to the
    /// callable `target` of another realm, wrapping arguments and the result.
    Wrapped {
        target: u32,
        realm: u16,
    },
    /// A ShadowRealm object, whose evaluation realm is `realm`.
    ShadowRealm {
        realm: u16,
    },
    /// A Temporal object of the class `class` (`temporal::duration::DURATION`, ...), whose
    /// internal slots are the elements of the internal array `data`.
    Temporal {
        class: u8,
        data: u32,
    },
    /// An Intl object of the class `class` (`intl::LOCALE`, ...), whose internal slots are the
    /// elements of the internal array `data`.
    Intl {
        class: u8,
        data: u32,
    },
    /// An arguments object: elements hold the argument values, and its `length` and `callee` are
    /// ordinary properties. In sloppy code an index that names a parameter is mapped to it: `env`
    /// is the function's environment and `map` is an internal array holding each mapped index's
    /// slot, with a hole where the index is unmapped. Both are `NO_OBJECT` until a mapping is made.
    Arguments {
        env: u32,
        map: u32,
    },
    /// A Date object, whose time value is a private slot.
    Date,
    /// An Error object, which carries the [[ErrorData]] internal slot: the array of the calls that
    /// ran when it was made, or `NO_OBJECT` until it is thrown.
    Error {
        trace: u32,
    },
    /// A generator object. Its suspended frame is the private `GENERATOR_RECORD` property.
    Generator {
        state: u32,
    },
    /// An async generator object. Its suspended frame is the private
    /// `GENERATOR_RECORD` property; `head` indexes its private request array.
    /// Keeping the dequeue cursor here avoids O(n) array shifts per request
    /// without increasing the twelve-byte Kind representation.
    AsyncGenerator {
        state: u32,
        head: u32,
    },
    /// A promise. Its result and reactions are private properties.
    Promise {
        state: u32,
    },
    /// A RegExp object, whose compiled pattern is entry `index` of the VM's RegExp table. `realm`
    /// is its [[Realm]], and `legacy` its [[LegacyFeaturesEnabled]]: whether %RegExp% of that
    /// realm made it, rather than a subclass or another realm's constructor.
    RegExp {
        index: u32,
        realm: u16,
        legacy: bool,
    },
    /// A String, Number, Boolean or Symbol wrapper. The primitive is stored as two halves of its
    /// bits, which keeps `Kind` at twelve bytes; use `Kind::wrapper` and `wrapped_value`.
    Wrapper {
        low: u32,
        high: u32,
    },
    /// A BigInt. Its limbs, least significant first, are a run of the arena of words, and
    /// it is negative when `negative` is set. Zero has no limbs.
    BigInt {
        negative: bool,
    },
    /// An ArrayBuffer, whose bytes are in a record of their own. A resizable buffer records its
    /// maximum in a private slot, and a detached one has lost its bytes.
    ArrayBuffer {
        resizable: bool,
        detached: bool,
        /// Whether this is a SharedArrayBuffer, which the ArrayBuffer methods refuse.
        shared: bool,
        /// Whether this is an immutable ArrayBuffer, whose bytes never change once it is made
        /// and which cannot be detached.
        immutable: bool,
        /// For a SharedArrayBuffer, its entry in `Vm::shared_blocks`, which holds its bytes.
        /// Otherwise the handle of its `Bytes`, or `NO_OBJECT` when it is detached.
        block: u32,
    },
    /// The bytes of an ArrayBuffer, which no script can reach: how many there are. The record's
    /// element run is in the arena of words instead of that of values. A word holds eight bytes,
    /// little-endian, and those past the last byte are zero.
    Bytes(u32),
    /// The same for a large ArrayBuffer, whose bytes are the block with this index in
    /// `Heap::blocks`.
    Block {
        len: u32,
        block: u32,
    },
    /// A typed array over the buffer object `buffer`, with element type index `element`.
    TypedArray {
        element: u8,
        buffer: u32,
    },
    /// A Proxy. `handler` is `NO_OBJECT` once the proxy is revoked.
    Proxy {
        target: u32,
        handler: u32,
    },
    /// A module namespace object of the module with this index in `Vm::modules`.
    ModuleNamespace(u32),
}

impl Kind {
    pub const NEW_ERROR: Self = Self::Error { trace: NO_OBJECT };

    /// Whether the element run is in the arena of words instead of that of values.
    #[inline]
    fn has_words(&self) -> bool {
        matches!(self, Kind::Bytes(_) | Kind::BigInt { .. })
    }

    /// The handles of other records that this one keeps alive, or `NO_OBJECT`.
    #[inline]
    fn handles(self) -> [u32; 2] {
        match self {
            Kind::Temporal { data, .. }
            | Kind::Intl { data, .. }
            | Kind::Wrapped { target: data, .. }
            | Kind::ArrayBuffer {
                shared: false,
                block: data,
                ..
            }
            | Kind::Bound { data }
            | Kind::Error { trace: data }
            | Kind::Closure { env: data, .. }
            | Kind::TypedArray { buffer: data, .. } => [data, NO_OBJECT],
            Kind::Accessor { get: a, set: b }
            | Kind::Arguments { env: a, map: b }
            | Kind::Proxy {
                target: a,
                handler: b,
            } => [a, b],
            _ => [NO_OBJECT; 2],
        }
    }

    /// Whether this tells at once that there are no [`Self::handles`], and no value that the record
    /// itself refers to.
    #[inline]
    fn refers_to_nothing(&self) -> bool {
        matches!(self, Kind::Ordinary | Kind::Array | Kind::Native { .. })
    }

    /// The value that the record itself keeps alive.
    #[inline]
    fn held_value(self) -> Option<Value> {
        self.cleanup_callback().or(self.wrapped_value())
    }

    /// The same kind with the new handles of what it refers to, where `weak` gives that of the
    /// target of a WeakRef.
    fn forwarded(self, forwarding: &Forwarding, weak: impl Fn(Value) -> Value) -> Self {
        let handle = |handle: u32| forwarding.handle(handle);
        match self {
            Kind::WeakRef { .. } => Kind::weak_ref(weak(self.weak_target().unwrap_or(Value::HOLE))),
            Kind::FinalizationRegistry { .. } => Kind::finalization_registry(
                forwarding.value(self.cleanup_callback().unwrap_or(Value::UNDEFINED)),
            ),
            Kind::Closure { code, env } => Kind::Closure {
                code,
                env: handle(env),
            },
            Kind::Accessor { get, set } => Kind::Accessor {
                get: handle(get),
                set: handle(set),
            },
            Kind::Bound { data } => Kind::Bound { data: handle(data) },
            Kind::Error { trace } => Kind::Error {
                trace: handle(trace),
            },
            Kind::ArrayBuffer {
                resizable,
                detached,
                shared: false,
                immutable,
                block,
            } => Kind::ArrayBuffer {
                resizable,
                detached,
                shared: false,
                immutable,
                block: handle(block),
            },
            Kind::Temporal { class, data } => Kind::Temporal {
                class,
                data: handle(data),
            },
            Kind::Intl { class, data } => Kind::Intl {
                class,
                data: handle(data),
            },
            Kind::Wrapped { target, realm } => Kind::Wrapped {
                target: handle(target),
                realm,
            },
            Kind::Arguments { env, map } => Kind::Arguments {
                env: handle(env),
                map: handle(map),
            },
            Kind::TypedArray { element, buffer } => Kind::TypedArray {
                element,
                buffer: handle(buffer),
            },
            Kind::Proxy { target, handler } => Kind::Proxy {
                target: handle(target),
                handler: handle(handler),
            },
            Kind::Wrapper { .. } => {
                Kind::wrapper(forwarding.value(self.wrapped_value().unwrap_or(Value::UNDEFINED)))
            }
            other => other,
        }
    }

    #[must_use]
    pub fn weak_ref(target: Value) -> Self {
        let bits = target.bits();
        Self::WeakRef {
            low: bits as u32,
            high: (bits >> 32) as u32,
        }
    }

    #[must_use]
    pub fn finalization_registry(callback: Value) -> Self {
        let bits = callback.bits();
        Self::FinalizationRegistry {
            low: bits as u32,
            high: (bits >> 32) as u32,
        }
    }

    #[must_use]
    pub fn weak_target(self) -> Option<Value> {
        match self {
            Self::WeakRef { low, high } => {
                Some(Value::from_bits(u64::from(low) | (u64::from(high) << 32)))
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn cleanup_callback(self) -> Option<Value> {
        match self {
            Self::FinalizationRegistry { low, high } => {
                Some(Value::from_bits(u64::from(low) | (u64::from(high) << 32)))
            }
            _ => None,
        }
    }

    /// The wrapper kind holding `value`.
    #[must_use]
    pub fn wrapper(value: Value) -> Self {
        let bits = value.bits();
        Self::Wrapper {
            low: bits as u32,
            high: (bits >> 32) as u32,
        }
    }

    /// The primitive a wrapper holds, or `None` for other kinds.
    #[must_use]
    pub fn wrapped_value(self) -> Option<Value> {
        match self {
            Self::Wrapper { low, high } => {
                Some(Value::from_bits(u64::from(low) | (u64::from(high) << 32)))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Object {
    /// The handle of the prototype, or `NO_OBJECT` for null.
    proto: u32,
    pub shape: u32,
    pub kind: Kind,
    slots: u32,
    elems: u32,
    elem_len: u32,
    /// The capacity of each run and, in the bit above it, one of the object's flags.
    slot_cap: u16,
    elem_cap: u16,
}

const _: () = assert!(core::mem::size_of::<Object>() <= 36);

const CAP_FLAG: u16 = 1 << 15;

/// The smallest capacity of at least `cells` that 15 bits can hold, as ten significant bits and
/// a shift. Capacities below 1,024 are exact and larger ones at most 0.2 % above `cells`.
#[inline]
fn capacity_for(cells: u32) -> HeapResult<u32> {
    let shift = 22_u32.saturating_sub(cells.leading_zeros());
    let digits = cells.div_ceil(1 << shift);
    if digits << shift >> shift != digits {
        return Err(Fault::OUT_OF_MEMORY);
    }
    Ok(digits << shift)
}

/// The eight bytes from byte `at` on, with zeros past the end.
#[inline]
fn bytes_at(words: &[u64], at: usize) -> u64 {
    let skipped = 8 * (at % 8);
    let low = words.get(at / 8).map_or(0, |word| word >> skipped);
    if skipped == 0 {
        return low;
    }
    let next = words.get(at / 8 + 1).copied().unwrap_or(0);
    low | next << (64 - skipped)
}

/// Stores the low `count` bytes of `bits` from byte `at` on, all in one word.
#[inline]
fn put_bytes(words: &mut [u64], at: usize, count: usize, bits: u64) {
    let mask = byte_mask(count) << (8 * (at % 8));
    if let Some(word) = words.get_mut(at / 8) {
        *word = *word & !mask | bits << (8 * (at % 8)) & mask;
    }
}

/// Copies `count` bytes from byte `start` to byte `at` of the same words. The two may overlap: the
/// target gets what the source held before.
fn move_within(words: &mut [u64], start: usize, at: usize, count: usize) {
    // What the target has in front of its first whole word, those words, and the rest.
    let head = (at.next_multiple_of(8) - at).min(count);
    let whole = (count - head) / 8;
    let tail = head + 8 * whole;
    let copy = |words: &mut [u64], offset: usize, count: usize| {
        let bits = bytes_at(words, start + offset);
        put_bytes(words, at + offset, count, bits);
    };
    let middle = |words: &mut [u64]| {
        let (source, target) = (start + head, (at + head) / 8);
        if source % 8 == 0 {
            words.copy_within(source / 8..source / 8 + whole, target);
        } else if at < start {
            for index in 0..whole {
                words[target + index] = bytes_at(words, source + 8 * index);
            }
        } else {
            for index in (0..whole).rev() {
                words[target + index] = bytes_at(words, source + 8 * index);
            }
        }
    };
    // A part is read before what overlaps it is written.
    if at < start {
        copy(words, 0, head);
        middle(words);
        copy(words, tail, count - tail);
    } else {
        copy(words, tail, count - tail);
        middle(words);
        copy(words, 0, head);
    }
}

/// Copies `count` bytes from byte `start` of `source` to byte `at` of `target`.
fn copy_across(source: &[u64], start: usize, target: &mut [u64], at: usize, count: usize) {
    let head = (at.next_multiple_of(8) - at).min(count);
    put_bytes(target, at, head, bytes_at(source, start));
    let (from, to, whole) = (start + head, (at + head) / 8, (count - head) / 8);
    let target_words = target.get_mut(to..to + whole).unwrap_or_default();
    if from % 8 == 0 {
        if let Some(words) = source.get(from / 8..from / 8 + whole) {
            target_words.copy_from_slice(words);
        }
    } else {
        for (index, word) in target_words.iter_mut().enumerate() {
            *word = bytes_at(source, from + 8 * index);
        }
    }
    let done = head + 8 * whole;
    put_bytes(
        target,
        at + done,
        count - done,
        bytes_at(source, start + done),
    );
}

/// A mask of the low `count` bytes, at most eight.
#[inline]
fn byte_mask(count: usize) -> u64 {
    match count {
        0 => 0,
        1..8 => (1 << (8 * count)) - 1,
        _ => u64::MAX,
    }
}

/// Gives the element run of `object`, which is in `slab`, a larger capacity. Returns where the run
/// starts then, and the bytes that `slab` grew by.
fn grow_run<T: Copy>(
    slab: &mut Vec<T>,
    object: &Object,
    capacity: u32,
    fill: T,
    used: usize,
    limit: usize,
) -> HeapResult<(u32, usize)> {
    let from = object.elems as usize;
    let len = slab.len();
    // When the object already owns the last run, that grows in place. The Vec may relocate its
    // backing allocation, but offsets are stable; no other object can observe the old pointer.
    // Appending to a single long-lived array therefore takes amortized linear work without
    // retaining each superseded doubled run until GC.
    let is_last = from.checked_add(object.elem_cap() as usize) == Some(len);
    let start = if is_last { from } else { len };
    let end = start
        .checked_add(capacity as usize)
        .filter(|&end| end <= u32::MAX as usize)
        .ok_or(Fault::OUT_OF_MEMORY)?;
    let added = reserve(slab, end - len, used, limit)?;
    if !is_last {
        slab.extend_from_within(from..from + object.elem_len as usize);
    }
    slab.resize(end, fill);
    Ok((start as u32, added))
}

/// The part of a capacity that compaction keeps for a run of `len` cells: half as many again.
#[inline]
fn trimmed_capacity(capacity: u32, len: u32) -> u32 {
    let keep = len.saturating_add(len / 2);
    if keep >= capacity {
        return capacity;
    }
    capacity_for(keep).map_or(capacity, |keep| keep.min(capacity))
}

/// The stored form of a capacity that `capacity_for` returned.
#[inline]
fn pack_capacity(cells: u32) -> u16 {
    let shift = 22_u32.saturating_sub(cells.leading_zeros());
    (shift << 10 | cells >> shift) as u16
}

#[inline]
fn unpack_capacity(packed: u16) -> u32 {
    u32::from(packed & 0x3ff) << (packed >> 10 & 31)
}

/// An array from whose front elements were taken by moving the start of its run. A capacity past
/// 1,024 cells is rounded, so the record can only have a lower bound of what is left.
#[derive(Clone, Copy)]
struct Queue {
    array: u32,
    /// The run as it was, and how many of its cells are now in front of the array.
    start: u32,
    capacity: u32,
    taken: u32,
    /// How often the elements had to move, as there was no room to spare.
    moved: u32,
}

impl Queue {
    const NONE: Self = Self {
        array: NO_OBJECT,
        start: 0,
        capacity: 0,
        taken: 0,
        moved: 0,
    };
    const COUNT: usize = 8;
    /// A run without room to spare gets some after its elements have moved this often.
    const MOST_MOVES: u32 = 16;
    /// Shorter arrays move their elements, which costs less than a run that has to grow again.
    const LEAST_LENGTH: u32 = 128;

    /// Whether this is about the run that `object`, the record of `array`, has now.
    fn is_of(&self, array: ObjRef, object: &Object) -> bool {
        self.array == array.0
            && self.start + self.taken == object.elems
            && object.elem_cap() <= self.capacity - self.taken
    }
}

impl Object {
    /// Whether the object has elements at most.
    #[inline]
    pub(crate) fn has_no_named_property(&self) -> bool {
        self.shape == ROOT_SHAPE
    }

    /// The prototype: an object or null.
    #[inline]
    #[must_use]
    pub fn proto(&self) -> Value {
        if self.proto == NO_OBJECT {
            Value::NULL
        } else {
            Value::object(ObjRef(self.proto))
        }
    }

    #[inline]
    pub fn set_proto(&mut self, proto: Value) {
        self.proto = proto.as_object().map_or(NO_OBJECT, |object| object.0);
    }

    /// Set by preventExtensions: the object refuses new properties and elements.
    #[inline]
    #[must_use]
    pub fn non_extensible(&self) -> bool {
        self.slot_cap & CAP_FLAG != 0
    }

    #[inline]
    pub fn set_non_extensible(&mut self) {
        self.slot_cap |= CAP_FLAG;
    }

    /// The object has an [[IsHTMLDDA]] internal slot (Annex B): it converts to false, its
    /// typeof is "undefined" and it loosely equals null and undefined.
    #[inline]
    #[must_use]
    pub fn html_dda(&self) -> bool {
        self.elem_cap & CAP_FLAG != 0
    }

    #[inline]
    pub fn set_html_dda(&mut self) {
        self.elem_cap |= CAP_FLAG;
    }

    #[inline]
    fn slot_cap(&self) -> u32 {
        unpack_capacity(self.slot_cap)
    }

    #[inline]
    fn set_slot_cap(&mut self, cells: u32) {
        self.slot_cap = self.slot_cap & CAP_FLAG | pack_capacity(cells);
    }

    #[inline]
    fn elem_cap(&self) -> u32 {
        unpack_capacity(self.elem_cap)
    }

    #[inline]
    fn set_elem_cap(&mut self, cells: u32) {
        self.elem_cap = self.elem_cap & CAP_FLAG | pack_capacity(cells);
    }
}
const _: () = assert!(core::mem::size_of::<Kind>() <= 12);

/// Marks the handle of an environment record. Environments are internal and far more numerous
/// than any other record with so little in it, so they have an arena of their own. Their handles
/// travel in the same places as object handles.
const ENV_BIT: u32 = 1 << 31;

/// A declarative environment. A single binding is stored in the record itself, and more of them
/// as a run of the slot arena.
#[derive(Clone, Copy, Debug)]
struct Env {
    parent: u32,
    size: u32,
    /// The value of the only binding, or the start of the run as raw bits, which read as a
    /// number and so never as a handle.
    binding: Value,
}

const _: () = assert!(core::mem::size_of::<Env>() == 16);

impl Env {
    fn run(&self) -> u32 {
        self.binding.bits() as u32
    }
}

/// The new handles of everything alive.
pub struct Forwarding {
    objects: Runs,
    envs: Runs,
    strings: Runs,
}

impl Forwarding {
    /// The new handle of an object or environment, or `NO_OBJECT` for one that is dead.
    #[inline]
    pub(crate) fn handle(&self, handle: u32) -> u32 {
        if handle & ENV_BIT == 0 {
            self.objects.position(handle).unwrap_or(NO_OBJECT)
        } else {
            self.envs
                .position(handle & !ENV_BIT)
                .map_or(NO_OBJECT, |index| index | ENV_BIT)
        }
    }

    #[inline]
    fn string(&self, handle: StrRef) -> StrRef {
        StrRef(self.strings.position(handle.0).unwrap_or(u32::MAX))
    }

    /// `value` with the new handle of what it refers to.
    #[inline]
    fn value(&self, value: Value) -> Value {
        if let Some(object) = value.as_object() {
            Value::object(ObjRef(self.handle(object.0)))
        } else if let Some(bigint) = value.bigint_object() {
            Value::bigint(ObjRef(self.handle(bigint.0)))
        } else if let Some(string) = value.as_string() {
            Value::string(self.string(string))
        } else {
            value
        }
    }
}

/// The names and shapes that something still uses, as a sweep finds them.
pub struct LiveNames {
    atoms: Vec<bool>,
    shapes: Vec<bool>,
}

impl LiveNames {
    #[inline]
    pub(crate) fn atom(&mut self, atom: Atom) {
        if let Some(live) = self.atoms.get_mut(atom.0 as usize) {
            *live = true;
        }
    }

    /// A symbol is an atom too.
    #[inline]
    pub(crate) fn value(&mut self, value: Value) {
        if let Some(symbol) = value.as_symbol() {
            self.atom(Atom(symbol));
        }
    }

    /// A dictionary's index is not one of a shape.
    #[inline]
    pub(crate) fn shape(&mut self, shape: u32) {
        if let Some(live) = self.shapes.get_mut(shape as usize) {
            *live = true;
        }
    }

    pub(crate) fn has_shape(&self, shape: u32) -> bool {
        self.shapes.get(shape as usize).copied().unwrap_or(true)
    }
}

/// The symbols that a collection has found alive. It looks for them only when a weak reference to
/// a symbol exists.
struct LiveSymbols {
    names: LiveNames,
    /// The live symbols that keys of WeakMaps may wait for.
    pending: Vec<u32>,
    /// For each atom the first WeakMap value that waits for it, or `NO_OBJECT`.
    waiters: Vec<u32>,
}

impl LiveSymbols {
    fn atom(&mut self, atom: Atom) {
        if let Some(live) = self.names.atoms.get_mut(atom.0 as usize) {
            if !*live {
                *live = true;
                // Each atom is pushed at most once, so this never reallocates.
                self.pending.push(atom.0);
            }
        }
    }
}

/// The realms that a collection has found alive, and those it still has to visit.
struct LiveRealms {
    live: Vec<bool>,
    pending: Vec<u16>,
}

impl LiveRealms {
    fn hold(&mut self, realm: u16) {
        if let Some(live) = self.live.get_mut(usize::from(realm)) {
            if !*live {
                *live = true;
                self.pending.push(realm);
            }
        }
    }
}

/// What a collection has found alive, and what it still has to trace.
struct Marker {
    objects: MarkBits,
    envs: MarkBits,
    strings: MarkBits,
    stack: Vec<u32>,
    symbols: Option<LiveSymbols>,
    /// The first dictionary that may move.
    dict_base: usize,
}

impl Marker {
    #[inline]
    fn value(&mut self, value: Value) {
        if let Some(object) = value.as_object().or(value.bigint_object()) {
            self.handle(object.0);
        } else if let Some(string) = value.as_string() {
            self.strings.insert(string.0 as usize);
        } else if self.symbols.is_some() {
            self.symbol(value);
        }
    }

    #[cold]
    #[inline(never)]
    fn symbol(&mut self, value: Value) {
        if let (Some(symbol), Some(symbols)) = (value.as_symbol(), &mut self.symbols) {
            symbols.atom(Atom(symbol));
        }
    }

    /// Whether a collection may move or free the object or environment.
    #[inline]
    fn covers(&self, handle: u32) -> bool {
        if handle & ENV_BIT == 0 {
            self.objects.covers(handle as usize)
        } else {
            self.envs.covers((handle & !ENV_BIT) as usize)
        }
    }

    /// Marks a value that is not itself collected here, and tells whether it may change.
    #[inline]
    fn visit_old(&mut self, value: Value) -> bool {
        let covered = if let Some(object) = value.as_object().or(value.bigint_object()) {
            self.covers(object.0)
        } else if let Some(string) = value.as_string() {
            self.strings.covers(string.0 as usize)
        } else {
            false
        };
        if covered {
            self.value(value);
        }
        covered
    }

    /// Marks an object or environment. `NO_OBJECT` is outside both arenas.
    #[inline]
    fn handle(&mut self, handle: u32) {
        let new = if handle & ENV_BIT == 0 {
            self.objects.insert(handle as usize)
        } else {
            self.envs.insert((handle & !ENV_BIT) as usize)
        };
        if new {
            self.stack.push(handle);
        }
    }
}

/// Where a word of a buffer is: in a block, or for `NO_OBJECT` in the arena of words.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    block: u32,
    at: usize,
}

/// The entries from before the last collection that refer to later ones.
#[derive(Default)]
struct OldReferences {
    objects: Vec<u32>,
    envs: Vec<u32>,
    slots: Vec<u32>,
    elems: Vec<u32>,
}

struct Shape {
    parent: u32,
    key: Atom,
    /// The number of properties, at most `DICTIONARY_THRESHOLD`.
    count: u8,
    /// Attributes are shared by all objects with this property-layout prefix.
    attrs: u8,
    /// Whether other objects can get this shape, which then is in the `ShapeIndex`.
    shared: bool,
}

const _: () = assert!(core::mem::size_of::<Shape>() == 12 && DICTIONARY_THRESHOLD < 256);

/// Finds the shape that extends another one by a property: a hash table with open addressing of
/// nothing but the numbers of shapes. Shapes are only removed by filling it again.
#[derive(Default)]
struct ShapeIndex {
    /// As many as [`places_for`] says, or none.
    places: Vec<u32>,
    len: usize,
}

impl ShapeIndex {
    /// The places after adding a shape.
    fn places_for_one(&self) -> usize {
        places_for(self.len + 1).max(self.places.len())
    }

    fn home(&self, parent: u32, key: Atom, attrs: u8) -> usize {
        let extension = u64::from(parent) << 32 | u64::from(key.0);
        crate::string::hash_ids(extension ^ u64::from(attrs) << 58) as usize
    }

    /// A shape is identified by the one that it extends, the key and its attributes.
    fn find(&self, shapes: &[Shape], parent: u32, key: Atom, attrs: u8) -> Option<u32> {
        let mask = self.places.len().wrapping_sub(1);
        let mut place = self.home(parent, key, attrs) & mask;
        loop {
            let index = *self.places.get(place)?;
            let shape = shapes.get(index as usize)?;
            if shape.parent == parent && shape.key == key && shape.attrs == attrs {
                return Some(index);
            }
            place = (place + 1) & mask;
        }
    }

    /// Adds a shape that is not here yet. There is room for it.
    fn insert(&mut self, index: u32, shape: &Shape) {
        let mask = self.places.len().wrapping_sub(1);
        let mut place = self.home(shape.parent, shape.key, shape.attrs) & mask;
        while let Some(slot) = self.places.get_mut(place) {
            if *slot == NO_SLOT {
                *slot = index;
                self.len += 1;
                return;
            }
            place = (place + 1) & mask;
        }
    }

    /// Fills the places with the shared ones of `shapes`, for which there is room.
    fn fill(&mut self, shapes: &[Shape]) {
        self.places.fill(NO_SLOT);
        self.len = 0;
        for (index, shape) in shapes.iter().enumerate() {
            if shape.shared {
                self.insert(index as u32, shape);
            }
        }
    }
}

struct Dict {
    /// The key of each slot in the order they were added, or `GAP` where one was deleted, so that
    /// a deletion moves nothing. The slot of a gap is undefined.
    keys: Vec<Atom>,
    /// Attribute bits for each key, parallel to `keys`.
    attrs: Vec<u8>,
    /// An index of `keys`: at the place a key hashes to, or else at the first free one after it,
    /// is its slot. Free places hold `NO_SLOT`, and at least a quarter of them are free.
    places: Vec<u32>,
    gaps: u32,
}

/// The key of a deleted property.
const GAP: Atom = Atom(u32::MAX);
const NO_SLOT: u32 = u32::MAX;

/// The number of places for the index of `count` keys.
fn places_for(count: usize) -> usize {
    (count + count / 3 + 1).next_power_of_two().max(8)
}

impl Dict {
    /// Bytes owned beyond this record.
    fn bytes(&self) -> usize {
        vec_bytes(&self.keys) + vec_bytes(&self.attrs) + vec_bytes(&self.places)
    }

    /// The properties in the order they were added.
    fn entries(&self) -> impl Iterator<Item = (Atom, u8)> + '_ {
        let all = self.keys.iter().copied().zip(self.attrs.iter().copied());
        all.filter(|&(key, _)| key != GAP)
    }

    fn live(&self) -> usize {
        self.keys.len() - self.gaps as usize
    }

    #[inline]
    fn home(&self, key: Atom) -> usize {
        // The high bits of the product depend on all bits of the atom.
        let hash = u64::from(key.0.wrapping_mul(0x9E37_79B9));
        ((hash * self.places.len() as u64) >> 32) as usize
    }

    /// Where the index has the slot of `key`, and that slot.
    #[inline]
    fn find(&self, key: Atom) -> Option<(usize, u32)> {
        let mask = self.places.len().wrapping_sub(1);
        let mut place = self.home(key);
        loop {
            let slot = *self.places.get(place)?;
            if slot == NO_SLOT {
                return None;
            }
            if self.keys.get(slot as usize) == Some(&key) {
                return Some((place, slot));
            }
            place = (place + 1) & mask;
        }
    }

    #[inline]
    fn slot(&self, key: Atom) -> Option<u32> {
        self.find(key).map(|(_, slot)| slot)
    }

    /// Enters the key at `slot`, which the index does not have yet.
    fn enter(&mut self, slot: u32) {
        let Some(&key) = self.keys.get(slot as usize) else {
            return;
        };
        let mask = self.places.len().wrapping_sub(1);
        let mut place = self.home(key);
        while self.places.get(place).is_some_and(|&used| used != NO_SLOT) {
            place = (place + 1) & mask;
        }
        if let Some(free) = self.places.get_mut(place) {
            *free = slot;
        }
    }

    /// Fills the index again, after the slots or the number of places changed.
    fn index_all(&mut self) {
        self.places.fill(NO_SLOT);
        for slot in 0..self.keys.len() as u32 {
            if self.keys[slot as usize] != GAP {
                self.enter(slot);
            }
        }
    }

    /// Frees a place of the index. Entries after it that would not be found any more move up.
    fn vacate(&mut self, mut free: usize) {
        let mask = self.places.len() - 1;
        let mut place = free;
        loop {
            place = (place + 1) & mask;
            let slot = self.places[place];
            if slot == NO_SLOT {
                break;
            }
            let home = self.home(self.keys[slot as usize]);
            // The entry may move unless its home lies after the free place.
            if place.wrapping_sub(home) & mask >= place.wrapping_sub(free) & mask {
                self.places[free] = slot;
                free = place;
            }
        }
        self.places[free] = NO_SLOT;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapStats {
    pub used_bytes: usize,
    pub limit_bytes: usize,
    /// Part of `used_bytes` held outside the heap arenas: compiled code and
    /// charged retained native RegExp payloads (not all native allocator overhead).
    pub external_bytes: usize,
    pub objects: usize,
    pub strings: usize,
    pub shapes: usize,
    pub collections: u64,
    /// Collections abandoned because scratch memory could not be reserved.
    pub collections_skipped: u64,
}

/// Collector mark flags, one byte per entry. A packed bitset was measured slower: its index
/// arithmetic in the hot marking path cost more than the memory bandwidth it saved.
struct MarkBits {
    /// The index of the first entry that has a flag.
    base: usize,
    flags: Vec<bool>,
}

impl MarkBits {
    #[inline]
    fn get(&self, index: usize) -> bool {
        let flag = self.flags.get(index.wrapping_sub(self.base));
        flag.copied().unwrap_or(false)
    }

    /// Whether the entry has a flag, set or not.
    #[inline]
    fn covers(&self, index: usize) -> bool {
        index.wrapping_sub(self.base) < self.flags.len()
    }

    fn count(&self) -> usize {
        self.flags.iter().filter(|live| **live).count()
    }

    /// Indices of set flags in increasing order.
    fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        self.flags
            .iter()
            .enumerate()
            .filter_map(|(index, &live)| live.then_some(self.base + index))
    }

    /// Turns the flags into a set that gives each entry its place among the marked ones.
    fn number(&self, runs: &mut Runs) {
        for (word, flags) in runs.words.iter_mut().zip(self.flags.chunks(64)) {
            for (bit, &live) in flags.iter().enumerate() {
                *word |= u64::from(live) << bit;
            }
        }
        runs.plan();
    }

    /// Sets the flag, returning `true` if it was newly set. Out-of-range indices are ignored.
    #[inline]
    fn insert(&mut self, index: usize) -> bool {
        match self.flags.get_mut(index.wrapping_sub(self.base)) {
            Some(flag) if !*flag => {
                *flag = true;
                true
            }
            _ => false,
        }
    }
}

/// The live entries of an arena, one bit each. Compaction slides them together in address order,
/// so a new position is the number of live entries before the old one. That takes neither a
/// second arena nor a table of new positions.
struct Runs {
    /// The first cell that has a bit. Those before it are alive and stay where they are.
    base: u32,
    words: Vec<u64>,
    /// The number of live cells before each word, filled in by [`Runs::plan`].
    before: Vec<u32>,
}

impl Runs {
    /// Marks the cells of a run that compaction keeps.
    #[inline]
    fn mark(&mut self, start: u32, len: u32) {
        let before = self.base.saturating_sub(start).min(len);
        let start = (start + before).saturating_sub(self.base);
        let (mut index, mut bit) = ((start / 64) as usize, start % 64);
        let mut left = len - before;
        while left > 0 {
            let here = left.min(64 - bit);
            if let Some(word) = self.words.get_mut(index) {
                *word |= (u64::MAX >> (64 - here)) << bit;
            }
            left -= here;
            index += 1;
            bit = 0;
        }
    }

    fn count(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    /// Counts the live cells before each word, and returns how many there are.
    fn plan(&mut self) -> usize {
        let mut total = 0_u32;
        for (word, before) in self.words.iter().zip(&mut self.before) {
            *before = total;
            total += word.count_ones();
        }
        total as usize
    }

    /// The position after compaction of a live entry, or `None` for a dead one.
    #[inline]
    fn position(&self, index: u32) -> Option<u32> {
        if index < self.base {
            return Some(index);
        }
        let index = index - self.base;
        let at = (index / 64) as usize;
        let (word, before) = (self.words.get(at)?, self.before.get(at)?);
        let bit = 1_u64 << (index % 64);
        (word & bit != 0).then(|| self.base + before + (word & (bit - 1)).count_ones())
    }

    /// The start of a live run after compaction, or 0 for an empty one.
    #[inline]
    fn forward(&self, start: u32) -> u32 {
        self.position(start).unwrap_or(0)
    }

    /// Moves the live cells of `slab` to its start, passing each one through `forward`.
    fn slide<T: Copy>(&self, slab: &mut Vec<T>, mut forward: impl FnMut(T) -> T) {
        let base = self.base as usize;
        let mut to = base;
        for (index, &word) in self.words.iter().enumerate() {
            let mut word = word;
            while word != 0 {
                let from = base + index * 64 + word.trailing_zeros() as usize;
                word &= word - 1;
                if let Some(&value) = slab.get(from) {
                    slab[to] = forward(value);
                    to += 1;
                }
            }
        }
        slab.truncate(to);
    }
}

/// Visits every root slot so the collector can mark and then forward it.
pub trait Roots {
    fn visit(&mut self, visitor: &mut dyn FnMut(&mut Value));

    /// Tells that objects with a handle below `first` stay as they are in this collection, so
    /// that `visit` may leave out what refers to nothing else.
    fn objects_stay_below(&mut self, _first: u32) {}

    /// Forward weak optimization handles after successful compaction. Dead
    /// object indices map to NO_OBJECT, so caches must discard those entries.
    /// These handles must never participate in marking.
    fn forward_weak(&mut self, _forwarding: &Forwarding) {}

    /// Called once object marking is complete, with the code index of every live closure, and
    /// again when forwarding. The implementation decides which compiled code stays alive and
    /// visits its constants. These must refer to no objects but BigInts, as object marking is
    /// finished.
    fn visit_code(&mut self, _closure_codes: &[u32], _visitor: &mut dyn FnMut(&mut Value)) {}

    /// Visits the constants of all compiled code, for a collection that frees no code.
    fn visit_all_code(&mut self, _visitor: &mut dyn FnMut(&mut Value)) {}

    /// Marks the names and shapes that the implementation uses without a heap object, except for
    /// those of caches.
    fn visit_names(&mut self, _names: &mut LiveNames) {}

    /// Drops the entries of caches whose shapes are not alive, as their ids get other shapes.
    fn forget_shapes(&mut self, _names: &LiveNames) {}

    /// How many realm ids are in use, or 0 when there is only one realm, which always lives.
    fn realm_count(&self) -> usize {
        0
    }

    /// The realms that live whatever the heap refers to.
    fn held_realms(&self, _hold: &mut dyn FnMut(u16)) {}

    /// The realm of a module, given its namespace object's index.
    fn module_realm(&self, _module: u32) -> Option<u16> {
        None
    }

    fn code_realm(&self, _code: u32) -> Option<u16> {
        None
    }

    /// Visits what a realm other than the current one owns. The collector does so for each realm
    /// that something alive belongs to: when marking, and again when forwarding.
    fn visit_realm(&mut self, _realm: u16, _visitor: &mut dyn FnMut(&mut Value)) {}

    /// Called when object marking is complete, with whether each realm lives. Nothing refers to
    /// the others, or to their modules.
    fn free_realms(&mut self, _live: &[bool]) {}

    /// External bytes freed by `visit_code` since the last call, released after collection.
    fn take_released_bytes(&mut self) -> usize {
        0
    }
}

/// What a collection has gone through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Collected {
    /// So little was dead that everything stayed as it was.
    Nothing,
    /// Only what is newer than the collection before.
    Young,
    All,
}

/// What existed when native code called into script. Native frames below that script may hold raw
/// values the collector does not see, but only of things that existed by then, so a collection
/// keeps all of those and moves none. As live entries keep their order, it is enough to treat
/// everything before these positions as alive. Nothing is held by default.
#[derive(Clone, Copy, Default)]
pub(crate) struct Held {
    objects: u32,
    envs: u32,
    strings: u32,
    slots: u32,
    elems: u32,
    words: u32,
    dicts: u32,
    /// The serial number of the last code, which the virtual machine gives.
    pub(crate) codes: u32,
    /// The number of compiled patterns, which the virtual machine gives.
    pub(crate) regexps: u32,
    names: HeldNames,
    /// The heap's triggers when the nested script started, once they have changed since then.
    /// Collections for it cannot free what its callers left behind, so what they find alive says
    /// nothing about the callers. The last two are for names.
    triggers: Option<[usize; 5]>,
    /// Whether the nested script has put off a collection.
    put_off: bool,
}

/// The part of `Held` for names: those with atoms and shapes below these numbers stay.
#[derive(Clone, Copy, Default)]
pub(crate) struct HeldNames {
    atoms: u32,
    shapes: u32,
}

impl Held {
    pub(crate) fn is_any(&self) -> bool {
        // The realm's own objects always exist by the time script runs.
        self.objects != 0 || self.names.atoms != 0
    }
}

/// What a search through a shape found that went past its newest keys, such as a method of a
/// prototype with many. A shape never changes, so this holds until its number is used again.
#[derive(Clone, Copy)]
struct FarKey {
    shape: u32,
    key: Atom,
    found: Option<(u32, u8)>,
}

impl FarKey {
    const NONE: Self = Self {
        shape: ROOT_SHAPE,
        key: Atom(u32::MAX),
        found: None,
    };
}

/// What a build with `--cfg acro_gc_stress` counts to force collections.
#[cfg(acro_gc_stress)]
#[derive(Default)]
struct Stress {
    safepoints: u32,
    forced: bool,
}

#[cfg(acro_gc_stress)]
impl Stress {
    /// A collection is forced at one of this many safepoints that follow an allocation. The
    /// variable `ACRO_GC_EVERY` sets it when the engine is compiled.
    const EVERY: u32 = {
        let text = match option_env!("ACRO_GC_EVERY") {
            Some(text) => text.as_bytes(),
            None => b"1",
        };
        let (mut at, mut value) = (0, 0);
        while at < text.len() {
            value = value * 10 + (text[at] - b'0') as u32;
            at += 1;
        }
        assert!(value > 0);
        value
    };
}

pub struct Heap {
    far_keys: [Cell<FarKey>; 64],
    /// What the next collection must leave where it is.
    held: Held,
    /// Where each arena ended after the last collection. A young collection takes all that is
    /// before as alive and leaves it where it is.
    old: Held,
    /// The bytes in use from which on a collection is a full one.
    major_threshold: usize,
    /// [`Heap::live_bytes`] after the last collection.
    live_after_collection: usize,
    objects: Vec<Object>,
    envs: Vec<Env>,
    slots: Vec<Value>,
    elems: Vec<Value>,
    /// The element runs of `Kind::Bytes` records.
    words: Vec<u64>,
    /// The bytes of `Kind::Block` records.
    blocks: Blocks,
    /// The last arrays that were used as queues since the last collection.
    queues: [Queue; Queue::COUNT],
    /// For each code index, the slot run with the `length` and `name` that every closure of the
    /// code borrows until one of its properties changes, or `NO_OBJECT`. A borrower has a
    /// `slot_cap` of 0, so that every write to its run goes through `own_slots`. The entries do
    /// not keep a run alive.
    closure_runs: Vec<u32>,
    strings: Vec<StrEntry>,
    string_bytes: usize,
    shapes: Vec<Shape>,
    /// Shapes that were freed, for new ones. It has room for every shape.
    shape_index: ShapeIndex,
    free_shapes: Vec<u32>,
    /// How many shapes the removal of properties has made since the last collection.
    removal_shapes: u32,
    /// How many names and shapes were left after the last sweep.
    swept_names: usize,
    /// Whether the next collection has to sweep names.
    sweep_due: bool,
    /// Bytes allocated in the heap since the last sweep of names.
    allocated_since_sweep: usize,
    /// The bytes in use after the last collection.
    used_after_collection: usize,
    /// The most bytes, other than names and shapes, that a collection has left since the last
    /// sweep of names.
    most_other_bytes: usize,
    /// [`Heap::spare_name_bytes_now`] after the last collection. The trigger is checked too often
    /// to work it out each time. What has been filled since counts as spare until the next
    /// collection, which delays that by less than the tables' spare room.
    spare_name_bytes: usize,
    /// Whether there may be a weak reference to a symbol.
    weak_symbols: bool,
    dicts: Vec<Dict>,
    pub atoms: AtomTable,
    limit: usize,
    #[cfg(acro_gc_stress)]
    stress: Stress,
    gc_threshold: usize,
    /// Whether a young collection has put off the next full one.
    full_waits: bool,
    /// The bytes in use, with the spare capacity, that also ask for a collection. This keeps
    /// room between them and the limit, where an allocation would fail.
    full_threshold: usize,
    collections: u64,
    collections_skipped: u64,
    /// [`Heap::uncounted_bytes_now`] after the last collection.
    uncounted_bytes: usize,
    /// Test-only fault injection: fail the collector scratch reservation after this many.
    #[cfg(test)]
    fail_scratch_after: Option<usize>,
    /// Test-only fault injection for a single object allocation, including iterator
    /// results and Promise reaction jobs even when arena capacity is spare.
    #[cfg(test)]
    fail_next_object_alloc: bool,
    /// Set by allocation paths; lets non-allocating loops skip the threshold check.
    allocated: bool,
    /// Running total of [`Heap::recount`], updated at every capacity or payload change.
    accounted: usize,
    /// Bytes charged by the owner for memory outside the arenas, including
    /// compiled code and retained RegExp matcher payloads.
    external: usize,
}

/// Bytes of one `Atom -> u32` table entry.
/// Control-group width and alignment of std's hash tables: 16 with SSE2, 8 elsewhere, so 16
/// is an upper bound.
const TABLE_GROUP: usize = 16;

/// Buckets std's hash table allocates to hold `items` entries: power-of-two counts at most
/// 7/8 full, with a minimum of four.
fn buckets_for(items: usize) -> usize {
    match items {
        0 => 0,
        1..4 => 4,
        4..8 => 8,
        _ => (items * 8 / 7).next_power_of_two(),
    }
}

/// Bytes allocated by a hash table with `capacity` usable entries: entry storage padded to the
/// group alignment, one control byte per bucket and a trailing group. This follows std's
/// table layout rather than a documented API; `table_growth_predictions_match_std` pins it.
fn table_bytes(capacity: usize, entry: usize) -> usize {
    layout_bytes(
        match capacity {
            0 => 0,
            1..8 => capacity + 1,
            _ => capacity / 7 * 8,
        },
        entry,
    )
}

fn layout_bytes(buckets: usize, entry: usize) -> usize {
    if buckets == 0 {
        return 0;
    }
    (buckets * entry).next_multiple_of(TABLE_GROUP) + buckets + TABLE_GROUP
}

/// Table bytes after inserting one new key into a table of `capacity` holding `len` keys.
/// These tables never hold a removed entry's tombstone, so a table grows exactly when it is full.
fn table_bytes_after_insert(len: usize, capacity: usize, entry: usize) -> usize {
    if len < capacity {
        table_bytes(capacity, entry)
    } else {
        layout_bytes(buckets_for(len + 1), entry)
    }
}

fn vec_bytes<T>(vec: &Vec<T>) -> usize {
    vec.capacity() * core::mem::size_of::<T>()
}

/// Grows `vec` for `additional` items without exceeding the heap limit, returning the bytes of
/// capacity added so the caller can keep the running total exact.
fn reserve<T>(vec: &mut Vec<T>, additional: usize, used: usize, limit: usize) -> HeapResult<usize> {
    let needed = vec
        .len()
        .checked_add(additional)
        .ok_or(Fault::OUT_OF_MEMORY)?;
    if needed <= vec.capacity() {
        return Ok(0);
    }
    let size = core::mem::size_of::<T>();
    let before = vec.capacity();
    // A source-controlled vector length can approach native usize limits.
    // Never let the geometric capacity heuristic overflow in debug builds or
    // wrap to a spuriously affordable reservation in release builds.
    let fits = |capacity: usize| {
        capacity
            .checked_sub(before)
            .and_then(|added| added.checked_mul(size))
            .and_then(|bytes| used.checked_add(bytes))
            .is_some_and(|total| total <= limit)
    };
    // The allocator moves the pages of a large allocation rather than its bytes, so that smaller
    // steps are cheap there, and they leave less room unused.
    let step = if before.saturating_mul(size) < LARGE_ARENA_BYTES {
        before / 2
    } else {
        before / 4
    };
    let mut target = needed.max(before.saturating_add(step)).max(8);
    if !fits(target) {
        if !fits(needed) {
            return Err(Fault::OUT_OF_MEMORY);
        }
        // Close to the limit, take half of what is left, so that growing stays geometric.
        let left = (limit - used) / size.max(1);
        target = needed.max(before.saturating_add(left / 2));
    }
    vec.try_reserve_exact(target - vec.len())
        .map_err(|_| Fault::OUT_OF_MEMORY)?;
    Ok((vec.capacity() - before) * size)
}

impl Heap {
    #[must_use]
    pub fn new(limit: usize) -> Self {
        let mut heap = Self {
            accounted: 0,
            external: 0,
            objects: Vec::new(),
            envs: Vec::new(),
            slots: Vec::new(),
            elems: Vec::new(),
            words: Vec::new(),
            blocks: Blocks::default(),
            queues: [Queue::NONE; Queue::COUNT],
            closure_runs: Vec::new(),
            strings: Vec::new(),
            string_bytes: 0,
            shapes: vec![Shape {
                parent: ROOT_SHAPE,
                key: Atom(u32::MAX),
                count: 0,
                attrs: ATTR_DEFAULT,
                shared: false,
            }],
            shape_index: ShapeIndex::default(),
            free_shapes: Vec::new(),
            removal_shapes: 0,
            far_keys: [const { Cell::new(FarKey::NONE) }; 64],
            swept_names: 0,
            sweep_due: false,
            allocated_since_sweep: 0,
            used_after_collection: 0,
            most_other_bytes: 0,
            spare_name_bytes: 0,
            weak_symbols: false,
            held: Held::default(),
            old: Held::default(),
            major_threshold: MIN_MAJOR_THRESHOLD.min(limit),
            live_after_collection: 0,
            dicts: Vec::new(),
            atoms: AtomTable::new(),
            limit,
            #[cfg(acro_gc_stress)]
            stress: Stress::default(),
            gc_threshold: MIN_MAJOR_THRESHOLD.min(limit),
            full_waits: false,
            full_threshold: limit / 2,
            collections: 0,
            collections_skipped: 0,
            uncounted_bytes: 0,
            #[cfg(test)]
            fail_scratch_after: None,
            #[cfg(test)]
            fail_next_object_alloc: false,
            allocated: false,
        };
        heap.accounted = heap.recount();
        heap
    }

    /// Engine heap bytes: arena capacities, string and dictionary payloads, shapes, atoms and
    /// external charges. Maintained incrementally; [`Self::recount`] defines the arena part.
    #[inline]
    #[must_use]
    pub fn used_bytes(&self) -> usize {
        self.accounted + self.atoms.bytes + self.external
    }

    /// Test-only deterministic object-allocation fault for failure-atomicity checks.
    #[cfg(test)]
    pub(crate) fn fail_next_object_allocation_for_test(&mut self) {
        self.fail_next_object_alloc = true;
    }

    /// Charges memory the owner keeps outside the arenas, such as compiled code, against the
    /// limit. The owner must release exactly what it charged when that memory is freed.
    pub fn charge_external(&mut self, bytes: usize) -> HeapResult<()> {
        self.charge(bytes)?;
        self.external += bytes;
        self.allocated = true;
        Ok(())
    }

    pub fn release_external(&mut self, bytes: usize) {
        debug_assert!(
            bytes <= self.external,
            "external release exceeds its charges"
        );
        self.external = self.external.saturating_sub(bytes);
        self.keep_triggers();
        // What takes this room next is new, even if it is no more than was released.
        self.uncounted_bytes = self.uncounted_bytes.min(self.uncounted_bytes_now());
    }

    /// Takes everything that exists as old. A new realm calls this, as all of it stays alive.
    pub(crate) fn settle(&mut self) {
        self.keep_triggers();
        self.old = self.arena_ends();
        self.spare_name_bytes = self.spare_name_bytes_now();
        self.live_after_collection = self.live_bytes();
        self.uncounted_bytes = self.uncounted_bytes_now();
        self.gc_threshold = self
            .live_after_collection
            .saturating_add(MIN_YOUNG_BYTES)
            .min(self.gc_threshold);
    }

    /// Whether charging `extra` bytes would cross the collection trigger.
    #[must_use]
    pub fn would_collect(&self, extra: usize) -> bool {
        self.live_bytes().saturating_add(extra) > self.major_threshold
    }

    /// Recomputes `accounted` from scratch (everything in `used_bytes` except atoms).
    fn recount(&self) -> usize {
        vec_bytes(&self.objects)
            + vec_bytes(&self.envs)
            + vec_bytes(&self.slots)
            + vec_bytes(&self.elems)
            + vec_bytes(&self.words)
            + self.blocks.bytes()
            + vec_bytes(&self.closure_runs)
            + vec_bytes(&self.strings)
            + self.string_bytes
            + vec_bytes(&self.shapes)
            + vec_bytes(&self.shape_index.places)
            + vec_bytes(&self.dicts)
            + self.dicts.iter().map(Dict::bytes).sum::<usize>()
    }

    #[must_use]
    pub fn stats(&self) -> HeapStats {
        HeapStats {
            used_bytes: self.used_bytes(),
            limit_bytes: self.limit,
            external_bytes: self.external,
            objects: self.objects.len() + self.envs.len(),
            strings: self.strings.len(),
            shapes: self.shapes.len() - self.free_shapes.len(),
            collections: self.collections,
            collections_skipped: self.collections_skipped,
        }
    }

    /// Whether a build that looks for missing roots collects at this safepoint, although no
    /// collection is due. Then a value that the collector does not know is freed or moved soon.
    #[cfg(acro_gc_stress)]
    pub(crate) fn force_collection(&mut self) -> bool {
        self.stress.safepoints = self.stress.safepoints.wrapping_add(1);
        self.stress.forced = self.stress.safepoints % Stress::EVERY == 0;
        self.stress.forced
    }

    /// The kind of a forced collection, in turns: most are young, and some also free names.
    #[cfg(acro_gc_stress)]
    fn stressed(&mut self, worth_it: bool, young: bool) -> (bool, bool) {
        if !core::mem::take(&mut self.stress.forced) {
            return (worth_it, young);
        }
        let turn = self.stress.safepoints / Stress::EVERY % 8;
        self.sweep_due |= turn == 0;
        self.weak_symbols |= turn == 4;
        let young = turn % 4 != 0 && !self.sweep_due && self.used_bytes() < self.limit / 2;
        (false, young)
    }

    /// Whether anything was allocated since the last call.
    #[inline]
    pub(crate) fn take_allocated(&mut self) -> bool {
        core::mem::take(&mut self.allocated)
    }

    /// The most bytes that the heap may use.
    pub(crate) fn limit_bytes(&self) -> usize {
        self.limit
    }

    /// Collection trigger heuristic, which only an allocation changes. The hard limit is
    /// enforced separately and exactly at allocation time.
    #[inline]
    pub(crate) fn above_threshold(&self) -> bool {
        self.used_bytes() > self.gc_threshold && self.is_live_above_threshold()
    }

    #[inline(never)]
    fn is_live_above_threshold(&self) -> bool {
        // Another buffer costs less memory than a collection for each one costs time.
        let new = (self.blocks.new_bytes() / 2).min(MIN_YOUNG_BYTES);
        let more = new.max(self.blocks.credit());
        self.live_bytes() > self.gc_threshold.saturating_add(more)
            || self.used_bytes() > self.full_threshold
    }

    /// Reserved bytes of the arenas that no entry uses.
    #[inline]
    fn spare_bytes(&self) -> usize {
        fn spare<T>(vec: &Vec<T>) -> usize {
            (vec.capacity() - vec.len()) * core::mem::size_of::<T>()
        }
        spare(&self.objects)
            + spare(&self.envs)
            + spare(&self.slots)
            + spare(&self.elems)
            + spare(&self.words)
            + self.blocks.spare_bytes()
            + spare(&self.strings)
            + self.spare_name_bytes
    }

    /// Reserved bytes of the tables of names and shapes that no entry uses.
    fn spare_name_bytes_now(&self) -> usize {
        let shapes = self.shapes.capacity() - self.shapes.len() + self.free_shapes.len();
        shapes * core::mem::size_of::<Shape>() + self.atoms.spare_bytes()
    }

    /// Bytes in use without the spare capacity of the arenas. The collection trigger counts
    /// these: compaction keeps the capacity for the next cycle, and unused capacity is not
    /// something a collection could free.
    #[inline]
    fn live_bytes(&self) -> usize {
        self.used_bytes() - self.spare_bytes()
    }

    /// Gives back arena capacity that the next cycle will not fill. The arenas grow to at most
    /// about twice their live size before the next collection, and less near the limit.
    ///
    /// Buffers often die all at once. Their arena keeps the `words` that it had before this
    /// collection, up to the least that a cycle allocates, as the system takes longer to map
    /// that memory again than the engine does to clear it.
    fn release_spare(&mut self, words: usize) {
        fn release<T>(vec: &mut Vec<T>, tight: bool, filled: usize) -> usize {
            let live = vec.len().max(64);
            let keep = if tight {
                live + live / 4
            } else {
                (live * 2).max(filled)
            };
            let before = vec.capacity();
            if before > keep + keep / 4 {
                vec.shrink_to(keep);
            }
            (before - vec.capacity()) * core::mem::size_of::<T>()
        }
        let tight = self.used_bytes() > self.limit / 2;
        self.accounted -= release(&mut self.objects, tight, 0)
            + release(&mut self.envs, tight, 0)
            + release(&mut self.slots, tight, 0)
            + release(&mut self.elems, tight, 0)
            + release(&mut self.words, tight, words)
            + release(&mut self.strings, tight, 0);
    }

    /// Bytes that may still be allocated before the hard limit.
    #[must_use]
    pub fn available_bytes(&self) -> usize {
        self.limit.saturating_sub(self.used_bytes())
    }

    /// Interns a property name, charged against the heap limit.
    pub fn intern(&mut self, name: JsStr) -> HeapResult<Atom> {
        let available = self.available_bytes();
        let before = self.atoms.bytes;
        let atom = self.atoms.intern_within(name, available);
        self.allocated |= self.atoms.bytes != before;
        atom
    }

    /// A private name: the key of a class's `#name` member, which no script can name or reflect.
    pub fn new_private_name(&mut self) -> HeapResult<Atom> {
        let available = self.available_bytes();
        self.allocated = true;
        self.atoms.new_private_symbol(available)
    }

    pub fn new_symbol(&mut self, description: Option<JsStr>) -> HeapResult<Atom> {
        let available = self.available_bytes();
        self.allocated = true;
        self.atoms.new_symbol(description, available)
    }

    /// Whether interning `name` as a new atom would fit within the limit.
    #[must_use]
    pub fn atom_fits(&self, name: &JsStr) -> bool {
        self.atoms.cost(name, self.available_bytes()) <= self.available_bytes()
    }

    pub fn intern_str(&mut self, name: &str) -> HeapResult<Atom> {
        // No string is made for a name that exists.
        if name.is_ascii() {
            if let Some(atom) = self.atoms.lookup_ascii(name.as_bytes()) {
                return Ok(atom);
            }
        }
        self.intern(JsStr::from_str_lossless(name))
    }

    /// Allocates an ordinary object with room for exactly `count` properties.
    pub(crate) fn alloc_with_room(&mut self, proto: ObjRef, count: u32) -> HeapResult<ObjRef> {
        let run = if count == 0 {
            0
        } else {
            self.alloc_run(count as usize, true)?
        };
        let handle = self.alloc_object(Value::object(proto), Kind::Ordinary)?;
        let object = self.object_mut(handle)?;
        object.slots = run;
        object.set_slot_cap(count);
        Ok(handle)
    }

    /// Allocates an object with the properties of `shape`, which an earlier object of the same
    /// make has, and their `values`.
    pub(crate) fn alloc_with_shape<const N: usize>(
        &mut self,
        proto: ObjRef,
        shape: u32,
        values: [Value; N],
    ) -> HeapResult<ObjRef> {
        debug_assert!(
            self.shapes
                .get(shape as usize)
                .is_some_and(|node| node.count as usize == N)
        );
        let run = self.alloc_run(N, true)?;
        if let Some(cells) = self.slots.get_mut(run as usize..run as usize + N) {
            cells.copy_from_slice(&values);
        }
        let handle = self.alloc_object(Value::object(proto), Kind::Ordinary)?;
        let object = self.object_mut(handle)?;
        object.slots = run;
        object.set_slot_cap(N as u32);
        object.shape = shape;
        Ok(handle)
    }

    /// Usage after charging `extra` bytes, or out-of-memory if that exceeds the limit. Pass the
    /// result to `reserve` so arena growth and the extra are checked as one delta.
    fn charged_total(&self, extra: usize) -> HeapResult<usize> {
        self.used_bytes()
            .checked_add(extra)
            .filter(|&total| total <= self.limit)
            .ok_or(Fault::OUT_OF_MEMORY)
    }

    fn charge(&self, extra: usize) -> HeapResult<()> {
        if self.used_bytes().saturating_add(extra) > self.limit {
            Err(Fault::OUT_OF_MEMORY)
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
            .ok_or(Fault::OUT_OF_MEMORY)?;
        if used_with_payload > self.limit {
            return Err(Fault::OUT_OF_MEMORY);
        }
        if self.strings.len() == self.strings.capacity() {
            self.accounted += reserve(&mut self.strings, 1, used_with_payload, self.limit)?;
        }
        if self.strings.len() >= u32::MAX as usize {
            return Err(Fault::OUT_OF_MEMORY);
        }
        let handle = StrRef(self.strings.len() as u32);
        self.string_bytes += bytes;
        self.accounted += bytes;
        self.strings.push(entry);
        Ok(handle)
    }

    /// Makes room for what a realm holds and a little more, so that the first realm of a heap does
    /// not grow the tables step by step. The sizes are hints: a heap that is too small for them, or
    /// a realm that needs more, grows as usual.
    pub(crate) fn expect_realm(&mut self) {
        let limit = self.limit / 4;
        let used = self.used_bytes();
        let grown = [
            reserve(&mut self.objects, 192, used, limit),
            reserve(&mut self.slots, 1_800, used, limit),
            reserve(&mut self.strings, 160, used, limit),
            reserve(&mut self.shapes, 660, used, limit),
        ];
        self.accounted += grown.into_iter().flatten().sum::<usize>();
    }

    pub fn alloc_string(&mut self, string: JsStr) -> HeapResult<StrRef> {
        self.push_string(StrEntry::Flat(string))
    }

    fn entry(&self, handle: StrRef) -> HeapResult<&StrEntry> {
        self.strings
            .get(handle.0 as usize)
            .ok_or(Fault(&Failure::Internal("dangling string handle")))
    }

    /// Contents of a flat string. Callers flatten ropes first with [`Self::flat`].
    pub fn string(&self, handle: StrRef) -> HeapResult<&JsStr> {
        match self.entry(handle)? {
            StrEntry::Flat(string) => Ok(string),
            _ => Err(Fault(&Failure::Internal("string read without flattening"))),
        }
    }

    /// Length in UTF-16 code units, without flattening.
    pub fn string_len(&self, handle: StrRef) -> HeapResult<usize> {
        Ok(match self.entry(handle)? {
            StrEntry::Flat(string) => string.len(),
            StrEntry::Rope { len, .. } | StrEntry::Slice { len, .. } => *len as usize,
        })
    }

    /// Contents of any string, flattening a rope in place first.
    pub fn flat(&mut self, handle: StrRef) -> HeapResult<&JsStr> {
        self.flatten(handle)?;
        self.string(handle)
    }

    /// The bytes of a flat Latin-1 string or of a slice of one.
    fn latin1_bytes(&self, handle: StrRef) -> HeapResult<&[u8]> {
        let (text, start, len) = match self.entry(handle)? {
            &StrEntry::Slice { parent, start, len } => {
                (self.string(parent)?, start as usize, len as usize)
            }
            _ => (self.string(handle)?, 0, self.string_len(handle)?),
        };
        match text {
            JsStr::Latin1(bytes) => bytes.get(start..start + len),
            JsStr::Utf16(_) => None,
        }
        .ok_or(Fault(&Failure::Internal("Latin-1 slice")))
    }

    /// The unit at `index` of any string. A string that was only joined or cut a few times since it
    /// was flat stays as it is, so that appending and reading in turns does not copy it each time.
    pub(crate) fn unit_at(&mut self, handle: StrRef, index: usize) -> HeapResult<Option<u16>> {
        let (mut at, mut offset) = (handle, index);
        for _ in 0..MAX_UNIT_STEPS {
            match self.entry(at)? {
                StrEntry::Flat(text) => return Ok(text.unit(offset)),
                &StrEntry::Slice { parent, start, len } => {
                    if offset >= len as usize {
                        return Ok(None);
                    }
                    offset += start as usize;
                    at = parent;
                }
                &StrEntry::Rope {
                    left, right, len, ..
                } => {
                    if offset >= len as usize {
                        return Ok(None);
                    }
                    let left_len = self.string_len(left)?;
                    if offset < left_len {
                        at = left;
                    } else {
                        offset -= left_len;
                        at = right;
                    }
                }
            }
        }
        Ok(self.flat(handle)?.unit(index))
    }

    /// The units `from..to` of any string, which are within it.
    pub(crate) fn substring(
        &mut self,
        handle: StrRef,
        from: usize,
        to: usize,
    ) -> HeapResult<StrRef> {
        if matches!(self.entry(handle)?, StrEntry::Rope { .. }) {
            self.flatten(handle)?;
        }
        let (parent, offset) = match self.entry(handle)? {
            &StrEntry::Slice { parent, start, .. } => (parent, start as usize),
            _ => (handle, 0),
        };
        let (start, len) = (offset + from, to - from);
        let text = self.string(parent)?;
        if len >= MIN_SLICE_UNITS && 2 * len >= text.len() && matches!(text, JsStr::Latin1(_)) {
            return self.push_string(StrEntry::Slice {
                parent,
                start: start as u32,
                len: len as u32,
            });
        }
        let part = text.slice(start, start + len).ok_or(Fault::OUT_OF_MEMORY)?;
        self.alloc_string(part)
    }

    /// Takes the text of a string out of the heap, so that it can be read while the heap or its
    /// owner is changed. [`Heap::restore_flat`] must put it back before anything reads the string
    /// or the heap is collected.
    pub(crate) fn take_flat(&mut self, handle: StrRef) -> HeapResult<JsStr> {
        self.flatten(handle)?;
        match self.strings.get_mut(handle.0 as usize) {
            Some(StrEntry::Flat(text)) => {
                Ok(core::mem::replace(text, JsStr::Latin1(Default::default())))
            }
            _ => Err(Fault(&Failure::Internal("flat string"))),
        }
    }

    pub(crate) fn restore_flat(&mut self, handle: StrRef, text: JsStr) {
        if let Some(entry) = self.strings.get_mut(handle.0 as usize) {
            *entry = StrEntry::Flat(text);
        }
    }

    /// Joins two strings. Long results become O(1) rope nodes, flattened on first read.
    pub fn concat(&mut self, left: StrRef, right: StrRef) -> HeapResult<StrRef> {
        let left_len = self.string_len(left)?;
        let right_len = self.string_len(right)?;
        let len = left_len
            .checked_add(right_len)
            .filter(|&len| len <= MAX_STRING_UNITS)
            .ok_or(Fault::STRING_TOO_LONG)?;
        if right_len == 0 {
            return Ok(left);
        }
        if left_len == 0 {
            return Ok(right);
        }
        if len < MIN_ROPE_UNITS {
            return self.join_flat(left, right);
        }
        let latin1 = self.entry(left)?.is_latin1() && self.entry(right)?.is_latin1();
        let depth = 1 + self.rope_depth(left)?.max(self.rope_depth(right)?);
        if depth as usize > (len / ROPE_DEPTH_DIVISOR).max(MIN_ROPE_DEPTH) {
            return self.join_flat(left, right);
        }
        self.push_string(StrEntry::Rope {
            left,
            right,
            len: len as u32,
            latin1,
            depth,
        })
    }

    /// Joins a string and ASCII text, unless the result is long enough to be a rope.
    pub(crate) fn concat_short_ascii(
        &mut self,
        string: StrRef,
        text: &[u8],
        before: bool,
    ) -> HeapResult<Option<StrRef>> {
        if self.string_len(string)? + text.len() >= MIN_ROPE_UNITS {
            return Ok(None);
        }
        let joined = self.flat(string)?.with_ascii(text, before);
        self.alloc_string(joined).map(Some)
    }

    fn join_flat(&mut self, left: StrRef, right: StrRef) -> HeapResult<StrRef> {
        self.flatten(left)?;
        self.flatten(right)?;
        let (first, last) = (self.string(left)?, self.string(right)?);
        crate::string::room((first.len() + last.len()) * 2).ok_or(Fault::OUT_OF_MEMORY)?;
        let joined = first.joined(last);
        self.alloc_string(joined)
    }

    /// The number of rope nodes on the longest chain below `handle`; a flat string has none.
    fn rope_depth(&self, handle: StrRef) -> HeapResult<u32> {
        Ok(match self.entry(handle)? {
            StrEntry::Rope { depth, .. } => *depth,
            _ => 0,
        })
    }

    /// Replaces a rope with its flat contents. Traversal uses an explicit stack, so deep
    /// left-leaning ropes from repeated appends cannot exhaust the native stack.
    pub(crate) fn flatten(&mut self, handle: StrRef) -> HeapResult<()> {
        let (len, latin1) = match self.entry(handle)? {
            StrEntry::Flat(_) => return Ok(()),
            &StrEntry::Rope { len, latin1, .. } => (len, latin1),
            &StrEntry::Slice { len, .. } => (len, true),
        };
        let len = len as usize;
        let payload = if latin1 { len } else { len * 2 };
        self.charge(payload)?;
        let mut latin1_units: Vec<u8> = Vec::new();
        let mut utf16_units: Vec<u16> = Vec::new();
        if latin1 {
            latin1_units
                .try_reserve_exact(len)
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
        } else {
            utf16_units
                .try_reserve_exact(len)
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
        }
        let mut pending = vec![handle];
        while let Some(next) = pending.pop() {
            match self.entry(next)? {
                StrEntry::Rope { left, right, .. } => {
                    pending.push(*right);
                    pending.push(*left);
                }
                StrEntry::Flat(JsStr::Latin1(_)) | StrEntry::Slice { .. } => {
                    let bytes = self.latin1_bytes(next)?;
                    if latin1 {
                        latin1_units.extend_from_slice(bytes);
                    } else {
                        utf16_units.extend(bytes.iter().map(|&byte| u16::from(byte)));
                    }
                }
                StrEntry::Flat(JsStr::Utf16(units)) => {
                    if latin1 {
                        return Err(Fault(&Failure::Internal("rope Latin-1 flag is wrong")));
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
            return Err(Fault(&Failure::Internal("rope length mismatch")));
        }
        let entry = self
            .strings
            .get_mut(handle.0 as usize)
            .ok_or(Fault(&Failure::Internal("dangling string handle")))?;
        let old_bytes = entry.payload_bytes();
        *entry = StrEntry::Flat(flat);
        self.string_bytes = self.string_bytes - old_bytes + payload;
        self.accounted = self.accounted - old_bytes + payload;
        Ok(())
    }

    // ------------------------------------------------------------------ objects

    pub fn alloc_object(&mut self, proto: Value, kind: Kind) -> HeapResult<ObjRef> {
        #[cfg(test)]
        if core::mem::take(&mut self.fail_next_object_alloc) {
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.allocated = true;
        // Reusing an already charged object arena cannot allocate. Only pay
        // for growth (and check the native-memory budget) when it is full.
        if self.objects.len() == self.objects.capacity() {
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.objects, 1, used, self.limit)?;
        }
        if self.objects.len() >= ENV_BIT as usize {
            return Err(Fault::OUT_OF_MEMORY);
        }
        let handle = ObjRef(self.objects.len() as u32);
        self.objects.push(Object {
            proto: proto.as_object().map_or(NO_OBJECT, |object| object.0),
            shape: ROOT_SHAPE,
            kind,
            slots: 0,
            elems: 0,
            elem_len: 0,
            slot_cap: 0,
            elem_cap: 0,
        });
        Ok(handle)
    }

    /// Allocates a declarative environment with `size` slots initialised to `undefined`.
    pub fn alloc_env(&mut self, parent: u32, size: u16) -> HeapResult<ObjRef> {
        let binding = if size > 1 {
            let start = self.alloc_run(usize::from(size), true)?;
            Value::from_bits(u64::from(start))
        } else {
            Value::UNDEFINED
        };
        self.push_env(Env {
            parent,
            size: u32::from(size),
            binding,
        })
    }

    #[inline]
    fn push_env(&mut self, env: Env) -> HeapResult<ObjRef> {
        self.allocated = true;
        // Reserved capacity is already charged, so only growth checks the budget.
        if self.envs.len() == self.envs.capacity() {
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.envs, 1, used, self.limit)?;
        }
        // The last index stays free: with ENV_BIT it would be NO_OBJECT.
        if self.envs.len() >= (ENV_BIT - 1) as usize {
            return Err(Fault::OUT_OF_MEMORY);
        }
        let handle = ObjRef(self.envs.len() as u32 | ENV_BIT);
        self.envs.push(env);
        Ok(handle)
    }

    /// Copies an environment (per-iteration `let` bindings).
    pub fn clone_env(&mut self, env: ObjRef) -> HeapResult<ObjRef> {
        let mut copy = *self.env(env)?;
        if copy.size > 1 {
            let from = copy.run() as usize;
            let size = copy.size as usize;
            let start = self.slots.len();
            if start + size > u32::MAX as usize {
                return Err(Fault::OUT_OF_MEMORY);
            }
            if start + size > self.slots.capacity() {
                let used = self.used_bytes();
                self.accounted += reserve(&mut self.slots, size, used, self.limit)?;
            }
            self.slots.extend_from_within(from..from + size);
            copy.binding = Value::from_bits(start as u64);
        }
        self.push_env(copy)
    }

    #[inline]
    fn env(&self, handle: ObjRef) -> HeapResult<&Env> {
        // An object's handle has no ENV_BIT, which leaves an index past the arena.
        self.envs
            .get((handle.0 ^ ENV_BIT) as usize)
            .ok_or(Fault(&Failure::Internal("environment chain is corrupt")))
    }

    #[inline]
    pub fn object(&self, handle: ObjRef) -> HeapResult<&Object> {
        self.objects
            .get(handle.0 as usize)
            .ok_or(Fault(&Failure::Internal("dangling object handle")))
    }

    #[inline]
    pub fn object_mut(&mut self, handle: ObjRef) -> HeapResult<&mut Object> {
        self.objects
            .get_mut(handle.0 as usize)
            .ok_or(Fault(&Failure::Internal("dangling object handle")))
    }

    fn alloc_run(&mut self, size: usize, slots: bool) -> HeapResult<u32> {
        self.allocated = true;
        let (start, capacity) = if slots {
            (self.slots.len(), self.slots.capacity())
        } else {
            (self.elems.len(), self.elems.capacity())
        };
        let end = start
            .checked_add(size)
            .filter(|&end| end <= u32::MAX as usize)
            .ok_or(Fault::OUT_OF_MEMORY)?;
        // Each already reserved slab cell is fully charged. Only the actual
        // growth path needs an allocator call and an updated budget check.
        if end > capacity {
            let used = self.used_bytes();
            let slab = if slots {
                &mut self.slots
            } else {
                &mut self.elems
            };
            self.accounted += reserve(slab, size, used, self.limit)?;
        }
        let slab = if slots {
            &mut self.slots
        } else {
            &mut self.elems
        };
        // A single lexical binding or element needs one initialized cell:
        // avoid Vec::resize's generic cloning path on this frequent case.
        if size == 1 {
            slab.push(Value::UNDEFINED);
        } else {
            slab.resize(end, Value::UNDEFINED);
        }
        Ok(start as u32)
    }

    #[inline]
    pub fn env_get(&self, env: ObjRef, slot: u16) -> HeapResult<Value> {
        let env = self.env(env)?;
        if u32::from(slot) >= env.size {
            return Err(Fault(&Failure::Internal("environment slot out of range")));
        }
        if env.size == 1 {
            return Ok(env.binding);
        }
        self.slots
            .get(env.run() as usize + usize::from(slot))
            .copied()
            .ok_or(Fault(&Failure::Internal("environment slot out of range")))
    }

    #[inline]
    pub fn env_set(&mut self, env: ObjRef, slot: u16, value: Value) -> HeapResult<()> {
        let env = self
            .envs
            .get_mut((env.0 ^ ENV_BIT) as usize)
            .ok_or(Fault(&Failure::Internal("environment chain is corrupt")))?;
        if u32::from(slot) >= env.size {
            return Err(Fault(&Failure::Internal("environment slot out of range")));
        }
        if env.size == 1 {
            env.binding = value;
            return Ok(());
        }
        let cell = self
            .slots
            .get_mut(env.run() as usize + usize::from(slot))
            .ok_or(Fault(&Failure::Internal("environment slot out of range")))?;
        *cell = value;
        Ok(())
    }

    #[inline]
    pub fn env_parent(&self, env: ObjRef) -> HeapResult<u32> {
        Ok(self.env(env)?.parent)
    }

    // ------------------------------------------------------------------ named properties

    fn shape_lookup(&self, shape: u32, key: Atom) -> Option<(u32, u8)> {
        const NEAR: usize = 8;
        let mut at = shape;
        for _ in 0..NEAR {
            if at == ROOT_SHAPE {
                return None;
            }
            let node = self.shapes.get(at as usize)?;
            if node.key == key {
                return Some((u32::from(node.count) - 1, node.attrs));
            }
            at = node.parent;
        }
        let place = (shape.wrapping_mul(0x9E37_79B1) ^ key.0.wrapping_mul(0x85EB_CA77)) >> 26;
        let cached = self.far_keys.get(place as usize)?;
        let last = cached.get();
        if last.shape == shape && last.key == key {
            debug_assert_eq!(last.found, self.far_lookup(at, key));
            return last.found;
        }
        let found = self.far_lookup(at, key);
        cached.set(FarKey { shape, key, found });
        found
    }

    fn far_lookup(&self, mut shape: u32, key: Atom) -> Option<(u32, u8)> {
        while shape != ROOT_SHAPE {
            let node = self.shapes.get(shape as usize)?;
            if node.key == key {
                return Some((u32::from(node.count) - 1, node.attrs));
            }
            shape = node.parent;
        }
        None
    }

    /// Forgets what [`Heap::shape_lookup`] found, before the number of a shape is used again.
    fn forget_far_keys(&mut self) {
        self.far_keys = [const { Cell::new(FarKey::NONE) }; 64];
    }

    /// Adds a shape that extends `shape`, for which there is room.
    fn push_shape(&mut self, shape: u32, key: Atom, attrs: u8, shared: bool) -> HeapResult<u32> {
        let count = self.shapes.get(shape as usize).map_or(0, |node| node.count) + 1;
        let created = Shape {
            parent: shape,
            key,
            count,
            attrs,
            shared,
        };
        if let Some(free) = self.free_shapes.pop() {
            *self
                .shapes
                .get_mut(free as usize)
                .ok_or(Fault(&Failure::Internal("bad free shape")))? = created;
            return Ok(free);
        }
        let next = u32::try_from(self.shapes.len()).map_err(|_| Fault::OUT_OF_MEMORY)?;
        self.shapes.push(created);
        Ok(next)
    }

    fn shape_transition(&mut self, shape: u32, key: Atom, attrs: u8) -> HeapResult<u32> {
        let found = self.shape_index.find(&self.shapes, shape, key, attrs);
        if let Some(next) = found {
            return Ok(next);
        }
        // The shape record and the growth of the index are one allocation: the vector may only
        // grow into headroom left after the index is charged.
        let places = self.shape_index.places_for_one();
        let more = places - self.shape_index.places.len();
        let used = self.charged_total(more * core::mem::size_of::<u32>())?;
        let mut larger = Vec::new();
        if more != 0 {
            larger
                .try_reserve_exact(places)
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
            larger.resize(places, NO_SLOT);
        }
        if self.free_shapes.is_empty() {
            self.accounted += reserve(&mut self.shapes, 1, used, self.limit)?;
        }
        if more != 0 {
            self.accounted += vec_bytes(&larger) - vec_bytes(&self.shape_index.places);
            self.shape_index.places = larger;
            self.shape_index.fill(&self.shapes);
        }
        let next = self.push_shape(shape, key, attrs, true)?;
        if let Some(created) = self.shapes.get(next as usize) {
            self.shape_index.insert(next, created);
        }
        Ok(next)
    }

    /// Own named properties in insertion order, with their attribute bits.
    pub fn own_named(&self, object: &Object) -> HeapResult<Vec<(Atom, u8)>> {
        let mut out = Vec::new();
        if object.shape & DICT_FLAG != 0 {
            let dict = self
                .dicts
                .get((object.shape & !DICT_FLAG) as usize)
                .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
            out.try_reserve_exact(dict.live())
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
            out.extend(dict.entries());
        } else {
            let count = self.slot_count(object) as usize;
            out.try_reserve_exact(count)
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
            out.resize(count, (Atom(0), ATTR_DEFAULT));
            let mut shape = object.shape;
            while shape != ROOT_SHAPE {
                let node = self
                    .shapes
                    .get(shape as usize)
                    .ok_or(Fault(&Failure::Internal("bad shape")))?;
                if let Some(entry) = out.get_mut(node.count as usize - 1) {
                    *entry = (node.key, node.attrs);
                }
                shape = node.parent;
            }
        }
        Ok(out)
    }

    /// Whether `object` may have a property that `for-in` lists.
    pub(crate) fn may_enumerate(&self, object: &Object) -> bool {
        if object.elem_len != 0 {
            return true;
        }
        let listed =
            |key: Atom, attrs: u8| attrs & ATTR_ENUMERABLE != 0 && !self.atoms.is_symbol(key);
        if object.shape & DICT_FLAG != 0 {
            return self
                .dicts
                .get((object.shape & !DICT_FLAG) as usize)
                .is_none_or(|dict| dict.entries().any(|(key, attrs)| listed(key, attrs)));
        }
        let mut shape = object.shape;
        while shape != ROOT_SHAPE {
            let Some(node) = self.shapes.get(shape as usize) else {
                return true;
            };
            if listed(node.key, node.attrs) {
                return true;
            }
            shape = node.parent;
        }
        false
    }

    /// The slot and attribute bits of an own property, if present.
    #[inline]
    pub fn own_property(&self, object: &Object, key: Atom) -> Option<(u32, u8)> {
        if object.shape & DICT_FLAG != 0 {
            let dict = self.dicts.get((object.shape & !DICT_FLAG) as usize)?;
            let slot = dict.slot(key)?;
            Some((slot, *dict.attrs.get(slot as usize)?))
        } else {
            self.shape_lookup(object.shape, key)
        }
    }

    /// Notes that some object has an accessor or read-only property `key`, unless it is a
    /// function: those have a read-only `name` and `length`, and stores that could inherit from
    /// one look for them.
    #[inline]
    fn note_restriction(&mut self, object: &Object, key: Atom, attrs: u8) {
        if attrs & (ATTR_ACCESSOR | ATTR_WRITABLE) != ATTR_WRITABLE
            && !matches!(
                object.kind,
                Kind::Closure { .. } | Kind::Native(..) | Kind::Bound { .. }
            )
        {
            self.atoms.restrict(key);
        }
    }

    /// Changes the attribute bits of an existing own property. A descriptor change
    /// converts the object to a dictionary; its original shared shape remains immutable.
    pub fn set_attributes(&mut self, handle: ObjRef, key: Atom, attrs: u8) -> HeapResult<()> {
        let object = *self.object(handle)?;
        self.note_restriction(&object, key, attrs);
        if object.shape & DICT_FLAG == 0 {
            if self
                .shape_lookup(object.shape, key)
                .is_some_and(|(_, current)| current == attrs)
            {
                return Ok(());
            }
            self.convert_to_dictionary(handle)?;
        }
        let object = *self.object(handle)?;
        let dict = self
            .dicts
            .get_mut((object.shape & !DICT_FLAG) as usize)
            .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
        let slot = dict.slot(key).ok_or(Fault(&Failure::Internal(
            "attributes set on an absent property",
        )))?;
        let cell = dict
            .attrs
            .get_mut(slot as usize)
            .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
        *cell = attrs;
        Ok(())
    }

    /// Whether `key` is the own property that was added last, whose removal costs the least.
    pub(crate) fn is_last_property(&self, object: &Object, key: Atom) -> bool {
        object.shape & DICT_FLAG == 0
            && self
                .shapes
                .get(object.shape as usize)
                .is_some_and(|node| node.key == key)
    }

    /// Removes an own property and reports whether it was present. The others keep their order.
    pub fn remove_property(&mut self, handle: ObjRef, key: Atom) -> HeapResult<bool> {
        let object = *self.object(handle)?;
        let Some(slot) = self.own_slot(&object, key) else {
            return Ok(false);
        };
        self.own_slots(handle)?;
        if object.shape & DICT_FLAG == 0 {
            // Without its last property an object has the shape from before that was added.
            let node = self
                .shapes
                .get(object.shape as usize)
                .ok_or(Fault(&Failure::Internal("bad shape")))?;
            if node.key == key {
                let parent = node.parent;
                self.set_slot_value(handle, slot, Value::UNDEFINED)?;
                self.object_mut(handle)?.shape = parent;
                return Ok(true);
            }
            if self.remove_slot(handle, slot as usize)? {
                return Ok(true);
            }
            self.convert_to_dictionary(handle)?;
        }
        self.set_slot_value(handle, slot, Value::UNDEFINED)?;
        let shape = self.object(handle)?.shape;
        let dict = self
            .dicts
            .get_mut((shape & !DICT_FLAG) as usize)
            .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
        let (place, _) = dict
            .find(key)
            .ok_or(Fault(&Failure::Internal("missing dictionary key")))?;
        dict.vacate(place);
        dict.keys[slot as usize] = GAP;
        dict.gaps += 1;
        while dict.keys.last() == Some(&GAP) {
            dict.keys.pop();
            dict.attrs.pop();
            dict.gaps -= 1;
        }
        // Every deletion pays for closing two gaps at most.
        if dict.gaps > 8 && dict.gaps as usize > dict.keys.len() / 2 {
            self.close_gaps(handle)?;
        }
        Ok(true)
    }

    /// Gives a small ordinary object the shape that it had if the property in `slot` had never been
    /// added. The result is `false`, with nothing changed, if it is to become a dictionary.
    fn remove_slot(&mut self, handle: ObjRef, slot: usize) -> HeapResult<bool> {
        let object = *self.object(handle)?;
        let count = self.slot_count(&object) as usize;
        if !matches!(object.kind, Kind::Ordinary)
            || count > REMOVAL_SLOTS
            || self.removal_shapes >= REMOVAL_SHAPES
        {
            return Ok(false);
        }
        let start = object.slots as usize;
        let mut values = [Value::UNDEFINED; REMOVAL_SLOTS];
        let values = &mut values[..count];
        values.copy_from_slice(
            self.slots
                .get(start..start + count)
                .ok_or(Fault(&Failure::Internal("property slot out of range")))?,
        );
        // A shape with one of those belongs to a single object.
        if values.iter().any(|value| value.is_lazy_native()) {
            return Ok(false);
        }
        let mut later = [(Atom(0), 0); REMOVAL_SLOTS];
        let mut shape = object.shape;
        for place in (slot..count).rev() {
            let node = self
                .shapes
                .get(shape as usize)
                .ok_or(Fault(&Failure::Internal("bad shape")))?;
            later[place] = (node.key, node.attrs);
            shape = node.parent;
        }
        let before = self.shapes.len() - self.free_shapes.len();
        for &(key, attrs) in &later[slot + 1..count] {
            shape = self.shape_transition(shape, key, attrs)?;
        }
        let made = self.shapes.len() - self.free_shapes.len() - before;
        self.removal_shapes += made as u32;
        values.copy_within(slot + 1.., slot);
        values[count - 1] = Value::UNDEFINED;
        self.slots[start..start + count].copy_from_slice(values);
        self.object_mut(handle)?.shape = shape;
        Ok(true)
    }

    /// Moves the properties of a dictionary together, in their order.
    fn close_gaps(&mut self, handle: ObjRef) -> HeapResult<()> {
        let object = *self.object(handle)?;
        let dict = self
            .dicts
            .get_mut((object.shape & !DICT_FLAG) as usize)
            .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
        let before = dict.bytes();
        let start = object.slots as usize;
        let run = self
            .slots
            .get_mut(start..start + dict.keys.len())
            .ok_or(Fault(&Failure::Internal("property slot out of range")))?;
        let mut live = 0;
        for slot in 0..dict.keys.len() {
            if dict.keys[slot] != GAP {
                dict.keys[live] = dict.keys[slot];
                dict.attrs[live] = dict.attrs[slot];
                run[live] = run[slot];
                live += 1;
            }
        }
        run[live..].fill(Value::UNDEFINED);
        dict.keys.truncate(live);
        dict.attrs.truncate(live);
        dict.gaps = 0;
        // What was much larger gives most of its memory back.
        if dict.keys.capacity() / 4 > live + 16 {
            dict.keys.shrink_to(live * 2);
            dict.attrs.shrink_to(live * 2);
        }
        let places = places_for(live * 2);
        if dict.places.len() / 4 >= places {
            let mut fewer = Vec::new();
            if fewer.try_reserve_exact(places).is_ok() {
                fewer.resize(places, NO_SLOT);
                dict.places = fewer;
            }
        }
        dict.index_all();
        self.accounted = self.accounted + dict.bytes() - before;
        Ok(())
    }

    /// Own-property slot index for `key`, if present.
    #[inline]
    pub fn own_slot(&self, object: &Object, key: Atom) -> Option<u32> {
        if object.shape & DICT_FLAG != 0 {
            let dict = self.dicts.get((object.shape & !DICT_FLAG) as usize)?;
            dict.slot(key)
        } else {
            self.shape_lookup(object.shape, key).map(|(slot, _)| slot)
        }
    }

    /// The first `N` property slots of an object with at least that many.
    #[inline]
    pub(crate) fn first_slots<const N: usize>(&self, object: &Object) -> Option<&[Value; N]> {
        let first = object.slots as usize;
        self.slots.get(first..first + N)?.try_into().ok()
    }

    #[inline]
    pub fn slot_value(&self, object: &Object, slot: u32) -> HeapResult<Value> {
        self.slots
            .get((object.slots + slot) as usize)
            .copied()
            .ok_or(Fault(&Failure::Internal("property slot out of range")))
    }

    /// The attributes of the property at `slot`, if the object has a dictionary and the property
    /// there is `key`.
    #[inline]
    pub(crate) fn dictionary_attrs(&self, object: &Object, slot: u32, key: Atom) -> Option<u8> {
        if object.shape & DICT_FLAG == 0 {
            return None;
        }
        let dict = self.dicts.get((object.shape & !DICT_FLAG) as usize)?;
        if *dict.keys.get(slot as usize)? != key {
            return None;
        }
        dict.attrs.get(slot as usize).copied()
    }

    #[inline(always)]
    pub fn set_slot_value(&mut self, handle: ObjRef, slot: u32, value: Value) -> HeapResult<()> {
        let object = self.object(handle)?;
        if object.slot_cap & !CAP_FLAG == 0 {
            return self.set_borrowed_slot(handle, slot, value);
        }
        let start = object.slots;
        let cell = self
            .slots
            .get_mut((start + slot) as usize)
            .ok_or(Fault(&Failure::Internal("property slot out of range")))?;
        *cell = value;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn set_borrowed_slot(&mut self, handle: ObjRef, slot: u32, value: Value) -> HeapResult<()> {
        self.own_slots(handle)?;
        if self.object(handle)?.slot_cap() == 0 {
            return Err(Fault(&Failure::Internal("property slot out of range")));
        }
        self.set_slot_value(handle, slot, value)
    }

    /// Gives a closure that borrows its slots a run of its own, before one of them changes.
    #[cold]
    #[inline(never)]
    fn own_slots(&mut self, handle: ObjRef) -> HeapResult<()> {
        let count = self.slot_count(self.object(handle)?);
        self.ensure_slot_capacity(handle, count)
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

    /// A shared shape only gains properties as its parent chain grows. Thus a
    /// cached *own data* slot remains at the same index in a descendant shape.
    /// Attribute changes switch the object to dictionary mode, and so do deletes, except of the
    /// last property, which give the object its former shape.
    /// Limit this check to three extensions: an unrelated polymorphic receiver
    /// must not turn a cache miss into an unbounded shape-ancestry walk.
    #[inline]
    pub(crate) fn extends_cached_shape(&self, mut shape: u32, ancestor: u32) -> bool {
        if !Self::cacheable_shape(shape) || !Self::cacheable_shape(ancestor) {
            return false;
        }
        let Some(parent_count) = self.shapes.get(ancestor as usize).map(|node| node.count) else {
            return false;
        };
        let Some(child_count) = self.shapes.get(shape as usize).map(|node| node.count) else {
            return false;
        };
        let Some(distance) = child_count.checked_sub(parent_count) else {
            return false;
        };
        if !(1..=3).contains(&distance) {
            return false;
        }
        for _ in 0..distance {
            let Some(node) = self.shapes.get(shape as usize) else {
                return false;
            };
            shape = node.parent;
        }
        shape == ancestor
    }

    /// The number of named properties of an object with a shape, or `None` for a dictionary.
    pub(crate) fn shape_len(&self, object: &Object) -> Option<u32> {
        if object.shape & DICT_FLAG != 0 {
            return None;
        }
        self.shapes
            .get(object.shape as usize)
            .map(|shape| u32::from(shape.count))
    }

    /// The number of slots an object uses: one for each named property, and for each gap that a
    /// deletion left in a dictionary.
    fn slot_count(&self, object: &Object) -> u32 {
        if object.shape & DICT_FLAG != 0 {
            self.dicts
                .get((object.shape & !DICT_FLAG) as usize)
                .map_or(0, |dict| dict.keys.len() as u32)
        } else {
            self.shapes
                .get(object.shape as usize)
                .map_or(0, |shape| u32::from(shape.count))
        }
    }

    /// Read-only, allocation-free property introspection for conservative
    /// built-in fast-path guards. It never creates a name or changes a shape.
    pub(crate) fn has_named_properties(&self, object: &Object) -> bool {
        if object.shape & DICT_FLAG != 0 {
            let dict = self.dicts.get((object.shape & !DICT_FLAG) as usize);
            return dict.is_some_and(|dict| dict.live() != 0);
        }
        object.shape != ROOT_SHAPE
    }

    pub(crate) fn has_indexed_named_property(&self, object: &Object) -> HeapResult<bool> {
        if !self.atoms.has_indices {
            return Ok(false);
        }
        // The length of an array is the name that is asked about the most.
        let numeric = |key: Atom| {
            key != names::LENGTH
                && self
                    .atoms
                    .name(key)
                    .is_some_and(|name| crate::string::parse_array_index(name).is_some())
        };
        if object.shape & DICT_FLAG != 0 {
            let dict = self
                .dicts
                .get((object.shape & !DICT_FLAG) as usize)
                .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
            return Ok(dict.entries().any(|(key, _)| numeric(key)));
        }
        let mut shape = object.shape;
        while shape != ROOT_SHAPE {
            let node = self
                .shapes
                .get(shape as usize)
                .ok_or(Fault(&Failure::Internal("bad shape")))?;
            if numeric(node.key) {
                return Ok(true);
            }
            shape = node.parent;
        }
        Ok(false)
    }

    fn ensure_slot_capacity(&mut self, handle: ObjRef, needed: u32) -> HeapResult<()> {
        let object = *self.object(handle)?;
        if needed <= object.slot_cap() {
            return Ok(());
        }
        self.allocated = true;
        // Native functions and ordinary script closures start with two own
        // properties (`length` and `name`). React-style short-lived callbacks
        // commonly never gain any others, so reserving four slots retains two
        // unused Values per closure. A later property still grows to four.
        let minimum = if matches!(object.kind, Kind::Native(..) | Kind::Closure { .. }) {
            2
        } else {
            4
        };
        let new_cap = needed.max(object.slot_cap().saturating_mul(2)).max(minimum);
        let new_cap = capacity_for(new_cap)?;
        let start = self.slots.len();
        let old_end = (object.slots as usize)
            .checked_add(object.slot_cap() as usize)
            .ok_or(Fault::OUT_OF_MEMORY)?;
        if old_end == start {
            // Like dense array elements, a property run at the tail can grow
            // without copying its live values into a second arena run. The
            // underlying Vec may move, but all references use slot offsets.
            let end = (object.slots as usize)
                .checked_add(new_cap as usize)
                .filter(|&end| end <= u32::MAX as usize)
                .ok_or(Fault::OUT_OF_MEMORY)?;
            let used = self.used_bytes();
            self.accounted += reserve(
                &mut self.slots,
                (new_cap - object.slot_cap()) as usize,
                used,
                self.limit,
            )?;
            self.slots.resize(end, Value::UNDEFINED);
            self.object_mut(handle)?.set_slot_cap(new_cap);
            return Ok(());
        }
        let end = start
            .checked_add(new_cap as usize)
            .filter(|&end| end <= u32::MAX as usize)
            .ok_or(Fault::OUT_OF_MEMORY)?;
        let used = self.used_bytes();
        self.accounted += reserve(&mut self.slots, new_cap as usize, used, self.limit)?;
        let live = self.slot_count(&object) as usize;
        let from = object.slots as usize;
        self.slots.extend_from_within(from..from + live);
        self.slots.resize(end, Value::UNDEFINED);
        let object = self.object_mut(handle)?;
        object.slots = start as u32;
        object.set_slot_cap(new_cap);
        Ok(())
    }

    /// Install the two prevalidated function descriptors directly into the
    /// append-only slot arena. The general property-growth path would first
    /// zero-fill both cells, then look up and overwrite each cell separately.
    /// Reserving the same two cells once preserves exact arena accounting.
    fn initialize_two_slot_function(
        &mut self,
        handle: ObjRef,
        shape: u32,
        length: Value,
        name: Value,
    ) -> HeapResult<()> {
        let start = self.slots.len();
        if start > u32::MAX as usize - 2 {
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.allocated = true;
        // Reserved arena cells are already fully budgeted. Closure creation
        // usually reuses this capacity many times before the next grow; only
        // enter native reservation/accounting when fewer than two cells remain.
        if self.slots.capacity() - self.slots.len() < 2 {
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.slots, 2, used, self.limit)?;
        }
        // Either existing charged capacity or a successful fallible growth
        // guarantees both stores can execute without another allocation.
        self.slots.push(length);
        self.slots.push(name);
        let object = self.object_mut(handle)?;
        object.slots = start as u32;
        object.set_slot_cap(2);
        object.shape = shape;
        Ok(())
    }

    /// Initializes a fresh built-in function using the shared two-property
    /// (`length`, `name`) shape created by the first native during bootstrap.
    /// A single exact two-slot reservation replaces repeated shape-transition
    /// lookups; later user properties still go through add_property_with.
    pub(crate) fn initialize_builtin_function(
        &mut self,
        handle: ObjRef,
        shape: u32,
        length: Value,
        name: Value,
    ) -> HeapResult<()> {
        let record = *self.object(handle)?;
        // Builder::native_shape comes only from the first length/name native
        // installation, and shared shapes are immutable. Avoid a redundant
        // shape-table lookup for every later native during realm bootstrap.
        debug_assert!(
            self.shapes
                .get(shape as usize)
                .is_some_and(|node| node.count == 2)
        );
        if !matches!(record.kind, Kind::Native(..))
            || record.shape != ROOT_SHAPE
            || record.slot_cap() != 0
        {
            return Err(Fault(&Failure::Internal("invalid native bootstrap layout")));
        }
        self.initialize_two_slot_function(handle, shape, length, name)
    }

    /// Installs the standard own `length` and `name` properties on a new
    /// script closure using an immutable layout learned from an earlier closure.
    /// A closure still owns its own values and later mutations copy-on-write
    /// through the normal shape/dictionary transitions.
    #[cfg(test)]
    pub(crate) fn initialize_closure_function(
        &mut self,
        handle: ObjRef,
        shape: u32,
        length: Value,
        name: Value,
    ) -> HeapResult<()> {
        let record = *self.object(handle)?;
        // The VM caches this shape only after initializing its first closure
        // with LENGTH then NAME, both ATTR_CONFIGURABLE. Shared shapes are
        // immutable, and the VM keeps this one. Rewalking both shape ancestors for
        // every subsequently allocated closure adds work without validating
        // anything that can change at runtime.
        debug_assert!(self.shapes.get(shape as usize).is_some_and(|node| {
            node.count == 2
                && node.key == names::NAME
                && node.attrs == ATTR_CONFIGURABLE
                && self.shapes.get(node.parent as usize).is_some_and(|parent| {
                    parent.count == 1
                        && parent.key == names::LENGTH
                        && parent.attrs == ATTR_CONFIGURABLE
                })
        }));
        if !matches!(record.kind, Kind::Closure { .. })
            || record.shape != ROOT_SHAPE
            || record.slot_cap() != 0
        {
            return Err(Fault(&Failure::Internal("invalid closure function layout")));
        }
        self.initialize_two_slot_function(handle, shape, length, name)
    }

    /// Creates a closure whose `length` and `name` are the standard ones of its code, given the
    /// shape an earlier closure learned. All such closures borrow one run of slots.
    pub(crate) fn alloc_closure_with_shape(
        &mut self,
        proto: Value,
        code: u32,
        env: u32,
        shape: u32,
        length: Value,
        name: Value,
    ) -> HeapResult<ObjRef> {
        debug_assert!(self.shapes.get(shape as usize).is_some_and(|node| {
            node.count == 2
                && node.key == names::NAME
                && node.attrs == ATTR_CONFIGURABLE
                && self.shapes.get(node.parent as usize).is_some_and(|parent| {
                    parent.count == 1
                        && parent.key == names::LENGTH
                        && parent.attrs == ATTR_CONFIGURABLE
                })
        }));
        let run = match self.closure_runs.get(code as usize) {
            Some(&run) if run != NO_OBJECT => run,
            _ => self.new_closure_run(code, length, name)?,
        };
        let closure = self.alloc_object(proto, Kind::Closure { code, env })?;
        let object = self.object_mut(closure)?;
        object.slots = run;
        object.shape = shape;
        Ok(closure)
    }

    #[cold]
    #[inline(never)]
    fn new_closure_run(&mut self, code: u32, length: Value, name: Value) -> HeapResult<u32> {
        let index = code as usize;
        if index >= self.closure_runs.len() {
            let missing = index + 1 - self.closure_runs.len();
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.closure_runs, missing, used, self.limit)?;
            self.closure_runs.resize(index + 1, NO_OBJECT);
        }
        let run = self.alloc_run(2, true)?;
        for (cell, value) in self.slots.iter_mut().skip(run as usize).zip([length, name]) {
            *cell = value;
        }
        self.closure_runs[index] = run;
        Ok(run)
    }

    /// Adds a new own property. The caller has established that `key` is not present.
    /// Returns the previous shape and the slot, for inline-cache updates.
    pub fn add_property(
        &mut self,
        handle: ObjRef,
        key: Atom,
        value: Value,
    ) -> HeapResult<(u32, u32)> {
        self.add_property_with(handle, key, value, ATTR_DEFAULT)
    }

    /// Adds a new own property with the given attribute bits. Immutable descriptor
    /// layouts are shared in shapes; a later descriptor mutation uses a dictionary.
    pub fn add_property_with(
        &mut self,
        handle: ObjRef,
        key: Atom,
        value: Value,
        attrs: u8,
    ) -> HeapResult<(u32, u32)> {
        self.allocated = true;
        let object = *self.object(handle)?;
        self.note_restriction(&object, key, attrs);
        let mut count = self.slot_count(&object);
        if object.shape & DICT_FLAG == 0 && count >= DICTIONARY_THRESHOLD {
            self.convert_to_dictionary(handle)?;
        }
        let object = *self.object(handle)?;
        if object.shape & DICT_FLAG != 0 {
            let dict = self.dicts.get((object.shape & !DICT_FLAG) as usize);
            // Closing the gaps makes as much room as growing by the fourth part.
            if dict.is_some_and(|dict| {
                dict.keys.len() == dict.keys.capacity()
                    && dict.gaps as usize > dict.keys.len() / 4 + 4
            }) {
                self.close_gaps(handle)?;
                count = self.slot_count(&object);
            }
        }
        self.ensure_slot_capacity(handle, count + 1)?;
        if object.shape & DICT_FLAG != 0 {
            let index = (object.shape & !DICT_FLAG) as usize;
            let dict = self
                .dicts
                .get(index)
                .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
            let before = dict.bytes();
            let keys_cap = if dict.keys.len() < dict.keys.capacity() {
                dict.keys.capacity()
            } else {
                dict.keys.capacity().saturating_mul(2).max(4)
            };
            let places = places_for(dict.live() + 1).max(dict.places.len());
            let more_places = places != dict.places.len();
            // The larger index replaces the old one, but both exist for a moment.
            let after = keys_cap * (core::mem::size_of::<Atom>() + core::mem::size_of::<u8>())
                + places * core::mem::size_of::<u32>();
            self.charge(after - before)?;
            let dict = self
                .dicts
                .get_mut(index)
                .ok_or(Fault(&Failure::Internal("bad dictionary")))?;
            let len = dict.keys.len();
            dict.keys
                .try_reserve_exact(keys_cap - len)
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
            dict.attrs
                .try_reserve_exact(keys_cap - len)
                .map_err(|_| Fault::OUT_OF_MEMORY)?;
            let mut larger = Vec::new();
            if more_places {
                larger
                    .try_reserve_exact(places)
                    .map_err(|_| Fault::OUT_OF_MEMORY)?;
                larger.resize(places, NO_SLOT);
            }
            dict.keys.push(key);
            dict.attrs.push(attrs);
            if more_places {
                dict.places = larger;
                dict.index_all();
            } else {
                dict.enter(count);
            }
            let now = dict.bytes();
            debug_assert!(now <= after, "dictionary outgrew its charge");
            self.accounted = self.accounted + now - before;
        } else {
            let next = self.shape_transition(object.shape, key, attrs)?;
            self.object_mut(handle)?.shape = next;
        }
        self.set_slot_value(handle, count, value)?;
        Ok((object.shape, count))
    }

    /// Adds a built-in method as [`Value::lazy_native`]. The object gets a shape that no other
    /// object can have, so a place that an inline cache knows for the shape has been read before
    /// and holds the function.
    pub(crate) fn add_lazy_method(
        &mut self,
        handle: ObjRef,
        key: Atom,
        method: Value,
        attrs: u8,
    ) -> HeapResult<()> {
        let object = *self.object(handle)?;
        let count = self.slot_count(&object);
        if object.shape & DICT_FLAG != 0 || count >= DICTIONARY_THRESHOLD {
            return self
                .add_property_with(handle, key, method, attrs)
                .map(|_| ());
        }
        self.note_restriction(&object, key, attrs);
        self.ensure_slot_capacity(handle, count + 1)?;
        if self.free_shapes.is_empty() {
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.shapes, 1, used, self.limit)?;
        }
        self.object_mut(handle)?.shape = self.push_shape(object.shape, key, attrs, false)?;
        self.set_slot_value(handle, count, method)
    }

    /// Applies a cached add-property transition. The result is `false`, with nothing changed, if
    /// the object has no room for the property and gets none.
    #[inline]
    pub fn try_cached_add(
        &mut self,
        handle: ObjRef,
        new_shape: u32,
        slot: u32,
        value: Value,
    ) -> bool {
        let Some(object) = self.objects.get(handle.0 as usize) else {
            return false;
        };
        if slot >= object.slot_cap() && self.ensure_slot_capacity(handle, slot + 1).is_err() {
            return false;
        }
        let Some(object) = self.objects.get_mut(handle.0 as usize) else {
            return false;
        };
        let Some(cell) = self.slots.get_mut((object.slots + slot) as usize) else {
            return false;
        };
        *cell = value;
        object.shape = new_shape;
        true
    }

    /// Makes room for `count` properties in all.
    pub(crate) fn reserve_properties(&mut self, handle: ObjRef, count: u32) -> HeapResult<()> {
        self.ensure_slot_capacity(handle, count)
    }

    pub(crate) fn convert_to_dictionary(&mut self, handle: ObjRef) -> HeapResult<()> {
        let object = *self.object(handle)?;
        let count = self.slot_count(&object) as usize;
        // The dictionary payload and any growth of the dictionary list are one allocation.
        // Check before building the key table, so a failing conversion allocates nothing.
        let bytes = count
            .checked_mul(core::mem::size_of::<Atom>() + core::mem::size_of::<u8>())
            .and_then(|keys| keys.checked_add(places_for(count) * core::mem::size_of::<u32>()))
            .ok_or(Fault::OUT_OF_MEMORY)?;
        let used_with_payload = self.charged_total(bytes)?;
        let mut keys = Vec::new();
        keys.try_reserve_exact(count)
            .map_err(|_| Fault::OUT_OF_MEMORY)?;
        keys.resize(count, Atom(0));
        let mut attrs = Vec::new();
        attrs
            .try_reserve_exact(count)
            .map_err(|_| Fault::OUT_OF_MEMORY)?;
        attrs.resize(count, ATTR_DEFAULT);
        let mut shape = object.shape;
        while shape != ROOT_SHAPE {
            let node = self
                .shapes
                .get(shape as usize)
                .ok_or(Fault(&Failure::Internal("bad shape")))?;
            if let Some(key) = keys.get_mut(node.count as usize - 1) {
                *key = node.key;
                attrs[node.count as usize - 1] = node.attrs;
            }
            shape = node.parent;
        }
        let mut places = Vec::new();
        places
            .try_reserve_exact(places_for(count))
            .map_err(|_| Fault::OUT_OF_MEMORY)?;
        places.resize(places_for(count), NO_SLOT);
        let mut dict = Dict {
            keys,
            attrs,
            places,
            gaps: 0,
        };
        dict.index_all();
        debug_assert!(dict.bytes() <= bytes, "dictionary outgrew its charge");
        let bytes = dict.bytes();
        self.accounted += reserve(&mut self.dicts, 1, used_with_payload, self.limit)?;
        self.accounted += bytes;
        let dict_index = u32::try_from(self.dicts.len()).map_err(|_| Fault::OUT_OF_MEMORY)?;
        self.dicts.push(dict);
        self.object_mut(handle)?.shape = DICT_FLAG | dict_index;
        Ok(())
    }

    // ------------------------------------------------------------------ elements

    #[must_use]
    pub fn element_len(object: &Object) -> u32 {
        object.elem_len
    }

    #[inline]
    pub fn element(&self, object: &Object, index: u32) -> HeapResult<Option<Value>> {
        if index >= object.elem_len {
            return Ok(None);
        }
        let value = self
            .elems
            .get((object.elems + index) as usize)
            .copied()
            .ok_or(Fault(&Failure::Internal("element out of range")))?;
        if value.is_hole() {
            return Ok(None);
        }
        // Only mapped Arguments objects redirect a present dense element to
        // an environment binding. Arrays and ordinary objects can return the
        // slot directly without a second object-kind dispatch.
        if !matches!(object.kind, Kind::Arguments { .. }) {
            return Ok(Some(value));
        }
        match self.mapped_argument(object, index)? {
            Some((env, slot)) => Ok(Some(self.env_get(env, slot)?)),
            None => Ok(Some(value)),
        }
    }

    /// The own element of an ordinary object or Array, or [`Value::HOLE`] if there is none.
    #[inline]
    pub(crate) fn dense_element(&self, object: &Object, index: u32) -> Value {
        if index >= object.elem_len {
            return Value::HOLE;
        }
        let at = object.elems as usize + index as usize;
        self.elems.get(at).copied().unwrap_or(Value::HOLE)
    }

    /// Read an internal dense slot without hiding the HOLE sentinel. This is
    /// for private WeakMap/WeakSet/FinalizationRegistry storage only: ordinary
    /// JavaScript indexed reads must keep using `element`, which maps holes to
    /// missing properties and handles mapped arguments.
    pub(crate) fn internal_element(&self, object: &Object, index: u32) -> HeapResult<Value> {
        if index >= object.elem_len {
            return Err(Fault(&Failure::Internal(
                "internal element index out of bounds",
            )));
        }
        let offset = (object.elems as usize)
            .checked_add(index as usize)
            .ok_or(Fault(&Failure::Internal(
                "internal element offset overflow",
            )))?;
        self.elems
            .get(offset)
            .copied()
            .ok_or(Fault(&Failure::Internal("internal element out of range")))
    }

    /// The environment and slot of the parameter that an arguments object's index is mapped to.
    #[inline(never)]
    pub(crate) fn mapped_argument(
        &self,
        object: &Object,
        index: u32,
    ) -> HeapResult<Option<(ObjRef, u16)>> {
        let Kind::Arguments { env, map } = object.kind else {
            return Ok(None);
        };
        if env == NO_OBJECT || map == NO_OBJECT {
            return Ok(None);
        }
        let table = self.object(ObjRef(map))?;
        let Some(slot) = self.element(table, index)? else {
            return Ok(None);
        };
        let slot = slot
            .as_number()
            .ok_or(Fault(&Failure::Internal("argument slot")))?;
        Ok(Some((ObjRef(env), slot as u16)))
    }

    /// Maps the index of an arguments object to the parameter in `slot` of the environment `env`.
    /// Only an index that has an element is mapped.
    pub fn map_argument(
        &mut self,
        handle: ObjRef,
        env: u32,
        index: u32,
        slot: u16,
    ) -> HeapResult<()> {
        let object = *self.object(handle)?;
        let Kind::Arguments { map, .. } = object.kind else {
            return Ok(());
        };
        if self.element(&object, index)?.is_none() {
            return Ok(());
        }
        let table = if map == NO_OBJECT {
            let table = self.alloc_object(Value::NULL, Kind::Ordinary)?;
            self.object_mut(handle)?.kind = Kind::Arguments { env, map: table.0 };
            table
        } else {
            ObjRef(map)
        };
        self.set_element(table, index, Value::number(f64::from(slot)))?;
        Ok(())
    }

    /// Breaks the mapping of an arguments object's index, which then keeps its own value.
    pub fn unmap_argument(&mut self, handle: ObjRef, index: u32) -> HeapResult<()> {
        let object = *self.object(handle)?;
        if self.mapped_argument(&object, index)?.is_none() {
            return Ok(());
        }
        if let Kind::Arguments { map, .. } = object.kind {
            self.set_element(ObjRef(map), index, Value::HOLE)?;
        }
        Ok(())
    }

    /// Writes an element, growing densely, and writes the parameter an arguments object maps the
    /// index to. Returns `false` when the index is too sparse for the dense representation.
    #[inline]
    pub fn set_element(&mut self, handle: ObjRef, index: u32, value: Value) -> HeapResult<bool> {
        if !self.store_element(handle, index, value)? {
            return Ok(false);
        }
        let mapping = match self.object(handle)? {
            object if matches!(object.kind, Kind::Arguments { .. }) => {
                self.mapped_argument(object, index)?
            }
            _ => None,
        };
        if let Some((env, slot)) = mapping {
            self.env_set(env, slot, value)?;
        }
        Ok(true)
    }

    /// Reserves one dense element run for an array whose size is already known. Array literals
    /// and array constructors can avoid intermediate doubled runs and their compaction cost.
    /// The unused capacity contains holes and is not visible until element_len grows.
    pub fn reserve_element_capacity(&mut self, handle: ObjRef, capacity: u32) -> HeapResult<()> {
        let object = *self.object(handle)?;
        if capacity <= object.elem_cap() {
            return Ok(());
        }
        let capacity = capacity_for(capacity)?;
        self.allocated = true;
        let (used, limit) = (self.used_bytes(), self.limit);
        let (start, added) = if object.kind.has_words() {
            grow_run(&mut self.words, &object, capacity, 0, used, limit)?
        } else {
            grow_run(&mut self.elems, &object, capacity, Value::HOLE, used, limit)?
        };
        self.accounted += added;
        let record = self.object_mut(handle)?;
        record.elems = start;
        record.set_elem_cap(capacity);
        Ok(())
    }

    /// Appends to the array `target` the elements of `source` from `start` up to its first hole,
    /// and returns how many these are. `target` has no indices among its named properties.
    pub(crate) fn append_values(
        &mut self,
        target: ObjRef,
        source: ObjRef,
        start: u32,
    ) -> HeapResult<u32> {
        let from = *self.object(source)?;
        let values = self.elements_from(&from, start)?;
        let count = values
            .iter()
            .position(|value| value.is_hole())
            .unwrap_or(values.len()) as u32;
        // Most literals with a spread have a few values more.
        let more = Self::element_len(self.object(target)?).saturating_add(count);
        let _ = self.reserve_element_capacity(target, more.saturating_add(more / 8 + 2));
        self.append_elements(target, source, start, count)?;
        Ok(count)
    }

    /// Appends `count` elements of `source` from `start`, which has them, to the array `target`,
    /// which has no indices among its named properties.
    pub(crate) fn append_elements(
        &mut self,
        target: ObjRef,
        source: ObjRef,
        start: u32,
        count: u32,
    ) -> HeapResult<()> {
        let from = *self.object(source)?;
        let len = Self::element_len(self.object(target)?);
        let new_len = len.checked_add(count).ok_or(Fault::OUT_OF_MEMORY)?;
        self.reserve_element_capacity(target, new_len)?;
        // The run of the source has not moved, nor has its record.
        let first = (from.elems + start) as usize;
        let to = (self.object(target)?.elems + len) as usize;
        self.elems.copy_within(first..first + count as usize, to);
        self.object_mut(target)?.elem_len = new_len;
        Ok(())
    }

    /// The elements of an object, holes included.
    pub(crate) fn elements_mut(&mut self, handle: ObjRef) -> HeapResult<&mut [Value]> {
        let object = *self.object(handle)?;
        let first = object.elems as usize;
        self.elems
            .get_mut(first..first + object.elem_len as usize)
            .ok_or(Fault(&Failure::Internal("element out of range")))
    }

    /// The capacity for a run of elements that is full: twice as much. A long run that grows in
    /// place takes smaller steps, as each cell of a run is written when it gets it.
    fn wider_run(&self, object: &Object) -> u32 {
        const LONG: u32 = 16 * 1024;
        let capacity = object.elem_cap();
        let end = object.elems as usize + capacity as usize;
        if capacity >= LONG && end == self.elems.len() {
            capacity.saturating_add(capacity / 4)
        } else {
            capacity.saturating_mul(2)
        }
    }

    /// Low-level dense element storage. Unlike set_element, this does not
    /// synchronize mapped Arguments bindings; callers must prove that their
    /// receiver is an ordinary Array with no such mapping.
    pub(crate) fn store_element(
        &mut self,
        handle: ObjRef,
        index: u32,
        value: Value,
    ) -> HeapResult<bool> {
        let object = *self.object(handle)?;
        if index < object.elem_len {
            let cell = self
                .elems
                .get_mut((object.elems + index) as usize)
                .ok_or(Fault(&Failure::Internal("element out of range")))?;
            *cell = value;
            return Ok(true);
        }
        if index > object.elem_len.saturating_mul(2).saturating_add(1024) {
            return Ok(false);
        }
        // Doubling the holes is only affordable while the store is small. Past this bound a
        // jump of more than a run of holes stays in named properties.
        if index >= DENSE_HOLE_LIMIT && index - object.elem_len > 1024 {
            return Ok(false);
        }
        let new_len = index.checked_add(1).ok_or(Fault::OUT_OF_MEMORY)?;
        self.widen_elements(handle, &object, new_len)?;
        let record = *self.object(handle)?;
        for slot in record.elem_len..index {
            if let Some(cell) = self.elems.get_mut((record.elems + slot) as usize) {
                *cell = Value::HOLE;
            }
        }
        let cell = self
            .elems
            .get_mut((record.elems + index) as usize)
            .ok_or(Fault(&Failure::Internal("element out of range")))?;
        *cell = value;
        self.object_mut(handle)?.elem_len = new_len;
        Ok(true)
    }

    /// Removes the first element of an array without a look at the others, if it is a long one.
    /// The result is `false`, with nothing changed, if it is not, or if its record cannot say what
    /// room is left.
    pub(crate) fn take_first(&mut self, handle: ObjRef) -> HeapResult<bool> {
        let object = *self.object(handle)?;
        if object.elem_len < Queue::LEAST_LENGTH {
            return Ok(false);
        }
        let known = self
            .queues
            .iter()
            .position(|queue| queue.is_of(handle, &object));
        let mut queue = known.map_or(
            Queue {
                array: handle.0,
                start: object.elems,
                capacity: object.elem_cap(),
                taken: 0,
                moved: 0,
            },
            |at| self.queues[at],
        );
        // A new queue takes the place of the one that was new the longest time ago.
        let at = known.unwrap_or(0);
        if known.is_none() {
            self.queues.rotate_right(1);
        }
        // The largest capacity of at most the cells that are left which a record can hold.
        let left = queue.capacity - queue.taken - 1;
        let shift = 22_u32.saturating_sub(left.leading_zeros());
        let capacity = left >> shift << shift;
        if capacity < object.elem_len - 1 {
            queue.moved += 1;
            self.queues[at] = queue;
            if queue.moved == Queue::MOST_MOVES {
                // The next ones find room. Without memory for that they move as before.
                let _ = self.reserve_element_capacity(handle, queue.capacity + queue.capacity / 4);
            }
            return Ok(false);
        }
        queue.taken += 1;
        self.queues[at] = queue;
        let record = self.object_mut(handle)?;
        record.elems += 1;
        record.elem_len -= 1;
        record.set_elem_cap(capacity);
        Ok(true)
    }

    /// Moves the elements of a queue back to where its run starts, if they need no more room than
    /// that has and enough of it is unused to pay for the move.
    fn rewind_queue(&mut self, handle: ObjRef, object: &Object, len: u32) -> HeapResult<bool> {
        let known = self
            .queues
            .iter()
            .position(|queue| queue.is_of(handle, object));
        let Some(at) = known else {
            return Ok(false);
        };
        let Queue {
            start,
            capacity,
            taken,
            ..
        } = self.queues[at];
        if len > capacity || taken < object.elem_len / 4 {
            return Ok(false);
        }
        let first = object.elems as usize;
        self.elems
            .copy_within(first..first + object.elem_len as usize, start as usize);
        self.queues[at] = Queue::NONE;
        let record = self.object_mut(handle)?;
        record.elems = start;
        record.set_elem_cap(capacity);
        Ok(true)
    }

    /// Makes room for `len` elements in `handle`, which is `object`, and for more to come.
    #[inline]
    fn widen_elements(&mut self, handle: ObjRef, object: &Object, len: u32) -> HeapResult<()> {
        if len <= object.elem_cap() {
            return Ok(());
        }
        self.widen_run(handle, object, len)
    }

    fn widen_run(&mut self, handle: ObjRef, object: &Object, len: u32) -> HeapResult<()> {
        if self.rewind_queue(handle, object, len)? {
            return Ok(());
        }
        let capacity = len.max(self.wider_run(object)).max(4);
        // Near the limit there may only be room for less than twice as much.
        self.reserve_element_capacity(handle, capacity)
            .or_else(|_| self.reserve_element_capacity(handle, len.saturating_add(len / 8)))
            .or_else(|_| self.reserve_element_capacity(handle, len))
    }

    /// Replaces the element `index` of a private array. The result is `false` if there is none.
    #[inline]
    pub(crate) fn replace_element(&mut self, handle: ObjRef, index: u32, value: Value) -> bool {
        let Some(object) = self.objects.get(handle.0 as usize) else {
            return false;
        };
        if index >= object.elem_len {
            return false;
        }
        match self.elems.get_mut((object.elems + index) as usize) {
            Some(cell) => {
                *cell = value;
                true
            }
            None => false,
        }
    }

    /// Adds `values` to the end of a private array.
    #[inline]
    pub(crate) fn append_cells(&mut self, handle: ObjRef, values: &[Value]) -> HeapResult<()> {
        let object = *self.object(handle)?;
        let len = u32::try_from(values.len())
            .ok()
            .and_then(|count| object.elem_len.checked_add(count))
            .ok_or(Fault::OUT_OF_MEMORY)?;
        self.widen_elements(handle, &object, len)?;
        let record = self.object_mut(handle)?;
        let start = (record.elems + record.elem_len) as usize;
        record.elem_len = len;
        self.elems
            .get_mut(start..start + values.len())
            .ok_or(Fault(&Failure::Internal("element out of range")))?
            .copy_from_slice(values);
        Ok(())
    }

    /// Stores `value` in the elements from `start`, which is no later than the end, up to `end`.
    pub(crate) fn fill_elements(
        &mut self,
        handle: ObjRef,
        start: u32,
        end: u32,
        value: Value,
    ) -> HeapResult<()> {
        self.reserve_element_capacity(handle, end)?;
        let object = self.object_mut(handle)?;
        object.elem_len = object.elem_len.max(end);
        let first = object.elems as usize;
        self.elems
            .get_mut(first + start as usize..first + end as usize)
            .ok_or(Fault(&Failure::Internal("element out of range")))?
            .fill(value);
        Ok(())
    }

    /// Adds holes to the elements of an array with room for them until it has `len`.
    pub(crate) fn append_holes(&mut self, handle: ObjRef, len: u32) -> HeapResult<()> {
        let object = *self.object(handle)?;
        if len <= object.elem_len {
            return Ok(());
        }
        self.elems
            .get_mut((object.elems + object.elem_len) as usize..(object.elems + len) as usize)
            .ok_or(Fault(&Failure::Internal("element out of range")))?
            .fill(Value::HOLE);
        self.object_mut(handle)?.elem_len = len;
        Ok(())
    }

    /// How many properties are in the dictionary of an object, 0 if it has none.
    pub(crate) fn dictionary_len(&self, object: &Object) -> usize {
        if object.shape & DICT_FLAG == 0 {
            return 0;
        }
        let dict = self.dicts.get((object.shape & !DICT_FLAG) as usize);
        dict.map_or(0, Dict::live)
    }

    /// Makes `count` times `value` the elements of a private array.
    pub(crate) fn fill_cells(
        &mut self,
        handle: ObjRef,
        value: Value,
        count: u32,
    ) -> HeapResult<()> {
        self.reserve_element_capacity(handle, count)?;
        let record = self.object_mut(handle)?;
        let start = record.elems as usize;
        record.elem_len = count;
        self.elems
            .get_mut(start..start + count as usize)
            .ok_or(Fault(&Failure::Internal("element out of range")))?
            .fill(value);
        Ok(())
    }

    /// Allocates a record of `len` zero bytes.
    pub(crate) fn alloc_bytes(&mut self, len: u32) -> HeapResult<ObjRef> {
        let bytes = self.alloc_object(Value::NULL, Kind::Bytes(0))?;
        self.resize_bytes(bytes, len)?;
        Ok(bytes)
    }

    pub(crate) fn bytes_len(&self, bytes: ObjRef) -> HeapResult<u32> {
        match self.object(bytes)?.kind {
            Kind::Bytes(len) | Kind::Block { len, .. } => Ok(len),
            _ => Err(Fault(&Failure::Internal("not a byte store"))),
        }
    }

    /// Changes the number of bytes. New ones are zero.
    pub(crate) fn resize_bytes(&mut self, bytes: ObjRef, len: u32) -> HeapResult<()> {
        let old_len = self.bytes_len(bytes)?;
        let object = *self.object(bytes)?;
        let count = len.div_ceil(8);
        if len < old_len {
            // The rest of the last word has to read as zero if the bytes grow back.
            let rest = (count * 8 - len) as usize;
            self.write_bytes(bytes, len as usize, rest, [0; 8])?;
        }
        if let Kind::Block { block, .. } = object.kind {
            self.allocated = true;
            self.charge(self.blocks.growth(block, count as usize))?;
            let before = self.blocks.bytes();
            let resized = self.blocks.resize(block, count as usize);
            self.accounted += self.blocks.bytes() - before;
            self.object_mut(bytes)?.kind = Kind::Block { len, block };
            return resized.ok_or(Fault::OUT_OF_MEMORY);
        }
        if len >= old_len.max(BLOCK_BYTES) {
            self.allocated = true;
            self.charge(self.blocks.cost(count as usize))?;
            let before = self.blocks.bytes();
            let block = self.blocks.add(bytes.0, count as usize);
            self.accounted += self.blocks.bytes() - before;
            let block = block.ok_or(Fault::OUT_OF_MEMORY)?;
            let run = object.elems as usize..(object.elems + object.elem_len) as usize;
            if let Some(old) = self.words.get(run).filter(|old| !old.is_empty()) {
                self.blocks.words_mut(block)[..old.len()].copy_from_slice(old);
            }
            let object = self.object_mut(bytes)?;
            object.elem_len = 0;
            object.set_elem_cap(0);
            object.kind = Kind::Block { len, block };
            return Ok(());
        }
        if len >= old_len {
            self.reserve_bytes(bytes, len)?;
            let start = self.object(bytes)?.elems as usize;
            // What the run had room for before may hold old bytes. The rest of it is new, and zero.
            let old_end = object.elem_cap().min(count).max(object.elem_len);
            if let Some(added) = self
                .words
                .get_mut(start + object.elem_len as usize..start + old_end as usize)
            {
                added.fill(0);
            }
        }
        let object = self.object_mut(bytes)?;
        object.elem_len = count;
        object.kind = Kind::Bytes(len);
        Ok(())
    }

    /// Allocates a BigInt with these limbs, the last of which is not zero.
    pub(crate) fn alloc_bigint(&mut self, negative: bool, limbs: &[u64]) -> HeapResult<ObjRef> {
        let number = self.alloc_object(Value::NULL, Kind::BigInt { negative })?;
        let count = u32::try_from(limbs.len()).map_err(|_| Fault::OUT_OF_MEMORY)?;
        let capacity = capacity_for(count)?;
        let start = self.words.len();
        if capacity as usize > self.words.capacity() - start {
            let used = self.used_bytes();
            self.accounted += reserve(&mut self.words, capacity as usize, used, self.limit)?;
        }
        let end = start + capacity as usize;
        if end > u32::MAX as usize {
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.words.extend_from_slice(limbs);
        self.words.resize(end, 0);
        let object = self.object_mut(number)?;
        object.elems = start as u32;
        object.elem_len = count;
        object.set_elem_cap(capacity);
        Ok(number)
    }

    /// The value of a BigInt whose magnitude is below 2^126, so that a sum of two of them fits.
    pub(crate) fn bigint_i128(&self, number: ObjRef) -> HeapResult<Option<i128>> {
        let object = self.object(number)?;
        let Kind::BigInt { negative } = object.kind else {
            return Err(Fault(&Failure::Internal("bigint kind")));
        };
        let start = object.elems as usize;
        let magnitude = match self.words.get(start..start + object.elem_len as usize) {
            Some(&[]) => 0,
            Some(&[low]) => i128::from(low),
            Some(&[low, high]) if high < 1 << 62 => i128::from(high) << 64 | i128::from(low),
            Some(_) => return Ok(None),
            None => return Err(Fault(&Failure::Internal("limb out of range"))),
        };
        Ok(Some(if negative { -magnitude } else { magnitude }))
    }

    /// The limbs of a BigInt and whether it is negative.
    pub(crate) fn bigint_limbs(&self, number: ObjRef) -> HeapResult<(bool, &[u64])> {
        let object = self.object(number)?;
        let Kind::BigInt { negative } = object.kind else {
            return Err(Fault(&Failure::Internal("bigint kind")));
        };
        let start = object.elems as usize;
        let words = self
            .words
            .get(start..start + object.elem_len as usize)
            .ok_or(Fault(&Failure::Internal("limb out of range")))?;
        Ok((negative, words))
    }

    /// Reserves room for `len` bytes. The first size is exact, as most buffers never change
    /// theirs, and later ones leave room to grow.
    pub(crate) fn reserve_bytes(&mut self, bytes: ObjRef, len: u32) -> HeapResult<()> {
        let count = len.div_ceil(8);
        let capacity = self.object(bytes)?.elem_cap();
        if count <= capacity {
            return Ok(());
        }
        self.reserve_element_capacity(bytes, count.max(capacity.saturating_add(capacity / 2)))
    }

    /// Reads up to eight bytes from `start`, into the low bytes of the result. Bytes past the end
    /// read as zero.
    #[inline]
    pub(crate) fn read_bytes(
        &self,
        bytes: ObjRef,
        start: usize,
        count: usize,
    ) -> HeapResult<[u8; 8]> {
        let words = self.used_words(bytes)?;
        let (at, skipped) = (start / 8, start % 8);
        let mut bits = words.get(at).map_or(0, |word| word >> (8 * skipped));
        if skipped + count > 8 {
            let next = words.get(at + 1).copied().unwrap_or(0);
            bits |= next << (8 * (8 - skipped));
        }
        Ok((bits & byte_mask(count)).to_le_bytes())
    }

    /// Where the element `index` of a typed array is: its type, the word with it and its first bit
    /// there. An element is aligned to its size, so it is in one word. `None` stands for any case
    /// that is not plain: an index or a view that is out of bounds, a view that tracks the length,
    /// a shared or detached buffer, and for a write also an immutable one.
    #[inline]
    pub(crate) fn typed_word(
        &self,
        record: &Object,
        index: u32,
        write: bool,
    ) -> Option<(Element, Place, usize)> {
        let Kind::TypedArray { element, buffer } = record.kind else {
            return None;
        };
        // `new_typed_array` makes the offset and the length the first two properties.
        let first = record.slots as usize;
        let [offset, length] = self.slots.get(first..first + 2)? else {
            return None;
        };
        let (offset, length) = (offset.as_number()? as usize, length.as_number()? as usize);
        let index = index as usize;
        let Kind::ArrayBuffer {
            shared: false,
            detached: false,
            immutable,
            block,
            ..
        } = self.objects.get(buffer as usize)?.kind
        else {
            return None;
        };
        // A detached buffer has no block, and `NO_OBJECT` is not in the arena.
        let record = self.objects.get(block as usize)?;
        let (bytes, block, start) = match record.kind {
            Kind::Block { len, block } => (len, block, 0),
            Kind::Bytes(len) => (len, NO_OBJECT, record.elems as usize),
            _ => return None,
        };
        let element = Element::from_index(element);
        let size = element.size();
        if index >= length || offset + length * size > bytes as usize || write && immutable {
            return None;
        }
        let at = offset + index * size;
        let place = Place {
            block,
            at: start + at / 8,
        };
        Some((element, place, 8 * (at % 8)))
    }

    #[inline]
    pub(crate) fn word(&self, place: Place) -> Option<u64> {
        if place.block == NO_OBJECT {
            return self.words.get(place.at).copied();
        }
        // The place is one of the buffer, and what a block does not have in use is zero.
        let word = self.blocks.words(place.block).get(place.at);
        Some(word.copied().unwrap_or(0))
    }

    /// Writes the low `count` bytes of `bits`, which has no others, from the bit `shift` of a word.
    #[inline]
    pub(crate) fn set_word(&mut self, place: Place, shift: usize, count: usize, bits: u64) -> bool {
        let word = if place.block == NO_OBJECT {
            self.words.get_mut(place.at)
        } else {
            self.blocks.word_mut(place.block, place.at)
        };
        let Some(word) = word else {
            return false;
        };
        *word = *word & !(byte_mask(count) << shift) | bits << shift;
        true
    }

    /// Writes the low `count` bytes of `raw`, up to eight, from `start`. The caller has checked
    /// the range: bytes past the last word are dropped.
    #[inline]
    pub(crate) fn write_bytes(
        &mut self,
        bytes: ObjRef,
        start: usize,
        count: usize,
        raw: [u8; 8],
    ) -> HeapResult<()> {
        let (at, skipped) = (start / 8, start % 8);
        let mask = byte_mask(count);
        let bits = u64::from_le_bytes(raw) & mask;
        let object = *self.object(bytes)?;
        if let Kind::Block { block, .. } = object.kind {
            if let Some(word) = self.blocks.word_mut(block, at) {
                *word = *word & !(mask << (8 * skipped)) | bits << (8 * skipped);
            }
            if skipped + count > 8 {
                let shift = 8 * (8 - skipped);
                if let Some(word) = self.blocks.word_mut(block, at + 1) {
                    *word = *word & !(mask >> shift) | bits >> shift;
                }
            }
            return Ok(());
        }
        if !matches!(object.kind, Kind::Bytes(_)) {
            return Err(Fault(&Failure::Internal("not a byte store")));
        }
        let start = object.elems as usize;
        let run = self.words.get_mut(start..start + object.elem_len as usize);
        let words = run.unwrap_or_default();
        if let Some(word) = words.get_mut(at) {
            *word = *word & !(mask << (8 * skipped)) | bits << (8 * skipped);
        }
        if skipped + count > 8 {
            let shift = 8 * (8 - skipped);
            if let Some(word) = words.get_mut(at + 1) {
                *word = *word & !(mask >> shift) | bits >> shift;
            }
        }
        Ok(())
    }

    /// The words with the bytes of a buffer, which may have room for a few more.
    pub(crate) fn byte_words(&mut self, bytes: ObjRef) -> HeapResult<&[u64]> {
        if let Kind::Block { block, .. } = self.object(bytes)?.kind {
            return Ok(self.blocks.all_words(block));
        }
        self.used_words(bytes)
    }

    /// [`Heap::byte_words`] without those at the end of a block that nothing has written to.
    fn used_words(&self, bytes: ObjRef) -> HeapResult<&[u64]> {
        if let Kind::Block { block, .. } = self.object(bytes)?.kind {
            return Ok(self.blocks.words(block));
        }
        let run = self.word_run(bytes)?;
        Ok(self.words.get(run).unwrap_or_default())
    }

    pub(crate) fn byte_words_mut(&mut self, bytes: ObjRef) -> HeapResult<&mut [u64]> {
        if let Kind::Block { block, .. } = self.object(bytes)?.kind {
            return Ok(self.blocks.words_mut(block));
        }
        let run = self.word_run(bytes)?;
        Ok(self.words.get_mut(run).unwrap_or_default())
    }

    /// Fills `count` bytes from `start` with those that `pattern` has at the same places in a
    /// word.
    pub(crate) fn fill_bytes(
        &mut self,
        bytes: ObjRef,
        start: usize,
        count: usize,
        pattern: u64,
    ) -> HeapResult<()> {
        let end = start + count;
        let (first, last) = (start.next_multiple_of(8), end / 8 * 8);
        if let Kind::Block { block, .. } = self.object(bytes)?.kind {
            if first <= last {
                self.blocks.fill(block, first / 8, last / 8, pattern);
                let head = pattern.rotate_right(8 * (start % 8) as u32);
                self.write_bytes(bytes, start, first - start, head.to_le_bytes())?;
                return self.write_bytes(bytes, last, end - last, pattern.to_le_bytes());
            }
            let part = pattern.rotate_right(8 * (start % 8) as u32);
            return self.write_bytes(bytes, start, count, part.to_le_bytes());
        }
        let words = self.byte_words_mut(bytes)?;
        if first <= last {
            if let Some(whole) = words.get_mut(first / 8..last / 8) {
                whole.fill(pattern);
            }
            put_bytes(words, start, first - start, pattern >> (8 * (start % 8)));
            put_bytes(words, last, end - last, pattern);
        } else {
            put_bytes(words, start, count, pattern >> (8 * (start % 8)));
        }
        Ok(())
    }

    /// Copies `count` bytes from one place to another, which may overlap: the target gets what
    /// the source held before.
    pub(crate) fn move_bytes(
        &mut self,
        from: ObjRef,
        start: usize,
        to: ObjRef,
        at: usize,
        count: usize,
    ) -> HeapResult<()> {
        let blocks = [self.object(from)?.kind, self.object(to)?.kind].map(|kind| match kind {
            Kind::Block { block, .. } => Some(block),
            _ => None,
        });
        if blocks != [None, None] {
            return self.move_block_bytes([from, to], [start, at], count, blocks);
        }
        let (source, target) = (self.word_run(from)?, self.word_run(to)?);
        if start + count > 8 * source.len() || at + count > 8 * target.len() {
            return Err(Fault(&Failure::Internal("bytes out of range")));
        }
        let (start, at) = (8 * source.start + start, 8 * target.start + at);
        move_within(&mut self.words, start, at, count);
        Ok(())
    }

    /// [`Heap::move_bytes`] where at least one of the two has a block.
    fn move_block_bytes(
        &mut self,
        [from, to]: [ObjRef; 2],
        [start, at]: [usize; 2],
        count: usize,
        [source, target]: [Option<u32>; 2],
    ) -> HeapResult<()> {
        let has = |bytes, block: Option<u32>, end: usize| {
            let words = end.div_ceil(8);
            Ok::<_, Fault>(match block {
                Some(block) => self.blocks.has(block, words),
                None => words <= self.word_run(bytes)?.len(),
            })
        };
        if !has(from, source, start + count)? || !has(to, target, at + count)? {
            return Err(Fault(&Failure::Internal("bytes out of range")));
        }
        match (source, target) {
            (Some(source), Some(target)) if source == target => {
                move_within(self.blocks.words_mut(target), start, at, count);
            }
            (_, Some(target)) => {
                if let Some(source) = source {
                    self.blocks.all_words(source);
                }
                self.blocks.words_mut(target);
                let mut words = self.blocks.take(target);
                copy_across(self.used_words(from)?, start, &mut words, at, count);
                self.blocks.put(target, words);
            }
            (Some(source), None) => {
                self.blocks.all_words(source);
                let words = self.blocks.take(source);
                let run = self.word_run(to)?;
                let target = self.words.get_mut(run).unwrap_or_default();
                copy_across(&words, start, target, at, count);
                self.blocks.put(source, words);
            }
            (None, None) => {}
        }
        Ok(())
    }

    fn word_run(&self, bytes: ObjRef) -> HeapResult<core::ops::Range<usize>> {
        let object = self.object(bytes)?;
        if !matches!(object.kind, Kind::Bytes(_)) {
            return Err(Fault(&Failure::Internal("not a byte store")));
        }
        let start = object.elems as usize;
        Ok(start..start + object.elem_len as usize)
    }

    /// The elements of `object` from `start`.
    pub(crate) fn elements_from(&self, object: &Object, start: u32) -> HeapResult<&[Value]> {
        let from = (object.elems + start.min(object.elem_len)) as usize;
        self.elems
            .get(from..(object.elems + object.elem_len) as usize)
            .ok_or(Fault(&Failure::Internal("element out of range")))
    }

    /// Makes `head` and then `size` more values the elements of a private array: those in `rest`,
    /// and undefined where it has fewer.
    pub(crate) fn save_elements(
        &mut self,
        handle: ObjRef,
        head: &[Value],
        rest: &[Value],
        size: usize,
    ) -> HeapResult<()> {
        let count = head.len() + size;
        let len = u32::try_from(count).map_err(|_| Fault::OUT_OF_MEMORY)?;
        self.reserve_element_capacity(handle, len)?;
        let start = self.object(handle)?.elems as usize;
        let cells = self
            .elems
            .get_mut(start..start + count)
            .ok_or(Fault(&Failure::Internal("element out of range")))?;
        let (first, others) = cells.split_at_mut(head.len());
        first.copy_from_slice(head);
        let (saved, missing) = others.split_at_mut(rest.len());
        saved.copy_from_slice(rest);
        missing.fill(Value::UNDEFINED);
        self.object_mut(handle)?.elem_len = len;
        Ok(())
    }

    pub fn truncate_elements(&mut self, handle: ObjRef, len: u32) -> HeapResult<()> {
        let object = self.object_mut(handle)?;
        object.elem_len = object.elem_len.min(len);
        Ok(())
    }

    /// Gives the running generator `generator` the state `state`, and returns the elements of its
    /// record, which is the value of its first property. An async generator has other states.
    #[inline]
    pub(crate) fn generator_cells(
        &mut self,
        generator: ObjRef,
        state: u32,
    ) -> Option<&mut [Value]> {
        let object = self.objects.get(generator.0 as usize)?;
        if !matches!(object.kind, Kind::Generator { .. }) {
            return None;
        }
        let record = self.slots.get(object.slots as usize)?.as_object()?;
        let record = self.objects.get(record.0 as usize)?;
        let first = record.elems as usize;
        let cells = self
            .elems
            .get_mut(first..first + record.elem_len as usize)?;
        self.objects.get_mut(generator.0 as usize)?.kind = Kind::Generator { state };
        Some(cells)
    }

    /// The elements of an internal array, whose length does not change here.
    #[inline]
    pub(crate) fn record_cells(&mut self, record: ObjRef) -> Option<&mut [Value]> {
        let object = self.objects.get(record.0 as usize)?;
        let first = object.elems as usize;
        self.elems.get_mut(first..first + object.elem_len as usize)
    }

    /// If the object `walk` has `shape` and its slots are an Array, an index and `kind`, gives the
    /// element of the Array at the index and adds one to that. The result is `None` or a hole, and
    /// nothing changes, if there is no such element.
    #[inline]
    pub(crate) fn step_over_array(
        &mut self,
        walk: ObjRef,
        shape: u32,
        kind: Value,
    ) -> Option<Value> {
        let walk = self.objects.get(walk.0 as usize)?;
        if walk.shape != shape {
            return None;
        }
        let first = walk.slots as usize;
        let [target, index, own_kind] = self.slots.get_mut(first..first + 3)? else {
            return None;
        };
        let target = self.objects.get(target.as_object()?.0 as usize)?;
        let at = index.as_number()?;
        if *own_kind != kind || target.kind != Kind::Array || at >= f64::from(target.elem_len) {
            return None;
        }
        let value = *self.elems.get((target.elems + at as u32) as usize)?;
        if !value.is_hole() {
            *index = Value::number(at + 1.0);
        }
        Some(value)
    }

    /// The target and the index of `walk` in the same case, whatever the target is.
    pub(crate) fn walk_state(
        &self,
        walk: ObjRef,
        shape: u32,
        kind: Value,
    ) -> Option<(ObjRef, u32)> {
        let walk = self.objects.get(walk.0 as usize)?;
        let first = walk.slots as usize;
        let [target, index, own_kind] = self.slots.get(first..first + 3)? else {
            return None;
        };
        let at = index.as_number()?;
        let found = walk.shape == shape && *own_kind == kind && at < f64::from(u32::MAX);
        found.then_some((target.as_object()?, at as u32))
    }

    /// Discard a dense element prefix without allocating. The private Promise
    /// queue uses this to compact consumed jobs. Array.prototype.shift may
    /// also use it only after proving that all indexed properties are ordinary
    /// dense slots/holes, no prototype interceptors exist, and length is the
    /// virtual dense length; the caller owns those ECMAScript checks.
    pub(crate) fn discard_element_prefix(&mut self, handle: ObjRef, count: u32) -> HeapResult<()> {
        let object = *self.object(handle)?;
        if count > object.elem_len {
            return Err(Fault(&Failure::Internal("element prefix exceeds length")));
        }
        let start = object.elems as usize;
        let end = start
            .checked_add(object.elem_len as usize)
            .ok_or(Fault(&Failure::Internal("element run overflow")))?;
        if end > self.elems.len() {
            return Err(Fault(&Failure::Internal("element run out of bounds")));
        }
        self.elems.copy_within(start + count as usize..end, start);
        self.object_mut(handle)?.elem_len -= count;
        Ok(())
    }

    /// Puts `values` in the place of the `removed` dense elements from `start` on, and moves the
    /// elements after them in one copy. The caller has made the checks that
    /// [`Heap::discard_element_prefix`] asks for. The result is `false`, with nothing changed, if
    /// the array has no room for more elements.
    pub(crate) fn replace_elements(
        &mut self,
        handle: ObjRef,
        start: u32,
        removed: u32,
        values: &[Value],
    ) -> HeapResult<bool> {
        let before = self.object(handle)?.elem_len;
        let count = u32::try_from(values.len()).unwrap_or(u32::MAX);
        let (Some(rest), Some(after)) = (
            start.checked_add(removed).filter(|&rest| rest <= before),
            (before - removed.min(before)).checked_add(count),
        ) else {
            return Ok(false);
        };
        if after == u32::MAX {
            return Ok(false);
        }
        for index in before..after {
            if !self.store_element(handle, index, Value::UNDEFINED)? {
                self.truncate_elements(handle, before)?;
                return Ok(false);
            }
        }
        let first = self.object(handle)?.elems as usize;
        let to = first + start as usize;
        let end = first + before.max(after) as usize;
        if end > self.elems.len() {
            return Err(Fault(&Failure::Internal("element run out of bounds")));
        }
        self.elems.copy_within(
            first + rest as usize..first + before as usize,
            to + values.len(),
        );
        self.elems[to..to + values.len()].copy_from_slice(values);
        if after < before {
            self.truncate_elements(handle, after)?;
        }
        Ok(true)
    }

    // ------------------------------------------------------------------ collection

    /// Reserves `additional` items of collector scratch without aborting on allocation failure.
    fn reserve_scratch<T>(&mut self, vec: &mut Vec<T>, additional: usize) -> HeapResult<()> {
        #[cfg(test)]
        if let Some(remaining) = self.fail_scratch_after.as_mut() {
            if *remaining == 0 {
                return Err(Fault::OUT_OF_MEMORY);
            }
            *remaining -= 1;
        }
        vec.try_reserve_exact(additional)
            .map_err(|_| Fault::OUT_OF_MEMORY)
    }

    fn mark_bits(&mut self, base: u32, len: usize) -> HeapResult<MarkBits> {
        let flags = self.filled_scratch(len, false)?;
        Ok(MarkBits {
            base: base as usize,
            flags,
        })
    }

    /// An empty set of live cells for the `cells` cells of a slab from `base` on.
    fn runs(&mut self, base: u32, cells: usize) -> HeapResult<Runs> {
        let words = cells.div_ceil(64);
        Ok(Runs {
            base,
            words: self.filled_scratch(words, 0)?,
            before: self.filled_scratch(words, 0)?,
        })
    }

    fn filled_scratch<T: Clone>(&mut self, len: usize, value: T) -> HeapResult<Vec<T>> {
        let mut vec = Vec::new();
        self.reserve_scratch(&mut vec, len)?;
        vec.resize(len, value);
        Ok(vec)
    }

    /// Slot run length and new capacity of a live object after compaction. Compaction keeps
    /// bounded headroom on growing runs: shrinking them to their exact length would make the
    /// next append copy the whole run, and repeated collections quadratic.
    fn compacted_runs(&self, object: &Object) -> (usize, u32, u32) {
        let slot_count = if object.shape & DICT_FLAG != 0 {
            self.dicts
                .get((object.shape & !DICT_FLAG) as usize)
                .map_or(0, |dict| dict.keys.len())
        } else {
            self.shapes
                .get(object.shape as usize)
                .map_or(0, |shape| shape.count as usize)
        };
        // A borrowed run stays borrowed, and all of it is kept.
        let slot_cap = if object.slot_cap() < slot_count as u32 {
            object.slot_cap()
        } else {
            trimmed_capacity(object.slot_cap(), slot_count as u32)
        };
        let elem_cap = trimmed_capacity(object.elem_cap(), object.elem_len);
        (slot_count, slot_cap, elem_cap)
    }

    #[cfg(test)]
    pub(crate) fn collect(&mut self, roots: &mut dyn Roots) -> HeapResult<()> {
        self.collect_if(roots, false).map(|_| ())
    }

    /// Holds everything that exists now, until [`Heap::restore_held`] gets the result.
    #[inline]
    pub(crate) fn hold_existing(&mut self, codes: u32, regexps: u32) -> Held {
        let held = Held {
            codes,
            regexps,
            names: self.names_now(),
            ..self.arena_ends()
        };
        self.hold(held)
    }

    /// The bytes of the arena entries from `start` on.
    fn bytes_since(&self, start: Held) -> usize {
        fn bytes<T>(arena: &[T], start: u32) -> usize {
            arena.len().saturating_sub(start as usize) * core::mem::size_of::<T>()
        }
        bytes(&self.objects, start.objects)
            + bytes(&self.envs, start.envs)
            + bytes(&self.strings, start.strings)
            + bytes(&self.slots, start.slots)
            + bytes(&self.elems, start.elems)
            + bytes(&self.words, start.words)
    }

    /// A handle above those of all objects.
    pub(crate) fn objects_end(&self) -> u32 {
        self.objects.len() as u32
    }

    /// Where each arena ends now.
    #[inline]
    fn arena_ends(&self) -> Held {
        Held {
            objects: self.objects.len() as u32,
            envs: self.envs.len() as u32,
            strings: self.strings.len() as u32,
            slots: self.slots.len() as u32,
            elems: self.elems.len() as u32,
            words: self.words.len() as u32,
            dicts: self.dicts.len() as u32,
            ..Held::default()
        }
    }

    /// As [`Heap::hold_existing`], but adds only the names to what is held already.
    pub(crate) fn hold_names(&mut self) -> Held {
        self.hold(Held {
            names: self.names_now(),
            ..self.held
        })
    }

    #[inline]
    fn names_now(&self) -> HeldNames {
        HeldNames {
            atoms: self.atoms.count() as u32,
            shapes: self.shapes.len() as u32,
        }
    }

    #[inline]
    fn hold(&mut self, held: Held) -> Held {
        let held = Held {
            triggers: None,
            ..held
        };
        core::mem::replace(&mut self.held, held)
    }

    #[inline]
    pub(crate) fn restore_held(&mut self, held: Held) {
        let changed = core::mem::replace(&mut self.held, held).triggers;
        if let Some(triggers) = changed {
            [
                self.gc_threshold,
                self.full_threshold,
                self.swept_names,
                self.uncounted_bytes,
                self.major_threshold,
            ] = triggers;
            // The caller decides at its next safepoint with its own triggers.
            self.allocated = true;
        }
    }

    /// Notes the triggers of the callers of a nested script before they change.
    fn keep_triggers(&mut self) {
        if self.held.triggers.is_none() {
            self.held.triggers = Some([
                self.gc_threshold,
                self.full_threshold,
                self.swept_names,
                self.uncounted_bytes,
                self.major_threshold,
            ]);
        }
    }

    /// Whether to leave a collection that is due to the callers of a nested script. It can free
    /// only what is newer than the script, so it waits, once, until there is some of that. This does
    /// not depend on how full the heap is: each call of a callback would collect otherwise.
    pub(crate) fn puts_off_collection(&mut self) -> bool {
        let few_bytes = (MIN_YOUNG_BYTES / 4).min(self.limit / LEAST_ROOM_SHARE);
        let live = self.live_bytes();
        let puts_off =
            self.held.is_any() && !self.held.put_off && self.bytes_since(self.held) < few_bytes;
        if puts_off {
            self.keep_triggers();
            self.held.put_off = true;
            self.gc_threshold = live + few_bytes;
        }
        puts_off
    }

    /// Makes the next safepoint collect, after an allocation that did not fit.
    pub(crate) fn request_collection(&mut self) {
        self.keep_triggers();
        (self.gc_threshold, self.full_threshold) = (0, 0);
        self.major_threshold = 0;
        self.sweep_due = true;
        self.allocated = true;
    }

    pub(crate) fn held(&self) -> Held {
        self.held
    }

    /// Marks from `roots`, compacts every arena and rewrites all handles.
    ///
    /// Collection runs in three phases: marking, which does not mutate the heap; planning,
    /// which reserves every scratch buffer; and committing, which allocates nothing. Live
    /// entries keep their order and slide to the start of their arena, so the peak is the arenas
    /// themselves plus a few bytes for each entry. If any reservation fails, the heap is left exactly as it was and
    /// `OutOfMemory` is returned, so allocation pressure never aborts the process. (Roots may
    /// already have released code that cannot run; that code is unreachable either way.)
    ///
    /// If `worth_it` is set and marking finds so little dead that moving everything else would be
    /// a waste, nothing is freed, as if no collection had run. The
    /// trigger is set from what is alive, so the heap grows no larger than it would have.
    ///
    /// With `worth_it`, a collection may also be a young one. It takes everything from before the
    /// last collection as alive, reads it once from start to end for references to what is newer,
    /// and marks, moves and frees only that. So it needs no note of which old entries changed.
    /// What has died among the old entries waits until those are a half more than after the last
    /// full collection.
    pub(crate) fn collect_if(
        &mut self,
        roots: &mut dyn Roots,
        worth_it: bool,
    ) -> HeapResult<Collected> {
        self.keep_triggers();
        let words = self.words.len().min(KEPT_BUFFER_BYTES / 8);
        let young = worth_it
            // Only a full collection frees code, so one runs if that is most of what is new.
            && self.uncounted_bytes_now().saturating_sub(self.uncounted_bytes)
                <= self.live_bytes().saturating_sub(self.live_after_collection) / 2
            // New blocks say nothing about how much garbage is old.
            && self.live_bytes() <= self.major_threshold.saturating_add(self.blocks.new_bytes())
            && self.used_bytes() <= self.full_threshold.min(self.limit / 4)
            && !self.sweep_due;
        #[cfg(acro_gc_stress)]
        let (worth_it, young) = self.stressed(worth_it, young);
        let result = self.try_collect(roots, worth_it, young);
        let released = roots.take_released_bytes();
        self.release_external(released);
        let many = self.bytes_since(self.old) > MIN_YOUNG_BYTES / 8;
        match result {
            // Few survivors stay young, as they may be what the script just works with. Looking
            // at them again costs little, and what they keep may be large.
            Ok(_) if !young || many => self.old = self.arena_ends(),
            Ok(_) => {}
            Err(_) => self.collections_skipped += 1,
        }
        // Advance the trigger either way, so a failing collection is not retried at every
        // safepoint.
        self.release_spare(words);
        self.spare_name_bytes = self.spare_name_bytes_now();
        let live = self.live_bytes() - result.as_ref().map_or(0, |spared| spared.unwrap_or(0));
        // Near the limit the triggers stay halfway between the live bytes and the limit, so that
        // garbage is collected before an allocation fails. But they keep a distance from the live
        // bytes, or a script that keeps the heap full would spend all its time on collections. If
        // there is less room than that, it is out of memory once it is used.
        let most = live
            .midpoint(self.limit)
            .max(live.saturating_add(self.limit / LEAST_ROOM_SHARE));
        // A large heap in which little dies is growing, and to look often would find little again.
        // A small one is looked at soon, and near the limit there is no room for more.
        let growing = matches!(result, Ok(Some(_)))
            && many
            && (GROWING_BYTES..self.limit / 8).contains(&live);
        if !young || result.is_err() {
            let more = if growing { live } else { live / 2 };
            self.major_threshold = live
                .saturating_add(more.max(MIN_MAJOR_GROWTH))
                .max(MIN_MAJOR_THRESHOLD)
                .min(most);
        }
        // Where a young collection found next to nothing, the heap is growing, and the full one can
        // wait for as much again.
        if young && matches!(result, Ok(Some(_))) && !self.full_waits {
            self.major_threshold = live
                .saturating_add(live / 2)
                .min(most)
                .max(self.major_threshold);
            self.full_waits = true;
        } else if !young {
            self.full_waits = false;
        }
        self.live_after_collection = live;
        let room = if growing { live } else { live / YOUNG_SHARE };
        self.gc_threshold = live
            .saturating_add(room.max(MIN_YOUNG_BYTES))
            .min(self.major_threshold.max(live + MIN_YOUNG_BYTES))
            .min(most);
        // Spare blocks take up memory in any case, so there is time until they are in use.
        let in_use = live.saturating_add(self.blocks.spare_bytes()).min(most);
        self.blocks.age(in_use.saturating_sub(self.gc_threshold));
        self.full_threshold = self.used_bytes().midpoint(self.limit);
        result.map(|spared| match spared {
            Some(_) => Collected::Nothing,
            None if young => Collected::Young,
            None => Collected::All,
        })
    }

    /// The bytes that [`Self::few_dead_bytes`] cannot tell to be dead or alive.
    fn uncounted_bytes_now(&self) -> usize {
        let shapes = self.shapes.len() - self.free_shapes.len();
        self.external + self.atoms.bytes - self.atoms.spare_bytes()
            + shapes * core::mem::size_of::<Shape>()
    }

    /// The bytes that marking has found dead, if they are few enough to leave them. A rope's
    /// parts are not marked yet and count as dead, and so does the room that a trimmed run would
    /// lose. What cannot be counted here must not have grown much since the last collection.
    fn few_dead_bytes(
        &self,
        marker: &Marker,
        slots: &Runs,
        elems: &Runs,
        words: &Runs,
        dicts: usize,
    ) -> Option<usize> {
        fn dead<T>(arena: &[T], base: usize, live: usize) -> usize {
            (arena.len() - base - live) * core::mem::size_of::<T>()
        }
        let used = self.used_bytes();
        let live = self.live_bytes();
        let new = live.saturating_sub(self.live_after_collection);
        let most = if live > MIN_MAJOR_THRESHOLD {
            live / 8
        } else {
            new / 8
        };
        if used > self.limit / 2
            || dicts != self.dicts.len() - marker.dict_base
            || self.uncounted_bytes_now() > self.uncounted_bytes + most / 2
        {
            return None;
        }
        let mut bytes = dead(&self.objects, marker.objects.base, marker.objects.count())
            + dead(&self.envs, marker.envs.base, marker.envs.count())
            + dead(&self.slots, slots.base as usize, slots.count())
            + dead(&self.elems, elems.base as usize, elems.count())
            + dead(&self.words, words.base as usize, words.count())
            + self.blocks.dead_bytes(|owner| {
                let owner = owner as usize;
                marker.objects.get(owner) || !marker.objects.covers(owner)
            });
        if bytes > most {
            return None;
        }
        for (string, live) in self
            .strings
            .iter()
            .skip(marker.strings.base)
            .zip(&marker.strings.flags)
        {
            if !live {
                bytes += core::mem::size_of::<StrEntry>() + string.payload_bytes();
            }
        }
        (bytes <= most).then_some(bytes)
    }

    /// Host polling hook. A cleared registry target remains in its private
    /// cells until a separately scheduled cleanup task consumes the held value.
    /// This does not execute JavaScript and does not allocate.
    pub(crate) fn has_pending_finalization(&self) -> bool {
        self.objects.iter().enumerate().any(|(index, object)| {
            if !matches!(object.kind, Kind::FinalizationRegistry { .. }) {
                return false;
            }
            let cells = self
                .get_own(ObjRef(index as u32), names::REGISTRY_CELLS)
                .ok()
                .flatten()
                .and_then(Value::as_object);
            let Some(cells) = cells else {
                return false;
            };
            let Ok(record) = self.object(cells) else {
                return false;
            };
            // `element` hides HOLE as None, but a cleared target is represented
            // by precisely that sentinel in a private registry triple.
            (0..record.elem_len - record.elem_len % 3)
                .step_by(3)
                .any(|index| {
                    self.internal_element(record, index)
                        .is_ok_and(Value::is_hole)
                })
        })
    }

    /// Native RegExp entries are indexed by live RegExp heap objects. After
    /// collection, this iterator contains only indices that must remain valid;
    /// the VM can discard every other compiled pattern.
    /// The `Vm::shared_blocks` entries that SharedArrayBuffers of this heap use.
    pub(crate) fn live_shared_blocks(&self) -> impl Iterator<Item = u32> + '_ {
        self.objects.iter().filter_map(|object| match object.kind {
            Kind::ArrayBuffer {
                shared: true,
                block,
                ..
            } => Some(block),
            _ => None,
        })
    }

    pub(crate) fn live_regexp_indices(&self) -> impl Iterator<Item = u32> + '_ {
        self.objects.iter().filter_map(|object| match object.kind {
            Kind::RegExp { index, .. } => Some(index),
            _ => None,
        })
    }

    /// Rewrite native cache indices after the VM has prepared a complete,
    /// fallible-to-allocate remapping. The caller has already verified every
    /// live index, so no allocation or failure is possible in this commit.
    pub(crate) fn remap_regexp_indices(&mut self, mapping: &[u32]) {
        for object in &mut self.objects {
            if let Kind::RegExp {
                index,
                realm,
                legacy,
            } = object.kind
            {
                debug_assert_ne!(mapping[index as usize], u32::MAX);
                object.kind = Kind::RegExp {
                    index: mapping[index as usize],
                    realm,
                    legacy,
                };
            }
        }
    }

    /// The result is the number of dead bytes if [`Self::collect_if`] should leave them.
    fn try_collect(
        &mut self,
        roots: &mut dyn Roots,
        worth_it: bool,
        young: bool,
    ) -> HeapResult<Option<usize>> {
        debug_assert_eq!(self.accounted, self.recount(), "heap accounting drifted");
        self.queues = [Queue::NONE; Queue::COUNT];
        let used_before = self.used_bytes();
        // ---- mark: no heap mutation
        let held = self.held;
        let base = if young {
            let old = self.old;
            Held {
                objects: old.objects.max(held.objects),
                envs: old.envs.max(held.envs),
                strings: old.strings.max(held.strings),
                slots: old.slots.max(held.slots),
                elems: old.elems.max(held.elems),
                words: old.words.max(held.words),
                dicts: old.dicts.max(held.dicts),
                ..Held::default()
            }
        } else {
            Held::default()
        };
        let object_count = self.objects.len() - base.objects as usize;
        let env_count = self.envs.len() - base.envs as usize;
        let string_count = self.strings.len() - base.strings as usize;
        let mut marker = Marker {
            objects: self.mark_bits(base.objects, object_count)?,
            envs: self.mark_bits(base.envs, env_count)?,
            strings: self.mark_bits(base.strings, string_count)?,
            stack: Vec::new(),
            symbols: None,
            dict_base: base.dicts as usize,
        };
        if self.weak_symbols && !young {
            marker.symbols = Some(self.live_symbols(roots)?);
        }
        // Each record is pushed at most once, so the stack never reallocates.
        self.reserve_scratch(&mut marker.stack, object_count + env_count)?;
        // Ephemeron waiters are GC-temporary. Once a key is marked, only the
        // values waiting on that key are activated; no repeated global scan.
        // The head table is allocated only if a live WeakMap needs it.
        roots.objects_stay_below(base.objects);
        let mut ephemeron_heads: Vec<u32> = Vec::new();
        let mut ephemeron_waiters: Vec<(Value, u32)> = Vec::new();
        roots.visit(&mut |value| marker.value(*value));
        // Marking visits each live object exactly once, so it also marks the cells it keeps
        // and records which code live closures use (each code index once).
        let mut slot_runs = self.runs(base.slots, self.slots.len() - base.slots as usize)?;
        let mut elem_runs = self.runs(base.elems, self.elems.len() - base.elems as usize)?;
        let mut word_runs = self.runs(base.words, self.words.len() - base.words as usize)?;
        // Each dictionary belongs to one object. First 0 for the dead ones, then the new places.
        let mut dict_places: Vec<u32> =
            self.filled_scratch(self.dicts.len() - base.dicts as usize, 0)?;
        let mut old = OldReferences::default();
        if young {
            self.mark_from_old(
                &base,
                &mut marker,
                [&mut slot_runs, &mut elem_runs, &mut word_runs],
                &mut dict_places,
                &mut old,
            )?;
            roots.visit_all_code(&mut |value| marker.value(*value));
        } else {
            for index in 0..held.objects {
                marker.handle(index);
            }
            for index in 0..held.envs {
                marker.handle(index | ENV_BIT);
            }
            for index in 0..held.strings {
                marker.strings.insert(index as usize);
            }
            slot_runs.mark(0, held.slots);
            elem_runs.mark(0, held.elems);
            word_runs.mark(0, held.words);
            dict_places[..held.dicts as usize].fill(1);
        }
        let mut code_seen: Vec<bool> = Vec::new();
        let mut closure_codes: Vec<u32> = Vec::new();
        // Every object of a realm can reach a function of that realm, so a realm lives as long as
        // an object that names it. One that is only found now brings its own objects.
        let realm_count = roots.realm_count();
        let mut realms = LiveRealms {
            live: Vec::new(),
            pending: Vec::new(),
        };
        if realm_count != 0 {
            realms.live = self.filled_scratch(realm_count, false)?;
            self.reserve_scratch(&mut realms.pending, realm_count)?;
            roots.held_realms(&mut |realm| realms.hold(realm));
            if young || held.is_any() {
                (0..realm_count).for_each(|realm| realms.hold(realm as u16));
            }
        }
        loop {
            let Some(index) = marker.stack.pop() else {
                if let Some(symbols) = &mut marker.symbols {
                    if let Some(symbol) = symbols.pending.pop() {
                        let first = symbols.waiters.get_mut(symbol as usize);
                        let mut waiter =
                            first.map_or(NO_OBJECT, |first| core::mem::replace(first, NO_OBJECT));
                        while waiter != NO_OBJECT {
                            let (value, next) = ephemeron_waiters[waiter as usize];
                            marker.value(value);
                            waiter = next;
                        }
                        continue;
                    }
                }
                let Some(realm) = realms.pending.pop() else {
                    break;
                };
                roots.visit_realm(realm, &mut |value| marker.value(*value));
                continue;
            };
            if index & ENV_BIT != 0 {
                if let Some(env) = self.envs.get((index & !ENV_BIT) as usize) {
                    marker.handle(env.parent);
                    if env.size > 1 {
                        slot_runs.mark(env.run(), env.size);
                        let start = env.run() as usize;
                        if let Some(run) = self.slots.get(start..start + env.size as usize) {
                            for &value in run {
                                marker.value(value);
                            }
                        }
                    } else {
                        marker.value(env.binding);
                    }
                }
                continue;
            }
            if let Some(head) = ephemeron_heads.get_mut(index as usize) {
                let mut pending = core::mem::replace(head, NO_OBJECT);
                while pending != NO_OBJECT {
                    let (value, next) = ephemeron_waiters[pending as usize];
                    marker.value(value);
                    pending = next;
                }
            }
            let Some(object) = self.objects.get(index as usize).copied() else {
                continue;
            };
            let (slot_count, slot_cap, elem_cap) = self.compacted_runs(&object);
            slot_runs.mark(object.slots, slot_cap.max(slot_count as u32));
            let has_words = object.kind.has_words();
            if has_words {
                word_runs.mark(object.elems, elem_cap);
            } else {
                elem_runs.mark(object.elems, elem_cap);
            }
            if object.shape & DICT_FLAG != 0 {
                if let Some(live) = dict_places.get_mut(
                    ((object.shape & !DICT_FLAG) as usize).wrapping_sub(base.dicts as usize),
                ) {
                    *live = 1;
                }
            }
            if let (false, Kind::Closure { code, .. }) = (young, object.kind) {
                let code = code as usize;
                if code >= code_seen.len() {
                    let grow = (code + 1).max(code_seen.len() * 2) - code_seen.len();
                    self.reserve_scratch(&mut code_seen, grow)?;
                    code_seen.resize(code_seen.len() + grow, false);
                }
                if let Some(seen) = code_seen.get_mut(code) {
                    if !*seen {
                        *seen = true;
                        self.reserve_scratch(&mut closure_codes, 1)?;
                        closure_codes.push(code as u32);
                    }
                }
            }
            if realm_count != 0 {
                let realm = match object.kind {
                    Kind::Native(_, realm)
                    | Kind::Wrapped { realm, .. }
                    | Kind::RegExp { realm, .. }
                    | Kind::ShadowRealm { realm } => Some(realm),
                    Kind::Closure { code, .. } => roots.code_realm(code),
                    Kind::ModuleNamespace(module) => roots.module_realm(module),
                    _ => None,
                };
                if let Some(realm) = realm {
                    realms.hold(realm);
                }
            }
            if let Some(symbols) = &mut marker.symbols {
                self.mark_keys(&object, symbols);
            }
            marker.handle(object.proto);
            for handle in object.kind.handles() {
                marker.handle(handle);
            }
            if let Some(value) = object.kind.held_value() {
                marker.value(value);
            }
            if young {
                if let Some(target) = object.kind.weak_target() {
                    marker.value(target);
                }
            }
            let start = object.slots as usize;
            if let Some(slots) = self.slots.get(start..start + slot_count) {
                for &value in slots {
                    marker.value(value);
                }
            }
            if has_words {
                continue;
            }
            if !young && matches!(object.kind, Kind::WeakMapEntries) {
                if ephemeron_heads.is_empty() && object_count != 0 {
                    ephemeron_heads = self.filled_scratch(object_count, NO_OBJECT)?;
                }
                // Reserve before borrowing the element slab. Worst-case scratch
                // is one pending entry per ephemeron and remains fallible.
                self.reserve_scratch(&mut ephemeron_waiters, object.elem_len as usize / 3)?;
            }
            let start = object.elems as usize;
            if let Some(elems) = self.elems.get(start..start + object.elem_len as usize) {
                match object.kind {
                    // A young collection does not look for dead referents.
                    _ if young => {
                        for &value in elems {
                            marker.value(value);
                        }
                    }
                    Kind::RegistryCells => {
                        for &held in elems.iter().skip(1).step_by(3) {
                            marker.value(held);
                        }
                    }
                    Kind::WeakMapEntries => {
                        for triple in elems.chunks_exact(3) {
                            let key = triple[0];
                            if key.is_hole() {
                                continue;
                            }
                            let value = triple[1];
                            if let Some(key_object) = key.as_object() {
                                let key_index = key_object.0 as usize;
                                if marker.objects.get(key_index) {
                                    marker.value(value);
                                } else if let Some(head) = ephemeron_heads.get_mut(key_index) {
                                    let next = *head;
                                    *head = ephemeron_waiters.len() as u32;
                                    ephemeron_waiters.push((value, next));
                                }
                            } else if let (Some(symbol), Some(symbols)) =
                                (key.as_symbol(), &mut marker.symbols)
                            {
                                let symbol = symbol as usize;
                                if symbols.names.atoms.get(symbol) == Some(&true) {
                                    marker.value(value);
                                } else if let Some(first) = symbols.waiters.get_mut(symbol) {
                                    let next = *first;
                                    *first = ephemeron_waiters.len() as u32;
                                    ephemeron_waiters.push((value, next));
                                }
                            }
                        }
                    }
                    Kind::WeakSetEntries => { /* Members are weak; links are numbers. */ }
                    _ => {
                        for &value in elems {
                            marker.value(value);
                        }
                    }
                }
            }
        }
        let dict_total = dict_places.iter().sum::<u32>() as usize;
        if worth_it {
            // So far nothing has changed, neither in the heap nor in what the roots keep.
            let spared =
                self.few_dead_bytes(&marker, &slot_runs, &elem_runs, &word_runs, dict_total);
            if spared.is_some() {
                return Ok(spared);
            }
        }
        if !young {
            if realm_count != 0 {
                roots.free_realms(&realms.live);
            }
            roots.visit_code(&closure_codes, &mut |value| {
                marker.value(*value);
            });
        }
        while let Some(index) = marker.stack.pop() {
            // The value of a literal, which refers to nothing but its limbs.
            if let Some(object) = self.objects.get(index as usize) {
                debug_assert!(matches!(object.kind, Kind::BigInt { .. }));
                word_runs.mark(object.elems, object.elem_cap());
            }
        }
        // Strings reference only strings (the parts of ropes and what slices are of), so they are
        // traced after objects.
        // Each string is pushed at most once.
        let mut pending: Vec<u32> = Vec::new();
        self.reserve_scratch(&mut pending, string_count)?;
        pending.extend(
            (base.strings as usize..self.strings.len())
                .filter(|&index| {
                    marker.strings.get(index)
                        && !matches!(self.strings.get(index), Some(StrEntry::Flat(_)) | None)
                })
                .map(|index| index as u32),
        );
        while let Some(index) = pending.pop() {
            let children = match self.strings.get(index as usize) {
                Some(&StrEntry::Rope { left, right, .. }) => [left, right],
                Some(&StrEntry::Slice { parent, .. }) => [parent; 2],
                _ => continue,
            };
            for child in children {
                if marker.strings.insert(child.0 as usize) {
                    pending.push(child.0);
                }
            }
        }

        marker.stack = Vec::new();
        // ---- plan: forwarding maps, all reserved fallibly
        let mut forwarding = Forwarding {
            objects: self.runs(base.objects, object_count)?,
            envs: self.runs(base.envs, env_count)?,
            strings: self.runs(base.strings, string_count)?,
        };
        marker.objects.number(&mut forwarding.objects);
        marker.envs.number(&mut forwarding.envs);
        marker.strings.number(&mut forwarding.strings);
        let mut next_dict = base.dicts;
        for place in &mut dict_places {
            let live = *place == 1;
            *place = if live { next_dict } else { NO_OBJECT };
            next_dict += u32::from(live);
        }
        let slot_total = slot_runs.plan();
        let elem_total = elem_runs.plan();
        let word_total = word_runs.plan();

        // ---- commit: nothing below allocates
        // Dead weak referents use HOLE, never a stale forwarded object index.
        let weak_symbols = core::cell::Cell::new(false);
        let forward_weak = |value: Value| -> Value {
            if let Some(handle) = value.as_object() {
                let index = forwarding.handle(handle.0);
                if index == NO_OBJECT {
                    Value::HOLE
                } else {
                    Value::object(ObjRef(index))
                }
            } else if let (Some(symbol), Some(symbols)) = (value.as_symbol(), &marker.symbols) {
                if symbols.names.atoms.get(symbol as usize) == Some(&true) {
                    weak_symbols.set(true);
                    value
                } else {
                    Value::HOLE
                }
            } else {
                value
            }
        };
        let new_dict = |shape: u32| {
            let index = shape & !DICT_FLAG;
            let place = index
                .checked_sub(base.dicts)
                .and_then(|young| dict_places.get(young as usize));
            DICT_FLAG | place.copied().unwrap_or(index)
        };
        // What the young collection leaves in place, but which refers to entries that move.
        for &index in &old.objects {
            if let Some(object) = self.objects.get_mut(index as usize) {
                object.proto = forwarding.handle(object.proto);
                object.kind = object.kind.forwarded(&forwarding, forward_weak);
                object.slots = slot_runs.forward(object.slots);
                object.elems = if object.kind.has_words() {
                    word_runs.forward(object.elems)
                } else {
                    elem_runs.forward(object.elems)
                };
                if object.shape & DICT_FLAG != 0 {
                    object.shape = new_dict(object.shape);
                }
            }
        }
        for &index in &old.envs {
            if let Some(env) = self.envs.get_mut(index as usize) {
                env.parent = forwarding.handle(env.parent);
                if env.size <= 1 {
                    env.binding = forwarding.value(env.binding);
                }
            }
        }
        for (cells, indices) in [(&mut self.slots, &old.slots), (&mut self.elems, &old.elems)] {
            for &index in indices {
                if let Some(cell) = cells.get_mut(index as usize) {
                    *cell = forwarding.value(*cell);
                }
            }
        }
        let payload = |strings: &[StrEntry]| -> usize {
            let young = strings.iter().skip(base.strings as usize);
            young.map(StrEntry::payload_bytes).sum()
        };
        let dict_bytes = |dicts: &[Dict]| -> usize {
            dicts
                .iter()
                .skip(base.dicts as usize)
                .map(Dict::bytes)
                .sum()
        };
        let before = (payload(&self.strings), dict_bytes(&self.dicts));
        let mut live_objects = base.objects as usize;
        for index in marker.objects.ones() {
            let Some(&object) = self.objects.get(index) else {
                continue;
            };
            let object = &object;
            let (slot_count, slot_cap, elem_cap) = self.compacted_runs(object);
            let mut moved = *object;
            moved.proto = forwarding.handle(object.proto);
            moved.kind = object.kind.forwarded(&forwarding, forward_weak);
            if object.shape & DICT_FLAG != 0 {
                moved.shape = new_dict(object.shape);
            }
            // The runs are prepared where they are; the slabs slide once every object is done.
            // Headroom may hold old values, whose handles would be meaningless after this.
            moved.slots = slot_runs.forward(object.slots);
            moved.set_slot_cap(slot_cap);
            let start = object.slots as usize;
            if let Some(headroom) = self
                .slots
                .get_mut(start + slot_count..start + slot_cap as usize)
            {
                headroom.fill(Value::UNDEFINED);
            }
            moved.set_elem_cap(elem_cap);
            let start = object.elems as usize;
            let mut len = object.elem_len as usize;
            let mut headroom_end = start + elem_cap as usize;
            if object.kind.has_words() {
                moved.elems = word_runs.forward(object.elems);
                (len, headroom_end) = (0, start);
            } else {
                moved.elems = elem_runs.forward(object.elems);
            }
            if let Some(headroom) = self.elems.get_mut(start + len..headroom_end) {
                headroom.fill(Value::HOLE);
            }
            if let Some(run) = self.elems.get_mut(start..start + len) {
                // Only a referent that died changes here. The slide forwards the others.
                let dead = |value: Value| forward_weak(value).is_hole();
                match object.kind {
                    _ if young => {}
                    Kind::RegistryCells => {
                        for cell in run.chunks_exact_mut(3) {
                            if dead(cell[0]) {
                                cell[0] = Value::HOLE;
                            }
                            if dead(cell[2]) {
                                cell[2] = Value::UNDEFINED;
                            }
                        }
                    }
                    Kind::WeakMapEntries | Kind::WeakSetEntries => {
                        for entry in run.chunks_exact_mut(3) {
                            if dead(entry[0]) {
                                entry[0] = Value::HOLE;
                                entry[1] = Value::UNDEFINED;
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(slot) = self.objects.get_mut(live_objects) {
                *slot = moved;
            }
            live_objects += 1;
        }
        self.objects.truncate(live_objects);
        let mut live_envs = base.envs as usize;
        for index in marker.envs.ones() {
            let Some(&env) = self.envs.get(index) else {
                continue;
            };
            if let Some(slot) = self.envs.get_mut(live_envs) {
                *slot = Env {
                    parent: forwarding.handle(env.parent),
                    size: env.size,
                    binding: if env.size > 1 {
                        Value::from_bits(u64::from(slot_runs.forward(env.run())))
                    } else {
                        forwarding.value(env.binding)
                    },
                };
            }
            live_envs += 1;
        }
        self.envs.truncate(live_envs);
        let forward = |value: Value| forwarding.value(value);
        for run in &mut self.closure_runs {
            *run = slot_runs.position(*run).unwrap_or(NO_OBJECT);
        }
        slot_runs.slide(&mut self.slots, forward);
        elem_runs.slide(&mut self.elems, forward);
        word_runs.slide(&mut self.words, |word| word);
        let kept = if used_before > self.limit / 2 {
            0
        } else {
            KEPT_BUFFER_BYTES
        };
        let block_bytes = self.blocks.bytes();
        self.blocks.collect(|owner| forwarding.handle(owner), kept);
        for (index, &place) in dict_places.iter().enumerate() {
            if place != NO_OBJECT {
                self.dicts.swap(place as usize, base.dicts as usize + index);
            }
        }
        self.dicts.truncate(base.dicts as usize + dict_total);
        let mut live_strings = base.strings as usize;
        for index in marker.strings.ones() {
            self.strings.swap(live_strings, index);
            match self.strings.get_mut(live_strings) {
                Some(StrEntry::Rope { left, right, .. }) => {
                    *left = forwarding.string(*left);
                    *right = forwarding.string(*right);
                }
                Some(StrEntry::Slice { parent, .. }) => *parent = forwarding.string(*parent),
                _ => {}
            }
            live_strings += 1;
        }
        self.strings.truncate(live_strings);
        debug_assert!(
            self.slots.len() == base.slots as usize + slot_total
                && self.elems.len() == base.elems as usize + elem_total
                && self.words.len() == base.words as usize + word_total,
            "compaction must keep exactly the live cells"
        );
        let freed = before.0 - payload(&self.strings);
        self.string_bytes -= freed;
        self.accounted -= freed + before.1 - dict_bytes(&self.dicts);
        self.accounted -= block_bytes - self.blocks.bytes();
        debug_assert_eq!(self.accounted, self.recount(), "heap accounting drifted");
        roots.visit(&mut |value| *value = forwarding.value(*value));
        for (realm, _) in realms.live.iter().enumerate().filter(|(_, live)| **live) {
            roots.visit_realm(realm as u16, &mut |value| *value = forwarding.value(*value));
        }
        if young {
            roots.visit_all_code(&mut |value| *value = forwarding.value(*value));
        } else {
            roots.visit_code(&closure_codes, &mut |value| {
                *value = forwarding.value(*value);
            });
        }
        roots.forward_weak(&forwarding);
        drop(forwarding);
        self.collections += 1;
        if young {
            self.allocated_since_sweep += used_before.saturating_sub(self.used_after_collection);
            self.used_after_collection = self.used_bytes();
            return Ok(None);
        }
        self.weak_symbols = weak_symbols.get();
        self.sweep_names(roots, used_before);
        self.uncounted_bytes = self.uncounted_bytes_now();
        Ok(None)
    }

    /// Marks what the entries before `base` refer to, and notes which of them refer to an entry
    /// that may move. `runs` are the slabs of slots, elements and words.
    fn mark_from_old(
        &self,
        base: &Held,
        marker: &mut Marker,
        runs: [&mut Runs; 3],
        dict_places: &mut [u32],
        old: &mut OldReferences,
    ) -> HeapResult<()> {
        fn note(list: &mut Vec<u32>, index: usize) -> HeapResult<()> {
            list.try_reserve(1).map_err(|_| Fault::OUT_OF_MEMORY)?;
            list.push(index as u32);
            Ok(())
        }
        let [slot_runs, elem_runs, word_runs] = runs;
        for (index, object) in self.objects[..base.objects as usize].iter().enumerate() {
            // What most of the objects lack, told apart from the rest as cheaply as possible.
            if object.kind.refers_to_nothing()
                && object.proto < base.objects
                && object.shape & DICT_FLAG == 0
                && object.elem_cap == 0
                && object.slots < base.slots
                && object.slots + object.slot_cap() <= base.slots
            {
                continue;
            }
            let [first, second] = object.kind.handles();
            let mut refers = false;
            for handle in [first, second, object.proto] {
                if marker.covers(handle) {
                    marker.handle(handle);
                    refers = true;
                }
            }
            if let Some(value) = object.kind.held_value().or(object.kind.weak_target()) {
                refers |= marker.visit_old(value);
            }
            if let Some(place) = (object.shape & DICT_FLAG != 0)
                .then(|| (object.shape & !DICT_FLAG).wrapping_sub(base.dicts))
                .and_then(|young| dict_places.get_mut(young as usize))
            {
                *place = 1;
                refers = true;
            }
            // The runs of an old record that grew, or that begin where the old cells end.
            if object.slots + object.slot_cap() > base.slots || object.slots >= base.slots {
                // A borrowed run has no capacity.
                let slot_cap = match object.slot_cap() {
                    0 => self.slot_count(object),
                    capacity => capacity,
                };
                slot_runs.mark(object.slots, slot_cap);
                refers |= object.slots >= base.slots;
                let from = object.slots.max(base.slots) as usize;
                let end = (object.slots + slot_cap).max(base.slots) as usize;
                for &value in &self.slots[from..end] {
                    marker.value(value);
                }
            }
            let has_words = object.kind.has_words();
            let (first, elem_end) = (object.elems, object.elems + object.elem_cap());
            if has_words {
                if elem_end > base.words && object.elem_cap() != 0 {
                    word_runs.mark(first, object.elem_cap());
                    refers |= first >= base.words;
                }
            } else if elem_end > base.elems && object.elem_cap() != 0 {
                elem_runs.mark(first, object.elem_cap());
                refers |= first >= base.elems;
                let from = first.max(base.elems) as usize;
                for &value in &self.elems[from..elem_end as usize] {
                    marker.value(value);
                }
            }
            if refers {
                note(&mut old.objects, index)?;
            }
        }
        for (index, env) in self.envs[..base.envs as usize].iter().enumerate() {
            let mut refers = marker.covers(env.parent);
            if refers {
                marker.handle(env.parent);
            }
            refers |= env.size <= 1 && marker.visit_old(env.binding);
            if refers {
                note(&mut old.envs, index)?;
            }
        }
        // Most old cells refer to nothing new, which the lower halves of their bits tell for many
        // at once. The parts have a fixed size for the compiler to use vector instructions.
        let least = base.objects.min(base.strings);
        let maybe_new = |value: Value| value.bits() as u32 >= least;
        for (cells, list) in [
            (&self.slots[..base.slots as usize], &mut old.slots),
            (&self.elems[..base.elems as usize], &mut old.elems),
        ] {
            const PART: usize = 32;
            for (part, values) in cells.chunks(PART).enumerate() {
                if let Ok(values) = <&[Value; PART]>::try_from(values) {
                    let found = values
                        .iter()
                        .fold(0, |any, &value| any | u32::from(maybe_new(value)));
                    if found == 0 {
                        continue;
                    }
                }
                for (index, &value) in values.iter().enumerate() {
                    if maybe_new(value) && marker.visit_old(value) {
                        note(list, part * PART + index)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Notes that a weak reference to a symbol may exist, so that collections look for the
    /// symbols that are alive.
    pub(crate) fn note_weak_symbol(&mut self) {
        self.weak_symbols = true;
    }

    /// The symbols that live whatever the heap refers to, with room for the others.
    fn live_symbols(&mut self, roots: &mut dyn Roots) -> HeapResult<LiveSymbols> {
        let count = self.atoms.count();
        let mut symbols = LiveSymbols {
            names: LiveNames {
                atoms: self.filled_scratch(count, false)?,
                shapes: self.filled_scratch(self.shapes.len(), false)?,
            },
            pending: Vec::new(),
            waiters: self.filled_scratch(count, NO_OBJECT)?,
        };
        self.reserve_scratch(&mut symbols.pending, count)?;
        roots.visit_names(&mut symbols.names);
        for atom in self.atoms.registry.values() {
            symbols.names.atom(*atom);
        }
        // From here on this says whether the keys of a shape are marked.
        symbols.names.shapes.fill(false);
        let certain = KNOWN.max(self.held.names.atoms as usize);
        symbols.names.atoms[..certain.min(count)].fill(true);
        Ok(symbols)
    }

    /// Marks the property keys of a live object.
    fn mark_keys(&self, object: &Object, symbols: &mut LiveSymbols) {
        if object.shape & DICT_FLAG != 0 {
            if let Some(dict) = self.dicts.get((object.shape & !DICT_FLAG) as usize) {
                dict.entries().for_each(|(key, _)| symbols.atom(key));
            }
            return;
        }
        let mut shape = object.shape;
        while shape != ROOT_SHAPE {
            let (Some(marked), Some(node)) = (
                symbols.names.shapes.get_mut(shape as usize),
                self.shapes.get(shape as usize),
            ) else {
                return;
            };
            if core::mem::replace(marked, true) {
                return;
            }
            symbols.atom(node.key);
            shape = node.parent;
        }
    }

    /// Bytes of the names and shapes.
    fn name_bytes(&self) -> usize {
        self.atoms.bytes + vec_bytes(&self.shapes) + vec_bytes(&self.shape_index.places)
    }

    /// Frees the names and shapes that nothing uses, given the bytes in use before this
    /// collection. It reads every cell once more, so it happens only
    /// - when their number has doubled since the last time,
    /// - when they take a quarter of the heap and most of the other data has gone since then,
    /// - when they take an eighth of a heap that is half full, and a sixteenth of the limit has
    ///   been allocated since then, or
    /// - when the host asks for it.
    ///
    /// Without memory for that, all of them stay.
    fn sweep_names(&mut self, roots: &mut dyn Roots, used_before: usize) {
        self.allocated_since_sweep += used_before.saturating_sub(self.used_after_collection);
        let used = self.used_bytes();
        let count = self.atoms.live_count() + self.shapes.len() - self.free_shapes.len();
        let mut due = self.sweep_due || count > 2 * self.swept_names + 2048;
        if !due {
            let others = used - self.atoms.bytes - vec_bytes(&self.shapes);
            self.most_other_bytes = self.most_other_bytes.max(others);
            let shrunk = others < self.most_other_bytes / 2;
            let short = used > self.limit / 2 && self.allocated_since_sweep >= self.limit / 16;
            if shrunk || short {
                due = self.name_bytes() > used / if shrunk { 4 } else { 8 };
            }
        }
        if due && self.try_sweep_names(roots).is_ok() {
            self.sweep_due = false;
            self.allocated_since_sweep = 0;
            self.swept_names = self.atoms.live_count() + self.shapes.len() - self.free_shapes.len();
            self.most_other_bytes = self.used_bytes() - self.atoms.bytes - vec_bytes(&self.shapes);
        }
        self.used_after_collection = self.used_bytes();
    }

    /// Makes the next collection free every unused name.
    pub(crate) fn sweep_names_next(&mut self) {
        self.sweep_due = true;
    }

    fn try_sweep_names(&mut self, roots: &mut dyn Roots) -> HeapResult<()> {
        let shape_count = self.shapes.len();
        let mut names = LiveNames {
            atoms: self.filled_scratch(self.atoms.count(), false)?,
            shapes: self.filled_scratch(shape_count, false)?,
        };
        self.free_shapes
            .try_reserve(shape_count - self.free_shapes.len())
            .map_err(|_| Fault::OUT_OF_MEMORY)?;
        // ---- mark. A collection has just run, so every cell belongs to something alive.
        roots.visit_names(&mut names);
        // Native code may hold a name that nothing else uses any more. A free place stays free.
        for (live, kind) in names.atoms[KNOWN..]
            .iter_mut()
            .zip(&self.atoms.kinds)
            .take((self.held.names.atoms as usize).saturating_sub(KNOWN))
        {
            *live |= *kind != FREE;
        }
        for live in names
            .shapes
            .iter_mut()
            .take(self.held.names.shapes as usize)
        {
            *live = true;
        }
        for &free in &self.free_shapes {
            names.shapes[free as usize] = false;
        }
        for atom in self.atoms.registry.values() {
            names.atom(*atom);
        }
        for &value in self.slots.iter().chain(&self.elems) {
            names.value(value);
        }
        for env in &self.envs {
            if env.size <= 1 {
                names.value(env.binding);
            }
        }
        for object in &self.objects {
            names.shape(object.shape);
            // The collection has cleared the weak references to symbols that died.
            let value = object.kind.wrapped_value().or(object.kind.weak_target());
            if let Some(value) = value {
                names.value(value);
            }
        }
        for dict in &self.dicts {
            for (key, _) in dict.entries() {
                names.atom(key);
            }
        }
        names.shape(ROOT_SHAPE);
        // A shape needs the ones it extends. `visited` ones have theirs marked already.
        let mut visited = self.filled_scratch(shape_count, false)?;
        for index in 0..shape_count {
            let mut shape = index;
            while names.shapes.get(shape) == Some(&true) && visited.get(shape) == Some(&false) {
                visited[shape] = true;
                let Some(node) = self.shapes.get(shape) else {
                    break;
                };
                if shape != ROOT_SHAPE as usize {
                    names.atom(node.key);
                    names.shape(node.parent);
                    shape = node.parent as usize;
                }
            }
        }

        let dead = self.atoms.count_dead(&names.atoms);
        let more = dead.saturating_sub(self.atoms.free.len());
        self.atoms
            .free
            .try_reserve_exact(more)
            .map_err(|_| Fault::OUT_OF_MEMORY)?;

        // ---- commit: nothing below fails
        roots.forget_shapes(&names);
        self.forget_far_keys();
        self.free_shapes.clear();
        self.removal_shapes = 0;
        let last = names.shapes.iter().rposition(|live| *live).unwrap_or(0);
        self.shapes.truncate(last + 1);
        if self.shapes.capacity() / 2 > self.shapes.len() + 64 {
            self.shapes
                .shrink_to(self.shapes.len() + self.shapes.len() / 4);
        }
        for (index, shape) in self.shapes.iter_mut().enumerate() {
            if !names.has_shape(index as u32) {
                // A free place is not in the index.
                shape.shared = false;
                self.free_shapes.push(index as u32);
            }
        }
        let shared = self.shapes.iter().filter(|shape| shape.shared).count();
        let places = places_for(shared + shared / 8);
        if places < self.shape_index.places.len() {
            self.shape_index.places.truncate(places);
            self.shape_index.places.shrink_to_fit();
        }
        self.shape_index.fill(&self.shapes);
        self.free_shapes.reverse();
        if self.free_shapes.capacity() / 2 > self.free_shapes.len() + 64 {
            self.free_shapes.shrink_to_fit();
        }
        self.atoms.sweep(&names.atoms);
        self.accounted = self.recount();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weakref_target_clears_and_never_aliases_reused_object_index() {
        let mut heap = Heap::new(1 << 20);
        let target = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("target");
        let weak = heap
            .alloc_object(Value::NULL, Kind::weak_ref(Value::object(target)))
            .expect("weak ref");
        let mut roots = VecRoots(vec![Value::object(weak)]);
        heap.collect(&mut roots).expect("collect");
        assert_eq!(heap.stats().objects, 1);
        let weak = roots.0[0].as_object().expect("forwarded root");
        assert_eq!(
            heap.object(weak).expect("weak").kind.weak_target(),
            Some(Value::HOLE)
        );
        let replacement = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("reuse");
        assert_ne!(
            heap.object(weak).expect("weak").kind.weak_target(),
            Some(Value::object(replacement))
        );
    }

    #[test]
    fn live_weakref_target_follows_compaction() {
        let mut heap = Heap::new(1 << 20);
        heap.alloc_object(Value::NULL, Kind::Ordinary)
            .expect("garbage");
        let target = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("target");
        let weak = heap
            .alloc_object(Value::NULL, Kind::weak_ref(Value::object(target)))
            .expect("weak");
        let mut roots = VecRoots(vec![Value::object(weak), Value::object(target)]);
        for _ in 0..3 {
            heap.collect(&mut roots).expect("collect");
            let weak = roots.0[0].as_object().expect("weak");
            assert_eq!(
                heap.object(weak).expect("weak").kind.weak_target(),
                Some(roots.0[1])
            );
        }
    }

    #[test]
    fn registry_cells_trace_held_values_and_callback_but_not_target_or_token() {
        let mut heap = Heap::new(1 << 20);
        let target = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("target");
        let held = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("held");
        let token = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("token");
        let callback = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("callback");
        let cells = heap
            .alloc_object(Value::NULL, Kind::RegistryCells)
            .expect("cells");
        for (i, value) in [
            Value::object(target),
            Value::object(held),
            Value::object(token),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(heap.set_element(cells, i as u32, value).expect("cell"));
        }
        let registry = heap
            .alloc_object(
                Value::NULL,
                Kind::finalization_registry(Value::object(callback)),
            )
            .expect("registry");
        heap.add_property_with(registry, names::REGISTRY_CELLS, Value::object(cells), 0)
            .expect("private cells");
        let mut roots = VecRoots(vec![Value::object(registry)]);
        heap.collect(&mut roots).expect("collect");
        assert_eq!(
            heap.stats().objects,
            4,
            "registry, cells, callback and held"
        );
        let registry = roots.0[0].as_object().expect("registry");
        let record = *heap.object(registry).expect("record");
        let cells = heap
            .get_own(registry, names::REGISTRY_CELLS)
            .expect("slot")
            .expect("cells")
            .as_object()
            .expect("object");
        assert!(
            record
                .kind
                .cleanup_callback()
                .unwrap()
                .as_object()
                .is_some()
        );
        let cells = heap.object(cells).expect("cells");
        // Public element lookup hides the internal HOLE sentinel as a missing entry.
        // Verify both the observable absence and the physical cleared slot: the
        // latter protects against dangling pre-compaction object indices.
        assert!(cells.elem_len >= 3);
        assert_eq!(heap.element(cells, 0).expect("target"), None);
        assert_eq!(heap.elems[cells.elems as usize], Value::HOLE);
        assert!(
            heap.element(cells, 1)
                .expect("held")
                .unwrap()
                .as_object()
                .is_some()
        );
        assert_eq!(
            heap.element(cells, 2).expect("token"),
            Some(Value::UNDEFINED)
        );
    }

    #[test]
    fn weakmap_value_backreference_does_not_keep_key_alive() {
        let mut heap = Heap::new(1 << 20);
        let key = heap.alloc_object(Value::NULL, Kind::Ordinary).expect("key");
        let value = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("value");
        let back = heap.intern_str("back").expect("name");
        heap.add_property_with(value, back, Value::object(key), 0)
            .expect("backreference");
        let entries = heap
            .alloc_object(Value::NULL, Kind::WeakMapEntries)
            .expect("entries");
        for (index, item) in [
            Value::object(key),
            Value::object(value),
            Value::number(-1.0),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                heap.set_element(entries, index as u32, item)
                    .expect("entry")
            );
        }
        let owner = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("owner");
        heap.add_property_with(owner, names::COLLECTION, Value::object(entries), 0)
            .expect("entries slot");
        let mut roots = VecRoots(vec![Value::object(owner)]);
        heap.collect(&mut roots).expect("collect");
        assert_eq!(heap.stats().objects, 2);
        let owner = roots.0[0].as_object().expect("owner");
        let entries = heap
            .get_own(owner, names::COLLECTION)
            .expect("slot")
            .unwrap()
            .as_object()
            .unwrap();
        let record = heap.object(entries).expect("entries");
        assert!(record.elem_len >= 3);
        assert_eq!(heap.element(record, 0).expect("key"), None);
        assert_eq!(heap.elems[record.elems as usize], Value::HOLE);
        assert_eq!(
            heap.element(record, 1).expect("value"),
            Some(Value::UNDEFINED)
        );
    }

    #[test]
    fn ephemeron_values_activate_transitive_weakmap_keys() {
        let mut heap = Heap::new(1 << 20);
        let first_key = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("key1");
        let next_key = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("key2");
        let first_value = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("value1");
        let next_value = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("value2");
        let next = heap.intern_str("next").expect("name");
        heap.add_property_with(first_value, next, Value::object(next_key), 0)
            .expect("transitive key");
        let entries = heap
            .alloc_object(Value::NULL, Kind::WeakMapEntries)
            .expect("entries");
        for (index, item) in [
            Value::object(next_key),
            Value::object(next_value),
            Value::number(-1.0),
            Value::object(first_key),
            Value::object(first_value),
            Value::number(-1.0),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                heap.set_element(entries, index as u32, item)
                    .expect("entry")
            );
        }
        let mut roots = VecRoots(vec![Value::object(entries), Value::object(first_key)]);
        heap.collect(&mut roots).expect("ephemeron fixpoint");
        assert_eq!(heap.stats().objects, 5);
        let record = heap.object(roots.0[0].as_object().unwrap()).unwrap();
        for index in [0, 1, 3, 4] {
            assert!(
                heap.element(record, index)
                    .unwrap()
                    .unwrap()
                    .as_object()
                    .is_some()
            );
        }
    }

    #[test]
    fn weakset_member_is_not_a_gc_root() {
        let mut heap = Heap::new(1 << 20);
        let member = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("member");
        let entries = heap
            .alloc_object(Value::NULL, Kind::WeakSetEntries)
            .expect("entries");
        assert!(
            heap.set_element(entries, 0, Value::object(member))
                .expect("member entry")
        );
        assert!(
            heap.set_element(entries, 1, Value::UNDEFINED)
                .expect("value")
        );
        assert!(
            heap.set_element(entries, 2, Value::number(-1.0))
                .expect("link")
        );
        let mut roots = VecRoots(vec![Value::object(entries)]);
        heap.collect(&mut roots).expect("collect");
        assert_eq!(heap.stats().objects, 1);
        let entries = roots.0[0].as_object().expect("entries");
        let record = heap.object(entries).expect("entries");
        assert!(record.elem_len >= 3);
        assert_eq!(heap.element(record, 0).expect("member"), None);
        assert_eq!(heap.elems[record.elems as usize], Value::HOLE);
    }

    #[test]
    fn weak_ephemeron_scratch_failures_do_not_partially_clear_handles() {
        let setup = || {
            let mut heap = Heap::new(1 << 20);
            let key = heap.alloc_object(Value::NULL, Kind::Ordinary).expect("key");
            let value = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("value");
            let entries = heap
                .alloc_object(Value::NULL, Kind::WeakMapEntries)
                .expect("entries");
            for (i, item) in [
                Value::object(key),
                Value::object(value),
                Value::number(-1.0),
            ]
            .into_iter()
            .enumerate()
            {
                assert!(heap.set_element(entries, i as u32, item).expect("entry"));
            }
            let weak = heap
                .alloc_object(Value::NULL, Kind::weak_ref(Value::object(key)))
                .expect("weak");
            (
                heap,
                VecRoots(vec![Value::object(entries), Value::object(weak)]),
            )
        };
        let (mut counted, mut roots) = setup();
        counted.fail_scratch_after = Some(usize::MAX);
        counted.collect(&mut roots).expect("count collection");
        let reservations = usize::MAX - counted.fail_scratch_after.unwrap();
        assert!(reservations > 10);
        for failing in 0..reservations {
            let (mut heap, mut roots) = setup();
            let before = heap.stats();
            let original_roots = roots.0.clone();
            heap.fail_scratch_after = Some(failing);
            assert_eq!(heap.collect(&mut roots), Err(Fault::OUT_OF_MEMORY));
            assert_eq!(heap.stats().objects, before.objects);
            assert_eq!(roots.0, original_roots);
            assert_eq!(heap.accounted, heap.recount());
            let weak = roots.0[1].as_object().unwrap();
            assert!(
                heap.object(weak)
                    .unwrap()
                    .kind
                    .weak_target()
                    .unwrap()
                    .as_object()
                    .is_some()
            );
            let entries = heap.object(roots.0[0].as_object().unwrap()).unwrap();
            assert!(
                heap.element(entries, 0)
                    .unwrap()
                    .unwrap()
                    .as_object()
                    .is_some()
            );
            heap.fail_scratch_after = None;
            heap.collect(&mut roots).expect("retry");
            let weak = roots.0[1].as_object().unwrap();
            assert_eq!(
                heap.object(weak).unwrap().kind.weak_target(),
                Some(Value::HOLE)
            );
        }
    }

    /// The growth predictions charge exactly what std's tables then allocate, so a change in
    /// std's table policy fails here instead of drifting the accounting silently.
    #[test]
    fn table_growth_predictions_match_std() {
        use crate::string::IdMap;
        const ENTRY_BYTES: usize = core::mem::size_of::<(u64, u32)>();
        let mut transitions: IdMap<u64, u32> = IdMap::default();
        for key in 0..5000 {
            let predicted =
                table_bytes_after_insert(transitions.len(), transitions.capacity(), ENTRY_BYTES);
            transitions.try_reserve(1).expect("reserve transition");
            transitions.insert(u64::from(key), key);
            assert_eq!(
                table_bytes(transitions.capacity(), ENTRY_BYTES),
                predicted,
                "transition key {key}"
            );
        }
        for count in 0..2000 {
            let mut map: IdMap<u64, u32> = IdMap::default();
            map.try_reserve(count).expect("reserve");
            assert_eq!(
                table_bytes(map.capacity(), ENTRY_BYTES),
                layout_bytes(buckets_for(count), ENTRY_BYTES),
                "count {count}"
            );
        }
        let mut atoms = AtomTable::new();
        for index in 0..5000 {
            let name = JsStr::from_str_lossless(&format!("name{index}"));
            let cost = atoms.cost(&name, usize::MAX);
            let before = atoms.bytes();
            atoms.intern_within(name, usize::MAX).expect("intern");
            assert_eq!(atoms.bytes() - before, cost, "atom {index}");
        }
    }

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
    fn non_default_descriptor_layouts_share_shapes_without_dictionaries() {
        let mut heap = Heap::new(1 << 22);
        let length = names::LENGTH;
        let name = names::NAME;
        let mut objects = Vec::new();
        for _ in 0..1000 {
            let object = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("object");
            heap.add_property_with(object, length, Value::number(1.0), ATTR_CONFIGURABLE)
                .expect("length");
            heap.add_property_with(object, name, Value::UNDEFINED, ATTR_CONFIGURABLE)
                .expect("name");
            objects.push(object);
        }
        let shared = heap.object(objects[0]).expect("first").shape;
        assert!(Heap::cacheable_shape(shared));
        assert!(
            objects
                .iter()
                .all(|&obj| heap.object(obj).expect("object").shape == shared)
        );
        assert_eq!(heap.shapes.len(), 3, "one shared prefix per property");
        assert_eq!(heap.dicts.len(), 0, "no private dictionary per closure");
        assert_eq!(
            heap.own_property(heap.object(objects[10]).expect("object"), length),
            Some((0, ATTR_CONFIGURABLE))
        );
        assert_eq!(
            heap.own_named(heap.object(objects[10]).expect("object"))
                .expect("keys"),
            vec![(length, ATTR_CONFIGURABLE), (name, ATTR_CONFIGURABLE)]
        );

        // Redefinition is object-local and must retain unchanged descriptor flags.
        heap.set_attributes(objects[0], name, ATTR_DEFAULT)
            .expect("reconfigure");
        assert!(!Heap::cacheable_shape(
            heap.object(objects[0]).expect("first").shape
        ));
        assert_eq!(heap.dicts.len(), 1);
        assert_eq!(
            heap.own_property(heap.object(objects[0]).expect("first"), length),
            Some((0, ATTR_CONFIGURABLE))
        );
        assert_eq!(
            heap.own_property(heap.object(objects[0]).expect("first"), name),
            Some((1, ATTR_DEFAULT))
        );
        assert_eq!(
            heap.own_property(heap.object(objects[1]).expect("second"), name),
            Some((1, ATTR_CONFIGURABLE))
        );
    }

    #[test]
    fn descriptor_flags_are_part_of_shared_shape_transition_identity() {
        let mut heap = Heap::new(1 << 20);
        let key = heap.intern_str("property").expect("intern");
        let variants = [ATTR_DEFAULT, ATTR_CONFIGURABLE, ATTR_WRITABLE, 0];
        let mut shapes = Vec::new();
        for attrs in variants {
            let object = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("object");
            heap.add_property_with(object, key, Value::number(7.0), attrs)
                .expect("property");
            let record = heap.object(object).expect("record");
            assert_eq!(heap.own_property(record, key), Some((0, attrs)));
            shapes.push(record.shape);
        }
        shapes.sort_unstable();
        shapes.dedup();
        assert_eq!(shapes.len(), variants.len());
        assert_eq!(heap.dicts.len(), 0);
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn predefined_property_names_need_no_new_allocation() {
        let mut heap = Heap::new(1 << 20);
        let before = heap.used_bytes();
        for (index, name) in names::PREDEFINED.iter().enumerate() {
            assert_eq!(
                heap.intern_str(name).expect("predefined"),
                Atom(index as u32)
            );
        }
        assert_eq!(heap.used_bytes(), before);
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn indexed_named_key_guard_scans_shapes_and_dictionaries_without_allocating() {
        let mut heap = Heap::new(1 << 20);
        let object = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("object");
        assert!(!heap.has_named_properties(heap.object(object).expect("empty")));
        let text = heap.intern_str("other").expect("name");
        heap.add_property_with(object, text, Value::number(1.0), ATTR_DEFAULT)
            .expect("ordinary name");
        assert!(heap.has_named_properties(heap.object(object).expect("shape")));
        assert!(
            !heap
                .has_indexed_named_property(heap.object(object).expect("shape"))
                .expect("shape scan")
        );

        let index = heap.intern_str("27").expect("numeric name");
        heap.add_property_with(object, index, Value::number(2.0), ATTR_DEFAULT)
            .expect("numeric property");
        assert!(
            heap.has_indexed_named_property(heap.object(object).expect("shape"))
                .expect("shape scan")
        );
        heap.convert_to_dictionary(object)
            .expect("dictionary conversion");
        assert!(
            heap.has_indexed_named_property(heap.object(object).expect("dictionary"))
                .expect("dictionary scan")
        );
        assert!(heap.remove_property(object, index).expect("delete"));
        assert!(
            !heap
                .has_indexed_named_property(heap.object(object).expect("dictionary"))
                .expect("dictionary scan")
        );
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn vector_reservation_rejects_capacity_arithmetic_overflow() {
        let mut items: Vec<[u8; 32]> = Vec::new();
        assert_eq!(
            reserve(&mut items, usize::MAX / 4, 0, usize::MAX),
            Err(Fault::OUT_OF_MEMORY),
        );
        assert!(items.is_empty());
        assert_eq!(
            reserve(&mut items, 8, usize::MAX - 64, usize::MAX),
            Err(Fault::OUT_OF_MEMORY),
        );
    }

    #[test]
    fn native_function_property_runs_start_with_two_slots_and_grow_safely() {
        let mut heap = Heap::new(1 << 20);
        let native = heap
            .alloc_object(Value::NULL, Kind::Native(0, 0))
            .expect("native");
        heap.add_property_with(native, names::LENGTH, Value::number(1.0), ATTR_CONFIGURABLE)
            .expect("length");
        heap.add_property_with(native, names::NAME, Value::number(2.0), ATTR_CONFIGURABLE)
            .expect("name");
        assert_eq!(heap.object(native).expect("native").slot_cap(), 2);

        let extra = heap.intern_str("extra").expect("extra atom");
        heap.add_property_with(native, extra, Value::number(3.0), ATTR_DEFAULT)
            .expect("grow");
        let record = heap.object(native).expect("grown native");
        assert_eq!(record.slot_cap(), 4);
        assert_eq!(
            heap.get_own(native, names::LENGTH).expect("length"),
            Some(Value::number(1.0))
        );
        assert_eq!(
            heap.get_own(native, names::NAME).expect("name"),
            Some(Value::number(2.0))
        );
        assert_eq!(
            heap.get_own(native, extra).expect("extra"),
            Some(Value::number(3.0))
        );
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn script_closures_start_with_two_slots_and_grow_after_compaction() {
        let mut heap = Heap::new(1 << 20);
        let closure = heap
            .alloc_object(
                Value::NULL,
                Kind::Closure {
                    code: 0,
                    env: NO_OBJECT,
                },
            )
            .expect("closure");
        heap.add_property_with(
            closure,
            names::LENGTH,
            Value::number(2.0),
            ATTR_CONFIGURABLE,
        )
        .expect("length");
        heap.add_property_with(closure, names::NAME, Value::UNDEFINED, ATTR_CONFIGURABLE)
            .expect("name");
        assert_eq!(heap.object(closure).expect("closure").slot_cap(), 2);
        let mut roots = VecRoots(vec![Value::object(closure)]);
        heap.collect(&mut roots).expect("compact");
        let closure = roots.0[0].as_object().expect("forwarded closure");
        assert_eq!(heap.object(closure).expect("closure").slot_cap(), 2);

        let custom = heap.intern_str("custom").expect("atom");
        heap.add_property_with(closure, custom, Value::number(3.0), ATTR_DEFAULT)
            .expect("extend closure");
        assert_eq!(heap.object(closure).expect("closure").slot_cap(), 4);
        assert_eq!(
            heap.get_own(closure, names::LENGTH).expect("length"),
            Some(Value::number(2.0))
        );
        assert_eq!(
            heap.get_own(closure, custom).expect("custom"),
            Some(Value::number(3.0))
        );
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn script_closures_reuse_standard_shape_with_independent_values() {
        let mut heap = Heap::new(1 << 20);
        let first = heap
            .alloc_object(
                Value::NULL,
                Kind::Closure {
                    code: 0,
                    env: NO_OBJECT,
                },
            )
            .expect("first");
        heap.add_property_with(first, names::LENGTH, Value::number(1.0), ATTR_CONFIGURABLE)
            .expect("length");
        heap.add_property_with(first, names::NAME, Value::number(2.0), ATTR_CONFIGURABLE)
            .expect("name");
        let shape = heap.object(first).expect("shape").shape;
        let second = heap
            .alloc_object(
                Value::NULL,
                Kind::Closure {
                    code: 0,
                    env: NO_OBJECT,
                },
            )
            .expect("second");
        let slots_before = heap.slots.len();
        heap.initialize_closure_function(second, shape, Value::number(3.0), Value::number(4.0))
            .expect("shared layout");
        assert_eq!(heap.slots.len(), slots_before + 2);
        assert_eq!(heap.accounted, heap.recount());
        assert_eq!(heap.object(second).expect("shape").shape, shape);
        assert_eq!(heap.object(second).expect("slots").slot_cap(), 2);
        assert_eq!(
            heap.get_own(first, names::LENGTH).expect("first length"),
            Some(Value::number(1.0))
        );
        assert_eq!(
            heap.get_own(second, names::LENGTH).expect("second length"),
            Some(Value::number(3.0))
        );
        assert_eq!(
            heap.get_own(second, names::NAME).expect("second name"),
            Some(Value::number(4.0))
        );
        let third = heap
            .alloc_closure_with_shape(
                Value::NULL,
                0,
                NO_OBJECT,
                shape,
                Value::number(6.0),
                Value::number(7.0),
            )
            .expect("fused closure factory");
        assert_eq!(heap.object(third).expect("third shape").shape, shape);
        assert_eq!(
            heap.get_own(third, names::LENGTH).expect("third length"),
            Some(Value::number(6.0))
        );
        let extra = heap.intern_str("extra").expect("atom");
        heap.add_property_with(second, extra, Value::number(5.0), ATTR_DEFAULT)
            .expect("later property");
        assert_eq!(heap.get_own(first, extra).expect("independent"), None);
        let mut roots = VecRoots(vec![
            Value::object(first),
            Value::object(second),
            Value::object(third),
        ]);
        heap.collect(&mut roots).expect("compact");
        let first = roots.0[0].as_object().expect("first survived");
        let second = roots.0[1].as_object().expect("second survived");
        let third = roots.0[2].as_object().expect("third survived");
        assert_eq!(
            heap.get_own(first, names::NAME).expect("first name"),
            Some(Value::number(2.0))
        );
        assert_eq!(
            heap.get_own(second, extra).expect("later property"),
            Some(Value::number(5.0))
        );
        assert_eq!(
            heap.get_own(third, names::NAME).expect("third name"),
            Some(Value::number(7.0))
        );
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn builtin_function_shape_can_be_shared_without_repeated_transitions() {
        let mut heap = Heap::new(1 << 20);
        let first = heap
            .alloc_object(Value::NULL, Kind::Native(1, 0))
            .expect("first");
        heap.add_property_with(first, names::LENGTH, Value::number(1.0), ATTR_CONFIGURABLE)
            .expect("length");
        heap.add_property_with(first, names::NAME, Value::number(2.0), ATTR_CONFIGURABLE)
            .expect("name");
        let shape = heap.object(first).expect("shape").shape;

        let next = heap
            .alloc_object(Value::NULL, Kind::Native(2, 0))
            .expect("second");
        let slots_before = heap.slots.len();
        heap.initialize_builtin_function(next, shape, Value::number(3.0), Value::number(4.0))
            .expect("shared shape");
        assert_eq!(heap.slots.len(), slots_before + 2);
        assert_eq!(heap.accounted, heap.recount());
        assert_eq!(heap.object(next).expect("second").shape, shape);
        assert_eq!(heap.object(next).expect("second").slot_cap(), 2);
        assert_eq!(
            heap.get_own(next, names::LENGTH).expect("length"),
            Some(Value::number(3.0))
        );
        assert_eq!(
            heap.get_own(next, names::NAME).expect("name"),
            Some(Value::number(4.0))
        );
        assert_eq!(
            heap.get_own(first, names::LENGTH).expect("original"),
            Some(Value::number(1.0))
        );

        let extra = heap.intern_str("extra").expect("atom");
        heap.add_property_with(next, extra, Value::number(5.0), ATTR_DEFAULT)
            .expect("extend second");
        assert_eq!(
            heap.get_own(next, extra).expect("extra"),
            Some(Value::number(5.0))
        );
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn dense_present_slots_bypass_argument_mapping_without_exposing_holes() {
        let mut heap = Heap::new(1 << 20);
        for kind in [Kind::Array, Kind::Ordinary] {
            let array = heap.alloc_object(Value::NULL, kind).expect("object");
            heap.set_element(array, 3, Value::number(42.0))
                .expect("element");
            let object = heap.object(array).expect("object");
            assert_eq!(heap.element(object, 0).expect("hole"), None);
            assert_eq!(heap.element(object, 2).expect("hole"), None);
            assert_eq!(
                heap.element(object, 3).expect("present"),
                Some(Value::number(42.0))
            );
            assert_eq!(heap.element(object, 4).expect("out of bounds"), None);
        }
    }

    #[test]
    fn preallocated_dense_arrays_avoid_intermediate_element_runs() {
        let mut heap = Heap::new(1 << 20);
        let array = heap.alloc_object(Value::NULL, Kind::Array).expect("array");
        heap.reserve_element_capacity(array, 17).expect("reserve");
        let start = heap.object(array).expect("array").elems;
        for index in 0..17 {
            assert!(
                heap.set_element(array, index, Value::number(f64::from(index)))
                    .expect("element")
            );
        }
        let object = heap.object(array).expect("array");
        assert_eq!(object.elems, start, "no intermediate copied runs");
        assert_eq!(object.elem_cap(), 17);
        assert_eq!(object.elem_len, 17);
        for index in 0..17 {
            assert_eq!(
                heap.element(object, index).expect("element"),
                Some(Value::number(f64::from(index)))
            );
        }
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn tail_property_growth_reuses_its_slot_run() {
        let mut heap = Heap::new(1 << 20);
        let object = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("object");
        let keys: Vec<_> = (0..12)
            .map(|i| heap.intern_str(&format!("tail{i}")).expect("atom"))
            .collect();
        for (i, &key) in keys.iter().enumerate() {
            heap.add_property(object, key, Value::number(i as f64))
                .expect("add");
            let record = heap.object(object).expect("object");
            assert_eq!(record.slots, 0, "the tail run must stay in place");
            assert_eq!(heap.slots.len(), record.slot_cap() as usize);
        }
        for (i, &key) in keys.iter().enumerate() {
            assert_eq!(
                heap.get_own(object, key).expect("read"),
                Some(Value::number(i as f64))
            );
        }
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn interleaved_property_growth_copies_only_the_non_tail_run() {
        let mut heap = Heap::new(1 << 20);
        let first = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("first");
        let second = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("second");
        let keys: Vec<_> = (0..20)
            .map(|i| heap.intern_str(&format!("item{i}")).expect("atom"))
            .collect();
        for (i, &key) in keys.iter().take(12).enumerate() {
            heap.add_property(first, key, Value::number(i as f64))
                .expect("first add");
        }
        let before = heap.object(first).expect("first").slots;
        let other_key = heap.intern_str("other").expect("atom");
        heap.add_property(second, other_key, Value::number(99.0))
            .expect("second add");
        for (i, &key) in keys.iter().enumerate().skip(12) {
            heap.add_property(first, key, Value::number(i as f64))
                .expect("non-tail add");
        }
        assert_ne!(heap.object(first).expect("first").slots, before);
        assert_eq!(
            heap.get_own(second, other_key).expect("second read"),
            Some(Value::number(99.0))
        );
        let mut roots = VecRoots(vec![Value::object(first), Value::object(second)]);
        heap.collect(&mut roots).expect("compact");
        let first = roots.0[0].as_object().expect("first root");
        let second = roots.0[1].as_object().expect("second root");
        for (i, &key) in keys.iter().enumerate() {
            assert_eq!(
                heap.get_own(first, key).expect("first read"),
                Some(Value::number(i as f64))
            );
        }
        assert_eq!(
            heap.get_own(second, other_key).expect("second read"),
            Some(Value::number(99.0))
        );
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn tail_dense_array_growth_does_not_abandon_prior_runs() {
        let mut heap = Heap::new(1 << 20);
        let array = heap.alloc_object(Value::NULL, Kind::Array).expect("array");
        for index in 0..1024u32 {
            heap.set_element(array, index, Value::number(f64::from(index)))
                .expect("append");
        }
        let record = *heap.object(array).expect("array");
        assert_eq!(record.elems, 0);
        assert_eq!(record.elem_len, 1024);
        assert_eq!(
            heap.elems.len(),
            record.elem_cap() as usize,
            "tail growth must not leave inaccessible dense runs"
        );
        for index in [0, 1, 7, 127, 511, 1023] {
            assert_eq!(
                heap.element(&record, index).expect("read"),
                Some(Value::number(f64::from(index)))
            );
        }
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn interleaved_arrays_use_distinct_runs_without_overwriting_each_other() {
        let mut heap = Heap::new(1 << 20);
        let a = heap.alloc_object(Value::NULL, Kind::Array).expect("a");
        heap.set_element(a, 0, Value::number(13.0)).expect("a 0");
        let b = heap.alloc_object(Value::NULL, Kind::Array).expect("b");
        heap.set_element(b, 0, Value::number(29.0)).expect("b 0");
        for index in 1..100u32 {
            heap.set_element(a, index, Value::number(f64::from(index)))
                .expect("grow a");
        }
        assert_eq!(
            heap.element(heap.object(b).expect("b"), 0).expect("read b"),
            Some(Value::number(29.0))
        );
        assert_eq!(
            heap.element(heap.object(a).expect("a"), 0).expect("read a"),
            Some(Value::number(13.0))
        );
        assert_eq!(heap.accounted, heap.recount());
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

    /// Removing and re-adding dictionary properties keeps the accounting exact: removal leaves
    /// no tombstone that would make a later insertion grow past what it charged.
    #[test]
    fn dictionary_removals_keep_the_accounting_exact() {
        for size in 40..200 {
            let mut heap = Heap::new(1 << 22);
            let object = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("alloc");
            let keys: Vec<Atom> = (0..size)
                .map(|index| heap.intern_str(&format!("k{index}")).expect("intern"))
                .collect();
            for (index, &key) in keys.iter().enumerate() {
                heap.add_property(object, key, Value::number(index as f64))
                    .expect("add");
            }
            for &key in &keys {
                assert!(heap.remove_property(object, key).expect("remove"));
                heap.add_property(object, key, Value::TRUE).expect("re-add");
                assert_eq!(heap.accounted, heap.recount(), "size {size}");
            }
            for &key in &keys {
                assert_eq!(heap.get_own(object, key).expect("get"), Some(Value::TRUE));
            }
        }
    }

    /// Random additions, deletions and collections give the same properties in the same order as
    /// a plain list, and the gaps never outnumber the properties by much.
    #[test]
    fn dictionary_gaps_keep_order_and_accounting() {
        let mut random = 12345_u32;
        let mut next = |below: u32| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random % below
        };
        for range in [3, 20, 90, 400, 3000] {
            let mut heap = Heap::new(1 << 24);
            let object = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("alloc");
            let mut roots = VecRoots(vec![Value::object(object)]);
            let mut model: Vec<(u32, u32)> = Vec::new();
            for step in 0..6000 {
                let object = roots.0[0].as_object().expect("object");
                let number = next(range);
                let key = heap.intern_str(&format!("k{number}")).expect("intern");
                let place = model.iter().position(|&(key, _)| key == number);
                // Whole phases of mostly adding and mostly deleting.
                if next(10) < if step / 1000 % 2 == 0 { 2 } else { 8 } {
                    let removed = heap.remove_property(object, key).expect("remove");
                    assert_eq!(removed, place.is_some());
                    if let Some(place) = place {
                        model.remove(place);
                    }
                } else if place.is_none() {
                    heap.add_property(object, key, Value::number(f64::from(step)))
                        .expect("add");
                    model.push((number, step));
                }
                assert_eq!(heap.accounted, heap.recount(), "step {step}");
                if step % 500 == 499 {
                    heap.sweep_names_next();
                    heap.collect(&mut roots).expect("collect");
                }
                if step % 50 == 0 || range < 90 {
                    let object = *heap
                        .object(roots.0[0].as_object().expect("object"))
                        .expect("record");
                    let slots = heap.slot_count(&object) as usize;
                    assert!(slots <= 2 * model.len() + 9, "{slots} slots");
                    let now: Vec<(String, f64)> = heap
                        .own_named(&object)
                        .expect("names")
                        .iter()
                        .map(|&(key, _)| {
                            let (slot, _) = heap.own_property(&object, key).expect("indexed");
                            let value = heap.slot_value(&object, slot).expect("value");
                            let name = heap.atoms.name(key).expect("name").to_rust_string();
                            (name, value.as_number().expect("number"))
                        })
                        .collect();
                    let expected: Vec<(String, f64)> = model
                        .iter()
                        .map(|&(key, value)| (format!("k{key}"), f64::from(value)))
                        .collect();
                    assert_eq!(now, expected, "step {step}");
                    assert_eq!(heap.has_named_properties(&object), !model.is_empty());
                }
            }
        }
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
        heap.collect(&mut roots).expect("collect");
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
        heap.collect(&mut roots).expect("collect");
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
        heap.collect(&mut VecRoots(roots)).expect("collect");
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

    /// A heap with ordinary objects, a dictionary, an array, environments, a rope and garbage,
    /// plus the roots that keep part of it alive.
    fn mixed_heap() -> (Heap, VecRoots) {
        let mut heap = Heap::new(64 << 20);
        let next = heap.intern_str("next").expect("intern");
        let mut head = Value::NULL;
        for index in 0..300 {
            let node = heap
                .alloc_object(Value::NULL, Kind::Ordinary)
                .expect("node");
            let text = heap
                .alloc_string(JsStr::from_str_lossless(&format!("node{index}")))
                .expect("string");
            heap.add_property(node, next, head).expect("next");
            let label = heap.intern_str("label").expect("intern");
            heap.add_property(node, label, Value::string(text))
                .expect("label");
            head = Value::object(node);
            // Garbage between live allocations.
            heap.alloc_object(Value::NULL, Kind::Ordinary)
                .expect("garbage");
            heap.alloc_string(JsStr::from_str_lossless("garbage"))
                .expect("garbage");
        }
        let dictionary = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("dict");
        for index in 0..100 {
            let key = heap.intern_str(&format!("d{index}")).expect("intern");
            heap.add_property(dictionary, key, Value::number(f64::from(index)))
                .expect("dict property");
        }
        let array = heap.alloc_object(Value::NULL, Kind::Array).expect("array");
        for index in 0..500 {
            heap.set_element(array, index, Value::number(f64::from(index)))
                .expect("element");
        }
        let outer = heap.alloc_env(NO_OBJECT, 2).expect("env");
        let inner = heap.alloc_env(outer.0, 1).expect("env");
        heap.env_set(outer, 1, Value::number(7.0))
            .expect("env slot");
        let closure = heap
            .alloc_object(
                Value::NULL,
                Kind::Closure {
                    code: 3,
                    env: inner.0,
                },
            )
            .expect("closure");
        let piece = heap
            .alloc_string(JsStr::from_str_lossless(&"r".repeat(80)))
            .expect("piece");
        let rope = heap.concat(piece, piece).expect("rope");
        let roots = VecRoots(vec![
            head,
            Value::object(dictionary),
            Value::object(array),
            Value::object(closure),
            Value::string(rope),
        ]);
        (heap, roots)
    }

    /// Reads back every root of `mixed_heap`, checking contents rather than handles.
    fn check_mixed_heap(heap: &mut Heap, roots: &VecRoots) {
        let next = heap
            .atoms
            .lookup(&JsStr::from_str_lossless("next"))
            .expect("atom");
        let label = heap
            .atoms
            .lookup(&JsStr::from_str_lossless("label"))
            .expect("atom");
        let mut node = roots.0[0];
        for index in (0..300).rev() {
            let object = node.as_object().expect("node");
            let text = heap.get_own(object, label).expect("get").expect("label");
            let text = heap.flat(text.as_string().expect("string")).expect("flat");
            assert_eq!(text.to_rust_string(), format!("node{index}"));
            node = heap.get_own(object, next).expect("get").expect("next");
        }
        assert!(node.is_null());
        let dictionary = roots.0[1].as_object().expect("dict");
        let key = heap
            .atoms
            .lookup(&JsStr::from_str_lossless("d77"))
            .expect("atom");
        assert_eq!(
            heap.get_own(dictionary, key).expect("get"),
            Some(Value::number(77.0))
        );
        let array = *heap
            .object(roots.0[2].as_object().expect("array"))
            .expect("array");
        assert_eq!(Heap::element_len(&array), 500);
        assert_eq!(
            heap.element(&array, 499).expect("element"),
            Some(Value::number(499.0))
        );
        let closure = *heap
            .object(roots.0[3].as_object().expect("closure"))
            .expect("closure");
        let Kind::Closure { code: 3, env } = closure.kind else {
            panic!("closure kind changed");
        };
        let outer = heap.env_parent(ObjRef(env)).expect("parent");
        assert_eq!(
            heap.env_get(ObjRef(outer), 1).expect("slot"),
            Value::number(7.0)
        );
        let rope = heap
            .flat(roots.0[4].as_string().expect("rope"))
            .expect("flat");
        assert_eq!(rope.to_rust_string(), "r".repeat(160));
    }

    #[test]
    fn capacities_survive_packing_beside_the_flags() {
        let near = |n: u32| [n - 1, n, n + 1];
        let cells = (0..5000).chain((12..32).flat_map(|bit| near(1 << bit)));
        for cells in cells {
            let capacity = capacity_for(cells).expect("capacity");
            assert!(
                capacity >= cells && capacity - cells <= cells / 512,
                "{cells}"
            );
            assert!(cells >= 1024 || capacity == cells);
            assert_eq!(capacity_for(capacity), Ok(capacity));
            assert_eq!(unpack_capacity(pack_capacity(capacity)), capacity);
            assert_eq!(
                unpack_capacity(pack_capacity(capacity) | CAP_FLAG),
                capacity
            );
            assert!(trimmed_capacity(capacity, cells) >= cells);
        }
        assert_eq!(capacity_for(u32::MAX), Err(Fault::OUT_OF_MEMORY));

        let mut heap = Heap::new(1 << 22);
        let handle = heap.alloc_object(Value::NULL, Kind::Array).expect("array");
        heap.object_mut(handle).expect("array").set_non_extensible();
        heap.reserve_element_capacity(handle, 5001).expect("run");
        let object = *heap.object(handle).expect("array");
        assert!(object.non_extensible() && !object.html_dda());
        assert_eq!(object.elem_cap(), 5008);
        assert_eq!(heap.elems.len(), 5008);
    }

    #[test]
    fn live_runs_slide_to_the_start_of_their_slab_in_order() {
        let mut slab: Vec<Value> = (0..400).map(|n| Value::number(f64::from(n))).collect();
        let mut runs = Runs {
            base: 0,
            words: vec![0; 7],
            before: vec![0; 7],
        };
        // Within a word, across words, covering whole words, up to the last cell, and empty.
        let live = [(3, 2), (60, 8), (100, 150), (250, 0), (399, 1)];
        for (start, len) in live {
            runs.mark(start, len);
            runs.mark(start, len);
        }
        assert_eq!(runs.plan(), 161);
        assert_eq!(
            live.map(|(start, _)| runs.forward(start)),
            [0, 2, 10, 0, 160]
        );
        runs.slide(&mut slab, |value| value);
        let kept: Vec<Value> = live
            .iter()
            .flat_map(|&(start, len)| (start..start + len).map(|n| Value::number(f64::from(n))))
            .collect();
        assert_eq!(slab, kept);
    }

    #[test]
    fn garbage_is_collected_before_the_limit_refuses_an_allocation() {
        // A third of the limit stays alive, so twice the live bytes would exceed the trigger.
        let limit = 1 << 20;
        let mut heap = Heap::new(limit);
        let mut roots = VecRoots(Vec::new());
        while heap.live_bytes() < limit * 2 / 5 {
            let object = heap.alloc_object(Value::NULL, Kind::Ordinary);
            roots.0.push(Value::object(object.expect("live object")));
        }
        heap.collect(&mut roots).expect("collection");
        let before = heap.stats().collections;
        for _ in 0..200_000 {
            heap.alloc_object(Value::NULL, Kind::Ordinary)
                .expect("garbage never fills the heap");
            if heap.take_allocated() && heap.above_threshold() {
                heap.collect(&mut roots).expect("collection");
            }
            debug_assert!(heap.used_bytes() <= limit);
        }
        let collections = heap.stats().collections - before;
        assert!((5..60).contains(&collections), "{collections} collections");
        assert_eq!(heap.accounted, heap.recount());
    }

    #[test]
    fn a_collection_that_cannot_reserve_scratch_leaves_the_heap_intact() {
        // Count the scratch reservations of one successful collection.
        let (mut heap, mut roots) = mixed_heap();
        heap.fail_scratch_after = Some(usize::MAX);
        heap.collect(&mut roots).expect("counting collection");
        let reservations = usize::MAX - heap.fail_scratch_after.expect("counter");
        assert!(reservations >= 10, "{reservations} reservations");

        for failing in 0..reservations {
            let (mut heap, mut roots) = mixed_heap();
            let before = heap.stats();
            let handles = roots.0.clone();
            heap.fail_scratch_after = Some(failing);
            assert_eq!(
                heap.collect(&mut roots),
                Err(Fault::OUT_OF_MEMORY),
                "reservation {failing}"
            );
            let after = heap.stats();
            assert_eq!(after.objects, before.objects, "reservation {failing}");
            assert_eq!(after.strings, before.strings, "reservation {failing}");
            assert_eq!(after.collections, before.collections);
            assert_eq!(after.collections_skipped, 1);
            assert_eq!(heap.accounted, heap.recount(), "reservation {failing}");
            assert_eq!(
                roots.0, handles,
                "roots were rewritten after a failed collection"
            );
            check_mixed_heap(&mut heap, &roots);

            heap.fail_scratch_after = None;
            heap.collect(&mut roots)
                .expect("collection after a failed one");
            assert!(
                heap.stats().objects < before.objects,
                "garbage was reclaimed"
            );
            check_mixed_heap(&mut heap, &roots);
        }
    }

    #[test]
    fn interning_is_charged_and_stops_exactly_at_the_limit() {
        let mut heap = Heap::new(1 << 20);
        heap.intern_str("makes room for more").expect("name");
        let name = JsStr::from_str_lossless("fits");
        heap.limit = heap.used_bytes() + heap.atoms.cost(&name, usize::MAX);
        let atom = heap.intern(name).expect("exact fit is accepted");
        assert_eq!(heap.used_bytes(), heap.limit);
        let before = heap.used_bytes();
        let other = "a name with bytes outside its record";
        assert_eq!(heap.intern_str(other), Err(Fault::OUT_OF_MEMORY));
        assert_eq!(heap.used_bytes(), before, "a rejected name records nothing");
        let other = JsStr::from_str_lossless(other);
        assert_eq!(heap.atoms.lookup(&other), None);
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
        assert!(matches!(heap.push_string(entry), Err(Fault::OUT_OF_MEMORY)));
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

#[cfg(test)]
mod lexical_clone_capacity_tests {
    use super::{Heap, Kind, NO_OBJECT, ObjRef, Roots, Value};

    #[test]
    fn one_slot_clones_preserve_independent_mutable_bindings_and_accounting() {
        let mut heap = Heap::new(16 * 1024 * 1024);
        let slots_before = heap.slots.len();
        let original = heap.alloc_env(NO_OBJECT, 1).expect("original");
        assert_eq!(heap.slots.len(), slots_before, "single binding is inline");
        heap.env_set(original, 0, Value::number(10.0))
            .expect("write");
        let mut clones = Vec::new();
        for i in 0..2_000 {
            let copy = heap.clone_env(original).expect("clone");
            heap.env_set(copy, 0, Value::number(f64::from(i)))
                .expect("independent write");
            clones.push(copy);
        }
        assert_eq!(heap.slots.len(), slots_before, "clones need no slot runs");
        for (i, copy) in clones.into_iter().enumerate() {
            assert_eq!(heap.env_get(copy, 0), Ok(Value::number(i as f64)));
        }
        assert_eq!(heap.env_get(original, 0), Ok(Value::number(10.0)));
        assert_eq!(heap.accounted, heap.recount(), "arena accounting");
    }

    struct TestRoots(Vec<Value>);

    impl Roots for TestRoots {
        fn visit(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
            for value in &mut self.0 {
                visitor(value);
            }
        }
    }

    #[test]
    fn inline_environment_values_are_forwarded_and_traced_by_gc() {
        let mut heap = Heap::new(1024 * 1024);
        heap.alloc_object(Value::NULL, Kind::Ordinary)
            .expect("dead object before live values");
        let held = heap
            .alloc_object(Value::NULL, Kind::Ordinary)
            .expect("held object");
        let env = heap.alloc_env(NO_OBJECT, 1).expect("environment");
        heap.env_set(env, 0, Value::object(held))
            .expect("capture object");
        let copy = heap.clone_env(env).expect("clone");
        let mut roots = TestRoots(vec![Value::object(env), Value::object(copy)]);
        heap.collect(&mut roots).expect("compaction");
        let original = roots.0[0].as_object().expect("forwarded environment");
        let clone = roots.0[1].as_object().expect("forwarded clone");
        let held = heap
            .env_get(original, 0)
            .expect("captured object survives")
            .as_object()
            .expect("object value");
        assert!(matches!(
            heap.object(held).expect("reachable").kind,
            Kind::Ordinary
        ));
        assert_eq!(heap.env_get(clone, 0), Ok(Value::object(held)));
        heap.env_set(original, 0, Value::number(3.0))
            .expect("independent post-GC write");
        assert_eq!(heap.env_get(clone, 0), Ok(Value::object(held)));
        assert_eq!(heap.accounted, heap.recount(), "compacted accounting");
    }

    #[test]
    fn inline_environment_parent_chain_survives_compaction() {
        let mut heap = Heap::new(1024 * 1024);
        let outer = heap.alloc_env(NO_OBJECT, 1).expect("outer");
        heap.env_set(outer, 0, Value::number(43.0))
            .expect("outer value");
        let inner = heap.alloc_env(outer.0, 1).expect("inner");
        let mut roots = TestRoots(vec![Value::object(inner)]);
        heap.collect(&mut roots).expect("collect");
        let inner = roots.0[0].as_object().expect("live inner");
        let outer = ObjRef(heap.env_parent(inner).expect("forwarded parent"));
        assert_eq!(heap.env_get(outer, 0), Ok(Value::number(43.0)));
        assert_eq!(heap.env_parent(outer), Ok(NO_OBJECT));
        assert_eq!(heap.accounted, heap.recount(), "arena accounting");
    }

    #[test]
    fn larger_environments_copy_all_slots_without_aliasing() {
        let mut heap = Heap::new(1024 * 1024);
        let empty = heap.alloc_env(NO_OBJECT, 0).expect("empty");
        assert!(heap.env_get(empty, 0).is_err());
        let original = heap.alloc_env(NO_OBJECT, 3).expect("original");
        for i in 0..3 {
            heap.env_set(original, i, Value::number(i as f64 + 1.0))
                .expect("write");
        }
        let copy = heap.clone_env(original).expect("copy");
        heap.env_set(original, 1, Value::number(88.0))
            .expect("overwrite original");
        assert_eq!(heap.env_get(copy, 0), Ok(Value::number(1.0)));
        assert_eq!(heap.env_get(copy, 1), Ok(Value::number(2.0)));
        assert_eq!(heap.env_get(copy, 2), Ok(Value::number(3.0)));
        assert_eq!(heap.env_get(original, 1), Ok(Value::number(88.0)));
        assert_eq!(heap.accounted, heap.recount(), "arena accounting");
    }
}
