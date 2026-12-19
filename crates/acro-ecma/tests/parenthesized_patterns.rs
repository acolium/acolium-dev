//! A parenthesized literal or assignment nested in an array or object literal keeps it from
//! becoming an assignment pattern, while a parenthesized simple target such as `(a)` or `(o.p)`
//! is allowed (ECMA-262 13.15.1).
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(source).expect("evaluates")
}

#[test]
fn parenthesized_nested_patterns_are_syntax_errors() {
    let source =
        "var bad = ['[(a = 5)] = [1];', '({ a: (b = 7) } = {});', '({ a: ({ b }) } = {});',
           '({ a: ([b]) } = {});', '[[(a = 5)]] = [[1]];', '[...([a])] = [];',
           'for ([(a = 1)] of []);', 'for ({ a: ([b]) } in {});', '[(o.p = 1)] = [];'];
         var errors = bad.map(function (code) {
           try { Function('var a, b, o = {}; ' + code); return 'parsed: ' + code; }
           catch (e) { return e.name; }
         });
         var a, b, o = {};
         [(a), (o.p) = 5, ...(b)] = [1, undefined, 3];
         ({ x: (a) } = { x: 2 });
         var seen = [a, o.p, b];
         var literal = [(a = 5)];
         errors.join() + '|' + seen.join() + ',' + literal.join()";
    let expected = "SyntaxError,".repeat(8) + "SyntaxError|2,5,3,5";
    assert_eq!(eval(source), Completion::String(expected));
}

#[test]
fn cover_initializer_on_a_member_base_is_a_syntax_error() {
    let source = "var bad = ['[{a = 0}.x] = [];', '[...{a = 0}.x] = [];', '({a: {b = 0}.x} = {});',
           '({...{b = 0}[0]} = {});', '[{a = 0}.f()] = [];'];
         var errors = bad.map(function (code) {
           try { Function(code); return 'parsed: ' + code; } catch (e) { return e.name; }
         });
         var r = {};
         [{a: 0}.x, ...[0].y] = [1, 2];
         ({ a: { b: 0 }.x } = { a: 3 });
         errors.join() + '|' + ({ a = 1 } = {}, a)";
    let expected = "SyntaxError,".repeat(4) + "SyntaxError|1";
    assert_eq!(eval(source), Completion::String(expected));
}
