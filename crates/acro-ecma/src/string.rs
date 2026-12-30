//! JavaScript strings and the ECMA-262 number/string conversions.
//!
//! A string is a sequence of UTF-16 code units. It is stored as Latin-1 when every unit is
//! below 256, which halves memory for ASCII-heavy web text. The representation is canonical, so
//! derived equality and hashing are JavaScript string equality.

use core::fmt::Write as _;
use core::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher};

/// Blocks from this size on are only asked for where it can be told that there is no memory. A
/// system that is out of memory refuses large blocks first, and scripts can ask for many of those.
const LARGE_BYTES: usize = 64 * 1024;

/// Work that takes less than this in all is not checked before it starts: the check would add more
/// to the memory in use than most such work does.
const LARGE_WORK_BYTES: usize = 512 * 1024;

/// Whether a block of `bytes` can be had, for code that allocates one where it cannot fail. An
/// allocation that fails there would end the process.
#[inline]
pub(crate) fn room(bytes: usize) -> Option<()> {
    if bytes < LARGE_BYTES {
        return Some(());
    }
    probe(bytes)
}

/// Whether `list` can take one more item. Lists that grow by what a script has are asked before each
/// `push`, which then cannot fail.
#[inline]
pub(crate) fn can_grow<T>(list: &mut Vec<T>) -> bool {
    list.len() < list.capacity() || list.try_reserve(1).is_ok()
}

/// Whether `table` can take one more entry.
#[inline]
pub(crate) fn can_insert<K, V, S>(table: &mut std::collections::HashMap<K, V, S>) -> bool
where
    K: Eq + Hash,
    S: BuildHasher,
{
    table.len() < table.capacity() || table.try_reserve(1).is_ok()
}

/// As [`room`], for code that allocates about `bytes` in parts.
#[inline]
pub(crate) fn room_for_work(bytes: usize) -> Option<()> {
    if bytes < LARGE_WORK_BYTES {
        return Some(());
    }
    probe(bytes)
}

#[cold]
fn probe(bytes: usize) -> Option<()> {
    let mut block = Vec::<u8>::new();
    block.try_reserve_exact(bytes).ok()?;
    // The attempt has to stay, though nothing is written to the block.
    core::hint::black_box(&block);
    Some(())
}

/// The bytes of a Latin-1 string. Short ones, which most names and pieces of text are, stay in
/// the record of the string, so that they need no allocation.
pub struct Latin1(Bytes);

const SHORT_BYTES: usize = 22;

enum Bytes {
    Short { len: u8, bytes: [u8; SHORT_BYTES] },
    Long(Box<[u8]>),
    Static(&'static [u8]),
}

const _: () = assert!(core::mem::size_of::<JsStr>() == 24);

impl Latin1 {
    /// The parts one after the other.
    pub(crate) fn join(parts: &[&[u8]]) -> Self {
        let len = parts.iter().map(|part| part.len()).sum();
        if len > SHORT_BYTES {
            let mut bytes = Vec::with_capacity(len);
            for part in parts {
                bytes.extend_from_slice(part);
            }
            return Self(Bytes::Long(bytes.into()));
        }
        let mut bytes = [0; SHORT_BYTES];
        let mut at = 0;
        for part in parts {
            bytes[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        Self(Bytes::Short {
            len: len as u8,
            bytes,
        })
    }

    /// The bytes that are outside the record.
    fn allocated_bytes(&self) -> usize {
        match &self.0 {
            Bytes::Short { .. } | Bytes::Static(_) => 0,
            Bytes::Long(bytes) => bytes.len(),
        }
    }
}

impl core::ops::Deref for Latin1 {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        match &self.0 {
            Bytes::Short { len, bytes } => &bytes[..usize::from(*len).min(SHORT_BYTES)],
            Bytes::Long(bytes) => bytes,
            Bytes::Static(bytes) => bytes,
        }
    }
}

impl From<&[u8]> for Latin1 {
    fn from(bytes: &[u8]) -> Self {
        Self::join(&[bytes])
    }
}

impl From<Vec<u8>> for Latin1 {
    fn from(bytes: Vec<u8>) -> Self {
        if bytes.len() > SHORT_BYTES {
            return Self(Bytes::Long(bytes.into()));
        }
        Self::join(&[&bytes])
    }
}

impl Default for Latin1 {
    fn default() -> Self {
        Self::join(&[])
    }
}

impl PartialEq for Latin1 {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Latin1 {}

impl core::fmt::Debug for Latin1 {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        (**self).fmt(formatter)
    }
}

/// The units of a string that is not Latin-1. A character or two stay in the record of the string.
pub struct Wide(Units);

const SHORT_UNITS: usize = 3;

enum Units {
    Short { len: u16, units: [u16; SHORT_UNITS] },
    Long(Box<[u16]>),
}

impl Wide {
    /// The bytes that are outside the record.
    fn allocated_bytes(&self) -> usize {
        match &self.0 {
            Units::Short { .. } => 0,
            Units::Long(units) => units.len() * 2,
        }
    }
}

impl core::ops::Deref for Wide {
    type Target = [u16];

    #[inline]
    fn deref(&self) -> &[u16] {
        match &self.0 {
            Units::Short { len, units } => &units[..usize::from(*len).min(SHORT_UNITS)],
            Units::Long(units) => units,
        }
    }
}

impl From<&[u16]> for Wide {
    fn from(units: &[u16]) -> Self {
        if units.len() > SHORT_UNITS {
            return Self(Units::Long(units.into()));
        }
        let mut short = [0; SHORT_UNITS];
        short[..units.len()].copy_from_slice(units);
        Self(Units::Short {
            len: units.len() as u16,
            units: short,
        })
    }
}

impl From<Vec<u16>> for Wide {
    fn from(units: Vec<u16>) -> Self {
        if units.len() > SHORT_UNITS {
            return Self(Units::Long(units.into()));
        }
        units.as_slice().into()
    }
}

impl PartialEq for Wide {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Wide {}

impl core::fmt::Debug for Wide {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        (**self).fmt(formatter)
    }
}

// Not `Clone`, since there may be no memory for a copy: see [`JsStr::try_clone`].
#[derive(Debug, PartialEq, Eq)]
pub enum JsStr {
    Latin1(Latin1),
    Utf16(Wide),
}

impl JsStr {
    /// An ASCII text that is part of the engine.
    pub(crate) const fn known(text: &'static str) -> Self {
        let text = text.as_bytes();
        if text.len() > SHORT_BYTES {
            return Self::Latin1(Latin1(Bytes::Static(text)));
        }
        let mut bytes = [0; SHORT_BYTES];
        let mut at = 0;
        while at < text.len() {
            bytes[at] = text[at];
            at += 1;
        }
        Self::Latin1(Latin1(Bytes::Short {
            len: text.len() as u8,
            bytes,
        }))
    }

