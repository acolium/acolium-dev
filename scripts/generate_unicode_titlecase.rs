use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

const PINNED_UNICODE_VERSION: (u8, u8, u8) = (17, 0, 0);
const UNICODE_DATA_SHA256: &str =
    "2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c";
const SPECIAL_CASING_SHA256: &str =
    "d1c12b5783391e32ef0d456cde9c630128f2fdf41f2cf29cf28574a7c541664b";

fn main() {
    assert_eq!(char::UNICODE_VERSION, PINNED_UNICODE_VERSION);
    let mut arguments = std::env::args().skip(1);
    let unicode_data_path = arguments
        .next()
        .expect("usage: generate_unicode_titlecase UnicodeData.txt SpecialCasing.txt");
    let special_casing_path = arguments
        .next()
        .expect("usage: generate_unicode_titlecase UnicodeData.txt SpecialCasing.txt");
    assert!(arguments.next().is_none(), "too many arguments");
    assert_eq!(
        file_sha256(Path::new(&unicode_data_path)),
        UNICODE_DATA_SHA256
    );
    assert_eq!(
        file_sha256(Path::new(&special_casing_path)),
        SPECIAL_CASING_SHA256
    );
    let unicode_data = std::fs::read_to_string(&unicode_data_path).unwrap_or_else(|error| {
        panic!("read {}: {error}", Path::new(&unicode_data_path).display())
    });
    let special_casing = std::fs::read_to_string(&special_casing_path).unwrap_or_else(|error| {
        panic!(
            "read {}: {error}",
            Path::new(&special_casing_path).display()
        )
    });
    assert!(
        special_casing.starts_with("# SpecialCasing-17.0.0.txt"),
        "SpecialCasing.txt must be Unicode 17.0.0"
    );

    let overrides = titlecase_overrides(&unicode_data, &special_casing);
    let mut output = String::from(
        "// Generated with Rust 1.95.0 and Unicode 17.0.0 from UnicodeData.txt and unconditional SpecialCasing.txt title mappings.\n\
         // UnicodeData.txt SHA-256: 2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c\n\
         // SpecialCasing.txt SHA-256: d1c12b5783391e32ef0d456cde9c630128f2fdf41f2cf29cf28574a7c541664b\n\
         // Unicode data is subject to Unicode License V3.0; see LICENSES/UNICODE_LICENSE_V3.txt.\n\
         pub(crate) static UNICODE_17_TITLECASE_OVERRIDES: &[(u32, &str)] = &[\n",
    );
    for (code_point, mapping) in overrides {
        writeln!(output, "    (0x{code_point:04X}, {mapping:?}),")
            .expect("writing to a string cannot fail");
    }
    output.push_str("];\n");
    write_ranges(
        &mut output,
        "UNICODE_17_LETTER_OR_NUMBER_RANGES",
        &letter_or_number_ranges(&unicode_data),
    );
    std::io::stdout()
        .write_all(output.as_bytes())
        .expect("write generated Unicode titlecase table");
}

