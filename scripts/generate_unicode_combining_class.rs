use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

const DERIVED_COMBINING_CLASS_SHA256: &str =
    "8476878529e78de2c447b5bff12ba098e388196ed4eedc3f17954a04dd5d8193";
const GENERATED_SUFFIX: &str = r#"];

/// Returns Unicode 17's canonical combining class for a scalar.
#[must_use]
pub fn unicode_17_canonical_combining_class(character: char) -> u8 {
    let code_point = character as u32;
    let index = UNICODE_17_NONZERO_COMBINING_CLASS
        .partition_point(|(start, _, _)| *start <= code_point);
    index
        .checked_sub(1)
        .and_then(|index| UNICODE_17_NONZERO_COMBINING_CLASS.get(index))
        .filter(|(_, end, _)| code_point <= *end)
        .map_or(0, |(_, _, class)| *class)
}

/// Returns whether a scalar has Unicode 17 canonical combining class 230.
#[must_use]
pub fn is_unicode_17_combining_class_230(character: char) -> bool {
    unicode_17_canonical_combining_class(character) == 230
}

#[cfg(test)]
mod tests {
    use super::{
        UNICODE_17_NONZERO_COMBINING_CLASS, is_unicode_17_combining_class_230,
        unicode_17_canonical_combining_class,
    };

    #[test]
    fn unicode_17_combining_class_ranges_are_ordered_and_complete() {
        let mut previous_end = None;
        let mut code_point_count = 0;
        for (start, end, class) in UNICODE_17_NONZERO_COMBINING_CLASS {
            assert!(start <= end);
            assert_ne!(*class, 0);
            assert!(previous_end.is_none_or(|previous| previous < *start));
            code_point_count += end - start + 1;
            previous_end = Some(*end);
        }
        assert_eq!(UNICODE_17_NONZERO_COMBINING_CLASS.len(), 403);
        assert_eq!(code_point_count, 968);
    }

    #[test]
    fn unicode_17_combining_class_lookup_matches_blocker_controls() {
        assert_eq!(unicode_17_canonical_combining_class('\u{0301}'), 230);
        assert_eq!(unicode_17_canonical_combining_class('\u{0323}'), 220);
        assert_eq!(unicode_17_canonical_combining_class('\u{125258}'), 7);
        assert_eq!(unicode_17_canonical_combining_class('\u{034F}'), 0);
        assert_eq!(unicode_17_canonical_combining_class('I'), 0);
        assert!(is_unicode_17_combining_class_230('\u{0301}'));
        assert!(!is_unicode_17_combining_class_230('\u{0323}'));
    }
}
"#;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let input_path = arguments
        .next()
        .expect("usage: generate_unicode_combining_class DerivedCombiningClass.txt");
    assert!(arguments.next().is_none(), "too many arguments");
    assert_eq!(
        file_sha256(Path::new(&input_path)),
        DERIVED_COMBINING_CLASS_SHA256
    );
    let source = std::fs::read_to_string(&input_path)
        .unwrap_or_else(|error| panic!("read {}: {error}", Path::new(&input_path).display()));
    assert!(
        source.starts_with("# DerivedCombiningClass-17.0.0.txt"),
        "DerivedCombiningClass.txt must be Unicode 17.0.0"
    );
    let ranges = canonical_combining_class_ranges(&source);
    let output = generated_source(&ranges);
    std::io::stdout()
        .write_all(output.as_bytes())
        .expect("write generated Unicode combining-class table");
}

fn file_sha256(path: &Path) -> String {
    let output = Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .expect("shasum is required to verify the Unicode 17 UCD input");
    assert!(
        output.status.success(),
        "shasum failed for {}",
        path.display()
    );
    String::from_utf8(output.stdout)
        .expect("shasum output is UTF-8")
        .split_whitespace()
        .next()
        .expect("shasum outputs a digest")
        .to_owned()
}

fn canonical_combining_class_ranges(source: &str) -> Vec<(u32, u32, u8)> {
    let merged = merge_nonzero_combining_class_ranges(parse_nonzero_combining_class_ranges(source));
    assert_eq!(
        merged.len(),
        403,
        "unexpected Unicode 17 nonzero CCC range count"
    );
    let code_point_count = merged
        .iter()
        .map(|(start, end, _)| end - start + 1)
        .sum::<u32>();
    assert_eq!(
        code_point_count, 968,
        "unexpected Unicode 17 nonzero CCC code-point count"
    );
    merged
}

