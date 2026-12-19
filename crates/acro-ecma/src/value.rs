//! Eight-byte NaN-boxed JavaScript values.
//!
//! Numbers are stored as their IEEE-754 bits with every NaN canonicalised to one quiet NaN.
//! The negative quiet-NaN space above `0xFFF8` therefore never holds a number and carries
//! tagged payloads: special constants and 32-bit heap handles.

const TAG_SHIFT: u32 = 48;
const TAG_SPECIAL: u64 = 0xFFF9;
const TAG_OBJECT: u64 = 0xFFFA;
const TAG_STRING: u64 = 0xFFFB;
const TAG_SYMBOL: u64 = 0xFFFC;
/// A BigInt. Its payload is the handle of a heap object holding the sign and the limbs.
const TAG_BIGINT: u64 = 0xFFFD;
const FIRST_TAG: u64 = TAG_SPECIAL;
const CANONICAL_NAN: u64 = 0x7FF8_0000_0000_0000;

const SPECIAL_UNDEFINED: u64 = 0;
const SPECIAL_NULL: u64 = 1;
const SPECIAL_FALSE: u64 = 2;
const SPECIAL_TRUE: u64 = 3;
const SPECIAL_HOLE: u64 = 4;

/// One JavaScript value. Equality is bitwise identity, not any JavaScript equality operator.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Value(u64);

const _: () = assert!(core::mem::size_of::<Value>() == 8);

/// Index of a heap object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjRef(pub u32);

/// Index of a heap string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StrRef(pub u32);

impl Value {
    pub const UNDEFINED: Self = Self::tagged(TAG_SPECIAL, SPECIAL_UNDEFINED);
    pub const NULL: Self = Self::tagged(TAG_SPECIAL, SPECIAL_NULL);
    pub const FALSE: Self = Self::tagged(TAG_SPECIAL, SPECIAL_FALSE);
    pub const TRUE: Self = Self::tagged(TAG_SPECIAL, SPECIAL_TRUE);
    /// Uninitialised lexical binding (temporal dead zone marker); never visible to script.
    pub const HOLE: Self = Self::tagged(TAG_SPECIAL, SPECIAL_HOLE);

    const fn tagged(tag: u64, payload: u64) -> Self {
        Self((tag << TAG_SHIFT) | payload)
    }

    #[inline]
    #[must_use]
    pub fn number(value: f64) -> Self {
        if value.is_nan() {
            Self(CANONICAL_NAN)
        } else {
            Self(value.to_bits())
        }
    }

    #[inline]
    #[must_use]
    pub const fn bool(value: bool) -> Self {
        if value { Self::TRUE } else { Self::FALSE }
    }

    #[inline]
    #[must_use]
    pub const fn object(handle: ObjRef) -> Self {
        Self::tagged(TAG_OBJECT, handle.0 as u64)
    }

    #[inline]
    #[must_use]
    pub const fn string(handle: StrRef) -> Self {
        Self::tagged(TAG_STRING, handle.0 as u64)
    }

    #[inline]
    const fn tag(self) -> u64 {
        self.0 >> TAG_SHIFT
    }

    #[inline]
    #[must_use]
    pub const fn is_number(self) -> bool {
        self.tag() < FIRST_TAG
    }

    #[inline]
    #[must_use]
    pub fn as_number(self) -> Option<f64> {
        self.is_number().then(|| f64::from_bits(self.0))
    }

    #[inline]
    #[must_use]
    pub const fn as_object(self) -> Option<ObjRef> {
        if self.tag() == TAG_OBJECT {
            Some(ObjRef(self.0 as u32))
        } else {
            None
        }
    }

    /// The raw bits of the value, for storing it in a payload narrower than a value.
    #[inline]
    #[must_use]
    pub const fn bits(self) -> u64 {
        self.0
    }

    #[inline]
    #[must_use]
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// A symbol, identified by its atom. Symbols never move, so they need no forwarding.
    #[inline]
    #[must_use]
    pub const fn symbol(atom: u32) -> Self {
        Self::tagged(TAG_SYMBOL, atom as u64)
    }

    /// The BigInt object of a BigInt value.
    #[inline]
    #[must_use]
    pub const fn as_bigint(self) -> Option<ObjRef> {
        if self.tag() == TAG_BIGINT {
            Some(ObjRef(self.0 as u32))
        } else {
            None
        }
    }

