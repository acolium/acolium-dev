use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

const DERIVED_COMBINING_CLASS_SHA256: &str =
    "8476878529e78de2c447b5bff12ba098e388196ed4eedc3f17954a04dd5d8193";
const GENERATED_SUFFIX: &str = r#"];

/// Returns whether a scalar has Unicode 17 canonical combining class 230.
#[must_use]
pub fn is_unicode_17_combining_class_230(character: char) -> bool {
    let code_point = character as u32;
    let index = UNICODE_17_COMBINING_CLASS_230.partition_point(|(start, _)| *start <= code_point);
    index
        .checked_sub(1)
        .and_then(|index| UNICODE_17_COMBINING_CLASS_230.get(index))
        .is_some_and(|(_, end)| code_point <= *end)
}

#[cfg(test)]
mod tests {
    use super::{UNICODE_17_COMBINING_CLASS_230, is_unicode_17_combining_class_230};

    #[test]
    fn unicode_17_combining_class_230_ranges_are_ordered_and_complete() {
        let mut previous_end = None;
        let mut code_point_count = 0;
        for (start, end) in UNICODE_17_COMBINING_CLASS_230 {
            assert!(start <= end);
            assert!(previous_end.is_none_or(|previous| previous < *start));
            code_point_count += end - start + 1;
            previous_end = Some(*end);
        }
        assert_eq!(UNICODE_17_COMBINING_CLASS_230.len(), 137);
        assert_eq!(code_point_count, 546);
    }

    #[test]
    fn unicode_17_combining_class_230_lookup_matches_blocker_controls() {
        assert!(is_unicode_17_combining_class_230('\u{0301}'));
        assert!(is_unicode_17_combining_class_230('\u{0898}'));
        assert!(is_unicode_17_combining_class_230('\u{1E4EF}'));
        assert!(!is_unicode_17_combining_class_230('\u{0323}'));
        assert!(!is_unicode_17_combining_class_230('\u{034F}'));
        assert!(!is_unicode_17_combining_class_230('I'));
    }
}
"#;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let input_path = arguments.next().expect(
        "usage: generate_unicode_combining_class DerivedCombiningClass.txt",
    );
    assert!(arguments.next().is_none(), "too many arguments");
    assert_eq!(
        file_sha256(Path::new(&input_path)),
        DERIVED_COMBINING_CLASS_SHA256
    );
    let source = std::fs::read_to_string(&input_path).unwrap_or_else(|error| {
        panic!("read {}: {error}", Path::new(&input_path).display())
    });
    assert!(
        source.starts_with("# DerivedCombiningClass-17.0.0.txt"),
        "DerivedCombiningClass.txt must be Unicode 17.0.0"
    );
    let ranges = combining_class_230_ranges(&source);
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

fn combining_class_230_ranges(source: &str) -> Vec<(u32, u32)> {
    let ranges = parse_combining_class_230_ranges(source);
    let code_point_count = ranges
        .iter()
        .map(|(start, end)| end - start + 1)
        .sum::<u32>();
    assert_eq!(ranges.len(), 137, "unexpected Unicode 17 CCC=230 range count");
    assert_eq!(
        code_point_count, 546,
        "unexpected Unicode 17 CCC=230 code-point count"
    );
    ranges
}

fn parse_combining_class_230_ranges(source: &str) -> Vec<(u32, u32)> {
    let mut ranges = Vec::new();
    let mut previous_end = None;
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
        if combining_class.trim() != "230" {
            continue;
        }
        let code_points = code_points.trim();
        let (start, end) = code_points
            .split_once("..")
            .map_or((code_points, code_points), |(start, end)| (start, end));
        let start = parse_code_point(start);
        let end = parse_code_point(end);
        assert!(start <= end, "reversed combining-class range");
        assert!(
            previous_end.is_none_or(|previous| previous < start),
            "combining-class ranges are unsorted or overlapping"
        );
        previous_end = Some(end);
        ranges.push((start, end));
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

fn generated_source(ranges: &[(u32, u32)]) -> String {
    let mut output = format!(
        "// Generated from Unicode 17.0.0 UCD extracted/DerivedCombiningClass.txt.\n\
         // DerivedCombiningClass.txt SHA-256: {DERIVED_COMBINING_CLASS_SHA256}\n\
         // Unicode data is subject to Unicode License V3.0; see LICENSES/UNICODE_LICENSE_V3.txt.\n\
         // This is the minimal CCC=230 blocker set used by Before_Dot/After_I contexts.\n\
         pub(crate) static UNICODE_17_COMBINING_CLASS_230: &[(u32, u32)] = &[\n"
    );
    for (start, end) in ranges {
        writeln!(output, "    (0x{start:X}, 0x{end:X}),")
            .expect("writing to a string cannot fail");
    }
    output.push_str(GENERATED_SUFFIX);
    output
}

#[cfg(test)]
mod tests {
    use super::{
        DERIVED_COMBINING_CLASS_SHA256, generated_source, parse_combining_class_230_ranges,
    };

    #[test]
    fn parser_extracts_only_ordered_class_230_ranges() {
        let source = "# DerivedCombiningClass-17.0.0.txt\n0300..0302 ; 230 # Above\n0303 ; 220 # Below\n0315 ; 232 # Right\n";
        assert_eq!(
            parse_combining_class_230_ranges(source),
            [(0x0300, 0x0302)]
        );
    }

    #[test]
    #[should_panic(expected = "unsorted or overlapping")]
    fn parser_rejects_unsorted_class_230_ranges() {
        parse_combining_class_230_ranges("0400 ; 230\n0300 ; 230\n");
    }

    #[test]
    fn generated_module_contains_the_pinned_table_and_lookup() {
        let output = generated_source(&[(0x0300, 0x0302)]);
        assert!(output.contains("0x300, 0x302"));
        assert!(output.contains("is_unicode_17_combining_class_230"));
        assert!(output.contains(DERIVED_COMBINING_CLASS_SHA256));
    }
}