fn merge_nonzero_combining_class_ranges(mut ranges: Vec<(u32, u32, u8)>) -> Vec<(u32, u32, u8)> {
    ranges.sort_unstable_by_key(|(start, _, _)| *start);
    let mut merged: Vec<(u32, u32, u8)> = Vec::with_capacity(ranges.len());
    for (start, end, class) in ranges {
        assert!(start <= end, "reversed combining-class range");
        if let Some((_, previous_end, previous_class)) = merged.last_mut() {
            assert!(
                *previous_end < start,
                "combining-class ranges are unsorted or overlapping"
            );
            if *previous_class == class && previous_end.checked_add(1) == Some(start) {
                *previous_end = end;
                continue;
            }
        }
        merged.push((start, end, class));
    }
    merged
}

fn parse_nonzero_combining_class_ranges(source: &str) -> Vec<(u32, u32, u8)> {
    let mut ranges = Vec::new();
    for line in source.lines() {
        let record = line
            .split_once('#')
            .map_or(line, |(record, _)| record)
            .trim();
        if record.is_empty() {
            continue;
        }
        let Some((code_points, combining_class)) = record.split_once(';') else {
            panic!("malformed DerivedCombiningClass.txt row: {line}");
        };
        let class = combining_class
            .trim()
            .parse::<u8>()
            .expect("UCD canonical combining class is an integer");
        if class == 0 {
            continue;
        }
        let code_points = code_points.trim();
        let (start, end) = code_points
            .split_once("..")
            .map_or((code_points, code_points), |(start, end)| (start, end));
        ranges.push((parse_code_point(start), parse_code_point(end), class));
    }
    ranges
}

fn parse_code_point(value: &str) -> u32 {
    let code_point = u32::from_str_radix(value, 16).expect("UCD code point is hexadecimal");
    assert!(
        char::from_u32(code_point).is_some(),
        "UCD code point is not a Unicode scalar"
    );
    code_point
}

fn generated_source(ranges: &[(u32, u32, u8)]) -> String {
    let mut output = format!(
        "// Generated from Unicode 17.0.0 UCD extracted/DerivedCombiningClass.txt.\n\
         // DerivedCombiningClass.txt SHA-256: {DERIVED_COMBINING_CLASS_SHA256}\n\
         // Unicode data is subject to Unicode License V3.0; see LICENSES/UNICODE_LICENSE_V3.txt.\n\
         // Unlisted scalars have canonical combining class zero.\n\
         pub(crate) static UNICODE_17_NONZERO_COMBINING_CLASS: &[(u32, u32, u8)] = &[\n"
    );
    for (start, end, class) in ranges {
        writeln!(output, "    (0x{start:X}, 0x{end:X}, {class}),")
            .expect("writing to a string cannot fail");
    }
    output.push_str(GENERATED_SUFFIX);
    output
}

#[cfg(test)]
mod tests {
    use super::{
        canonical_combining_class_ranges, generated_source, merge_nonzero_combining_class_ranges,
        parse_nonzero_combining_class_ranges, DERIVED_COMBINING_CLASS_SHA256,
    };

    #[test]
    fn parser_sorts_coalesces_and_preserves_nonzero_classes() {
        let source = "# DerivedCombiningClass-17.0.0.txt\n0302 ; 230 # Above\n0300..0301 ; 230 # Above\n0303 ; 220 # Below\n0304 ; 230 # Above\n0305 ; 0 # Not_Reordered\n";
        assert_eq!(
            merge_nonzero_combining_class_ranges(parse_nonzero_combining_class_ranges(source)),
            [
                (0x0300, 0x0302, 230),
                (0x0303, 0x0303, 220),
                (0x0304, 0x0304, 230)
            ]
        );
    }

    #[test]
    #[should_panic(expected = "overlapping")]
    fn parser_rejects_overlapping_ranges() {
        canonical_combining_class_ranges("0300..0302 ; 230\n0302 ; 220\n");
    }

    #[test]
    fn parser_skips_zero_class_entries() {
        assert!(parse_nonzero_combining_class_ranges("034F ; 0\n").is_empty());
    }

    #[test]
    fn generated_module_pins_the_source_and_zero_default() {
        let output = generated_source(&[(0x0300, 0x0302, 230)]);
        assert!(output.contains("0x300, 0x302, 230"));
        assert!(output.contains("unicode_17_canonical_combining_class"));
        assert!(output.contains(DERIVED_COMBINING_CLASS_SHA256));
        assert!(output.contains("Unlisted scalars have canonical combining class zero."));
    }
}
