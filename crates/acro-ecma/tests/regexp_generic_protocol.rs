//! RegExp.prototype.test goes through the receiver's `exec`, toString reads `source` and `flags`
//! of any object, and RegExpBuiltinExec reads lastIndex before it takes the pattern, which the
//! conversion may recompile.
use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::Bool(true),
        "{source}"
    );
}

#[test]
fn test_calls_the_receivers_exec() {
    check(
        "var calls = 0;
         var like = { exec(s) { calls++; return s === 'yes' ? function () {} : null; } };
         RegExp.prototype.test.call(like, 'yes') === true
           && RegExp.prototype.test.call(like, 'no') === false && calls === 2",
    );
    check(
        "var re = /a/; re.exec = function () { return 1; };
         var thrown; try { re.test('a'); } catch (e) { thrown = e; }
         thrown instanceof TypeError",
    );
}

#[test]
fn to_string_is_generic() {
    check(
        "RegExp.prototype.toString.call({ source: 'x', flags: 'yz' }) === '/x/yz'
           && RegExp.prototype.toString() === '/(?:)/' && String(/a\\/b/gi) === '/a\\\\/b/gi'",
    );
}

#[test]
fn last_index_is_read_before_the_pattern() {
    check(
        "var re = new RegExp('a');
         re.lastIndex = { valueOf() { re.compile('b'); return 0; } };
         var first = re.exec('b');
         var g = new RegExp('a');
         g.lastIndex = { valueOf() { g.compile('a', 'g'); return 0; } };
         g.exec('xa');
         first !== null && first[0] === 'b' && g.lastIndex === 2",
    );
}
