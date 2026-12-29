//! The array built-ins that work on runs of elements at once: holes, inherited elements,
//! arguments that change the array, and arrays that were made with a length.

use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    match runtime.eval(source) {
        Ok(Completion::String(text)) => text,
        other => format!("{other:?}"),
    }
}

/// Shows an array with its holes and its length.
const SHOW: &str = "const show = a => { let s = ''; for (let i = 0; i < a.length; i++) \
    s += (Object.hasOwn(a, i) ? String(a[i]) : '_') + ' '; return s + a.length; };";

fn check(cases: &[(&str, &str)]) {
    for &(source, expected) in cases {
        assert_eq!(eval(&format!("{SHOW}{source}")), expected, "{source}");
    }
}

#[test]
fn holes_between_the_runs_stay_or_become_undefined() {
    check(&[
        ("show([1,,3,,5].slice(0))", "1 _ 3 _ 5 5"),
        ("show([1,,3,,].slice(1))", "_ 3 _ 3"),
        ("show([1,,3].concat([,4,,], 5))", "1 _ 3 _ 4 _ 5 7"),
        ("show([1,,3,4].reverse())", "4 3 _ 1 4"),
        ("show([1,,3].toReversed())", "3 undefined 1 3"),
        ("show([1,,3].with(0, 9))", "9 undefined 3 3"),
        (
            "show([1,,3,4].toSpliced(2, 1, 7, 8))",
            "1 undefined 7 8 4 5",
        ),
        ("show([1,,3,4,5].copyWithin(2, 0, 2))", "1 _ 1 _ 5 5"),
        ("show([1,,3].splice(0, 2))", "1 _ 2"),
        ("show([1,,3].fill(0, 1, 2))", "1 0 3 3"),
        ("show(new Array(4).fill(7, 2))", "_ _ 7 7 4"),
    ]);
}

#[test]
fn an_inherited_element_is_read_where_the_array_has_a_hole() {
    check(&[
        (
            "Array.prototype[1] = 'p'; const a = [1,,3];
             const r = [a.slice(0), a.concat(), a.toReversed(), a.with(0, 0)].map(show).join('; ')
               + ' ' + a.indexOf('p') + a.lastIndexOf('p') + a.includes('p');
             delete Array.prototype[1]; r",
            "1 p 3 3; 1 p 3 3; 3 p 1 3; 0 p 3 3 11true",
        ),
        (
            "Object.defineProperty(Array.prototype, 1, { get() { return this.length = 0; },
               configurable: true });
             const a = [1,,3]; const r = a.lastIndexOf(1) + show(a);
             delete Array.prototype[1]; r",
            "-10",
        ),
    ]);
}

#[test]
fn a_search_compares_strictly() {
    check(&[(
        "const n = NaN, a = [1, 'ab', n, -0, 2n ** 70n, null, , 'ab'];
             [a.indexOf(n), a.includes(n), a.lastIndexOf(n), a.indexOf(0), a.indexOf('a' + 'b'),
              a.lastIndexOf('a' + 'b'), a.indexOf(2n ** 70n), a.lastIndexOf(2n ** 70n),
              a.indexOf(undefined), a.includes(undefined), a.lastIndexOf(undefined),
              a.indexOf('ac'), a.indexOf(null, 6), a.lastIndexOf(null, -3),
              a.indexOf(1, -1), a.lastIndexOf('ab', 1)].join()",
        "-1,true,-1,3,1,7,4,4,-1,true,-1,-1,-1,5,-1,1",
    )]);
}

#[test]
fn an_argument_may_change_the_array_first() {
    check(&[
        (
            "const a = [1, 2, 3, 4]; show(a.slice({ valueOf() { a.length = 2; return 0; } }))",
            "1 2 _ _ 4",
        ),
        (
            "const a = [1, 2, 3]; show(a.with({ valueOf() { a.length = 1; return 1; } }, 9))",
            "1 9 undefined 3",
        ),
        (
            "const a = [1, 2, 3]; a.fill(0, { valueOf() { a.length = 0; return 1; } }); show(a)",
            "_ 0 0 3",
        ),
        (
            "const a = [1, 2, 3]; a.lastIndexOf(3, { valueOf() { a.length = 1; return 2; } }) + ''",
            "-1",
        ),
        (
            "const a = [1, 2, 3];
             a.copyWithin({ valueOf() { a.length = 1; return 1; } }, 0); show(a)",
            "1 1 2",
        ),
    ]);
}

#[test]
fn a_fixed_array_refuses_as_before() {
    for act in [
        "reverse()",
        "copyWithin(1, 0)",
        "fill(0)",
        "shift()",
        "push(1)",
    ] {
        let source = format!(
            "{SHOW}const a = Object.freeze([1, 2, 3]); let r;
             try {{ a.{act}; }} catch (e) {{ r = e.name; }} r + show(a)"
        );
        assert_eq!(eval(&source), "TypeError1 2 3 3", "{act}");
    }
    check(&[(
        "const a = Object.defineProperty(Array.from([1, 2]), 'length', { writable: false });
         let r = ''; for (const f of ['push', 'pop', 'shift', 'unshift'])
           try { a[f](1); } catch (e) { r += e.name + ' '; }
         r + a.length",
        "TypeError TypeError TypeError TypeError 2",
    )]);
}

#[test]
fn an_array_made_with_a_length_changes_like_any_other() {
    for made in [
        "Array.from([1, 2, 3])",
        "[1, 2, 3].map(x => x)",
        "(a => { a[0] = 1; a[1] = 2; a[2] = 3; return a; })(new Array(3))",
        "[1, 2, 3, 4].slice(0, 3)",
        "(a => { a.length = 3; return a; })([1, 2, 3, 4])",
    ] {
        let source = format!(
            "{SHOW}const a = {made}; const r = [a.shift(), a.unshift(8, 9), a.pop(), a.push(5, 6),
               a.splice(1, 1, 'x', 'y')].join() + ' ' + show(a);
             a.length = 7; a.push(1); a.named = 1;
             r + ' ' + show(a) + ' ' + Object.getOwnPropertyNames(a).join()"
        );
        assert_eq!(
            eval(&source),
            "1,4,3,5,9 8 x y 2 5 6 6 8 x y 2 5 6 _ 1 8 0,1,2,3,4,5,7,length,named",
            "{made}"
        );
    }
}

#[test]
fn a_run_counts_as_work() {
    let limits = Limits {
        tick_budget: 200_000,
        ..Limits::default()
    };
    for act in [
        "slice()",
        "reverse()",
        "indexOf(-1)",
        "lastIndexOf(-1)",
        "fill(1)",
        "toReversed()",
    ] {
        let mut runtime = Runtime::new(limits).unwrap();
        let source = format!("const a = new Array(1e5).fill(0); for (;;) a.{act};");
        assert!(runtime.eval(&source).is_err(), "{act}");
    }
}
