//! Annex B built-in functions of web browsers (ECMA-262 B.2).

use acro_ecma::{Limits, Runtime};

fn text(source: &str) -> String {
    Runtime::new(Limits::default())
        .expect("runtime starts")
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

#[test]
fn string_html_methods_wrap_the_string_in_a_tag() {
    assert_eq!(
        text("'x'.anchor('a\"b') + 'y'.bold() + 'z'.fontsize(7) + 'w'.link(undefined)"),
        "<a name=\"a&quot;b\">x</a><b>y</b><font size=\"7\">z</font><a href=\"undefined\">w</a>"
    );
    assert_eq!(
        text("[String.prototype.fixed.length, String.prototype.fontcolor.length].join()"),
        "0,1"
    );
    assert_eq!(
        text("try { String.prototype.sup.call(null); 'no' } catch (e) { e.name }"),
        "TypeError"
    );
}

#[test]
fn trim_left_and_trim_right_are_the_trim_start_and_trim_end_functions() {
    assert_eq!(
        text(
            "[String.prototype.trimLeft === String.prototype.trimStart,
              String.prototype.trimRight === String.prototype.trimEnd,
              ' a '.trimLeft() + '|'].join()"
        ),
        "true,true,a |"
    );
}
