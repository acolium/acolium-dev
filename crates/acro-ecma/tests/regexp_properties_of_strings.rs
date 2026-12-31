//! `\p{...}` properties of strings in `v`-flag regular expressions, and repeats of string classes.
use acro_ecma::{Completion, Limits, Runtime};

fn text(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result: Completion = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    result.to_js_string()
}

#[test]
fn emoji_sequence_properties_match_whole_sequences() {
    assert_eq!(
        text(
            r##"var family = "\u{1F468}\u200D\u{1F469}\u200D\u{1F467}";
            [/^\p{RGI_Emoji}$/v.test(family), /^\p{RGI_Emoji_ZWJ_Sequence}$/v.test(family),
             /^\p{Basic_Emoji}$/v.test(family), /^\p{Emoji_Keycap_Sequence}$/v.test("#️⃣"),
             /^\p{RGI_Emoji_Flag_Sequence}$/v.test("\u{1F1FA}\u{1F1F8}"),
             /^[\p{RGI_Emoji}--\q{⌚}]$/v.test("⌚")].join()"##
        ),
        "true,true,false,true,true,false"
    );
}

#[test]
fn properties_of_strings_need_the_v_flag_and_cannot_be_negated() {
    // A literal that fails to compile is an early error, so each is built by the constructor.
    for (pattern, flags) in [
        (r"\\p{RGI_Emoji}", "u"),
        (r"\\P{RGI_Emoji}", "v"),
        (r"[^\\p{RGI_Emoji}]", "v"),
    ] {
        let source = format!("{pattern}/{flags}");
        let constructed = format!(
            "(function () {{ try {{ new RegExp('{pattern}', '{flags}'); return 'ok'; }} \
             catch (error) {{ return error.name; }} }})()"
        );
        assert_eq!(text(&constructed), "SyntaxError", "{source}");
    }
}

#[test]
fn long_repeats_of_string_classes_do_not_reach_the_depth_limit() {
    assert_eq!(
        text(
            r#"var flag = "\u{1F1FA}\u{1F1F8}";
            [/^\p{RGI_Emoji}+$/v.test(flag.repeat(20000)),
             JSON.stringify(/([\q{aa|a}]{2,3}?)(a*)$/v.exec("aaaaaaa").slice())].join()"#
        ),
        r#"true,["aaaaaaa","aaaa","aaa"]"#
    );
}
