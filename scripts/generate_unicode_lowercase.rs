use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

const PINNED_UNICODE_VERSION: (u8, u8, u8) = (17, 0, 0);
const DERIVED_CORE_PROPERTIES_SHA256: &str =
    "24c7fed1195c482faaefd5c1e7eb821c5ee1fb6de07ecdbaa64b56a99da22c08";

fn main() {
    assert_eq!(char::UNICODE_VERSION, PINNED_UNICODE_VERSION);
    let mut arguments = std::env::args().skip(1);
    let input_path = arguments
        .next()
        .expect("usage: generate_unicode_lowercase DerivedCoreProperties.txt");
    assert!(arguments.next().is_none(), "too many arguments");
    assert_eq!(
        file_sha256(Path::new(&input_path)),
        DERIVED_CORE_PROPERTIES_SHA256
    );
    let properties = std::fs::read_to_string(input_path).expect("read DerivedCoreProperties.txt");
    assert!(properties.starts_with("# DerivedCoreProperties-17.0.0.txt"));

    let mut output = String::from(
        "// Generated with Rust 1.95.0 and Unicode 17.0.0.\n\
         // Unicode data is subject to Unicode License V3.0; see LICENSES/UNICODE_LICENSE_V3.txt.\n\
         // DerivedCoreProperties.txt SHA-256: ",
    );
    output.push_str(DERIVED_CORE_PROPERTIES_SHA256);
    output.push_str("\n");
    output.push_str("pub(crate) static UNICODE_17_LOWERCASE: &[(u32, &str)] = &[\n");
    for code_point in 0..=char::MAX as u32 {
        let Some(character) = char::from_u32(code_point) else {
            continue;
        };
        let mapping = character.to_lowercase().collect::<String>();
        if mapping != character.to_string() {
            writeln!(output, "    (0x{code_point:04X}, {mapping:?}),")
                .expect("writing to a string cannot fail");
        }
    }
    output.push_str("];\n");
    write_ranges(
        &mut output,
        "UNICODE_17_ALPHABETIC_RANGES",
        &parse_property_ranges(&properties, "Alphabetic"),
    );
    write_ranges(
        &mut output,
        "UNICODE_17_LOWERCASE_RANGES",
        &parse_property_ranges(&properties, "Lowercase"),
    );
    write_ranges(
        &mut output,
        "UNICODE_17_CASED_RANGES",
        &parse_property_ranges(&properties, "Cased"),
    );
    write_ranges(
        &mut output,
        "UNICODE_17_CASE_IGNORABLE_RANGES",
        &parse_property_ranges(&properties, "Case_Ignorable"),
    );

    std::io::stdout()
        .write_all(output.as_bytes())
        .expect("write generated Unicode lowercase data");
}

fn file_sha256(path: &Path) -> String {
    let output = Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .expect("shasum is required to verify DerivedCoreProperties.txt");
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

fn write_ranges(output: &mut String, name: &str, ranges: &[(u32, u32)]) {
    writeln!(output, "\npub(crate) static {name}: &[(u32, u32)] = &[")
        .expect("writing to a string cannot fail");
    for (start, end) in ranges {
        writeln!(output, "    (0x{start:04X}, 0x{end:04X}),")
            .expect("writing to a string cannot fail");
    }
    output.push_str("];\n");
}

fn parse_property_ranges(input: &str, property_name: &str) -> Vec<(u32, u32)> {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for line in input.lines() {
        let fields = line
            .split_once('#')
            .map_or(line, |(fields, _)| fields)
            .trim();
        if fields.is_empty() {
            continue;
        }
        let (range, property) = fields
            .split_once(';')
            .expect("property line contains a semicolon");
        if property.trim() != property_name {
            continue;
        }
        let (start, end) = if let Some((start, end)) = range.trim().split_once("..") {
            (parse_code_point(start), parse_code_point(end))
        } else {
            let code_point = parse_code_point(range.trim());
            (code_point, code_point)
        };
        assert!(start <= end, "property range is reversed");
        if let Some((_, previous_end)) = ranges.last_mut() {
            assert!(
                start > *previous_end,
                "property ranges overlap or are unsorted"
            );
            if start == previous_end.saturating_add(1) {
                *previous_end = end;
                continue;
            }
        }
        ranges.push((start, end));
    }
    ranges
}

fn parse_code_point(value: &str) -> u32 {
    let code_point = u32::from_str_radix(value, 16).expect("property range uses hexadecimal");
    assert!(
        code_point <= char::MAX as u32,
        "property range exceeds Unicode"
    );
    code_point
}

#[cfg(test)]
mod tests {
    use super::parse_property_ranges;

    #[test]
    fn property_ranges_merge_adjacent_records_and_ignore_other_properties() {
        assert_eq!(
            parse_property_ranges(
                "0001..0002 ; Lowercase # first\n0003 ; Lowercase\n0004 ; Other\n0006 ; Lowercase",
                "Lowercase"
            ),
            [(1, 3), (6, 6)]
        );
        assert_eq!(
            parse_property_ranges(
                "0001..0002 ; Alphabetic # first\n0003 ; Alphabetic\n0004 ; Other\n0006 ; Alphabetic",
                "Alphabetic"
            ),
            [(1, 3), (6, 6)]
        );
    }

    #[test]
    fn property_ranges_reject_overlap_or_unsorted_input() {
        assert!(
            std::panic::catch_unwind(|| {
                parse_property_ranges("0002 ; Lowercase\n0001 ; Lowercase", "Lowercase")
            })
            .is_err()
        );
    }

    #[test]
    fn property_ranges_reject_code_points_outside_unicode() {
        assert!(
            std::panic::catch_unwind(|| {
                parse_property_ranges("110000 ; Lowercase", "Lowercase")
            })
            .is_err()
        );
    }
}
