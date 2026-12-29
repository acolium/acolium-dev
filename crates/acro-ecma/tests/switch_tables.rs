//! `switch` statements whose tests are constants, which jump through a table.

use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    match runtime.eval(source) {
        Ok(Completion::String(text)) => text,
        other => format!("{other:?}"),
    }
}

#[test]
fn numbers_are_found_by_strict_equality() {
    // Close together and far apart.
    for cases in [
        "case 0: return 'zero'; case 1: return 'one'; case -2: return 'minus'; case 3: return '3';",
        "case -2147483648: return 'low'; case 0: return 'zero'; case 2147483647: return 'high';
         case 1: return 'one'; case -2: return 'minus';",
    ] {
        let source = format!(
            "const f = v => {{ switch (v) {{ {cases} }} return '-'; }};
             [0, -0, 1, 1.5, -2, NaN, '1', true, null, undefined, 1n, {{ valueOf() {{ return 1; }} }},
              4294967296, 4294967297, Infinity, 2].map(f).join()"
        );
        assert_eq!(
            eval(&source),
            "zero,zero,one,-,minus,-,-,-,-,-,-,-,-,-,-,-",
            "{cases}"
        );
    }
    assert_eq!(
        eval(
            "const g = v => { switch (v) { case -2147483648: return 'low'; case 0: return 'zero';
               case 2147483647: return 'high'; case 5: return '5'; } };
             [-2147483648, 2147483647, 2147483648, -0].map(g).join()"
        ),
        "low,high,,zero"
    );
}

#[test]
fn strings_are_found_by_their_text() {
    assert_eq!(
        eval(
            "const f = v => { switch (v) { case 'ab': return 1; case '': return 2; case 'a': return 3;
               case 'axb': return 4; case 'ayb': return 5; case '\\u4e00': return 6;
               case '\\u00e9': return 7; case 'length of forty units, more than a slice': return 8;
               } return 0; };
             const text = '>length of forty units, more than a slice<';
             ['a' + 'b', '', 'a', 'axb', 'a' + 'yb', 'azb', '\\u4e00', '\\u4e01', '\\xe9', 'b', 'x'.repeat(99),
              text.slice(1, -1), new String('a'), 0].map(f).join()"
        ),
        "1,2,3,4,5,0,6,0,7,0,0,8,0,0"
    );
}

#[test]
fn other_tests_keep_their_order_between_tables() {
    assert_eq!(
        eval(
            "const log = []; const t = x => { log.push(x); return x; };
             const f = v => { switch (v) {
               case 1: return 'a'; case 2: return 'b'; default: return 'd'; case 3: return 'c';
               case 'x': return 'x'; case t(1): return 'late'; case t(9): return 'nine';
               case 9: return 'never'; case 10: return 'ten'; case 11: return 'eleven';
               case 12: return 'twelve'; case 1: return 'never'; } };
             [1, 3, 'x', 9, 11, 13].map(f).join() + ' ' + log.join()"
        ),
        "a,c,x,nine,eleven,d 1,9,1,9,1,9"
    );
}

#[test]
fn bodies_fall_through_and_hold_more_tables() {
    assert_eq!(
        eval(
            "const f = (v, w) => { let r = ''; switch (v) {
               case 1: r += 1; case 2: r += 2;
                 switch (w) { case 'a': r += 'a'; case 'b': r += 'b'; break; case 'c': r += 'c';
                   case 'd': r += 'd'; }
               case 3: r += 3; break; default: r += 'd'; case 4: let z = r; r = () => z + 4; r = r();
               } return r; };
             [f(1, 'a'), f(2, 'd'), f(3), f(4), f(5), f(1, 'e')].join()"
        ),
        "12ab3,2d3,3,4,d4,123"
    );
    assert_eq!(
        eval(
            "var v = 3; String(eval('switch (v) { case 1: 1; case 2: 2; case 3: 30; case 4: 4; break; case 5: 5; }'))"
        ),
        "4"
    );
}

#[test]
fn a_large_switch_costs_the_same_for_every_case() {
    let cases: String = (0..5000)
        .map(|n| format!("case {n}: return {n}; case 's{n}': return -{n};"))
        .collect();
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    let source = format!(
        "const f = v => {{ switch (v) {{ {cases} }} }}; let sum = 0;
         for (let i = 0; i < 100000; i++) sum += f(4000 + i % 1000) + f('s' + (4000 + i % 1000));
         String(sum)"
    );
    match runtime.eval(&source) {
        Ok(Completion::String(text)) => assert_eq!(text, "0"),
        other => panic!("{other:?}"),
    }
}
