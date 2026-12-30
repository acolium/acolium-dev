//! Unicode case conversion over the generated tables in `unicode_case_data`, so that casing
//! follows the engine's pinned Unicode version rather than the compiler's.

use crate::tables::unicode_case_data::{LOWERCASE, UPPERCASE};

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
    mapping(&UPPERCASE, value)
}

/// The full lower case mapping of `value` outside the Final_Sigma context, or `None` when it
/// maps to itself.
pub(crate) fn lower(value: u32) -> Option<&'static [u32]> {
    mapping(&LOWERCASE, value)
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
    single(&UPPERCASE, value)
}

/// The lower case of `value` when it is a single code point, else `value`.
pub(crate) fn single_lower(value: u32) -> u32 {
    single(&LOWERCASE, value)
}

/// The characters that the upper or the lower case mapping changes.
pub(crate) fn changing() -> impl Iterator<Item = u32> {
    LOWERCASE.iter().chain(&UPPERCASE).map(|entry| entry.0)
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
    change_points(&points, 0..points.len(), lower_case, &mut out);
    out
}

/// Appends the characters of `points` in `range` with their case changed.
fn change_points(
    points: &[u32],
    range: core::ops::Range<usize>,
    lower_case: bool,
    out: &mut Vec<u16>,
) {
    let mut sigma: Option<SigmaContext> = None;
    for (index, &value) in points.iter().enumerate().take(range.end).skip(range.start) {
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
                .is_final(points, index)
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
            Some(parts) => parts.iter().for_each(|&part| push_utf16(part, out)),
            None if (0xD800..0xE000).contains(&value) => out.push(value as u16),
            None => push_utf16(value, out),
        }
    }
}

/// The languages with case mappings of their own in SpecialCasing.txt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpecialCasing {
    /// Turkish and Azerbaijani, where i and dotless i are different letters.
    Turkic,
    /// Lithuanian, where i keeps its dot below other accents.
    Lithuanian,
}

const DOT_ABOVE: u32 = 0x0307;
const DOTLESS_I: u32 = 0x0131;
const CAPITAL_I: u32 = 'I' as u32;
const CAPITAL_I_DOT: u32 = 0x0130;

/// The combining class of accents above the letter.
const ABOVE: u8 = 230;

/// The nearest of `neighbours` that is not a combining mark of another place than above.
fn neighbour<'a>(mut neighbours: impl Iterator<Item = &'a u32>) -> Option<u32> {
    let blocks = |point: u32| matches!(crate::normalization::combining_class(point), 0 | ABOVE);
    neighbours.find(|&&point| blocks(point)).copied()
}

/// [`change_case`] with the mappings of a language.
pub(crate) fn change_case_in(language: SpecialCasing, units: &[u16], lower_case: bool) -> Vec<u16> {
    let points = code_points(units);
    let mut out = Vec::with_capacity(units.len());
    let mut start = 0;
    for (index, &value) in points.iter().enumerate() {
        let before = || neighbour(points[..index].iter().rev());
        let after = || neighbour(points[index + 1..].iter());
        let special: &[u32] = match (language, lower_case, value) {
            (SpecialCasing::Turkic, true, CAPITAL_I_DOT) => &[0x69],
            (SpecialCasing::Turkic, true, DOT_ABOVE) if before() == Some(CAPITAL_I) => &[],
            (SpecialCasing::Turkic, true, CAPITAL_I) if after() != Some(DOT_ABOVE) => &[DOTLESS_I],
            (SpecialCasing::Turkic, false, 0x69) => &[CAPITAL_I_DOT],
            (SpecialCasing::Lithuanian, true, 0x49 | 0x4A | 0x12E)
                if after()
                    .is_some_and(|mark| crate::normalization::combining_class(mark) == ABOVE) =>
            {
                match value {
                    0x49 => &[0x69, DOT_ABOVE],
                    0x4A => &[0x6A, DOT_ABOVE],
                    _ => &[0x12F, DOT_ABOVE],
                }
            }
            (SpecialCasing::Lithuanian, true, 0xCC) => &[0x69, DOT_ABOVE, 0x300],
            (SpecialCasing::Lithuanian, true, 0xCD) => &[0x69, DOT_ABOVE, 0x301],
            (SpecialCasing::Lithuanian, true, 0x128) => &[0x69, DOT_ABOVE, 0x303],
            (SpecialCasing::Lithuanian, false, DOT_ABOVE) if before().is_some_and(is_dotted) => &[],
            _ => continue,
        };
        change_points(&points, start..index, lower_case, &mut out);
        special.iter().for_each(|&part| push_utf16(part, &mut out));
        start = index + 1;
    }
    change_points(&points, start..points.len(), lower_case, &mut out);
    out
}

/// Whether an accent above the character replaces its dot.
fn is_dotted(point: u32) -> bool {
    crate::unicode_property::contains(crate::unicode_property::binary("Soft_Dotted"), point)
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
    fn mappings_of_languages() {
        let convert = |language, text: &str, lower_case| {
            let units: Vec<u16> = text.encode_utf16().collect();
            String::from_utf16(&change_case_in(language, &units, lower_case)).expect("well-formed")
        };
        let turkic = SpecialCasing::Turkic;
        assert_eq!(convert(turkic, "DİYARBAKIR ΟΣ", true), "diyarbakır ος");
        assert_eq!(convert(turkic, "I\u{323}\u{307}", true), "i\u{323}");
        assert_eq!(convert(turkic, "diyarbakır ß", false), "DİYARBAKIR SS");
        let lithuanian = SpecialCasing::Lithuanian;
        assert_eq!(
            convert(lithuanian, "Ì J\u{303}", true),
            "i\u{307}\u{300} j\u{307}\u{303}"
        );
        assert_eq!(convert(lithuanian, "i\u{307}\u{300}", false), "I\u{300}");
    }

    #[test]
    fn lone_surrogates_are_kept_and_break_the_sigma_context() {
        let units = [0x0391, 0x03A3, 0xD800, 0x0391];
        assert_eq!(change_case(&units, true), [0x03B1, 0x03C2, 0xD800, 0x03B1]);
        assert_eq!(change_case(&[0xDC00, 0x61], false), [0xDC00, 0x41]);
    }
}
