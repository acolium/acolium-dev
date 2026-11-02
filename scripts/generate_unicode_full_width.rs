use std::fmt::Write as _;
use std::io::Write as _;

const GENERATED_HEADER: &str = "// Generated from Unicode 17.0.0 UCD UnicodeData.txt.\n\
                            // Copyright © 1991-2026 Unicode, Inc.; see LICENSES/UNICODE_LICENSE_V3.txt.\n\
                            // Printable ASCII is mapped separately; U+0020 remains unchanged.\n\
                            pub(crate) static UNICODE_17_FULL_WIDTH: &[(u32, char)] = &[\n";

fn generate(source: &str) -> Result<String, String> {
    let mut mappings = Vec::new();
    for (line_index, line) in source.lines().enumerate() {
        let mut fields = line.split(';');
        let code_point = fields
            .next()
            .ok_or_else(|| format!("line {} is missing a code point", line_index + 1))?;
        let decomposition = fields
            .nth(4)
            .ok_or_else(|| format!("line {} is missing decomposition data", line_index + 1))?;

        let (kind, value) = if let Some(value) = decomposition.strip_prefix("<wide> ") {
            ("wide", value)
        } else if let Some(value) = decomposition.strip_prefix("<narrow> ") {
            ("narrow", value)
        } else {
            continue;
        };

        let code_point = parse_scalar(code_point, line_index)?;
        let mut values = value.split_ascii_whitespace();
        let mapping = values
            .next()
            .ok_or_else(|| format!("line {} has an empty width mapping", line_index + 1))?;
        if values.next().is_some() {
            return Err(format!(
                "line {} has a multi-scalar width mapping unsupported by this table",
                line_index + 1
            ));
        }
        let mapping = parse_scalar(mapping, line_index)?;
        let (source, rendered) = match kind {
            "wide" => (mapping, code_point),
            "narrow" => (code_point, mapping),
            _ => unreachable!(),
        };

        if source < 0x80 {
            continue;
        }
        mappings.push((source, rendered));
    }

    mappings.sort_unstable_by_key(|(source, _)| *source);
    for pair in mappings.windows(2) {
        if pair[0].0 == pair[1].0 {
            return Err(format!("duplicate source mapping U+{:04X}", pair[0].0));
        }
    }

    let mut output = String::from(GENERATED_HEADER);
    for (source, rendered) in mappings {
        writeln!(output, "    (0x{source:04X}, '\\u{{{rendered:04X}}}'),")
            .expect("writing to a string cannot fail");
    }
    output.push_str("];\n");
    Ok(output)
}

fn parse_scalar(value: &str, line_index: usize) -> Result<u32, String> {
    let scalar = u32::from_str_radix(value, 16).map_err(|_| {
        format!(
            "line {} contains invalid hex scalar {value:?}",
            line_index + 1
        )
    })?;
    char::from_u32(scalar)
        .map(|_| scalar)
        .ok_or_else(|| format!("line {} contains non-scalar U+{scalar:04X}", line_index + 1))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("pass the Unicode 17.0.0 UCD UnicodeData.txt path")?;
    let source = std::fs::read_to_string(path)?;
    let output = generate(&source).map_err(std::io::Error::other)?;
    std::io::stdout().write_all(output.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::generate;

    #[test]
    fn width_decomposition_tags_map_in_the_css_direction() {
        let source = concat!(
            "FFE0;FULLWIDTH CENT SIGN;Sc;0;ET;<wide> 00A2;;;;N;;;;;\n",
            "FF61;HALFWIDTH IDEOGRAPHIC FULL STOP;Po;0;ON;<narrow> 3002;;;;N;;;;;\n",
            "3000;IDEOGRAPHIC SPACE;Zs;0;WS;<wide> 0020;;;;N;;;;;\n",
            "0041;LATIN CAPITAL LETTER A;Lu;0;L;;;;;N;;;;0061;\n",
        );
        let output = generate(source).unwrap();

        assert!(output.contains("(0x00A2, '\\u{FFE0}'),"));
        assert!(output.contains("(0xFF61, '\\u{3002}'),"));
        assert!(!output.contains("0x0020"));
        assert_eq!(output.matches("    (0x").count(), 2);
    }

    #[test]
    fn unsupported_duplicate_or_multiscalar_mappings_are_rejected() {
        let duplicate = concat!(
            "FFE0;FULLWIDTH CENT SIGN;Sc;0;ET;<wide> 00A2;;;;N;;;;;\n",
            "FFE1;FULLWIDTH POUND SIGN;Sc;0;ET;<wide> 00A2;;;;N;;;;;\n",
        );
        assert!(
            generate(duplicate)
                .unwrap_err()
                .contains("duplicate source")
        );

        let multi_scalar = "FF9E;HALFWIDTH MARK;Lm;0;L;<narrow> 3099 309A;;;;N;;;;;\n";
        assert!(generate(multi_scalar).unwrap_err().contains("multi-scalar"));
    }
}
