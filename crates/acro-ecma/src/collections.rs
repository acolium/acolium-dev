//! Map, Set, WeakMap and WeakSet. A collection is an ordinary object whose private `COLLECTION`
//! slot holds a store array: element 0 is the entries array, 1 the buckets, 2 the live count, 3 the
//! entry count, 4 the kind and 5 the number of deleted entries that a Map or Set starts with, which
//! a new iterator skips. An entry is the key, the value, which a Set goes without, and the next
//! entry in the bucket chain. A deleted entry keeps its place with a hole key, so that the index of
//! an iterator stays valid, until there are so many that the live entries move together. An
//! iterator holds the entries array it walks. If there may be one, the live entries move to new
//! arrays. The old one is cut down to
//! the array that replaced it, where the link of the first entry was, and a bit for each entry
//! that moved, from which the iterator works out its new index. A key's hash comes from the key
//! itself: a string by its content, a number by its bits, and an object by a hidden identity
//! number.

use crate::builtins::{OVER_MAP, OVER_SET, Walk, arg, new_array, store_element, walk_of};
use crate::heap::{Heap, Kind, names};
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Rounds, Vm, VmResult};

/// The kinds of collection a store records.
pub(crate) const MAP: u32 = 0;
pub(crate) const SET: u32 = 1;
pub(crate) const WEAK_MAP: u32 = 2;
pub(crate) const WEAK_SET: u32 = 3;

/// Slots of the store array.
const ENTRIES: u32 = 0;
const BUCKETS: u32 = 1;
const LIVE: u32 = 2;
const COUNT: u32 = 3;
const KIND: u32 = 4;
const FIRST: u32 = 5;
/// Added to the kind once something may hold the entries array to walk it.
const WALKED: u32 = 4;

/// The chain head of an empty bucket.
const NONE: f64 = -1.0;
/// An entry's link is a whole number: the next entry in the low bits, where all ones is no entry,
/// and the low bits of the hash of its own key above them. These tell most other keys apart without
/// a look at their strings, and find the bucket of the entry when there are more buckets.
const LINK_BITS: u32 = 31;
const HASH_BITS: u32 = f64::MANTISSA_DIGITS - LINK_BITS;
const LAST: u64 = (1 << LINK_BITS) - 1;
/// The first bucket count, a power of two.
const INITIAL_BUCKETS: u32 = 8;

/// What an iterator yields: the keys (or a set's values), the values, or both as an entry.
pub(crate) const ITER_KEYS: u32 = 0;
pub(crate) const ITER_VALUES: u32 = 1;
pub(crate) const ITER_ENTRIES: u32 = 2;

/// The store of the collection `this`, which must be one of `kinds`.
fn store_of(vm: &mut Vm, this: Value, kinds: &[u32], method: &str) -> VmResult<ObjRef> {
    Ok(table_of(vm, this, kinds, method)?.0)
}

/// The store of the collection `this`, as [`store_of`] gives it, and its table.
#[inline]
fn table_of(vm: &mut Vm, this: Value, kinds: &[u32], method: &str) -> VmResult<(ObjRef, Table)> {
    if let Some(object) = this.as_object() {
        let record = vm.heap.object(object)?;
        if let Some((slot, _)) = vm.heap.own_property(record, names::COLLECTION) {
            if let Some(store) = vm.heap.slot_value(record, slot)?.as_object() {
                let table = Table::of(vm, store)?;
                if kinds.contains(&table.kind) {
                    return Ok((store, table));
                }
            }
        }
    }
    let message = format!("{method} called on incompatible receiver");
    Err(vm.throw_error(ErrorKind::Type, &message))
}

/// Element `index` of `array`. A deleted entry's key is the hole, which the element store reports as
/// no element, so that is returned as the hole itself.
fn slot(vm: &Vm, array: ObjRef, index: u32) -> VmResult<Value> {
    let record = vm.heap.object(array)?;
    Ok(vm.heap.element(record, index)?.unwrap_or(Value::HOLE))
}

/// Element `index` of `array` as a number, zero when it is not one.
fn number(vm: &Vm, array: ObjRef, index: u32) -> VmResult<f64> {
    Ok(slot(vm, array, index)?.as_number().unwrap_or(0.0))
}

/// What a store array holds.
#[derive(Clone, Copy)]
struct Table {
    entries: ObjRef,
    buckets: ObjRef,
    live: u32,
    count: u32,
    kind: u32,
    /// No entry before this one is live.
    first: u32,
    walked: bool,
}

impl Table {
    fn of(vm: &Vm, store: ObjRef) -> VmResult<Self> {
        let cells = vm.heap.elements_from(vm.heap.object(store)?, 0)?;
        let &[entries, buckets, live, count, kind, first] = cells else {
            return Err(Exn(&Failure::Internal("collection store")));
        };
        // All are small whole numbers, for which the conversion to `i64` is the cheap one.
        let number = |value: Value| value.as_number().unwrap_or(0.0) as i64 as u32;
        match (entries.as_object(), buckets.as_object()) {
            (Some(entries), Some(buckets)) => Ok(Self {
                entries,
                buckets,
                live: number(live),
                count: number(count),
                kind: number(kind) % WALKED,
                first: number(first),
                walked: number(kind) >= WALKED,
            }),
            _ => Err(Exn(&Failure::Internal("collection store"))),
        }
    }

    fn is_weak(&self) -> bool {
        self.kind == WEAK_MAP || self.kind == WEAK_SET
    }

    fn stride(&self) -> u32 {
        stride(self.kind == SET)
    }
}

/// How many cells an entry has. The collector relies on three for the weak kinds.
fn stride(is_set: bool) -> u32 {
    if is_set { 2 } else { 3 }
}

#[inline]
fn put(vm: &mut Vm, array: ObjRef, index: u32, value: Value) -> VmResult<()> {
    if vm.heap.replace_element(array, index, value) {
        return Ok(());
    }
    store_element(vm, array, index, value)
}