    #[must_use]
    pub fn from_units(units: &[u16]) -> Self {
        if units.iter().all(|&unit| unit < 256) {
            if units.len() <= SHORT_BYTES {
                let mut bytes = [0; SHORT_BYTES];
                for (byte, &unit) in bytes.iter_mut().zip(units) {
                    *byte = unit as u8;
                }
                return Self::Latin1(bytes[..units.len()].into());
            }
            let bytes: Vec<u8> = units.iter().map(|&unit| unit as u8).collect();
            Self::Latin1(bytes.into())
        } else {
            Self::Utf16(units.into())
        }
    }

    #[must_use]
    pub fn from_str_lossless(text: &str) -> Self {
        if text.is_ascii() {
            Self::Latin1(text.as_bytes().into())
        } else {
            let units: Vec<u16> = text.encode_utf16().collect();
            Self::from_units(&units)
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Latin1(bytes) => bytes.len(),
            Self::Utf16(units) => units.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn unit(&self, index: usize) -> Option<u16> {
        match self {
            Self::Latin1(bytes) => bytes.get(index).map(|&byte| u16::from(byte)),
            Self::Utf16(units) => units.get(index).copied(),
        }
    }

    /// Bytes owned by this string's payload, used for heap accounting.
    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        match self {
            Self::Latin1(bytes) => bytes.allocated_bytes(),
            Self::Utf16(units) => units.allocated_bytes(),
        }
    }

    pub fn push_units_to(&self, out: &mut Vec<u16>) {
        match self {
            Self::Latin1(bytes) => out.extend(bytes.iter().map(|&byte| u16::from(byte))),
            Self::Utf16(units) => out.extend_from_slice(units),
        }
    }

    /// Both texts, or `None` when there is no memory for them.
    #[must_use]
    pub(crate) fn concat(&self, other: &Self) -> Option<Self> {
        room((self.len() + other.len()) * 2)?;
        Some(self.joined(other))
    }

    /// As [`Self::concat`], after a check that there is [`room`].
    pub(crate) fn joined(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Latin1(left), Self::Latin1(right)) => Self::Latin1(Latin1::join(&[left, right])),
            _ => {
                let mut units = Vec::with_capacity(self.len() + other.len());
                self.push_units_to(&mut units);
                other.push_units_to(&mut units);
                Self::Utf16(units.into())
            }
        }
    }

    /// Source text for the parser. Lone surrogates become U+FFFD, and each one is listed by its
    /// byte offset in the text with its code unit, so the lexer can restore it in literals.
    #[must_use]
    pub fn to_source_text(&self) -> (String, Vec<(u32, u16)>) {
        let mut text = String::with_capacity(self.len());
        let mut lone = Vec::new();
        self.push_source_text(&mut text, &mut lone);
        (text, lone)
    }

    /// [`Self::to_source_text`] after the text that is there.
    pub(crate) fn push_source_text(&self, text: &mut String, lone: &mut Vec<(u32, u16)>) {
        let units = match self {
            Self::Latin1(bytes) => match core::str::from_utf8(bytes) {
                Ok(ascii) if ascii.is_ascii() => return text.push_str(ascii),
                _ => return text.extend(bytes.iter().map(|&byte| char::from(byte))),
            },
            Self::Utf16(units) => units,
        };
        for decoded in char::decode_utf16(units.iter().copied()) {
            match decoded {
                Ok(character) => text.push(character),
                Err(error) => {
                    lone.push((text.len() as u32, error.unpaired_surrogate()));
                    text.push(char::REPLACEMENT_CHARACTER);
                }
            }
        }
    }

    /// Lossy conversion for host-facing text: lone surrogates become U+FFFD.
    #[must_use]
    pub fn to_rust_string(&self) -> String {
        match self {
            Self::Latin1(bytes) if bytes.is_ascii() => {
                String::from_utf8(bytes.to_vec()).unwrap_or_default()
            }
            Self::Latin1(bytes) => bytes.iter().map(|&byte| char::from(byte)).collect(),
            Self::Utf16(units) => char::decode_utf16(units.iter().copied())
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
        }
    }

    /// The code units from `from` up to `to`, or `None` when there is no memory for them.
    #[must_use]
    pub(crate) fn slice(&self, from: usize, to: usize) -> Option<Self> {
        match self {
            Self::Latin1(bytes) => {
                let part = bytes.get(from..to)?;
                if part.len() <= SHORT_BYTES {
                    return Some(Self::Latin1(part.into()));
                }
                let mut copy = Vec::new();
                copy.try_reserve_exact(part.len()).ok()?;
                copy.extend_from_slice(part);
                Some(Self::Latin1(copy.into()))
            }
            Self::Utf16(units) => {
                let units = units.get(from..to)?;
                room(units.len() * 2)?;
                Some(Self::from_units(units))
            }
        }
    }

    /// A copy, or `None` when there is no memory for it.
    #[inline]
    pub(crate) fn try_clone(&self) -> Option<Self> {
        Some(match self {
            Self::Latin1(Latin1(bytes)) => Self::Latin1(Latin1(match *bytes {
                Bytes::Short { len, bytes } => Bytes::Short { len, bytes },
                Bytes::Static(text) => Bytes::Static(text),
                Bytes::Long(ref bytes) => {
                    room(bytes.len())?;
                    Bytes::Long((**bytes).into())
                }
            })),
            Self::Utf16(Wide(units)) => Self::Utf16(Wide(match *units {
                Units::Short { len, units } => Units::Short { len, units },
                Units::Long(ref units) => {
                    room(units.len() * 2)?;
                    Units::Long((**units).into())
                }
            })),
        })
    }

