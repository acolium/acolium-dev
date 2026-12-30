//! The four Unicode normalization forms over code points: decomposition, canonical reordering and
//! composition, as UAX #15 specifies them. The tables are in `normalization_data`. Hangul syllables
//! are decomposed and composed by arithmetic. A lone surrogate is a code point of its own, which
//! has no decomposition and so passes through unchanged.

use crate::tables::normalization_data::{self, COMBINING_CLASSES, COMPOSITIONS};

/// Single-level decompositions without pointers, which would be written when the program is
/// loaded: the characters in order, and the end of each one's mapping in `parts`.
struct Decompositions {
    characters: &'static [u32],
    ends: &'static [u16],
    parts: &'static [u32],
}

/// Packs one of the generated tables.
macro_rules! decompositions {
    ($name:ident = $table:expr) => {
        static $name: Decompositions = {
            const ROWS: usize = $table.len();
            const PARTS: usize = {
                let (mut parts, mut row) = (0, 0);
                while row < ROWS {
                    parts += $table[row].1.len();
                    row += 1;
                }
                assert!(parts <= u16::MAX as usize);
                parts
            };
            const PACKED: ([u32; ROWS], [u16; ROWS], [u32; PARTS]) = {
                let (mut characters, mut ends) = ([0; ROWS], [0; ROWS]);
                let mut parts = [0; PARTS];
                let (mut at, mut row) = (0, 0);
                while row < ROWS {
                    let (character, mapping) = $table[row];
                    let mut index = 0;
                    while index < mapping.len() {
                        parts[at] = mapping[index];
                        at += 1;
                        index += 1;
                    }
                    characters[row] = character;
                    ends[row] = at as u16;
                    row += 1;
                }
                (characters, ends, parts)
            };
            static CHARACTERS: [u32; ROWS] = PACKED.0;
            static ENDS: [u16; ROWS] = PACKED.1;
            static MAPPINGS: [u32; PARTS] = PACKED.2;
            Decompositions {
                characters: &CHARACTERS,
                ends: &ENDS,
                parts: &MAPPINGS,
            }
        };
    };
}

decompositions!(CANONICAL = normalization_data::CANONICAL_DECOMPOSITIONS);
decompositions!(COMPATIBILITY = normalization_data::COMPATIBILITY_DECOMPOSITIONS);

impl Decompositions {
    /// The single-level mapping of a character.
    fn get(&self, character: u32) -> Option<&'static [u32]> {
        let row = self.characters.binary_search(&character).ok()?;
        let start = row.checked_sub(1).map_or(0, |above| self.ends[above]);
        self.parts
            .get(usize::from(start)..usize::from(self.ends[row]))
    }
}

const SYLLABLE_BASE: u32 = 0xAC00;
const LEADING_BASE: u32 = 0x1100;
const VOWEL_BASE: u32 = 0x1161;
const TRAILING_BASE: u32 = 0x11A7;
const LEADING_COUNT: u32 = 19;
const VOWEL_COUNT: u32 = 21;
const TRAILING_COUNT: u32 = 28;
const SYLLABLE_COUNT: u32 = LEADING_COUNT * VOWEL_COUNT * TRAILING_COUNT;

/// A normalization form, named as `String.prototype.normalize` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Nfc,
    Nfd,
    Nfkc,
    Nfkd,
}

impl Form {
    /// The form with this name, or `None` for any other string.
    pub(crate) fn parse(name: &str) -> Option<Form> {
        match name {
            "NFC" => Some(Form::Nfc),
            "NFD" => Some(Form::Nfd),
            "NFKC" => Some(Form::Nfkc),
            "NFKD" => Some(Form::Nfkd),
            _ => None,
        }
    }

    fn composes(self) -> bool {
        matches!(self, Form::Nfc | Form::Nfkc)
    }

    fn compatibility(self) -> bool {
        matches!(self, Form::Nfkc | Form::Nfkd)
    }
}

