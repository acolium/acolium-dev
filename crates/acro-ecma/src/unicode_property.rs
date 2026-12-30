//! Lookups over the generated Unicode property tables in `unicode_property_data`, which
//! scripts/generate-unicode-properties.js rewrites in full.

use crate::tables::unicode_property_data::{self as data, Property};

/// The properties of a generated table without pointers, which would be written when the program
/// is loaded.
pub(crate) struct Properties {
    /// The names of all properties, each followed by a space.
    names: &'static [u8],
    ranges: &'static [u32],
    /// For each property, the ends of its part of `names` and of `ranges`.
    ends: &'static [(u16, u32)],
}

impl Properties {
    /// The code points of a property, by any of its names, as pairs of inclusive bounds.
    pub(crate) fn find(&self, name: &str) -> Option<&'static [u32]> {
        let (mut name_start, mut start) = (0, 0);
        for &(name_end, end) in self.ends {
            let (name_end, end) = (usize::from(name_end), end as usize);
            let mut names = self
                .names
                .get(name_start..name_end)?
                .split(|&byte| byte == b' ');
            if !name.is_empty() && names.any(|known| known == name.as_bytes()) {
                return self.ranges.get(start..end);
            }
            (name_start, start) = (name_end, end);
        }
        None
    }
}

/// The length of the names and the ranges of a table.
const fn lengths(table: &[Property]) -> (usize, usize) {
    let (mut names, mut ranges, mut row) = (0, 0, 0);
    while row < table.len() {
        let mut index = 0;
        while index < table[row].names.len() {
            names += table[row].names[index].len() + 1;
            index += 1;
        }
        ranges += table[row].ranges.len();
        row += 1;
    }
    assert!(names <= u16::MAX as usize);
    (names, ranges)
}

type Packed<const NAMES: usize, const RANGES: usize, const ROWS: usize> =
    ([u8; NAMES], [u32; RANGES], [(u16, u32); ROWS]);

const fn pack<const NAMES: usize, const RANGES: usize, const ROWS: usize>(
    table: &[Property],
) -> Packed<NAMES, RANGES, ROWS> {
    let (mut names, mut ranges, mut ends) = ([0; NAMES], [0; RANGES], [(0, 0); ROWS]);
    let (mut name_at, mut at, mut row) = (0, 0, 0);
    while row < ROWS {
        let mut index = 0;
        while index < table[row].names.len() {
            let name = table[row].names[index].as_bytes();
            let mut byte = 0;
            while byte < name.len() {
                assert!(name[byte] != b' ');
                names[name_at] = name[byte];
                name_at += 1;
                byte += 1;
            }
            names[name_at] = b' ';
            name_at += 1;
            index += 1;
        }
        let mut index = 0;
        while index < table[row].ranges.len() {
            ranges[at] = table[row].ranges[index];
            at += 1;
            index += 1;
        }
        ends[row] = (name_at as u16, at as u32);
        row += 1;
    }
    (names, ranges, ends)
}

macro_rules! properties {
    ($name:ident) => {
        pub(crate) static $name: Properties = {
            const LENGTHS: (usize, usize) = lengths(data::$name);
            const ROWS: usize = data::$name.len();
            const PACKED: Packed<{ LENGTHS.0 }, { LENGTHS.1 }, ROWS> = pack(data::$name);
            static NAMES: [u8; LENGTHS.0] = PACKED.0;
            static RANGES: [u32; LENGTHS.1] = PACKED.1;
            static ENDS: [(u16, u32); ROWS] = PACKED.2;
            Properties {
                names: &NAMES,
                ranges: &RANGES,
                ends: &ENDS,
            }
        };
    };
}

properties!(GENERAL_CATEGORY);
properties!(SCRIPT);
properties!(SCRIPT_EXTENSIONS);
properties!(BINARY_PROPERTY);

/// Whether `value` lies in one of the pairs of inclusive bounds in `ranges`, which are sorted.
pub(crate) fn contains(ranges: &[u32], value: u32) -> bool {
    let pairs = ranges.len() / 2;
    let (mut low, mut high) = (0, pairs);
    while low < high {
        let middle = (low + high) / 2;
        if ranges[2 * middle + 1] < value {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low < pairs && ranges[2 * low] <= value
}

/// The code points with the general category Decimal_Number.
pub(crate) fn decimal_digits() -> &'static [u32] {
    GENERAL_CATEGORY.find("Nd").unwrap_or_default()
}

/// The code points of the binary property called `name`, by any of its names.
pub(crate) fn binary(name: &str) -> &'static [u32] {
    BINARY_PROPERTY.find(name).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_tables_have_the_properties_of_their_source() {
        for (packed, source) in [
            (&GENERAL_CATEGORY, data::GENERAL_CATEGORY),
            (&SCRIPT, data::SCRIPT),
            (&SCRIPT_EXTENSIONS, data::SCRIPT_EXTENSIONS),
            (&BINARY_PROPERTY, data::BINARY_PROPERTY),
        ] {
            for property in source {
                for name in property.names {
                    let first = source.iter().find(|other| other.names.contains(name));
                    assert_eq!(packed.find(name), first.map(|first| first.ranges));
                }
            }
            for absent in ["", " ", "Greek ", "Gree"] {
                assert_eq!(packed.find(absent), None);
            }
        }
    }
}