fn file_sha256(path: &Path) -> String {
    let output = Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .expect("shasum is required to verify the Unicode 17 UCD inputs");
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

fn letter_or_number_ranges(unicode_data: &str) -> Vec<(u32, u32)> {
    let mut ranges = Vec::new();
    let mut pending_range = None;
    for line in unicode_data.lines() {
        if line.is_empty() {
            continue;
        }
        let fields = line.split(';').collect::<Vec<_>>();
        assert!(fields.len() >= 3, "UnicodeData record has too few fields");
        let code_point =
            u32::from_str_radix(fields[0], 16).expect("UnicodeData code point is hexadecimal");
        assert!(
            code_point <= char::MAX as u32,
            "UnicodeData code point exceeds Unicode"
        );
        let category = is_letter_or_number(fields[2]);
        if fields[1].ends_with(", First>") {
            assert!(pending_range.is_none(), "nested UnicodeData range");
            pending_range = Some((code_point, category));
        } else if fields[1].ends_with(", Last>") {
            let (start, first_is_letter_or_number) =
                pending_range.take().expect("UnicodeData Last has a First");
            assert_eq!(
                first_is_letter_or_number, category,
                "UnicodeData range categories disagree"
            );
            if category {
                push_category_range(&mut ranges, start, code_point);
            }
        } else if category {
            push_category_range(&mut ranges, code_point, code_point);
        }
    }
    assert!(pending_range.is_none(), "UnicodeData range has no Last");
    ranges
}

fn is_letter_or_number(category: &str) -> bool {
    category.starts_with('L') || category.starts_with('N')
}

fn push_category_range(ranges: &mut Vec<(u32, u32)>, start: u32, end: u32) {
    if let Some((_, previous_end)) = ranges.last_mut() {
        assert!(
            start > *previous_end,
            "UnicodeData categories overlap or are unsorted"
        );
        if start == previous_end.saturating_add(1) {
            *previous_end = end;
            return;
        }
    }
    ranges.push((start, end));
}

fn titlecase_overrides(unicode_data: &str, special_casing: &str) -> Vec<(u32, String)> {
    let mut titlecase = BTreeMap::new();
    for line in unicode_data.lines() {
        if line.is_empty() {
            continue;
        }
        let fields = line.split(';').collect::<Vec<_>>();
        assert!(fields.len() >= 15, "UnicodeData record has too few fields");
        if fields[14].is_empty() {
            continue;
        }
        let code_point = parse_code_point(fields[0]);
        titlecase.insert(code_point, parse_mapping(fields[14]));
    }

    for line in special_casing.lines() {
        let fields = line
            .split_once('#')
            .map_or(line, |(fields, _)| fields)
            .split(';')
            .map(str::trim)
            .collect::<Vec<_>>();
        if fields.len() < 4 || fields[0].is_empty() || fields[2].is_empty() {
            continue;
        }
        if fields.get(4).is_some_and(|condition| !condition.is_empty()) {
            continue;
        }
        titlecase.insert(parse_code_point(fields[0]), parse_mapping(fields[2]));
    }

    titlecase
        .into_iter()
        .filter_map(|(code_point, mapping)| {
            let character = char::from_u32(code_point)?;
            if !character.is_lowercase() {
                return None;
            }
            let uppercase = character.to_uppercase().collect::<String>();
            (mapping != uppercase).then_some((code_point, mapping))
        })
        .collect()
}

fn parse_code_point(value: &str) -> u32 {
    let code_point = u32::from_str_radix(value, 16).expect("code point is hexadecimal");
    assert!(
        char::from_u32(code_point).is_some(),
        "code point is not a scalar"
    );
    code_point
}

fn parse_mapping(value: &str) -> String {
    value
        .split_ascii_whitespace()
        .map(|code_point| char::from_u32(parse_code_point(code_point)).expect("valid scalar"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{letter_or_number_ranges, titlecase_overrides};

    #[test]
    fn unconditional_special_casing_overrides_unicode_data_titlecase() {
        let unicode_data = "00DF;LATIN SMALL LETTER SHARP S;Ll;0;L;;;;;N;;;;0053;;";
        let special_casing =
            "# SpecialCasing-17.0.0.txt\n00DF; 00DF; 0053 0073; 0053 0053; # sharp s\n";

        assert_eq!(
            titlecase_overrides(unicode_data, special_casing),
            [(0x00DF, "Ss".to_owned())]
        );
    }

    #[test]
    fn conditional_special_casing_does_not_replace_default_titlecase() {
        let unicode_data = "0069;LATIN SMALL LETTER I;Ll;0;L;;;;;N;;;;0049;;";
        let special_casing = "# SpecialCasing-17.0.0.txt\n0069; 0069; 0130; 0130; tr; # Turkic\n";

        assert!(titlecase_overrides(unicode_data, special_casing).is_empty());
    }

    #[test]
    fn letter_or_number_ranges_expand_unicode_data_ranges_and_exclude_marks() {
        let unicode_data = "0041;LATIN CAPITAL LETTER A;Lu\n0042;LATIN CAPITAL LETTER B;Lu\n0345;COMBINING GREEK YPOGEGRAMMENI;Mn\n0370;<TEST LETTERS, First>;Lo\n0372;<TEST LETTERS, Last>;Lo\n2160;ROMAN NUMERAL ONE;Nl";

        assert_eq!(
            letter_or_number_ranges(unicode_data),
            [(0x0041, 0x0042), (0x0370, 0x0372), (0x2160, 0x2160)]
        );
    }
}
