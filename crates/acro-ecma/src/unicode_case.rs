//! Unicode case conversion over the generated tables in `unicode_case_data`, so that casing
//! follows the engine's pinned Unicode version rather than the compiler's.

use crate::unicode_case_data::{LOWERCASE, UPPERCASE};

const CAPITAL_SIGMA: u32 = 0x03A3;
const FINAL_SIGMA: u32 = 0x03C2;

/// The code points `value` maps to in `table`, or `None` when it maps to itself.
fn mapping(table: &'static [(u32, [u32; 3])], value: u32) -> Option<&'static [u32]> {
    let index = table.binary_search_by_key(&value, |entry| entry.0).ok()?;
    let mapped = &table[index].1;
    let length = mapped
        .iter()
        .position(|&part| part == 0)
        .unwrap_or(mapped.len());
    Some(&mapped[..length])
}

/// The full upper case mapping of `value`, or `None` when it maps to itself.
pub(crate) fn upper(value: u32) -> Option<&'static [u32]> {
    mapping(UPPERCASE, value)
}

/// The full lower case mapping of `value` outside the Final_Sigma context, or `None` when it
/// maps to itself.
pub(crate) fn lower(value: u32) -> Option<&'static [u32]> {
    mapping(LOWERCASE, value)
}

/// The single code point that `value` maps to in `table`, when its mapping has one.
fn single(table: &'static [(u32, [u32; 3])], value: u32) -> u32 {
    match mapping(table, value) {
        Some(&[mapped]) => mapped,
        _ => value,
    }
}

/// The upper case of `value` when it is a single code point, else `value`.
pub(crate) fn single_upper(value: u32) -> u32 {
    single(UPPERCASE, value)
}

/// The lower case of `value` when it is a single code point, else `value`.
pub(crate) fn single_lower(value: u32) -> u32 {
    single(LOWERCASE, value)
}

/// The code points of a UTF-16 string, with each lone surrogate kept as its code unit.
fn code_points(units: &[u16]) -> Vec<u32> {
    let mut points = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        let next = units.get(index + 1).copied();
        match next {
            Some(low) if (0xD800..0xDC00).contains(&unit) && (0xDC00..0xE000).contains(&low) => {
                points
                    .push(0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00));
                index += 2;
            }
            _ => {
                points.push(u32::from(unit));
                index += 1;
            }
        }
    }
    points
}

fn push_utf16(value: u32, out: &mut Vec<u16>) {
    match u16::try_from(value) {
        Ok(unit) => out.push(unit),
        Err(_) => {
            let offset = value - 0x10000;
            out.push(0xD800 + (offset >> 10) as u16);
            out.push(0xDC00 + (offset & 0x3FF) as u16);
        }
    }
}

/// The Cased and Case_Ignorable code points, which decide Final_Sigma.
struct SigmaContext {
    cased: &'static [u32],
    ignorable: &'static [u32],
}

impl SigmaContext {
    fn new() -> Self {
        Self {
            cased: crate::unicode_property::binary("Cased"),
            ignorable: crate::unicode_property::binary("Case_Ignorable"),
        }
    }

    /// Whether the capital sigma at `index` ends a word (Unicode 3.13, Final_Sigma): a cased
    /// character precedes it and none follows it, ignoring case-ignorable characters between.
    /// A lone surrogate is neither cased nor case-ignorable. Each scan stops at the nearest
    /// character that is not case-ignorable, so the checks of a string take linear time.
    fn is_final(&self, points: &[u32], index: usize) -> bool {
        self.cased_neighbour(points[..index].iter().rev())
            && !self.cased_neighbour(points[index + 1..].iter())
    }

    /// Whether the first of `neighbours` that is not case-ignorable is cased.
    fn cased_neighbour<'a>(&self, mut neighbours: impl Iterator<Item = &'a u32>) -> bool {
        let is = |ranges: &[u32], value: u32| crate::unicode_property::contains(ranges, value);
        neighbours
            .find(|&&value| !is(self.ignorable, value))
            .is_some_and(|&value| is(self.cased, value))
    }
}

/// String.prototype.toLowerCase or toUpperCase of UTF-16 code units: the full, language
/// insensitive case mapping of each code point, with Final_Sigma when lowering. A lone
/// surrogate has no case and is kept as it is.
pub(crate) fn change_case(units: &[u16], lower_case: bool) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    if units.iter().all(|&unit| unit < 0x80) {
        out.extend(units.iter().map(|&unit| {
            let byte = unit as u8;
            u16::from(if lower_case {
                byte.to_ascii_lowercase()
            } else {
                byte.to_ascii_uppercase()
            })
        }));
        return out;
    }
    let points = code_points(units);
    let mut sigma: Option<SigmaContext> = None;
    for (index, &value) in points.iter().enumerate() {
        if let Ok(byte) = u8::try_from(value) {
            if byte.is_ascii() {
                out.push(u16::from(if lower_case {
                    byte.to_ascii_lowercase()
                } else {
                    byte.to_ascii_uppercase()
                }));
                continue;
            }
        }
        if lower_case
            && value == CAPITAL_SIGMA
            && sigma
                .get_or_insert_with(SigmaContext::new)
                .is_final(&points, index)
        {
            out.push(FINAL_SIGMA as u16);
            continue;
        }
        let mapped = if lower_case {
            lower(value)
        } else {
            upper(value)
        };
        match mapped {
            Some(parts) => parts.iter().for_each(|&part| push_utf16(part, &mut out)),
            None if (0xD800..0xE000).contains(&value) => out.push(value as u16),
            None => push_utf16(value, &mut out),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(text: &str, lower_case: bool) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16(&change_case(&units, lower_case)).expect("well-formed")
    }

    #[test]
    fn full_mappings_and_final_sigma() {
        assert_eq!(convert("straße ǆ ŉ", false), "STRASSE Ǆ ʼN");
        assert_eq!(convert("İ", true), "i\u{307}");
        assert_eq!(convert("ΌΣΟΣ Σ", true), "όσος σ");
        assert_eq!(convert("ΑΣ.\u{301}", true), "ας.\u{301}");
        assert_eq!(convert("ΑΣ\u{301}Β", true), "ασ\u{301}β");
        assert_eq!(convert("𐐀", true), "𐐨");
        assert_eq!(convert("abc XYZ", false), "ABC XYZ");
    }

    #[test]
    fn lone_surrogates_are_kept_and_break_the_sigma_context() {
        let units = [0x0391, 0x03A3, 0xD800, 0x0391];
        assert_eq!(change_case(&units, true), [0x03B1, 0x03C2, 0xD800, 0x03B1]);
        assert_eq!(change_case(&[0xDC00, 0x61], false), [0xDC00, 0x41]);
    }
}