/// A 64-bit mixing function, so that nearby numbers spread over the buckets.
fn mix(bits: u64) -> u64 {
    let mut z = bits.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The link of an entry whose key has this hash, before the entry `head` of its bucket.
#[inline]
fn link(hash: u64, head: Value) -> Value {
    relink(hash << LINK_BITS, head)
}

/// The link of an entry that had the link `old`, before the entry `head` of its bucket.
#[inline]
fn relink(old: u64, head: Value) -> Value {
    let hash = (old % (1 << f64::MANTISSA_DIGITS)) & !LAST;
    Value::number((hash | first_entry(Some(head))) as f64)
}

/// The link of the entry at `place`, whose key is `key`, and its bucket among `buckets`, a power of
/// two.
fn link_and_bucket(
    vm: &mut Vm,
    table: &Table,
    place: u32,
    key: Value,
    buckets: u32,
) -> VmResult<(u64, u32)> {
    let link = slot(vm, table.entries, place + table.stride() - 1)?;
    let link = link.as_number().unwrap_or(0.0) as i64 as u64;
    let hash = if buckets <= 1 << HASH_BITS {
        link >> LINK_BITS
    } else {
        key_hash(vm, key)?
    };
    Ok((link, (hash & u64::from(buckets - 1)) as u32))
}

/// The hidden identity number of an object, assigned on first use.
fn identity(vm: &mut Vm, object: ObjRef) -> VmResult<u64> {
    let record = *vm.heap.object(object)?;
    if let Some((slot, _)) = vm.heap.own_property(&record, names::OBJECT_HASH) {
        let value = vm.heap.slot_value(&record, slot)?;
        return Ok(value.as_number().unwrap_or(0.0) as u64);
    }
    vm.next_object_hash = vm.next_object_hash.wrapping_add(1);
    let hash = u64::from(vm.next_object_hash);
    vm.heap
        .add_property_with(object, names::OBJECT_HASH, Value::number(hash as f64), 0)?;
    Ok(hash)
}

/// Hashes a string by its units, eight bytes at a time. A string is Latin-1 if it can be, so the
/// two kinds need not hash alike.
fn text_hash(text: &JsStr) -> u64 {
    const FACTOR: u64 = 0x9e37_79b9_7f4a_7c15;
    let add = |hash: u64, part: u64| (hash.rotate_left(23) ^ part).wrapping_mul(FACTOR);
    let mut hash = text.len() as u64;
    match text {
        JsStr::Latin1(bytes) => {
            let mut parts = bytes.chunks_exact(8);
            for part in &mut parts {
                hash = add(
                    hash,
                    part.iter().fold(0, |sum, &byte| sum << 8 | u64::from(byte)),
                );
            }
            let rest = parts.remainder().iter();
            add(hash, rest.fold(0, |sum, &byte| sum << 8 | u64::from(byte)))
        }
        JsStr::Utf16(units) => units.chunks(4).fold(hash, |hash, part| {
            add(
                hash,
                part.iter()
                    .fold(0, |sum, &unit| sum << 16 | u64::from(unit)),
            )
        }),
    }
}

/// The hash of a key. Keys that are SameValueZero-equal hash alike, so +0 and -0 do.
fn key_hash(vm: &mut Vm, key: Value) -> VmResult<u64> {
    if let Some(number) = key.as_number() {
        let number = if number == 0.0 { 0.0 } else { number };
        let bits = if number.is_nan() {
            f64::NAN.to_bits()
        } else {
            number.to_bits()
        };
        return Ok(mix(bits));
    }
    if let Some(string) = key.as_string() {
        return Ok(mix(text_hash(vm.heap.flat(string)?)));
    }
    if let Some(symbol) = key.as_symbol() {
        return Ok(mix(u64::from(symbol) | (1 << 40)));
    }
    if let Some(object) = key.as_object() {
        return Ok(mix(identity(vm, object)? | (1 << 41)));
    }
    if key.as_small_bigint().is_some() {
        return Ok(mix(key.bits()));
    }
    if key.is_bigint() {
        let number = vm.read_bigint(key)?;
        let start = u64::from(number.negative);
        let limbs = number.limbs.iter();
        return Ok(limbs.fold(start, |hash, &limb| mix(hash ^ limb)));
    }
    let tag = if key.is_undefined() {
        1
    } else if key.is_null() {
        2
    } else if key == Value::TRUE {
        3
    } else {
        4
    };
    Ok(mix(tag | (1 << 42)))
}

/// [`key_hash`], with the work of reading a long key counted. That can end the script, so nothing is
/// half done where this is called.
#[inline]
fn counted_hash(vm: &mut Vm, key: Value) -> VmResult<u64> {
    if let Some(string) = key.as_string() {
        vm.charge_text(vm.heap.string_len(string)?)?;
    } else if key.bigint_object().is_some() {
        vm.charge_bigints(key, key)?;
    }
    key_hash(vm, key)
}

/// SameValueZero: NaN is the same as NaN, and otherwise the strict equality holds.
fn same_value_zero(vm: &mut Vm, left: Value, right: Value) -> VmResult<bool> {
    if let (Some(x), Some(y)) = (left.as_number(), right.as_number()) {
        return Ok(x == y || (x.is_nan() && y.is_nan()));
    }
    vm.strict_equals(left, right)
}

/// The index of the live entry of `table` whose key is `key` and has the hash `hash`, if there is
/// one.
fn find_hashed(vm: &mut Vm, table: &Table, key: Value, hash: u64) -> VmResult<Option<u32>> {
    let stride = table.stride() as usize;
    if key.bigint_object().is_some() {
        return find_large(vm, table, key, hash);
    }
    let heap = &vm.heap;
    let buckets = heap.elements_from(heap.object(table.buckets)?, 0)?;
    let cells = heap.elements_from(heap.object(table.entries)?, 0)?;
    let first = buckets.get(hash as usize & buckets.len().wrapping_sub(1));
    // The hash has made a string flat, also that of an entry.
    let text = key.as_string().map(|text| heap.string(text)).transpose()?;
    let number = key.as_number();
    let tag = hash % (1 << HASH_BITS);
    let mut entry = first_entry(first.copied());
    while entry != LAST {
        let index = entry as usize;
        let Some(&[stored, .., link]) = cells.get(stride * index..stride * (index + 1)) else {
            return Err(Exn(&Failure::Internal("collection entry")));
        };
        let link = link.as_number().unwrap_or(0.0) as i64 as u64;
        entry = link & LAST;
        if link >> LINK_BITS != tag {
            continue;
        }
        let same = stored == key
            || match (number, text) {
                (Some(x), _) => stored
                    .as_number()
                    .is_some_and(|y| x == y || x.is_nan() && y.is_nan()),
                (_, Some(text)) => match stored.as_string() {
                    Some(stored) => heap.string(stored)? == text,
                    None => false,
                },
                _ => false,
            };
        if same {
            return Ok(Some(index as u32));
        }
    }
    Ok(None)
}

/// The entry that a bucket starts with, or [`LAST`].
#[inline]
fn first_entry(head: Option<Value>) -> u64 {
    let head = head.and_then(|head| head.as_number()).unwrap_or(NONE);
    head as i64 as u64 & LAST
}

/// [`find_hashed`] for a key that is a BigInt outside its value.
fn find_large(vm: &mut Vm, table: &Table, key: Value, hash: u64) -> VmResult<Option<u32>> {
    let stride = table.stride();
    let mask = Heap::element_len(vm.heap.object(table.buckets)?).wrapping_sub(1);
    let mut entry = first_entry(Some(slot(vm, table.buckets, hash as u32 & mask)?));
    while entry != LAST {
        let index = entry as u32;
        let stored = slot(vm, table.entries, stride * index)?;
        if !stored.is_hole() && same_value_zero(vm, stored, key)? {
            return Ok(Some(index));
        }
        let link = slot(vm, table.entries, stride * index + stride - 1)?;
        entry = link.as_number().unwrap_or(0.0) as i64 as u64 & LAST;
    }
    Ok(None)
}

/// The table of `store`, and the entry under `key`.
fn find(vm: &mut Vm, store: ObjRef, key: Value) -> VmResult<(Table, Option<u32>)> {
    let hash = counted_hash(vm, key)?;
    let table = Table::of(vm, store)?;
    Ok((table, find_hashed(vm, &table, key, hash)?))
}

fn holds(vm: &mut Vm, store: ObjRef, key: Value) -> VmResult<bool> {
    Ok(find(vm, store, key)?.1.is_some())
}

/// A new entries array for a collection of `kind`, with room for `count` entries.
fn new_entries(vm: &mut Vm, kind: u32, count: u32) -> VmResult<ObjRef> {
    let entries = new_array(vm)?;
    // The backing array is private. Its Kind informs the moving collector that
    // weak keys/members must not become strong roots. Ordinary Map/Set arrays
    // keep the pre-existing strong tracing and iterator semantics.
    if kind == WEAK_MAP {
        vm.heap.object_mut(entries)?.kind = Kind::WeakMapEntries;
    } else if kind == WEAK_SET {
        vm.heap.object_mut(entries)?.kind = Kind::WeakSetEntries;
    }
    if count != 0 {
        let cells = count.checked_mul(stride(kind == SET));
        vm.heap
            .reserve_element_capacity(entries, cells.ok_or(Exn::OUT_OF_MEMORY)?)?;
    }
    Ok(entries)
}

/// An array of `count` empty buckets.
fn new_buckets(vm: &mut Vm, count: u32) -> VmResult<ObjRef> {
    let buckets = new_array(vm)?;
    vm.heap.fill_cells(buckets, Value::number(NONE), count)?;
    Ok(buckets)
}

/// The buckets for `live` entries and half as many more. There are at most two entries to a
/// bucket, so that this is a quarter below what the buckets take.
fn buckets_for(live: u32) -> VmResult<u32> {
    let least = live.checked_add(1).and_then(|count| count.checked_mul(2));
    let least = least.ok_or(Exn::OUT_OF_MEMORY)?.div_ceil(3);
    Ok(least.next_power_of_two().max(INITIAL_BUCKETS))
}

/// A new store for a collection of `kind`.
fn new_store(vm: &mut Vm, kind: u32) -> VmResult<ObjRef> {
    let entries = new_entries(vm, kind, 0)?;
    let buckets = new_buckets(vm, INITIAL_BUCKETS)?;
    let store = new_array(vm)?;
    vm.heap.reserve_element_capacity(store, FIRST + 1)?;
    put(vm, store, ENTRIES, Value::object(entries))?;
    put(vm, store, BUCKETS, Value::object(buckets))?;
    put(vm, store, LIVE, Value::number(0.0))?;
    put(vm, store, COUNT, Value::number(0.0))?;
    put(vm, store, KIND, Value::number(f64::from(kind)))?;
    put(vm, store, FIRST, Value::number(0.0))?;
    Ok(store)
}

/// The entries array of `store`, for a walk that goes on after other code has run.
fn walk(vm: &mut Vm, store: ObjRef) -> VmResult<ObjRef> {
    let table = Table::of(vm, store)?;
    put(
        vm,
        store,
        KIND,
        Value::number(f64::from(table.kind + WALKED)),
    )?;
    Ok(table.entries)
}

/// Links every live entry into a new bucket array of `bucket_count` buckets.
fn rehash(vm: &mut Vm, store: ObjRef, table: &Table, bucket_count: u32) -> VmResult<()> {
    let buckets = new_buckets(vm, bucket_count)?;
    let stride = table.stride();
    for index in 0..table.count {
        let key = slot(vm, table.entries, stride * index)?;
        if key.is_hole() {
            continue;
        }
        let (old, bucket) = link_and_bucket(vm, table, stride * index, key, bucket_count)?;
        let link = relink(old, slot(vm, buckets, bucket)?);
        put(vm, table.entries, stride * index + stride - 1, link)?;
        put(vm, buckets, bucket, Value::number(f64::from(index)))?;
    }
    put(vm, store, BUCKETS, Value::object(buckets))
}

/// Moves the live entries to the front of the entries array and links them into the same buckets.
/// Their keys have been hashed before, which made their strings flat, so that nothing can fail.
fn compact_in_place(vm: &mut Vm, store: ObjRef, table: &Table) -> VmResult<()> {
    vm.heap
        .elements_mut(table.buckets)?
        .fill(Value::number(NONE));
    let bucket_count = Heap::element_len(vm.heap.object(table.buckets)?);
    let stride = table.stride() as usize;
    let mut write = 0usize;
    for index in 0..table.count as usize {
        let key = slot(vm, table.entries, (stride * index) as u32)?;
        if key.is_hole() {
            continue;
        }
        let place = (stride * index) as u32;
        let (old, bucket) = link_and_bucket(vm, table, place, key, bucket_count)?;
        let link = relink(old, slot(vm, table.buckets, bucket)?);
        put(vm, table.buckets, bucket, Value::number(write as f64))?;
        let cells = vm.heap.elements_mut(table.entries)?;
        cells.copy_within(stride * index..stride * (index + 1), stride * write);
        cells[stride * write + stride - 1] = link;
        write += 1;
    }
    let count = write as u32;
    vm.heap
        .truncate_elements(table.entries, table.stride() * count)?;
    let count = Value::number(f64::from(count));
    put(vm, store, LIVE, count)?;
    put(vm, store, FIRST, Value::number(0.0))?;
    put(vm, store, COUNT, count)
}

/// Moves the live entries together, in new arrays if the old ones are too large or walked, without the places of the deleted ones and, in a weak
/// collection, of the ones the collector cleared. Without this, a collection that entries are
/// added to and deleted from would grow without end. All that can fail comes before the first
/// change to the store.
fn compact(vm: &mut Vm, store: ObjRef, table: &Table) -> VmResult<()> {
    vm.charge_native_work(u64::from(table.count))?;
    let stride = table.stride();
    let mut live = 0u32;
    // The hash of a large BigInt takes memory.
    let mut stays = !table.walked;
    for index in 0..table.count {
        let key = slot(vm, table.entries, stride * index)?;
        if !key.is_hole() {
            live += 1;
            stays &= key.bigint_object().is_none();
        }
    }
    let bucket_count = buckets_for(live)?;
    vm.charge_native_work(u64::from(bucket_count))?;
    if stays && bucket_count == Heap::element_len(vm.heap.object(table.buckets)?) {
        return compact_in_place(vm, store, table);
    }
    let entries = new_entries(vm, table.kind, live.saturating_add(live / 2))?;
    let buckets = new_buckets(vm, bucket_count)?;
    let mut write = 0u32;
    for index in 0..table.count {
        let key = slot(vm, table.entries, stride * index)?;
        if key.is_hole() {
            continue;
        }
        let (old, bucket) = link_and_bucket(vm, table, stride * index, key, bucket_count)?;
        let link = relink(old, slot(vm, buckets, bucket)?);
        if stride == 3 {
            let value = slot(vm, table.entries, stride * index + 1)?;
            vm.heap.append_cells(entries, &[key, value, link])?;
        } else {
            vm.heap.append_cells(entries, &[key, link])?;
        }
        put(vm, buckets, bucket, Value::number(f64::from(write)))?;
        write += 1;
    }
    replace(vm, store, entries, buckets, write)?;
    if table.is_weak() {
        // It has no iterators.
        return Ok(());
    }
    // An entry has at least two cells and there are more entries than one, so that the bits of
    // some entries never reach a cell of an entry that comes after them.
    let words = table.count.div_ceil(32);
    for word in 0..words {
        let mut bits = 0u32;
        for bit in 0..32 {
            let place = stride * (32 * word + bit);
            if 32 * word + bit < table.count && !slot(vm, table.entries, place)?.is_hole() {
                bits |= 1 << bit;
            }
        }
        let bits = Value::number(f64::from(bits));
        put(vm, table.entries, stride + word, bits)?;
    }
    forward(vm, table, entries, words)
}

/// Gives the store new arrays with `count` live entries. What walks the old entries goes on in the
/// new ones, so that they count as walked if the old ones did. These places exist, so that nothing can
/// fail.
fn replace(
    vm: &mut Vm,
    store: ObjRef,
    entries: ObjRef,
    buckets: ObjRef,
    count: u32,
) -> VmResult<()> {
    put(vm, store, ENTRIES, Value::object(entries))?;
    put(vm, store, BUCKETS, Value::object(buckets))?;
    put(vm, store, LIVE, Value::number(f64::from(count)))?;
    put(vm, store, FIRST, Value::number(0.0))?;
    put(vm, store, COUNT, Value::number(f64::from(count)))
}

/// Cuts the entries array of `table` down to what an iterator needs to go on in `entries`. The
/// bits of the entries that moved are in `words` cells after the first entry.
fn forward(vm: &mut Vm, table: &Table, entries: ObjRef, words: u32) -> VmResult<()> {
    let stride = table.stride();
    put(vm, table.entries, 0, Value::HOLE)?;
    if stride == 3 {
        put(vm, table.entries, 1, Value::UNDEFINED)?;
    }
    put(vm, table.entries, stride - 1, Value::object(entries))?;
    vm.heap.truncate_elements(table.entries, stride + words)?;
    Ok(())
}

/// The key and the value, which for a set is the key, of the first live entry from `index` on in
/// `entries`. Both become those of the entry, also when its array was replaced since.
fn next_live(
    vm: &Vm,
    entries: &mut ObjRef,
    index: &mut u32,
    is_set: bool,
) -> VmResult<Option<(Value, Value)>> {
    let stride = stride(is_set) as usize;
    loop {
        let cells = vm.heap.elements_from(vm.heap.object(*entries)?, 0)?;
        if let Some(next) = cells.get(stride - 1).and_then(|link| link.as_object()) {
            let words = cells[stride..].iter().take(index.div_ceil(32) as usize);
            let moved = words.enumerate().map(|(word, bits)| {
                let bits = bits.as_number().unwrap_or(0.0) as u32;
                let before = *index - 32 * word as u32;
                if before < 32 {
                    (bits & ((1 << before) - 1)).count_ones()
                } else {
                    bits.count_ones()
                }
            });
            *index = moved.sum();
            *entries = next;
            continue;
        }
        while let Some(entry) = cells.get(stride * *index as usize..stride * (*index as usize + 1))
        {
            if !entry[0].is_hole() {
                return Ok(Some((entry[0], entry[if is_set { 0 } else { 1 }])));
            }
            *index += 1;
        }
        return Ok(None);
    }
}

/// Stores `value` under `key`, replacing the value of a live entry with the same key.
fn insert(vm: &mut Vm, store: ObjRef, key: Value, value: Value) -> VmResult<()> {
    let table = Table::of(vm, store)?;
    insert_in(vm, store, table, key, value)
}

/// [`insert`] in the store whose table is `table`.
fn insert_in(
    vm: &mut Vm,
    store: ObjRef,
    mut table: Table,
    key: Value,
    value: Value,
) -> VmResult<()> {
    // Map.prototype.set and Set.prototype.add store +0 for -0.
    let key = match key.as_number() {
        Some(number) => Value::number(number + 0.0),
        None => key,
    };
    let hash = counted_hash(vm, key)?;
    let found = find_hashed(vm, &table, key, hash)?;
    let stride = table.stride();
    if let Some(index) = found {
        if stride == 3 {
            put(vm, table.entries, stride * index + 1, value)?;
        }
        return Ok(());
    }
    let mut bucket_count = Heap::element_len(vm.heap.object(table.buckets)?);
    if u64::from(table.count) >= 2 * u64::from(bucket_count) {
        if table.is_weak() || table.live <= table.count / 4 * 3 {
            compact(vm, store, &table)?;
        } else {
            let more = bucket_count.checked_mul(2);
            rehash(vm, store, &table, more.ok_or(Exn::OUT_OF_MEMORY)?)?;
        }
        table = Table::of(vm, store)?;
        bucket_count = Heap::element_len(vm.heap.object(table.buckets)?);
    }
    let Table {
        entries,
        buckets,
        live,
        count,
        ..
    } = table;
    let bucket = (hash & u64::from(bucket_count - 1)) as u32;
    let link = link(hash, slot(vm, buckets, bucket)?);
    debug_assert_eq!(Heap::element_len(vm.heap.object(entries)?), stride * count);
    if stride == 3 {
        vm.heap.append_cells(entries, &[key, value, link])?;
    } else {
        vm.heap.append_cells(entries, &[key, link])?;
    }
    put(vm, buckets, bucket, Value::number(f64::from(count)))?;
    let cells = vm.heap.elements_mut(store)?;
    cells[COUNT as usize] = Value::number(f64::from(count + 1));
    cells[LIVE as usize] = Value::number(f64::from(live + 1));
    Ok(())
}

/// Entries that are not worth a move when most of them are deleted.
const FEW_ENTRIES: u32 = 32;

/// Removes the entry under `key`, leaving a hole in its place. The result says whether one was
/// removed.
fn remove(vm: &mut Vm, store: ObjRef, key: Value) -> VmResult<bool> {
    let (mut table, Some(index)) = find(vm, store, key)? else {
        return Ok(false);
    };
    let place = table.stride() * index;
    put(vm, table.entries, place, Value::HOLE)?;
    if table.stride() == 3 {
        put(vm, table.entries, place + 1, Value::UNDEFINED)?;
    }
    table.live = table.live.saturating_sub(1);
    put(vm, store, LIVE, Value::number(f64::from(table.live)))?;
    if table.is_weak() {
        return Ok(true);
    }
    if table.count >= FEW_ENTRIES && table.live <= table.count / 4 {
        compact(vm, store, &table)?;
    } else if index == table.first {
        // The walk goes on where the last one ended, so that it passes each entry once however
        // often the oldest one is removed.
        let stride = table.stride() as usize;
        let cells = vm.heap.elements_from(vm.heap.object(table.entries)?, 0)?;
        let rest = cells.chunks_exact(stride).skip(index as usize);
        let deleted = rest.take_while(|entry| entry[0].is_hole()).count() as u32;
        put(vm, store, FIRST, Value::number(f64::from(index + deleted)))?;
    }
    Ok(true)
}

/// Empties the collection. A live iterator goes on at the start of the new entries.
fn clear(vm: &mut Vm, store: ObjRef) -> VmResult<()> {
    let table = Table::of(vm, store)?;
    if table.count == 0 {
        return Ok(());
    }
    let entries = new_entries(vm, table.kind, 0)?;
    let buckets = new_buckets(vm, INITIAL_BUCKETS)?;
    replace(vm, store, entries, buckets, 0)?;
    forward(vm, &table, entries, 0)
}

/// The constructor of a collection of `kind`. `new` is required, and an iterable fills the new
/// collection through its `set` or `add` method.
pub(crate) fn construct(
    vm: &mut Vm,
    args: &[Value],
    construct: bool,
    kind: u32,
) -> VmResult<Value> {
    let name = match kind {
        MAP => "Map",
        SET => "Set",
        WEAK_MAP => "WeakMap",
        _ => "WeakSet",
    };
    if !construct {
        let message = format!("Constructor {name} requires 'new'");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let proto = match kind {
        MAP => vm.realm.map_proto,
        SET => vm.realm.set_proto,
        WEAK_MAP => vm.realm.weak_map_proto,
        _ => vm.realm.weak_set_proto,
    };
    // The prototype is in place before the iterable is added, so that a subclass's own `set` or
    // `add` fills the collection.
    let proto = crate::typed_array_builtins::prototype_from_new_target(vm, proto)?;
    let object = vm.heap.alloc_object(Value::object(proto), Kind::Ordinary)?;
    let store = new_store(vm, kind)?;
    vm.heap
        .add_property_with(object, names::COLLECTION, Value::object(store), 0)?;
    let iterable = arg(args, 0);
    if iterable.is_nullish() {
        return Ok(Value::object(object));
    }
    let adder_name = if kind == MAP || kind == WEAK_MAP {
        "set"
    } else {
        "add"
    };
    let adder_atom = vm.heap.intern_str(adder_name)?;
    let adder = vm.get_named_uncached(Value::object(object), adder_atom)?;
    if !vm.is_callable(adder) {
        let message = format!("'{adder_name}' is not a function");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    let iterator = vm.get_iterator(iterable)?;
    let next_method = vm.iterator_next_method(iterator)?;
    let pairs = kind == MAP || kind == WEAK_MAP;
    let roots = [iterator, next_method, adder, Value::object(object)];
    vm.with_roots(&roots, |vm, at| {
        while let Some(entry) = vm.iterator_step(vm.native_roots[at], vm.native_roots[at + 1])? {
            let (adder, target) = (vm.native_roots[at + 2], vm.native_roots[at + 3]);
            let outcome = if !pairs {
                vm.call_unheld(adder, target, &[entry])
            } else if entry.as_object().is_none() {
                Err(vm.throw_error(ErrorKind::Type, "Iterator value is not an entry object"))
            } else {
                vm.get_keyed(entry, Value::number(0.0)).and_then(|key| {
                    let value = vm.get_keyed(entry, Value::number(1.0))?;
                    vm.call_unheld(adder, target, &[key, value])
                })
            };
            if let Err(error) = outcome {
                return Err(vm.close_iterator_on_error(vm.native_roots[at], error));
            }
        }
        Ok(vm.native_roots[at + 3])
    })
}

/// Map.prototype.get, WeakMap.prototype.get: the value under the key, or undefined.
pub(crate) fn get(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    kinds: &[u32],
    method: &str,
) -> VmResult<Value> {
    let (_, table) = table_of(vm, this, kinds, method)?;
    let key = arg(args, 0);
    // A hash can make the key flat or give it an identity, neither of which changes a collection.
    let hash = counted_hash(vm, key)?;
    match find_hashed(vm, &table, key, hash)? {
        Some(index) => slot(vm, table.entries, table.stride() * index + 1),
        None => Ok(Value::UNDEFINED),
    }
}

/// Map.prototype.getOrInsert and getOrInsertComputed, and their WeakMap forms. The value under
/// `key` is returned. When the key is absent, it is first stored, with the value given, or with the
/// result of the callback. A weak key must be holdable weakly, and that is checked before the
/// callback runs.
pub(crate) fn get_or_insert(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    computed: bool,
    weak: bool,
) -> VmResult<Value> {
    // The callback and the stored entry both see +0 for -0.
    let key = normalize_zero(arg(args, 0));
    let method = match (weak, computed) {
        (false, false) => "Map.prototype.getOrInsert",
        (false, true) => "Map.prototype.getOrInsertComputed",
        (true, false) => "WeakMap.prototype.getOrInsert",
        (true, true) => "WeakMap.prototype.getOrInsertComputed",
    };
    let kinds: &[u32] = if weak { &[WEAK_MAP] } else { &[MAP] };
    let argument = arg(args, 1);
    if computed && !vm.is_callable(argument) {
        let message = format!("{method} callback is not a function");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    }
    if weak && !crate::weak_refs::can_be_held(vm, key) {
        return Err(vm.throw_error(ErrorKind::Type, "Invalid value used as weak map key"));
    }
    if has(vm, this, &[key], kinds, method)? == Value::TRUE {
        return get(vm, this, &[key], kinds, method);
    }
    let value = if computed {
        vm.call_value(argument, Value::UNDEFINED, &[key])?
    } else {
        argument
    };
    set(vm, this, &[key, value], kinds, method)?;
    Ok(value)
}

/// Map.prototype.set and WeakMap.prototype.set. Weak keys must be holdable weakly.
pub(crate) fn set(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    kinds: &[u32],
    method: &str,
) -> VmResult<Value> {
    let (store, table) = table_of(vm, this, kinds, method)?;
    let key = arg(args, 0);
    if table.kind == WEAK_MAP && !crate::weak_refs::can_be_held(vm, key) {
        return Err(vm.throw_error(ErrorKind::Type, "Invalid value used as weak map key"));
    }
    insert_in(vm, store, table, key, arg(args, 1))?;
    Ok(this)
}

/// Set.prototype.add and WeakSet.prototype.add. Weak values must be holdable weakly.
pub(crate) fn add(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    kinds: &[u32],
    method: &str,
) -> VmResult<Value> {
    let (store, table) = table_of(vm, this, kinds, method)?;
    let value = arg(args, 0);
    if table.kind == WEAK_SET && !crate::weak_refs::can_be_held(vm, value) {
        return Err(vm.throw_error(ErrorKind::Type, "Invalid value used in weak set"));
    }
    insert_in(vm, store, table, value, value)?;
    Ok(this)
}

/// `has` for any collection.
pub(crate) fn has(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    kinds: &[u32],
    method: &str,
) -> VmResult<Value> {
    let (_, table) = table_of(vm, this, kinds, method)?;
    let key = arg(args, 0);
    let hash = counted_hash(vm, key)?;
    Ok(Value::bool(find_hashed(vm, &table, key, hash)?.is_some()))
}

/// `delete` for any collection.
pub(crate) fn delete(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    kinds: &[u32],
    method: &str,
) -> VmResult<Value> {
    let store = store_of(vm, this, kinds, method)?;
    Ok(Value::bool(remove(vm, store, arg(args, 0))?))
}

/// `clear` for Map and Set.
pub(crate) fn clear_collection(
    vm: &mut Vm,
    this: Value,
    kinds: &[u32],
    method: &str,
) -> VmResult<Value> {
    let store = store_of(vm, this, kinds, method)?;
    clear(vm, store)?;
    Ok(Value::UNDEFINED)
}

/// `size` for Map and Set: the number of live entries.
pub(crate) fn size(vm: &mut Vm, this: Value, kinds: &[u32], method: &str) -> VmResult<Value> {
    let store = store_of(vm, this, kinds, method)?;
    Ok(Value::number(number(vm, store, LIVE)?))
}

/// The key and value of the first live entry from place `rounds.index` on, which becomes the place
/// of the entry.
fn walked_entry(
    vm: &mut Vm,
    rounds: &mut Rounds,
    is_set: bool,
) -> VmResult<Option<(Value, Value)>> {
    let walked = vm.native_roots[rounds.at + 3];
    let mut entries = walked
        .as_object()
        .ok_or(Exn(&Failure::Internal("walked entries")))?;
    let mut index = rounds.index as u32;
    let entry = next_live(vm, &mut entries, &mut index, is_set)?;
    vm.native_roots[rounds.at + 3] = Value::object(entries);
    rounds.index = u64::from(index);
    Ok(entry)
}

fn step_for_each<const SET: bool>(
    vm: &mut Vm,
    rounds: &mut Rounds,
    _: Value,
    args: &mut [Value; 4],
) -> usize {
    let Ok(Some((key, value))) = walked_entry(vm, rounds, SET) else {
        return 0;
    };
    rounds.index += 1;
    // This counts the rounds, for the budget of the script.
    rounds.left = rounds.left.wrapping_sub(1);
    args[0] = value;
    args[1] = key;
    args[2] = vm.native_roots[rounds.at + 2];
    3
}

/// `forEach` for Map and Set. The callback sees each live entry, including ones added during the
/// walk, and skips the ones removed before it is reached.
pub(crate) fn for_each(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    kinds: &[u32],
    method: &str,
) -> VmResult<Value> {
    let store = store_of(vm, this, kinds, method)?;
    let callback = arg(args, 0);
    if !vm.is_callable(callback) {
        return Err(vm.throw_error(ErrorKind::Type, "forEach callback is not a function"));
    }
    let this_arg = arg(args, 1);
    let is_set = Table::of(vm, store)?.kind == SET;
    let entries = walk(vm, store)?;
    let roots = [callback, this_arg, this, Value::object(entries)];
    let step = if is_set {
        step_for_each::<true>
    } else {
        step_for_each::<false>
    };
    vm.with_roots(&roots, |vm, at| {
        let mut rounds = Rounds::new(step, at, at, Some(at + 1));
        while let Some((key, value)) = walked_entry(vm, &mut rounds, is_set)? {
            rounds.index += 1;
            vm.call_rounds(&mut rounds, &[value, key, vm.native_roots[at + 2]])?;
        }
        Ok(Value::UNDEFINED)
    })
}

/// keys, values and entries for Map and Set. A set's keys and values are its elements.
pub(crate) fn iterator(
    vm: &mut Vm,
    this: Value,
    kinds: &[u32],
    method: &str,
    iter_kind: u32,
    proto: crate::value::ObjRef,
) -> VmResult<Value> {
    let store = store_of(vm, this, kinds, method)?;
    let table = Table::of(vm, store)?;
    let over = if table.kind == SET {
        OVER_SET
    } else {
        OVER_MAP
    };
    let target = Value::object(walk(vm, store)?);
    let iterator = crate::builtins::new_iterator(vm, proto, target, over + iter_kind)?;
    if let (Some(iterator), 1..) = (iterator.as_object(), table.first) {
        let first = Value::number(f64::from(table.first));
        vm.heap.set_slot_value(iterator, 1, first)?;
    }
    Ok(iterator)
}

/// The next() of a Map or Set iterator. Its target is cleared once the walk is over.
pub(crate) fn iterator_step(vm: &mut Vm, this: Value, over: u32) -> VmResult<Option<Value>> {
    let Some(walk) = walk_of(vm, this, over)? else {
        let name = if over == OVER_SET { "Set" } else { "Map" };
        let message = format!("{name} Iterator.prototype.next called on incompatible receiver");
        return Err(vm.throw_error(ErrorKind::Type, &message));
    };
    let Walk {
        iterator,
        kind: iter_kind,
        ..
    } = walk;
    let Some(walked) = walk.target.as_object() else {
        return Ok(None);
    };
    let mut index = walk.index as u32;
    let is_set = over == OVER_SET;
    let mut entries = walked;
    let Some((key, value)) = next_live(vm, &mut entries, &mut index, is_set)? else {
        vm.heap.set_slot_value(iterator, 0, Value::UNDEFINED)?;
        return Ok(None);
    };
    if entries != walked {
        vm.heap
            .set_slot_value(iterator, 0, Value::object(entries))?;
    }
    vm.heap
        .set_slot_value(iterator, 1, Value::number(f64::from(index + 1)))?;
    match iter_kind {
        ITER_KEYS => Ok(Some(key)),
        ITER_VALUES => Ok(Some(value)),
        _ => crate::builtins::array_of_values(vm, &[key, value]).map(Some),
    }
}

/// The Set methods that combine a set with a set-like argument.
#[derive(Clone, Copy)]
pub(crate) enum SetOperation {
    Union,
    Intersection,
    Difference,
    SymmetricDifference,
    IsSubsetOf,
    IsSupersetOf,
    IsDisjointFrom,
}

/// GetSetRecord: the size, `has` and `keys` of a set-like argument.
struct SetRecord {
    object: Value,
    size: f64,
    has: Value,
    keys: Value,
}

fn set_record(vm: &mut Vm, other: Value) -> VmResult<SetRecord> {
    if other.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "set-like argument must be an object"));
    }
    let size_name = vm.heap.intern_str("size")?;
    let raw_size = vm.get_named_uncached(other, size_name)?;
    let number = vm.coerce_number(raw_size)?;
    if number.is_nan() {
        return Err(vm.throw_error(ErrorKind::Type, "set-like size is not a number"));
    }
    let size = if number.is_infinite() {
        number
    } else {
        number.trunc()
    };
    if size < 0.0 {
        return Err(vm.throw_error(ErrorKind::Range, "set-like size is negative"));
    }
    let has_name = vm.heap.intern_str("has")?;
    let has = vm.get_named_uncached(other, has_name)?;
    if !vm.is_callable(has) {
        return Err(vm.throw_error(ErrorKind::Type, "set-like has is not a function"));
    }
    let keys_name = vm.heap.intern_str("keys")?;
    let keys = vm.get_named_uncached(other, keys_name)?;
    if !vm.is_callable(keys) {
        return Err(vm.throw_error(ErrorKind::Type, "set-like keys is not a function"));
    }
    Ok(SetRecord {
        object: other,
        size,
        has,
        keys,
    })
}

