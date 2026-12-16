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

#[test]
fn escape_and_unescape_round_trip_code_units() {
    assert_eq!(text("escape('a b+\\u00e9\\u0100/@')"), "a%20b+%E9%u0100/@");
    assert_eq!(
        text("unescape('%41%u0042%zz%u12%') + '|' + unescape(escape('\\ud83d\\ude00!')).length"),
        "AB%zz%u12%|3"
    );
}

#[test]
fn set_year_reads_two_digit_years_as_twentieth_century() {
    assert_eq!(
        text(
            "var d = new Date(0); d.setYear(99);
             var e = new Date(NaN); e.setYear(2000);
             [d.getUTCFullYear(), d.getYear(), e.getUTCFullYear(), new Date(0).setYear(NaN),
              Date.prototype.toGMTString === Date.prototype.toUTCString].join()"
        ),
        "1999,99,2000,NaN,true"
    );
}

#[test]
fn regexp_compile_reinitializes_the_object_in_place() {
    assert_eq!(
        text(
            "var r = /a/g; r.lastIndex = 3;
             var same = r.compile('b+', 'i') === r;
             var copied = r.compile(/c/y).source;
             var errors = [];
             try { r.compile(/c/, 'g'); } catch (e) { errors.push(e.name); }
             try { r.compile('?'); } catch (e) { errors.push(e.name); }
             try { RegExp.prototype.compile.call({}); } catch (e) { errors.push(e.name); }
             [same, r.lastIndex, copied, r.flags, r.test('xc'), errors].join()"
        ),
        "true,0,c,y,false,TypeError,SyntaxError,TypeError"
    );
}

#[test]
fn a_lookbehind_does_not_make_k_a_named_reference() {
    // Without the u flag, \k is a named reference only when a GroupName exists (B.1.2).
    assert_eq!(
        text(
            "[/\\k<a>(?<=>)a/.test('k<a>a'), /(?<!a>)\\k<a>/.test('k<a>'),
              /[(?<a>]\\k<a>/.test('(k<a>')].join()"
        ),
        "true,true,true"
    );
}

#[test]
fn a_class_control_escape_accepts_digits_and_underscore() {
    // Annex B.1.2 ClassControlLetter; outside a class, `\c0` stays a backslash, `c` and `0`.
    assert_eq!(
        text(
            "[/[\\c0]/.exec('\\x0f\\x10')[0].charCodeAt(0), /[\\c_]/.exec('\\x1f')[0].charCodeAt(0),
              /\\c0/.test('\\x10'), /\\c0/.test('\\\\c0')].join()"
        ),
        "16,31,false,true"
    );
}