    /// A BigInt value whose object is `handle`.
    #[inline]
    #[must_use]
    pub const fn bigint(handle: ObjRef) -> Self {
        Self::tagged(TAG_BIGINT, handle.0 as u64)
    }

    pub const fn as_symbol(self) -> Option<u32> {
        if self.tag() == TAG_SYMBOL {
            Some(self.0 as u32)
        } else {
            None
        }
    }

    #[inline]
    #[must_use]
    pub const fn as_string(self) -> Option<StrRef> {
        if self.tag() == TAG_STRING {
            Some(StrRef(self.0 as u32))
        } else {
            None
        }
    }

    #[inline]
    #[must_use]
    pub const fn is_undefined(self) -> bool {
        self.0 == Self::UNDEFINED.0
    }

    #[inline]
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.0 == Self::NULL.0
    }

    #[inline]
    #[must_use]
    pub const fn is_nullish(self) -> bool {
        self.0 == Self::UNDEFINED.0 || self.0 == Self::NULL.0
    }

    #[inline]
    #[must_use]
    pub const fn is_hole(self) -> bool {
        self.0 == Self::HOLE.0
    }

    #[inline]
    #[must_use]
    pub const fn as_bool(self) -> Option<bool> {
        if self.0 == Self::TRUE.0 {
            Some(true)
        } else if self.0 == Self::FALSE.0 {
            Some(false)
        } else {
            None
        }
    }

    /// Returns a copy whose heap handle is rewritten through the collector's forwarding tables.
    #[inline]
    #[must_use]
    pub fn forwarded(self, objects: &[u32], strings: &[u32]) -> Self {
        if let Some(object) = self.as_object() {
            objects
                .get(object.0 as usize)
                .map_or(self, |&index| Self::object(ObjRef(index)))
        } else if let Some(bigint) = self.as_bigint() {
            objects
                .get(bigint.0 as usize)
                .map_or(self, |&index| Self::bigint(ObjRef(index)))
        } else if let Some(string) = self.as_string() {
            strings
                .get(string.0 as usize)
                .map_or(self, |&index| Self::string(StrRef(index)))
        } else {
            self
        }
    }
}

impl core::fmt::Debug for Value {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if let Some(number) = self.as_number() {
            write!(formatter, "Number({number})")
        } else if let Some(object) = self.as_object() {
            write!(formatter, "Object({})", object.0)
        } else if let Some(string) = self.as_string() {
            write!(formatter, "String({})", string.0)
        } else if self.is_undefined() {
            formatter.write_str("Undefined")
        } else if self.is_null() {
            formatter.write_str("Null")
        } else if self.is_hole() {
            formatter.write_str("Hole")
        } else if let Some(atom) = self.as_symbol() {
            write!(formatter, "Symbol({atom})")
        } else {
            write!(formatter, "Bool({})", self.0 == Self::TRUE.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_trip_and_nan_is_canonical() {
        for number in [
            0.0,
            -0.0,
            1.5,
            -1e308,
            f64::INFINITY,
            f64::NEG_INFINITY,
            5e-324,
        ] {
            let value = Value::number(number);
            assert!(value.is_number());
            assert_eq!(value.as_number().map(f64::to_bits), Some(number.to_bits()));
        }
        let negative_nan = f64::from_bits(0xFFFF_FFFF_FFFF_FFFF);
        assert_eq!(Value::number(negative_nan), Value::number(f64::NAN));
        assert!(
            Value::number(negative_nan)
                .as_number()
                .is_some_and(f64::is_nan)
        );
    }

    #[test]
    fn tagged_values_are_not_numbers() {
        for value in [
            Value::UNDEFINED,
            Value::NULL,
            Value::TRUE,
            Value::FALSE,
            Value::HOLE,
            Value::object(ObjRef(u32::MAX)),
            Value::string(StrRef(7)),
        ] {
            assert!(!value.is_number());
        }
        assert_eq!(Value::object(ObjRef(9)).as_object(), Some(ObjRef(9)));
        assert_eq!(Value::string(StrRef(9)).as_string(), Some(StrRef(9)));
        assert_eq!(Value::object(ObjRef(9)).as_string(), None);
    }
}
