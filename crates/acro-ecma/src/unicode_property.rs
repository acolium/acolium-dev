//! Lookups over the generated Unicode property tables in `unicode_property_data`, which
//! scripts/generate-unicode-properties.js rewrites in full.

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
    crate::unicode_property_data::GENERAL_CATEGORY
        .iter()
        .find(|property| property.names.contains(&"Nd"))
        .map_or(&[], |property| property.ranges)
}

/// The code points of the binary property called `name`, by any of its names.
pub(crate) fn binary(name: &str) -> &'static [u32] {
    crate::unicode_property_data::BINARY_PROPERTY
        .iter()
        .find(|property| property.names.contains(&name))
        .map_or(&[], |property| property.ranges)
}