/// The code points of the canonical decomposition of `units`, a UTF-16 string.
pub(crate) fn decomposed_points(units: &[u16]) -> Vec<u32> {
    // No character before U+00C0 decomposes or combines.
    if units.iter().all(|&unit| unit < 0xC0) {
        return units.iter().map(|&unit| u32::from(unit)).collect();
    }
    decomposition(units, false)
}

/// The code points of `units`, decomposed, compatibility mappings included when `compat`, and in
/// canonical order.
fn decomposition(units: &[u16], compat: bool) -> Vec<u32> {
    let mut decomposed = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = u32::from(units[index]);
        let character = match units.get(index + 1) {
            Some(&low) if (0xD800..0xDC00).contains(&unit) && (0xDC00..0xE000).contains(&low) => {
                index += 2;
                0x10000 + ((unit - 0xD800) << 10) + (u32::from(low) - 0xDC00)
            }
            _ => {
                index += 1;
                unit
            }
        };
        decompose(character, compat, &mut decomposed);
    }
    reorder(&mut decomposed);
    decomposed
}

/// The normalized form of `units`, a UTF-16 string.
pub(crate) fn normalize(units: &[u16], form: Form) -> Vec<u16> {
    let decomposed = decomposition(units, form.compatibility());
    let normalized = if form.composes() {
        compose(&decomposed)
    } else {
        decomposed
    };
    let mut out = Vec::with_capacity(normalized.len());
    for character in normalized {
        if character < 0x10000 {
            out.push(character as u16);
        } else {
            let offset = character - 0x10000;
            out.push(0xD800 + (offset >> 10) as u16);
            out.push(0xDC00 + (offset & 0x3FF) as u16);
        }
    }
    out
}

/// Appends the full decomposition of `character`, compatibility mappings included when `compat`.
fn decompose(character: u32, compat: bool, out: &mut Vec<u32>) {
    if (SYLLABLE_BASE..SYLLABLE_BASE + SYLLABLE_COUNT).contains(&character) {
        let index = character - SYLLABLE_BASE;
        let leading = LEADING_BASE + index / (VOWEL_COUNT * TRAILING_COUNT);
        let vowel = VOWEL_BASE + (index % (VOWEL_COUNT * TRAILING_COUNT)) / TRAILING_COUNT;
        let trailing = TRAILING_BASE + index % TRAILING_COUNT;
        out.push(leading);
        out.push(vowel);
        if trailing != TRAILING_BASE {
            out.push(trailing);
        }
        return;
    }
    let mapping = if compat {
        COMPATIBILITY
            .get(character)
            .or_else(|| CANONICAL.get(character))
    } else {
        CANONICAL.get(character)
    };
    match mapping {
        Some(parts) => {
            for &part in parts {
                decompose(part, compat, out);
            }
        }
        None => out.push(character),
    }
}

/// The canonical combining class of `character`, which is zero for a starter.
pub(crate) fn combining_class(character: u32) -> u8 {
    COMBINING_CLASSES
        .binary_search_by_key(&character, |&(code_point, _)| code_point)
        .map_or(0, |index| COMBINING_CLASSES[index].1)
}