/// The live elements of a set, in order.
fn elements(vm: &mut Vm, store: ObjRef) -> VmResult<Vec<Value>> {
    let mut entries = Table::of(vm, store)?.entries;
    let mut index = 0;
    let mut out = Vec::new();
    while let Some((key, _)) = next_live(vm, &mut entries, &mut index, true)? {
        vm.tick()?;
        vm.push_within(&mut out, key)?;
        index += 1;
    }
    Ok(out)
}

/// Whether the set-like argument's `has` says it has `key`.
fn record_has(vm: &mut Vm, record: &SetRecord, key: Value) -> VmResult<bool> {
    let result = vm.call_value(record.has, record.object, &[key])?;
    vm.to_boolean(result)
}

/// The keys of the set-like argument, each in turn, with the iterator to close when a walk stops
/// early.
fn record_keys(vm: &mut Vm, record: &SetRecord) -> VmResult<(Value, Value)> {
    let iterator = vm.call_value(record.keys, record.object, &[])?;
    if iterator.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "keys() must return an object"));
    }
    let next_name = crate::heap::names::NEXT;
    let next = vm.get_named_uncached(iterator, next_name)?;
    Ok((iterator, next))
}

/// A new set holding `elements`, the keys normalized so that -0 is +0.
fn new_set(vm: &mut Vm, elements: &[Value]) -> VmResult<Value> {
    let result = construct(vm, &[], true, SET)?;
    let store = store_of(vm, result, &[SET], "Set.prototype")?;
    for &key in elements {
        vm.tick()?;
        let key = normalize_zero(key);
        if !holds(vm, store, key)? {
            insert(vm, store, key, key)?;
        }
    }
    Ok(result)
}

