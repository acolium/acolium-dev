//! Arrow function heads whose parameters contain templates and regular expression literals.

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn literals_with_brackets_do_not_end_the_head() {
    for (source, expected) in [
        ("((a = `8` / 2) => a)()", "4"),
        ("((a = `8${''}` / 2, b = `9` / 3) => a + b)()", "7"),
        ("((a = `)`) => a)()", ")"),
        ("((a = `${`)`}` + `${{ b: '}' }.b}`) => a)()", ")}"),
        ("((a = String.raw`\\unicode)`) => a)()", "\\unicode)"),
        ("((a = `\n(\n` + 1, b = 2) => b)()", "2"),
        ("((a = /[)]/) => a.source)()", "[)]"),
        ("((a = /=>`\"/) => a.source)()", "=>`\""),
        ("((a = {}, { b = /}/ } = {}) => b.source)()", "}"),
        ("((a = [6][0] / 2 / 1) => a)()", "3"),
        ("((a = { return: 4 }.return / 2 / 1) => a)()", "2"),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
}

#[test]
fn text_after_a_rescanned_literal_is_parsed_as_usual() {
    for (source, expected) in [
        ("(`a` + `)`)", "a)"),
        ("(8) / 2 / `2`", "2"),
        ("(/[)]/.source)", "[)]"),
        ("(`${(x = `)`) => x}`)", "(x = `)`) => x"),
        ("(1, `${1}/${2}`)\n+ 1", "1/21"),
    ] {
        assert_eq!(eval(source), expected, "{source}");
    }
    assert!(eval("(`a").contains("SyntaxError"));
    assert!(eval("(a = /[)]) => a").contains("SyntaxError"));
}