    /// Looks for `needle`, which is not empty, from the unit `from`, but does not compare many
    /// more than `effort` units.
    pub(crate) fn search(&self, needle: &Self, from: usize, effort: usize) -> Search {
        match (self, needle) {
            (Self::Latin1(text), Self::Latin1(needle)) => search_units(text, needle, from, effort),
            (Self::Utf16(text), Self::Utf16(needle)) => search_units(text, needle, from, effort),
            (Self::Latin1(text), Self::Utf16(needle)) => search_units(text, needle, from, effort),
            (Self::Utf16(text), Self::Latin1(needle)) => search_units(text, needle, from, effort),
        }
    }

    /// Whether the code units are the same. Most texts that differ do so in length or at the start.
    #[inline]
    #[must_use]
    pub(crate) fn same_units(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Latin1(left), Self::Latin1(right)) => {
                left.len() == right.len()
                    && left.first() == right.first()
                    && (left.len() < 2 || **left == **right)
            }
            _ => self.len() == other.len() && self.cmp_units(other).is_eq(),
        }
    }

    /// Compares by UTF-16 code units, as the relational operators require.
    #[must_use]
    pub fn cmp_units(&self, other: &Self) -> core::cmp::Ordering {
        match (self, other) {
            (Self::Latin1(left), Self::Latin1(right)) => (**left).cmp(right),
            _ => {
                let length = self.len().min(other.len());
                for index in 0..length {
                    let ordering = self.unit(index).cmp(&other.unit(index));
                    if ordering.is_ne() {
                        return ordering;
                    }
                }
                self.len().cmp(&other.len())
            }
        }
    }
}

/// Fast multiply-rotate hasher for engine tables keyed by script-chosen names.
///
/// The state starts from a per-process random seed and `finish` applies a full avalanche mix,
/// so colliding keys cannot be precomputed offline: unseeded, 20,000 precomputed property names
/// sharing their low 15 hash bits made compilation 5.5 times slower. It is still not a
/// cryptographic hash.
#[derive(Clone, Copy)]
pub struct FastHasher(u64);

impl Default for FastHasher {
    #[inline]
    fn default() -> Self {
        Self(hash_seed())
    }
}

/// Process-wide random seed, drawn once from the standard library's randomly keyed hasher.
fn hash_seed() -> u64 {
    static SEED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *SEED.get_or_init(|| {
        use std::hash::BuildHasher;
        std::collections::hash_map::RandomState::new().hash_one(0x6163_726f_6563_6d61_u64)
    })
}

/// MurmurHash3's 64-bit finalizer: every output bit depends on every input bit.
#[inline]
const fn avalanche(mut value: u64) -> u64 {
    value ^= value >> 33;
    value = value.wrapping_mul(0xff51_afd7_ed55_8ccd);
    value ^= value >> 33;
    value = value.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    value ^ (value >> 33)
}

/// A hash of numbers that the engine assigned, which depends on the seed of the process.
#[inline]
pub(crate) fn hash_ids(ids: u64) -> u64 {
    avalanche(ids ^ hash_seed())
}

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        avalanche(self.0)
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_u16(&mut self, value: u16) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

/// A string made of parts. It has one byte for each unit until a part needs two.
pub(crate) enum TextBuilder {
    Latin1(Vec<u8>),
    Utf16(Vec<u16>),
}

impl TextBuilder {
    pub(crate) const fn new() -> Self {
        Self::Latin1(Vec::new())
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Latin1(bytes) => bytes.len(),
            Self::Utf16(units) => units.len(),
        }
    }

    /// Appends the characters whose code units are `bytes`.
    #[inline]
    #[must_use]
    pub(crate) fn push_bytes(&mut self, bytes: &[u8]) -> Option<()> {
        match self {
            Self::Latin1(own) => {
                own.try_reserve(bytes.len()).ok()?;
                own.extend_from_slice(bytes);
            }
            Self::Utf16(own) => {
                own.try_reserve(bytes.len()).ok()?;
                own.extend(bytes.iter().map(|&byte| u16::from(byte)));
            }
        }
        Some(())
    }

    #[inline]
    #[must_use]
    pub(crate) fn push_unit(&mut self, unit: u16) -> Option<()> {
        if let (Self::Latin1(own), Ok(byte)) = (&mut *self, u8::try_from(unit)) {
            own.try_reserve(1).ok()?;
            own.push(byte);
            return Some(());
        }
        self.widen(1)?;
        if let Self::Utf16(own) = self {
            own.try_reserve(1).ok()?;
            own.push(unit);
        }
        Some(())
    }

    #[inline]
    fn widen(&mut self, more: usize) -> Option<()> {
        match self {
            Self::Latin1(_) => self.widen_now(more),
            Self::Utf16(_) => Some(()),
        }
    }

    /// Goes on with two bytes for each unit, with room for `more` units.
    #[cold]
    fn widen_now(&mut self, more: usize) -> Option<()> {
        if let Self::Latin1(own) = self {
            let mut wide = Vec::new();
            wide.try_reserve(own.len() + more).ok()?;
            wide.extend(own.iter().map(|&byte| u16::from(byte)));
            *self = Self::Utf16(wide);
        }
        Some(())
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        match self {
            Self::Latin1(bytes) => bytes.truncate(len),
            Self::Utf16(units) => units.truncate(len),
        }
    }

    /// Appends `part`. The result is `None` when there is no memory for it.
    pub(crate) fn push(&mut self, part: &JsStr) -> Option<()> {
        self.push_range(part, 0, part.len())
    }

    /// As [`Self::push`], for the units of `part` from `from` up to `to`.
    pub(crate) fn push_range(&mut self, part: &JsStr, from: usize, to: usize) -> Option<()> {
        match part {
            JsStr::Latin1(bytes) => {
                let bytes = bytes.get(from..to)?;
                match self {
                    Self::Latin1(own) => {
                        own.try_reserve(bytes.len()).ok()?;
                        own.extend_from_slice(bytes);
                    }
                    Self::Utf16(_) => self.push_bytes(bytes)?,
                }
            }
            JsStr::Utf16(units) => {
                let units = units.get(from..to)?;
                self.widen(units.len())?;
                if let Self::Utf16(own) = self {
                    own.try_reserve(units.len()).ok()?;
                    own.extend_from_slice(units);
                }
            }
        }
        Some(())
    }

    /// Makes room for `len` more units of the width of `text`.
    pub(crate) fn reserve_like(&mut self, text: &JsStr, len: usize) -> Option<()> {
        if let (true, JsStr::Utf16(_)) = (self.len() == 0, text) {
            *self = Self::Utf16(Vec::new());
        }
        match self {
            Self::Latin1(own) => own.try_reserve_exact(len).ok(),
            Self::Utf16(own) => own.try_reserve_exact(len).ok(),
        }
    }

    /// The string, or `None` when there is no memory for it. Bytes stay in their block, which only
    /// gets smaller. Units are copied, since they may all fit in bytes.
    pub(crate) fn finish(self) -> Option<JsStr> {
        Some(match self {
            Self::Latin1(bytes) => JsStr::Latin1(bytes.into()),
            Self::Utf16(units) => {
                room(units.len() * 2)?;
                JsStr::from_units(&units)
            }
        })
    }
}

