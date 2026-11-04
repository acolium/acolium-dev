use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

const PINNED_UNICODE_VERSION: (u8, u8, u8) = (17, 0, 0);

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
         // Unicode data is subject to Unicode License V3.0; see LICENSES/UNICODE_LICENSE_V3.txt.\n\
         pub(crate) static UNICODE_17_TITLECASE_OVERRIDES: &[(u32, &str)] = &[\n",
    );
    for (code_point, mapping) in overrides {
        writeln!(output, "    (0x{code_point:04X}, {mapping:?}),")
            .expect("writing to a string cannot fail");
    }
    output.push_str("];\n");
    std::io::stdout()
        .write_all(output.as_bytes())
        .expect("write generated Unicode titlecase table");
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
    use super::titlecase_overrides;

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
}
