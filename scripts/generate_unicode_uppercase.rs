use std::fmt::Write as _;
use std::io::Write as _;

const PINNED_UNICODE_VERSION: (u8, u8, u8) = (17, 0, 0);

fn main() {
    assert_eq!(char::UNICODE_VERSION, PINNED_UNICODE_VERSION);

    let mut output = String::from(
        "// Generated with Rust 1.95.0 from Unicode 17.0.0 per-scalar uppercase mappings.\n\
         pub(crate) static UNICODE_17_UPPERCASE: &[(u32, &str)] = &[\n",
    );
    for code_point in 0..=char::MAX as u32 {
        let Some(character) = char::from_u32(code_point) else {
            continue;
        };
        let mapping = character.to_uppercase().collect::<String>();
        if mapping != character.to_string() {
            writeln!(output, "    (0x{code_point:04X}, {mapping:?}),")
                .expect("writing to a string cannot fail");
        }
    }
    output.push_str("];\n");
    std::io::stdout()
        .write_all(output.as_bytes())
        .expect("write generated Unicode case table");
}