/// How far a search for a string came.
pub(crate) enum Search {
    Found(usize, usize),
    /// Nothing was found.
    Missing(usize),
    /// The search has to go on from the first number. The second is the units it compared, as
    /// for the others.
    More(usize, usize),
}

fn search_units<T: Copy + Into<u16>, N: Copy + Into<u16>>(
    text: &[T],
    needle: &[N],
    from: usize,
    effort: usize,
) -> Search {
    let Some((&first, rest)) = needle.split_first() else {
        return Search::Found(from, 0);
    };
    let first: u16 = first.into();
    let mut at = from;
    let mut work = 0;
    loop {
        // The places that are left where the needle would fit.
        let Some(starts) = text
            .len()
            .checked_sub(rest.len())
            .and_then(|end| text.get(at..end))
        else {
            return Search::Missing(work);
        };
        let window = starts.get(..effort).unwrap_or(starts);
        match window.iter().position(|&unit| unit.into() == first) {
            None if window.len() == starts.len() => return Search::Missing(work + window.len()),
            None => return Search::More(at + window.len(), work + window.len()),
            Some(skipped) => {
                work += skipped + needle.len();
                at += skipped;
                let mut others = text[at + 1..].iter().zip(rest);
                if others.all(|(&unit, &wanted)| unit.into() == wanted.into()) {
                    return Search::Found(at, work);
                }
                at += 1;
                if work >= effort {
                    return Search::More(at, work);
                }
            }
        }
    }
}

/// The text of a string, or an ASCII name for which no string is made.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Text<'a> {
    Latin1(&'a [u8]),
    Utf16(&'a [u16]),
}

impl Default for JsStr {
    fn default() -> Self {
        Self::Latin1(Latin1::default())
    }
}

impl JsStr {
    #[inline]
    pub(crate) fn text(&self) -> Text<'_> {
        match self {
            Self::Latin1(bytes) => Text::Latin1(bytes),
            Self::Utf16(units) => Text::Utf16(units),
        }
    }
}

impl Text<'_> {
    /// A hash that depends on the seed of the process. Eight bytes are mixed at a time by folding
    /// a product of twice their width, because with the step of [`FastHasher`] a script could
    /// choose blocks that collide whatever the seed is.
    pub(crate) fn hash(self) -> u64 {
        #[inline]
        fn mix(state: u64, block: u64) -> u64 {
            let product = u128::from(state ^ block) * 0x9e37_79b9_7f4a_7c15;
            product as u64 ^ (product >> 64) as u64
        }
        let seed = hash_seed();
        match self {
            Self::Latin1(bytes) => {
                let mut state = mix(seed, bytes.len() as u64);
                let mut blocks = bytes.chunks_exact(8);
                for block in &mut blocks {
                    let block = block.try_into().map_or(0, u64::from_le_bytes);
                    state = mix(state, block);
                }
                let rest = blocks.remainder().iter();
                let rest = rest.fold(0, |rest, &byte| rest << 8 | u64::from(byte));
                avalanche(mix(state, rest))
            }
            Self::Utf16(units) => {
                let mut state = mix(seed, !(units.len() as u64));
                for &unit in units {
                    state = mix(state, u64::from(unit));
                }
                avalanche(state)
            }
        }
    }
}

// One kind of string never equals the other, so it is not hashed.
impl core::hash::Hash for JsStr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Latin1(bytes) => (**bytes).hash(state),
            Self::Utf16(units) => units.hash(state),
        }
    }
}

pub type FastMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// Single-multiply hasher for keys the engine assigns densely from zero, such as atoms.
///
/// Multiplying by an odd constant is a bijection on every low-bit window, so `k` keys sharing a
/// table of `2^b` buckets need `k * 2^b` assigned IDs: a script pays more to create colliding IDs
/// than the collisions cost. Never use it for keys whose bits a script chooses.
#[derive(Default, Clone, Copy)]
pub struct IdHasher(u64);

impl Hasher for IdHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

pub type IdMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<IdHasher>>;

