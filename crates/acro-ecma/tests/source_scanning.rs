//! Short paths of the scanner and the name analysis give what the general ones give.

use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    match runtime.eval(source) {
        Ok(Completion::String(text)) => text,
        other => format!("{other:?}"),
    }
}

#[test]
fn decimal_literals_end_where_they_should() {
    assert_eq!(
        eval(
            "[0, 7, 999999999999999, 1234567890123456, 12345678901234567890, 1_0, 1., 1.5, 2e3, 5n,
              7..toString(), 1 .toFixed(1), 3/2, 4\u{a0}+1].map(String).join()"
        ),
        "0,7,999999999999999,1234567890123456,12345678901234567000,10,1,1.5,2000,5,7,1.0,1.5,5"
    );
    assert_eq!(
        eval(
            "['3a', '3in []', '3$', '3_', '3\\\\u0061', '3é', '3.a', '3.toString()', '08n'].map(text => {
               try { return typeof (0, eval)(text); } catch (e) { return e.name; }
             }).join()"
        ),
        ["SyntaxError"; 9].join(",")
    );
}

#[test]
fn many_names_stay_apart() {
    assert_eq!(
        eval(
            "let source = '', sum = 0;
             for (let i = 0; i < 3000; i++) source += `var v${i} = ${i}; `;
             for (let i = 0; i < 3000; i++) source += `if (v${i} !== ${i}) throw ${i}; sum += v${i};`;
             (0, eval)(source); String(sum)"
        ),
        "4498500"
    );
}

#[test]
fn functions_in_every_place_capture() {
    // Each holds its only nested function somewhere else.
    assert_eq!(
        eval(
            "const made = [
               x => () => x,
               (x, get = () => x) => get,
               x => ({ get })=> x,
               x => ({ get() { return x; } }).get,
               x => class { static get = () => x; }.get,
               x => class { static get() { return x; } }.get,
               x => { class A { [(() => x)()]() {} } return () => Object.getOwnPropertyNames(A.prototype)[0]; },
               x => { for (const get of [() => x]) return get; },
               x => { switch (x) { default: function get() { return x; } } return get; },
               x => { with ({ y: 1 }) return () => x; },
               x => { const { get = () => x } = {}; return get; },
               x => { try { throw () => x; } catch (get) { return get; } },
               x => { label: { return () => x; } },
             ];
             made.map((f, i) => String(f(i)({}))).join()"
        ),
        "0,1,2,3,4,5,6,7,8,9,10,11,12"
    );
}
