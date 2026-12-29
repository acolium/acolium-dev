//! Eight-byte NaN-boxed JavaScript values.
//!
//! Numbers are stored as their IEEE-754 bits with every NaN canonicalised to one quiet NaN.
//! The negative quiet-NaN space above `0xFFF8` therefore never holds a number and carries
//! tagged payloads: special constants and 32-bit heap handles.

const TAG_SHIFT: u32 = 48;
const TAG_SPECIAL: u64 = 0xFFF9;
pub(crate) const TAG_OBJECT: u64 = 0xFFFA;
pub(crate) const TAG_STRING: u64 = 0xFFFB;
const TAG_SYMBOL: u64 = 0xFFFC;
/// A BigInt. Its payload is the handle of a heap object holding the sign and the limbs.
pub(crate) const TAG_BIGINT: u64 = 0xFFFD;
/// A BigInt whose value is the payload, in two's complement. Every BigInt that fits is held so.
const TAG_SMALL_BIGINT: u64 = 0xFFFE;
const FIRST_TAG: u64 = TAG_SPECIAL;
/// The payload bit of special values that marks [`Value::lazy_native`]. The id is in the upper half
/// of the bits: a collection looks closer at values with a lower half like that of a handle.
const LAZY_NATIVE: u64 = 1 << 3;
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

/// An integer that a BigInt value holds without a heap object: one of 48 bits with its sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SmallBigInt(i64);

impl SmallBigInt {
    const BITS: u32 = 48;

    #[inline]
    #[must_use]
    pub const fn new(value: i64) -> Option<Self> {
        let unused = i64::BITS - Self::BITS;
        if (value << unused) >> unused == value {
            Some(Self(value))
        } else {
            None
        }
    }
}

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

    /// What the slot of a built-in method holds until it is first read: the id of the native
    /// function, and whether it is the getter of an accessor. See `Vm::own_value`.
    pub(crate) const fn lazy_native(id: u16, getter: bool) -> Self {
        Self::tagged(TAG_SPECIAL, LAZY_NATIVE | getter as u64 | (id as u64) << 32)
    }

    #[inline]
    pub(crate) const fn is_lazy_native(self) -> bool {
        self.0 & !(0xFFFF << 32 | 1) == TAG_SPECIAL << TAG_SHIFT | LAZY_NATIVE
    }

    #[inline]
    pub(crate) const fn as_lazy_native(self) -> Option<(u16, bool)> {
        if self.is_lazy_native() {
            Some(((self.0 >> 32) as u16, self.0 & 1 != 0))
        } else {
            None
        }
    }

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
    pub(crate) const fn tag(self) -> u64 {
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

    #[inline]
    #[must_use]
    pub const fn is_bigint(self) -> bool {
        matches!(self.tag(), TAG_BIGINT | TAG_SMALL_BIGINT)
    }

    #[inline]
    #[must_use]
    pub const fn small_bigint(value: SmallBigInt) -> Self {
        Self::tagged(
            TAG_SMALL_BIGINT,
            value.0 as u64 & ((1 << SmallBigInt::BITS) - 1),
        )
    }

    /// The value of a BigInt that has no heap object.
    #[inline]
    #[must_use]
    pub const fn as_small_bigint(self) -> Option<i64> {
        if self.tag() == TAG_SMALL_BIGINT {
            let unused = i64::BITS - SmallBigInt::BITS;
            Some((self.0 << unused) as i64 >> unused)
        } else {
            None
        }
    }

    /// The heap object of a BigInt that is too large for the value.
    #[inline]
    #[must_use]
    pub const fn bigint_object(self) -> Option<ObjRef> {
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
        } else if let Some(number) = self.as_small_bigint() {
            write!(formatter, "BigInt({number})")
        } else if let Some(object) = self.bigint_object() {
            write!(formatter, "BigIntObject({})", object.0)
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

    #[test]
    fn small_bigints_keep_their_sign_and_range() {
        let limit = 1_i64 << 47;
        for number in [0, 1, -1, 1 << 32, -(1 << 32), limit - 1, -limit] {
            let value = SmallBigInt::new(number).map(Value::small_bigint);
            assert_eq!(value.and_then(Value::as_small_bigint), Some(number));
            let value = value.unwrap_or(Value::UNDEFINED);
            assert!(value.is_bigint() && !value.is_number());
            assert_eq!((value.bigint_object(), value.as_object()), (None, None));
            assert_eq!((value.as_string(), value.as_symbol()), (None, None));
        }
        for number in [limit, -limit - 1, i64::MAX, i64::MIN] {
            assert_eq!(SmallBigInt::new(number), None);
        }
        let large = Value::bigint(ObjRef(3));
        assert!(large.is_bigint() && large.as_small_bigint().is_none());
    }
}