/// The decimal digits of an integer, written into a buffer that has room for every `i64`.
pub(crate) fn integer_digits(value: i64, buffer: &mut [u8; 20]) -> &[u8] {
    let mut at = buffer.len();
    let mut rest = value.unsigned_abs();
    loop {
        at -= 1;
        buffer[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if value < 0 {
        at -= 1;
        buffer[at] = b'-';
    }
    &buffer[at..]
}

/// The shortest digits of a positive number that is no integer, as an integer, and how many of them
/// follow the point, when these are at most four and there are at most 15 digits in all.
///
/// The quotient of two integers that doubles hold is correctly rounded, so it is `value` exactly
/// when these digits read as `value`. Two decimals of up to 15 digits never read as the same
/// normal number, so no other digits are as short.
#[inline]
fn short_decimal(value: f64) -> Option<(i64, i32)> {
    let mut scale = 1.0;
    for places in 1..=4 {
        scale *= 10.0;
        let significand = (value * scale).round();
        if significand >= 1e15 {
            return None;
        }
        if significand / scale == value {
            return Some((significand as i64, places));
        }
    }
    None
}

/// The integer that a number is, if its digits are those of the shortest form: below 2^53,
/// neighbouring integers are one apart, so all their digits are needed.
#[inline]
pub(crate) fn as_exact_integer(value: f64) -> Option<i64> {
    (value.abs() < 9_007_199_254_740_992.0 && value as i64 as f64 == value).then_some(value as i64)
}

impl JsStr {
    /// ECMA-262 Number::toString(10).
    #[must_use]
    pub fn from_number(value: f64) -> Self {
        match as_exact_integer(value) {
            Some(integer) => Self::Latin1(integer_digits(integer, &mut [0; 20]).into()),
            None => Self::Latin1(NumberText::of(value).as_bytes().into()),
        }
    }

    /// The string with ASCII text put after it, or before it.
    pub(crate) fn with_ascii(&self, text: &[u8], before: bool) -> Self {
        let len = self.len() + text.len();
        match self {
            Self::Latin1(own) => {
                let (first, last) = if before {
                    (text, &**own)
                } else {
                    (&**own, text)
                };
                Self::Latin1(Latin1::join(&[first, last]))
            }
            Self::Utf16(own) => {
                let wide = text.iter().map(|&byte| u16::from(byte));
                let mut units = Vec::with_capacity(len);
                if before {
                    units.extend(wide);
                    units.extend_from_slice(own);
                } else {
                    units.extend_from_slice(own);
                    units.extend(wide);
                }
                Self::Utf16(units.into())
            }
        }
    }
}

/// The ASCII text of a number, which needs no storage of its own. It has room for the longest
/// result of Number.prototype.toFixed: a sign, 21 digits, a point and 100 more digits.
pub(crate) struct NumberText {
    bytes: [u8; 128],
    len: usize,
}

impl NumberText {
    pub(crate) const fn new() -> Self {
        Self {
            bytes: [0; 128],
            len: 0,
        }
    }

    pub(crate) fn push(&mut self, text: &[u8]) {
        let end = self.len + text.len();
        if let Some(place) = self.bytes.get_mut(self.len..end) {
            place.copy_from_slice(text);
            self.len = end;
        }
    }

    pub(crate) fn push_zeros(&mut self, count: i32) {
        for _ in 0..count {
            self.push(b"0");
        }
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    /// ECMA-262 Number::toString(10).
    pub(crate) fn of(value: f64) -> Self {
        let mut out = Self::new();
        if value.is_nan() {
            out.push(b"NaN");
            return out;
        }
        if let Some(integer) = as_exact_integer(value) {
            out.push(integer_digits(integer, &mut [0; 20]));
            return out;
        }
        if value < 0.0 {
            out.push(b"-");
        }
        if value.is_infinite() {
            out.push(b"Infinity");
            return out;
        }
        let mut buffer = [0; 20];
        let mut scientific;
        let even;
        let digits;
        let exponent;
        if let Some((significand, places)) = short_decimal(value.abs()) {
            digits = integer_digits(significand, &mut buffer);
            exponent = digits.len() as i32 - 1 - places;
        } else {
            // `{:e}` prints the shortest round-tripping digits for f64: at most 17 of them, a
            // point and the exponent.
            scientific = Self::new();
            let _ = write!(scientific, "{:e}", value.abs());
            exponent = scientific.take_exponent();
            even = even_digits_of_tie(value.abs(), scientific.as_bytes());
            digits = match &even {
                Some(even) => even.as_bytes(),
                None => scientific.as_bytes(),
            };
        }
        let k = digits.len() as i32;
        let n = exponent + 1;
        if k <= n && n <= 21 {
            out.push(digits);
            out.push_zeros(n - k);
        } else if 0 < n && n <= 21 {
            let (integer, fraction) = digits.split_at(n as usize);
            out.push(integer);
            out.push(b".");
            out.push(fraction);
        } else if -6 < n && n <= 0 {
            out.push(b"0.");
            out.push_zeros(-n);
            out.push(digits);
        } else {
            let (first, rest) = digits.split_at(1);
            out.push(first);
            if !rest.is_empty() {
                out.push(b".");
                out.push(rest);
            }
            out.push(if n - 1 < 0 { b"e-" } else { b"e+" });
            out.push(integer_digits(i64::from(n - 1).abs(), &mut [0; 20]));
        }
        out
    }

    /// Leaves only the digits of what `{:e}` printed, without the point, and gives the exponent.
    pub(crate) fn take_exponent(&mut self) -> i32 {
        let text = self.as_bytes();
        let end = text.iter().position(|&byte| byte == b'e');
        let end = end.unwrap_or(text.len());
        let exponent = core::str::from_utf8(text.get(end + 1..).unwrap_or(&[]))
            .ok()
            .and_then(|exponent| exponent.parse().ok())
            .unwrap_or(0);
        self.len = end;
        if end > 1 {
            self.bytes.copy_within(2..end, 1);
            self.len -= 1;
        }
        exponent
    }
}

impl core::fmt::Write for NumberText {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        if text.len() > self.bytes.len() - self.len {
            return Err(core::fmt::Error);
        }
        self.push(text.as_bytes());
        Ok(())
    }
}

/// ECMA-262 Number::toString(10).
#[must_use]
pub fn number_to_string(value: f64) -> String {
    let text = NumberText::of(value);
    text.as_bytes()
        .iter()
        .map(|&byte| char::from(byte))
        .collect()
}

/// The exponent of the lowest set bit of a finite number that is not zero: the number is odd
/// after division by two to this power.
pub(crate) fn lowest_bit(value: f64) -> i32 {
    let bits = value.to_bits();
    let fraction = bits & ((1 << 52) - 1);
    let (significand, exponent) = match (bits >> 52) as i32 & 0x7FF {
        0 => (fraction, -1074),
        biased => (fraction | 1 << 52, biased - 1075),
    };
    exponent + significand.trailing_zeros() as i32
}

/// The digits to use instead of the shortest digits `{:e}` printed, when another decimal of that
/// length is as close to `value`. Number::toString recommends the even one of the two (ECMA-262
/// 6.1.6.1.20, note 2), and `{:e}` takes the higher one.
fn even_digits_of_tie(value: f64, digits: &[u8]) -> Option<String> {
    // Different decimals of 15 digits are different numbers, unless these are subnormal, which
    // have too many decimal places for a tie.
    if digits.len() <= 15 {
        return None;
    }
    let bits = value.to_bits();
    let fraction = bits & ((1 << 52) - 1);
    let (significand, exponent) = match (bits >> 52) as i32 {
        0 => (fraction, -1074),
        biased => (fraction | 1 << 52, biased - 1075),
    };
    let zeros = significand.trailing_zeros();
    // `value` is odd / 2^places, whose exact decimal is odd * 5^places without its point. In a tie
    // that decimal is one digit longer than the shortest, so it has at most 18 digits. Without
    // decimal places there is no tie: half of the last digit is more than the rounding error.
    let places = u32::try_from(-(exponent + zeros as i32)).ok()?;
    if places == 0 || places > 25 {
        return None;
    }
    let exact = u128::from(significand >> zeros) * 5u128.pow(places);
    let below = exact / 10;
    if below >= 10u128.pow(17) || below.to_string().len() != digits.len() {
        return None;
    }
    let even = (below + (below & 1)).to_string();
    // Below a power of two the numbers are closer together, so the lower decimal can belong to
    // another number.
    let reads_back = format!("{even}e-{}", places - 1).parse() == Ok(value);
    (reads_back && even.as_bytes() != digits).then_some(even)
}

/// WhiteSpace or LineTerminator (ECMA-262 12.2, 12.3): the Zs characters, the ASCII controls
/// TAB, LF, VT, FF and CR, ZWNBSP and the two Unicode line terminators. Unlike Unicode's
/// White_Space property it excludes U+0085 NEXT LINE.
pub(crate) fn is_js_whitespace(unit: u16) -> bool {
    matches!(
        unit,
        0x09 | 0x0A | 0x0B | 0x0C | 0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000
            ..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF
    )
}

/// ECMA-262 StringToNumber. Most web numeric strings are Latin-1;
/// scan their code units in place and parse an ASCII slice without scratch Vecs.
#[must_use]
pub fn string_to_number(text: &JsStr) -> f64 {
    let mut start = 0;
    while start < text.len() && is_js_whitespace(text.unit(start).unwrap_or(0)) {
        start += 1;
    }
    if start == text.len() {
        return 0.0;
    }
    let mut end = text.len();
    while end > start && is_js_whitespace(text.unit(end - 1).unwrap_or(0)) {
        end -= 1;
    }
    match text {
        JsStr::Latin1(bytes) => {
            let trimmed = &bytes[start..end];
            // ECMAScript numeric grammar is ASCII after Unicode whitespace trim.
            if !trimmed.is_ascii() {
                return f64::NAN;
            }
            let Ok(ascii) = core::str::from_utf8(trimmed) else {
                return f64::NAN;
            };
            parse_numeric_literal(ascii).unwrap_or(f64::NAN)
        }
        JsStr::Utf16(units) => {
            let trimmed = &units[start..end];
            if trimmed.iter().any(|&unit| unit > 0x7F) {
                return f64::NAN;
            }
            // A noncanonical UTF-16 representation still needs one conversion,
            // but no longer duplicates the entire source before trimming.
            let ascii: Vec<u8> = trimmed.iter().map(|&unit| unit as u8).collect();
            let Ok(ascii) = core::str::from_utf8(&ascii) else {
                return f64::NAN;
            };
            parse_numeric_literal(ascii).unwrap_or(f64::NAN)
        }
    }
}

fn parse_radix_integer(digits: &str, radix: u32) -> Option<f64> {
    if digits.is_empty() {
        return None;
    }
    if !digits.chars().all(|digit| digit.is_digit(radix)) {
        return None;
    }
    let digits = digits.chars().filter_map(|digit| digit.to_digit(radix));
    Some(power_radix_value(digits, radix))
}

/// The Number nearest to the integer with these digits, for a `radix` that is a power of two.
/// Adding digit by digit in Numbers would round more than once.
pub(crate) fn power_radix_value(digits: impl Iterator<Item = u32>, radix: u32) -> f64 {
    let bits = radix.trailing_zeros();
    let (mut leading, mut rest, mut exponent) = (0_u64, false, 0_u64);
    for digit in digits {
        if leading >> (u64::BITS - bits) == 0 {
            leading = leading << bits | u64::from(digit);
        } else {
            // There are at least 59 leading bits now, so only whether a later one is set matters.
            rest |= digit != 0;
            exponent += u64::from(bits);
        }
    }
    let leading = (leading | u64::from(rest)) as f64;
    match exponent {
        0..=1023 => leading * f64::from_bits((1023 + exponent) << 52),
        _ => f64::INFINITY,
    }
}

fn parse_numeric_literal(text: &str) -> Option<f64> {
    if let [b'0', letter, ..] = text.as_bytes() {
        let radix = match letter {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            b'b' | b'B' => 2,
            _ => 0,
        };
        if radix != 0 {
            return parse_radix_integer(text.get(2..)?, radix);
        }
    }
    let (negative, body) = match text.as_bytes().first() {
        Some(b'+') => (false, text.get(1..)?),
        Some(b'-') => (true, text.get(1..)?),
        _ => (false, text),
    };
    let magnitude = if body == "Infinity" {
        f64::INFINITY
    } else {
        if body.is_empty() || decimal_length(body.as_bytes()) != body.len() {
            return None;
        }
        body.parse::<f64>().ok()?
    };
    Some(if negative { -magnitude } else { magnitude })
}

/// The length of the longest decimal literal without a sign that `bytes` begins with, or zero.
pub(crate) fn decimal_length(bytes: &[u8]) -> usize {
    let digits_from = |start: usize| {
        let digits = bytes.get(start..).unwrap_or_default().iter();
        digits.take_while(|byte| byte.is_ascii_digit()).count()
    };
    let integer = digits_from(0);
    let mut end = integer;
    if bytes.get(end) == Some(&b'.') {
        let fraction = digits_from(end + 1);
        if integer + fraction > 0 {
            end += 1 + fraction;
        }
    }
    if end > 0 && matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits_from(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    end
}

/// ECMA-262 ToIntegerOrInfinity of a number: NaN and negative zero give +0. The cast there and
/// back takes a few instructions, where `trunc` calls a function on targets without SSE4.1.
#[inline]
#[must_use]
pub(crate) fn to_integer(value: f64) -> f64 {
    let whole = value as i64 as f64;
    // Values from 2^63 have no fraction, and the cast gives 0 for NaN.
    if value.abs() >= 9_223_372_036_854_775_808.0 {
        return value;
    }
    whole
}

/// ECMA-262 ToInt32.
#[must_use]
pub fn to_int32(value: f64) -> i32 {
    to_uint32(value) as i32
}

/// ECMA-262 ToUint32.
#[must_use]
pub fn to_uint32(value: f64) -> u32 {
    // The low half of the integer part, which this cast gives for either sign. Asking for the
    // sign first is slow where it is as good as random, as in the state of a hash.
    if value.abs() < 9_223_372_036_854_775_808.0 {
        return (value as i64) as u32;
    }
    large_to_uint32(value)
}

/// [`to_uint32`] for a value that does not fit in 64 bits, or is not finite.
#[cold]
#[inline(never)]
fn large_to_uint32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    value.rem_euclid(4_294_967_296.0) as u32
}

/// Returns the array index for a canonical numeric string such as `"12"`.
#[must_use]
pub fn parse_array_index(text: &JsStr) -> Option<u32> {
    let JsStr::Latin1(bytes) = text else {
        return None;
    };
    if bytes.is_empty() || bytes.len() > 10 || (bytes.len() > 1 && bytes.first() == Some(&b'0')) {
        return None;
    }
    let mut value = 0_u64;
    for &byte in bytes.iter() {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u64::from(byte - b'0');
    }
    (value < u64::from(u32::MAX)).then_some(value as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash_with(seed: u64, value: u64) -> u64 {
        let mut hasher = FastHasher(seed);
        hasher.write_u64(value);
        hasher.finish()
    }

    #[test]
    fn to_uint32_is_exact_at_the_ends_of_its_paths() {
        let two = |exponent| 2_f64.powi(exponent);
        for (value, expected) in [
            (two(63) - 1024.0, u32::MAX - 1023),
            (1024.0 - two(63), 1024),
            (two(63), 0),
            (-two(63), 0),
            (two(63) + 2048.0, 2048),
            (-two(63) - 2048.0, u32::MAX - 2047),
            (two(83) + two(31), 1 << 31),
            (-two(83) - two(31), 1 << 31),
            (two(84), 0),
            (f64::MAX, 0),
            (-0.9, 0),
            (-two(32) - 1.5, u32::MAX),
            (f64::NAN, 0),
            (f64::NEG_INFINITY, 0),
        ] {
            assert_eq!(to_uint32(value), expected, "ToUint32({value})");
        }
    }

    #[test]
    fn to_uint32_small_number_fast_path_matches_modulo() {
        const MODULUS: f64 = 4_294_967_296.0;
        let boundary = [
            f64::NEG_INFINITY,
            -1e300,
            -MODULUS - 1.0,
            -MODULUS,
            -MODULUS + 0.5,
            -1.75,
            -0.0,
            0.0,
            0.25,
            1.75,
            2_147_483_648.0,
            MODULUS - 1.0,
            MODULUS,
            MODULUS + 1.0,
            9_007_199_254_740_992.0,
            1e300,
            f64::INFINITY,
            f64::NAN,
        ];
        for value in boundary
            .into_iter()
            .chain((-4096..=4096).map(|n| f64::from(n) * 0.75))
        {
            let expected = if value.is_finite() {
                value.trunc().rem_euclid(MODULUS) as u32
            } else {
                0
            };
            assert_eq!(to_uint32(value), expected, "ToUint32({value})");
        }
    }

    #[test]
    fn string_to_number_keeps_ecmascript_whitespace_and_number_edge_cases() {
        let cases = [
            ("", 0.0),
            ("  \t ", 0.0),
            (" 12.5 ", 12.5),
            ("0x10", 16.0),
            ("1e3", 1_000.0),
            ("-0", -0.0),
            ("Infinity", f64::INFINITY),
            ("\u{00A0} -0 \u{FEFF}", -0.0),
        ];
        for (input, expected) in cases {
            let canonical = JsStr::from_str_lossless(input);
            let utf16 = JsStr::Utf16(input.encode_utf16().collect::<Vec<_>>().into());
            for text in [&canonical, &utf16] {
                assert_eq!(
                    string_to_number(text).to_bits(),
                    expected.to_bits(),
                    "StringToNumber of {input:?}"
                );
            }
        }
        for text in [
            JsStr::from_str_lossless("not a number"),
            JsStr::from_str_lossless("\u{0661}"),
            JsStr::Utf16(vec![0xD800, 0x0031].into()),
        ] {
            assert!(string_to_number(&text).is_nan());
        }
    }

    #[test]
    fn hasher_output_depends_on_the_seed() {
        assert_eq!(FastHasher::default().0, FastHasher::default().0);
        let differing = (0..64_u64)
            .filter(|&seed| hash_with(seed, 7) != hash_with(seed + 64, 7))
            .count();
        assert_eq!(differing, 64);
    }

    #[test]
    fn id_hasher_spreads_dense_ids_over_every_low_bit_window() {
        let mut seen = vec![false; 1 << 16];
        for id in 0..1_u32 << 16 {
            let mut hasher = IdHasher::default();
            hasher.write_u32(id);
            let bucket = (hasher.finish() & 0xffff) as usize;
            assert!(!seen[bucket], "ids collide in the low 16 bits");
            seen[bucket] = true;
        }
    }

    #[test]
    fn hasher_flips_about_half_the_output_bits_per_input_bit() {
        let mut flipped = 0_u32;
        let mut trials = 0_u32;
        for value in 0..64_u64 {
            for bit in 0..64 {
                flipped += (hash_with(0, value) ^ hash_with(0, value ^ (1 << bit))).count_ones();
                trials += 1;
            }
        }
        let mean = f64::from(flipped) / f64::from(trials);
        assert!((30.0..34.0).contains(&mean), "mean flipped bits {mean}");
    }

    #[test]
    fn number_to_string_follows_ecma_262() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (123_456_789.0, "123456789"),
            (0.1, "0.1"),
            (0.000_001, "0.000001"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (123e20, "1.23e+22"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (0.1 + 0.2, "0.30000000000000004"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (value, expected) in cases {
            assert_eq!(number_to_string(value), expected, "{value:e}");
        }
    }

    #[test]
    fn short_text_is_in_the_record() {
        for len in [0, 1, SHORT_BYTES - 1, SHORT_BYTES, SHORT_BYTES + 1, 100] {
            let text: String = (0..len)
                .map(|at| char::from(b'a' + (at % 26) as u8))
                .collect();
            let allocated = if len > SHORT_BYTES { len } else { 0 };
            let units: Vec<u16> = text.encode_utf16().collect();
            let (start, end) = text.as_bytes().split_at(len / 3);
            for made in [
                JsStr::from_str_lossless(&text),
                JsStr::from_units(&units),
                JsStr::Latin1(text.as_bytes().to_vec().into()),
                JsStr::Latin1(start.into())
                    .concat(&JsStr::Latin1(end.into()))
                    .expect("memory"),
                JsStr::Latin1(start.into()).with_ascii(end, false),
                JsStr::Latin1(end.into()).with_ascii(start, true),
            ] {
                assert_eq!(made, JsStr::from_str_lossless(&text));
                assert_eq!((made.len(), made.payload_bytes()), (len, allocated));
                assert_eq!(made.to_rust_string(), text);
            }
        }
    }

    #[test]
    fn integers_are_written_without_a_string() {
        for value in [0, 1, 9, 10, 99, 100, 9_007_199_254_740_991, i64::MAX] {
            assert_eq!(
                integer_digits(value, &mut [0; 20]),
                value.to_string().as_bytes()
            );
            assert_eq!(
                integer_digits(-value, &mut [0; 20]),
                (-value).to_string().as_bytes()
            );
        }
        assert_eq!(
            integer_digits(i64::MIN, &mut [0; 20]),
            i64::MIN.to_string().as_bytes()
        );
        for value in [
            0.0,
            -0.0,
            -7.0,
            0.5,
            1e15,
            1e16,
            1e21,
            f64::NAN,
            f64::INFINITY,
        ] {
            let expected = JsStr::from_str_lossless(&number_to_string(value));
            assert_eq!(JsStr::from_number(value), expected);
        }
    }

    #[test]
    fn text_joins_on_either_side() {
        for (own, before) in [
            ("", true),
            ("ab", false),
            ("ab", true),
            ("\u{e9}\u{4e00}", true),
            ("\u{4e00}", false),
        ] {
            let string = JsStr::from_str_lossless(own);
            let expected = if before {
                format!("12{own}")
            } else {
                format!("{own}12")
            };
            assert_eq!(
                string.with_ascii(b"12", before),
                JsStr::from_str_lossless(&expected)
            );
        }
    }

    #[test]
    fn integers_have_the_digits_of_the_shortest_form() {
        // The digits `{:e}` prints for an integer, without its point and with its zeros.
        let shortest = |value: f64| {
            let text = format!("{:e}", value.abs());
            let (mantissa, exponent) = text.split_once('e').expect("an exponent");
            let mut digits: String = mantissa.chars().filter(|unit| *unit != '.').collect();
            let zeros = exponent.parse::<usize>().expect("an integer") + 1 - digits.len();
            digits.extend(core::iter::repeat_n('0', zeros));
            format!("{}{digits}", if value < 0.0 { "-" } else { "" })
        };
        for power in 0..=60 {
            let power = 2_f64.powi(power);
            for value in [power - 1.0, power, power + 1.0, power * 1.25].map(f64::trunc) {
                if value != 0.0 {
                    assert_eq!(number_to_string(value), shortest(value));
                    assert_eq!(number_to_string(-value), shortest(-value));
                }
            }
        }
        let mut seed = 1_u64;
        for _ in 0..200_000 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let value = (seed >> (11 + seed % 50)) as f64 + 1.0;
            assert_eq!(number_to_string(value), shortest(value));
        }
    }

    #[test]
    fn string_to_number_follows_string_numeric_literal() {
        let cases: [(&str, f64); 12] = [
            ("", 0.0),
            ("  \n ", 0.0),
            ("42", 42.0),
            (" -1.5e3 ", -1500.0),
            (".5", 0.5),
            ("5.", 5.0),
            ("0x1F", 31.0),
            ("0b101", 5.0),
            ("0o17", 15.0),
            ("Infinity", f64::INFINITY),
            ("-Infinity", f64::NEG_INFINITY),
            ("\u{FEFF}7\u{3000}", 7.0),
        ];
        for (text, expected) in cases {
            assert_eq!(
                string_to_number(&JsStr::from_str_lossless(text)),
                expected,
                "{text:?}"
            );
        }
        for text in ["inf", "nan", "1_0", "-0x1", "e5", "1e", ".", "+", "12px"] {
            assert!(
                string_to_number(&JsStr::from_str_lossless(text)).is_nan(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn integer_conversions_wrap_modulo_two_to_the_thirty_two() {
        assert_eq!(to_int32(2_147_483_648.0), i32::MIN);
        assert_eq!(to_int32(-1.0), -1);
        assert_eq!(to_uint32(-1.0), u32::MAX);
        assert_eq!(to_int32(f64::NAN), 0);
        assert_eq!(to_int32(4_294_967_297.5), 1);
    }

    #[test]
    fn strings_are_canonical_and_compare_by_code_unit() {
        assert_eq!(
            JsStr::from_units(&[0x61, 0x62]),
            JsStr::from_str_lossless("ab")
        );
        assert!(matches!(JsStr::from_str_lossless("é"), JsStr::Latin1(_)));
        assert!(matches!(JsStr::from_str_lossless("€"), JsStr::Utf16(_)));
        let euro = JsStr::from_str_lossless("€");
        let a = JsStr::from_str_lossless("a");
        assert!(a.cmp_units(&euro).is_lt());
        assert_eq!(a.concat(&euro).map(|both| both.len()), Some(2));
        assert_eq!(parse_array_index(&JsStr::from_str_lossless("10")), Some(10));
        assert_eq!(parse_array_index(&JsStr::from_str_lossless("010")), None);
        assert_eq!(
            parse_array_index(&JsStr::from_str_lossless("4294967295")),
            None
        );
    }
}
