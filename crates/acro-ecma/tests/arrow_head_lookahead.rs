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

/// A slash after the head of a control statement or a block starts a literal, and one after a
/// call, an object or the body of a function expression divides.
#[test]
fn a_slash_after_a_bracket_depends_on_what_the_bracket_closed() {
    for (body, expected) in [
        ("if (true) /[)]/.test(')'); return 1", "1"),
        ("while (n++ < 1) /[(]/; return n", "2"),
        ("for (const x of /[)]/.exec(')')) n = x; return n", ")"),
        ("do n = 5; while (0) /[}]/; return n", "5"),
        ("if (true) {} /[(]/.test('('); return 2", "2"),
        ("function g() {} /[)]/.exec(')'); return 3", "3"),
        ("class C {} /[)]/.exec(')'); return 4", "4"),
        ("L: {} /[)]/.exec(')'); return 5", "5"),
        ("switch (1) { case 1 ? 1 : 2: {} /[)]/; } return 6", "6"),
        ("try {} catch {} /[)]/; return 7", "7"),
        ("if (0) ; else /[)]/; return 8", "8"),
        ("n = (12) / 2 / (3); return n", "2"),
        ("n = [12] / 2 / [3]; return n", "2"),
        ("n = {} / 2 / 3; return n", "NaN"),
        ("n = function () {} / 2 / 3; return n", "NaN"),
        ("n = class { if(a) {} } / 2 / 3; return n", "NaN"),
        ("n = 1 ? {} : {} / 2 / 3; return typeof n", "object"),
        ("n = { if() { return 8 } }.if() / 2 / 2; return n", "2"),
        ("n = { function: 8, b: {} }.function / 2 / 2; return n", "2"),
    ] {
        let source = format!("((a = function (n = 0) {{ {body} }}) => a())()");
        assert_eq!(eval(&source), expected, "{source}");
    }
}

/// Whether `await` and `yield` are operators, or names that a slash divides, depends on the
/// function that they are in.
#[test]
fn a_literal_can_follow_await_and_yield() {
    for (body, expected) in [
        ("async function () { await /[)]/.test(')') }", "function"),
        (
            "async function () { var o = { await: 8 }; o.await / 2; await /[)]/ }",
            "function",
        ),
        ("async () => { await /[)]/ }", "function"),
        ("async () => await /[)]/", "function"),
        ("async x => await /[)]/", "function"),
        ("async (x) => [await /[)]/, `${await /[)]/}`]", "function"),
        (
            "async function () { var h = () => 1\nawait /[)]/ }",
            "function",
        ),
        (
            "async function () { var h = () => { }; await /[)]/ }",
            "function",
        ),
        ("async function () { (() => 1, await /[)]/) }", "function"),
        ("{ async m() { await /[)]/ } }", "object"),
        (
            "{ n() { return 1 }, async *m() { await /[)]/; yield /[(]/ }, *[1]() { yield /[)]/ } }",
            "object",
        ),
        (
            "class { a = 1; async m() { await /[)]/ } static async *n() { yield /[)]/ } }",
            "function",
        ),
        ("class { m() { } *n() { yield /[)]/ } o() { } }", "function"),
        ("function* () { yield /[)]/ }", "function"),
        ("function* () { yield\n/[)]/ }", "function"),
        (
            "async function () { for await (var x of []) /[)]/.test(1) }",
            "function",
        ),
        // As names, both can be divided.
        ("(await = 8, x = await / 2 / 1, y = ')') => x", "function"),
        (
            "function () { var await = 8, yield = 2; return await / 2 / yield }",
            "function",
        ),
        (
            "async function () { return function () { var await = 8; return await / 2 / 1 } }",
            "function",
        ),
        (
            "async function () { return () => 1, { m() { var yield = 8; return yield / 2 / 1 } } }",
            "function",
        ),
    ] {
        let source = format!("((a = {body}) => typeof a)()");
        assert_eq!(eval(&source), expected, "{source}");
    }
    let source = "((a = function* () { yield /[)]/.test(')'); }) => a().next().value)()";
    assert_eq!(eval(source), "true");
    let source =
        "((a = function () { var await = 8, yield = 2; return await / 2 / yield }) => a())()";
    assert_eq!(eval(source), "2");
}

#[test]
fn a_literal_can_follow_a_statement_that_a_line_ends() {
    for (body, expected) in [
        ("var h = () => { }\n/[)]/.test(')'); return 1", "1"),
        ("var h = async (x) => { }\n/[)]/.test(')'); return 2", "2"),
        (
            "var h = x => { return { } }\n/[)]/.test(')'); return 3",
            "3",
        ),
        (
            "var h = 1\nfunction g() { }\n/[)]/.test(')'); return 4",
            "4",
        ),
        ("var h = function () { } / 2; return /[)]/.source", "[)]"),
        ("var h = 8\n/ 2 / 1; return h + ')'", "4)"),
    ] {
        let source = format!("((a = function () {{ {body} }}) => a())()");
        assert_eq!(eval(&source), expected, "{source}");
    }
}