fn normalize_zero(key: Value) -> Value {
    match key.as_number() {
        Some(0.0) => Value::number(0.0),
        _ => key,
    }
}

/// One of the Set methods that combine a set with a set-like argument.
/// Iterate the actual SetData slots so a user-defined other.has() can delete or append
/// entries without freezing the receiver to a stale snapshot. Deleted slots are skipped;
/// entries appended during the visit are observed, as with SetData list iteration.
fn live_set_has_results(
    vm: &mut Vm,
    store: ObjRef,
    record: &SetRecord,
    expected: bool,
) -> VmResult<bool> {
    let mut entries = walk(vm, store)?;
    let mut index = 0;
    while let Some((key, _)) = next_live(vm, &mut entries, &mut index, true)? {
        index += 1;
        vm.tick()?;
        if record_has(vm, record, key)? != expected {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn set_operation(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    operation: SetOperation,
) -> VmResult<Value> {
    let store = store_of(vm, this, &[SET], "Set.prototype")?;
    let record = set_record(vm, arg(args, 0))?;
    let own_size = number(vm, store, LIVE)?;
    match operation {
        SetOperation::Union => {
            // The receiver is copied after the iterator is made, which runs user code.
            let (iterator, next) = record_keys(vm, &record)?;
            let mut all = elements(vm, store)?;
            while let Some(key) = crate::iterator_helpers::step_value(vm, iterator, next)? {
                vm.push_within(&mut all, key)?;
            }
            new_set(vm, &all)
        }
        SetOperation::Intersection => {
            let mut kept = Vec::new();
            if own_size <= record.size {
                // The receiver's entries are visited live, as SetData list iteration is: `has`
                // may delete and re-add one, which visits it again, and new_set keeps it once.
                let mut entries = walk(vm, store)?;
                let mut index = 0;
                while let Some((key, _)) = next_live(vm, &mut entries, &mut index, true)? {
                    index += 1;
                    vm.tick()?;
                    if record_has(vm, &record, key)? {
                        vm.push_within(&mut kept, key)?;
                    }
                }
            } else {
                let (iterator, next) = record_keys(vm, &record)?;
                while let Some(key) = crate::iterator_helpers::step_value(vm, iterator, next)? {
                    if holds(vm, store, key)? {
                        vm.push_within(&mut kept, key)?;
                    }
                }
            }
            new_set(vm, &kept)
        }
        SetOperation::Difference => {
            let own = elements(vm, store)?;
            let result = new_set(vm, &own)?;
            let result_store = store_of(vm, result, &[SET], "Set.prototype")?;
            if own_size <= record.size {
                for key in own {
                    vm.tick()?;
                    if record_has(vm, &record, key)? {
                        remove(vm, result_store, key)?;
                    }
                }
            } else {
                let (iterator, next) = record_keys(vm, &record)?;
                while let Some(key) = crate::iterator_helpers::step_value(vm, iterator, next)? {
                    remove(vm, result_store, normalize_zero(key))?;
                }
            }
            Ok(result)
        }
        SetOperation::SymmetricDifference => {
            // The receiver is copied after the iterator is made, which runs user code.
            let (iterator, next) = record_keys(vm, &record)?;
            let own = elements(vm, store)?;
            let result = new_set(vm, &own)?;
            let result_store = store_of(vm, result, &[SET], "Set.prototype")?;
            while let Some(key) = crate::iterator_helpers::step_value(vm, iterator, next)? {
                let key = normalize_zero(key);
                if holds(vm, store, key)? {
                    remove(vm, result_store, key)?;
                } else if !holds(vm, result_store, key)? {
                    insert(vm, result_store, key, key)?;
                }
            }
            Ok(result)
        }
        SetOperation::IsSubsetOf => {
            if own_size > record.size {
                return Ok(Value::FALSE);
            }
            Ok(Value::bool(live_set_has_results(vm, store, &record, true)?))
        }
        SetOperation::IsSupersetOf => {
            if own_size < record.size {
                return Ok(Value::FALSE);
            }
            let (iterator, next) = record_keys(vm, &record)?;
            while let Some(key) = crate::iterator_helpers::step_value(vm, iterator, next)? {
                if !holds(vm, store, key)? {
                    crate::iterator_helpers::close_normal(vm, iterator)?;
                    return Ok(Value::FALSE);
                }
            }
            Ok(Value::TRUE)
        }
        SetOperation::IsDisjointFrom => {
            if own_size <= record.size {
                return Ok(Value::bool(live_set_has_results(
                    vm, store, &record, false,
                )?));
            } else {
                let (iterator, next) = record_keys(vm, &record)?;
                while let Some(key) = crate::iterator_helpers::step_value(vm, iterator, next)? {
                    if holds(vm, store, key)? {
                        crate::iterator_helpers::close_normal(vm, iterator)?;
                        return Ok(Value::FALSE);
                    }
                }
            }
            Ok(Value::TRUE)
        }
    }
}
