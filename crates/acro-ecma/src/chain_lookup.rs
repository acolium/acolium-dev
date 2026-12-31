//! Remembers where a lookup along the prototypes ended: with a property some levels up, or
//! without one. Inline caches do that for an object itself and its prototype only.
//!
//! An entry has the shapes of all objects that the walk visited, and each use compares them
//! again. Which names an object has as own properties, and in which slots, follows from its
//! shape, so a match proves the answer, whichever objects these are. Nothing has to tell this
//! table about changes. What does not follow from the shape is left out:
//! - objects in dictionary mode, whose names change in place,
//! - proxies and module namespaces, which have no own slots for script to see,
//! - the names `length` and `prototype`, which some objects have without a slot,
//! - numeric strings, which typed arrays do not look for in their prototypes.

use crate::heap::{ATTR_ACCESSOR, Atom, Heap, Kind, Object, names};
use crate::ops::Key;
use crate::value::{ObjRef, Value};
use crate::vm::Vm;

/// The most objects of a walk that has an entry, with the one where it starts.
const LEVELS: usize = 5;
/// The table starts with so many entries, and has four times as many when they do not suffice.
const FIRST_ENTRIES: usize = 16;
const MOST_ENTRIES: usize = 256;

/// No atom has this number.
const NO_ATOM: Atom = Atom(u32::MAX);

#[derive(Clone, Copy)]
pub(crate) struct Entry {
    atom: Atom,
    shapes: [u32; LEVELS],
    slot: u32,
    /// How many of `shapes` there are.
    levels: u8,
    /// Whether the last object has the property. If not, that object has no prototype.
    found: bool,
    accessor: bool,
}

const _: () = assert!(core::mem::size_of::<Entry>() == 32);

const EMPTY: Entry = Entry {
    atom: NO_ATOM,
    shapes: [0; LEVELS],
    slot: 0,
    levels: 0,
    found: false,
    accessor: false,
};

/// Where a lookup ends.
pub(crate) enum End {
    Absent,
    At {
        holder: ObjRef,
        slot: u32,
        accessor: bool,
        /// How many prototypes up the holder is.
        level: usize,
    },
}

/// The first place of two for an entry.
#[inline]
fn place(entries: usize, shape: u32, atom: Atom) -> usize {
    let hash = crate::string::hash_ids(u64::from(shape) << 32 | u64::from(atom.0));
    hash as usize & entries.wrapping_sub(1) & !1
}

#[inline]
fn has_own_rules(record: &Object) -> bool {
    matches!(record.kind, Kind::Proxy { .. } | Kind::ModuleNamespace(_))
}

impl Vm {
    /// Where the lookup of `atom` ends that starts at `start`, if an entry proves it.
    #[inline]
    pub(crate) fn known_end(&self, start: ObjRef, record: &Object, atom: Atom) -> Option<End> {
        let place = place(self.chain_lookups.len(), record.shape, atom);
        let is_here = |entry: &&Entry| entry.atom == atom && entry.shapes[0] == record.shape;
        let entry = match self.chain_lookups.get(place).filter(is_here) {
            Some(entry) => entry,
            None => self.chain_lookups.get(place + 1).filter(is_here)?,
        };
        if has_own_rules(record) {
            return None;
        }
        let (mut holder, mut record) = (start, record);
        for &shape in entry.shapes[1..].iter().take(usize::from(entry.levels) - 1) {
            holder = record.proto().as_object()?;
            record = self.heap.object(holder).ok()?;
            if record.shape != shape || has_own_rules(record) {
                return None;
            }
        }
        if entry.found {
            Some(End::At {
                holder,
                slot: entry.slot,
                accessor: entry.accessor,
                level: usize::from(entry.levels) - 1,
            })
        } else {
            record.proto().is_null().then_some(End::Absent)
        }
    }

    /// Remembers that the lookup of `atom` that started at `start` ended `levels` objects on, at a
    /// property with this slot and these attributes, or at the end of the chain.
    #[cold]
    #[inline(never)]
    pub(crate) fn remember_end(
        &mut self,
        start: ObjRef,
        atom: Atom,
        levels: usize,
        found: Option<(u32, u8)>,
    ) {
        if levels > LEVELS || atom == names::LENGTH || atom == names::PROTOTYPE {
            return;
        }
        let (slot, attrs) = found.unwrap_or_default();
        let mut entry = Entry {
            atom,
            shapes: [0; LEVELS],
            slot,
            levels: levels as u8,
            found: found.is_some(),
            accessor: attrs & ATTR_ACCESSOR != 0,
        };
        // The shapes come first: a prototype that is a dictionary comes here at each lookup.
        let mut current = Value::object(start);
        for shape in &mut entry.shapes[..levels] {
            let Some(Ok(record)) = current.as_object().map(|object| self.heap.object(object))
            else {
                return;
            };
            if !Heap::cacheable_shape(record.shape) || has_own_rules(record) {
                return;
            }
            *shape = record.shape;
            current = record.proto();
        }
        if crate::typed_array::numeric_key(self, Key::Atom(atom)).is_some() {
            return;
        }
        let mut current = Value::object(start);
        for (level, shape) in entry.shapes[..levels].iter().enumerate() {
            let Some(Ok(record)) = current.as_object().map(|object| self.heap.object(object))
            else {
                return;
            };
            // Script can have run since the lookup, in the trap of a proxy.
            let expected = found.filter(|_| level + 1 == levels);
            if record.shape != *shape || self.heap.own_property(record, atom) != expected {
                return;
            }
            current = record.proto();
        }
        let at = place(self.chain_lookups.len(), entry.shapes[0], atom);
        let older = self.chain_lookups.get(at + 1);
        if older.is_none_or(|older| older.atom != NO_ATOM)
            && self.chain_lookups.len() < MOST_ENTRIES
        {
            // What the smaller table knew comes back with the next lookups.
            let entries = (self.chain_lookups.len() * 4).max(FIRST_ENTRIES);
            self.chain_lookups.clear();
            // Without memory for the table there is none.
            if self.chain_lookups.try_reserve_exact(entries).is_err() {
                return;
            }
            self.chain_lookups.resize(entries, EMPTY);
        }
        // The older one of two entries that belong here goes.
        let at = place(self.chain_lookups.len(), entry.shapes[0], atom);
        self.chain_lookups[at + 1] = self.chain_lookups[at];
        self.chain_lookups[at] = entry;
    }
}