/// Canonical ordering: each run of non-starters is sorted by combining class, stably. A stable
/// sort per run keeps long runs of combining marks at O(n log n) rather than quadratic.
fn reorder(characters: &mut [u32]) {
    let mut start = 0;
    while start < characters.len() {
        if combining_class(characters[start]) == 0 {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < characters.len() && combining_class(characters[end]) != 0 {
            end += 1;
        }
        if end - start > 1 {
            characters[start..end].sort_by_key(|&character| combining_class(character));
        }
        start = end;
    }
}

/// The primary composite of two characters, the Hangul syllable of a jamo pair included.
fn compose_pair(first: u32, second: u32) -> Option<u32> {
    if (LEADING_BASE..LEADING_BASE + LEADING_COUNT).contains(&first)
        && (VOWEL_BASE..VOWEL_BASE + VOWEL_COUNT).contains(&second)
    {
        let leading = first - LEADING_BASE;
        let vowel = second - VOWEL_BASE;
        return Some(SYLLABLE_BASE + (leading * VOWEL_COUNT + vowel) * TRAILING_COUNT);
    }
    if (SYLLABLE_BASE..SYLLABLE_BASE + SYLLABLE_COUNT).contains(&first)
        && (first - SYLLABLE_BASE).is_multiple_of(TRAILING_COUNT)
        && (TRAILING_BASE + 1..TRAILING_BASE + TRAILING_COUNT).contains(&second)
    {
        return Some(first + second - TRAILING_BASE);
    }
    COMPOSITIONS
        .binary_search_by_key(&(first, second), |&(a, b, _)| (a, b))
        .ok()
        .map(|index| COMPOSITIONS[index].2)
}

/// Canonical composition: each character that is not blocked from its starter combines with it.
fn compose(characters: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::with_capacity(characters.len());
    let mut starter: Option<usize> = None;
    let mut last_class: u8 = 0;
    for &character in characters {
        let class = combining_class(character);
        if let Some(index) = starter {
            let adjacent = index + 1 == out.len();
            let blocked = !adjacent && (last_class == 0 || last_class >= class);
            if !blocked {
                if let Some(composite) = compose_pair(out[index], character) {
                    out[index] = composite;
                    continue;
                }
            }
        }
        if class == 0 {
            starter = Some(out.len());
        }
        out.push(character);
        last_class = class;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical ordering algorithm as UAX #15 states it: swap adjacent non-starters out
    /// of class order until none are.
    fn reorder_by_swaps(characters: &mut [u32]) {
        for index in 1..characters.len() {
            let class = combining_class(characters[index]);
            if class == 0 {
                continue;
            }
            let mut position = index;
            while position > 0 && combining_class(characters[position - 1]) > class {
                characters.swap(position - 1, position);
                position -= 1;
            }
        }
    }

    #[test]
    fn packed_tables_have_the_decompositions_of_their_source() {
        for (packed, source) in [
            (&CANONICAL, normalization_data::CANONICAL_DECOMPOSITIONS),
            (
                &COMPATIBILITY,
                normalization_data::COMPATIBILITY_DECOMPOSITIONS,
            ),
        ] {
            assert_eq!(packed.characters.len(), source.len());
            for &(character, mapping) in source {
                assert_eq!(packed.get(character), Some(mapping));
            }
            assert_eq!(packed.get(0x41), None);
        }
    }

    #[test]
    fn reordering_matches_the_swap_algorithm() {
        // Starters, and marks of classes 1, 202, 220 (two), 230 (two) and 240.
        const ALPHABET: [u32; 9] = [
            0x61, 0x1100, 0x0334, 0x0327, 0x0316, 0x0317, 0x0301, 0x0300, 0x0345,
        ];
        let mut state: u32 = 0x1234_5678;
        for length in 0..40 {
            for _ in 0..50 {
                let sequence: Vec<u32> = (0..length)
                    .map(|_| {
                        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        ALPHABET[(state >> 24) as usize % ALPHABET.len()]
                    })
                    .collect();
                let mut expected = sequence.clone();
                reorder_by_swaps(&mut expected);
                let mut actual = sequence;
                reorder(&mut actual);
                assert_eq!(actual, expected);
            }
        }
    }

    #[test]
    fn a_long_run_of_marks_is_sorted_stably() {
        let mut characters = vec![0x61];
        for _ in 0..10_000 {
            characters.extend([0x0301, 0x0316, 0x0300, 0x0317]);
        }
        reorder(&mut characters);
        assert_eq!(characters[0], 0x61);
        let below: Vec<u32> = characters[1..20_001].to_vec();
        let above: Vec<u32> = characters[20_001..].to_vec();
        assert!(below.chunks(2).all(|pair| pair == [0x0316, 0x0317]));
        assert!(above.chunks(2).all(|pair| pair == [0x0301, 0x0300]));
    }
}
