//! An operator with a small constant on its right gives the same result, and fails in the same
//! way, as with the constant in a variable.

use acro_ecma::{Limits, Runtime};

const VALUES: &[&str] = &[
    "0",
    "-0",
    "1",
    "-1",
    "7",
    "-7",
    "2.5",
    "-2.5",
    "NaN",
    "Infinity",
    "-Infinity",
    "2147483647",
    "-2147483648",
    "2147483648",
    "4294967295",
    "4294967296",
    "9007199254740993",
    "-9007199254740992",
    "9223372036854775807",
    "-9223372036854775808",
    "1e300",
    "5e-324",
    "'12'",
    "'x'",
    "''",
    "null",
    "undefined",
    "true",
    "[5]",
    "({})",
    "({ valueOf() { log += 'v'; return 6; } })",
    "({ toString() { log += 't'; return '6'; } })",
    "10n",
    "-3n",
    "Symbol()",
    "({ valueOf() { throw new RangeError('no'); } })",
    "new Date(5)",
];
const CONSTANTS: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "7",
    "31",
    "32",
    "33",
    "255",
    "32767",
    "32768",
    "65536",
    "1000003",
    "2147483647",
    "2147483648",
    "0.5",
];

#[test]
fn constants_and_variables_give_the_same() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(
            "var log = '';
            var show = (f, x) => { log = ''; let r;
              try { r = f(x); r = typeof r + (Object.is(r, -0) ? '-0' : String(r)); }
              catch (e) { r = 'threw ' + e.name; }
              return r + log; };",
        )
        .expect("helpers");
    for constant in CONSTANTS {
        let mut source = String::from("var wrong = [];");
        for operator in [
            "+", "-", "*", "/", "%", "**", "&", "|", "^", "<<", ">>", ">>>", "<", ">", "<=", ">=",
            "==", "!=", "===", "!==",
        ] {
            let mut forms = vec![(
                format!("(x) => x {operator} {constant}"),
                format!("(x) => x {operator} k"),
            )];
            // In place, after another operation, and as a condition.
            forms.push((
                format!("(x) => (x, x) {operator} {constant}"),
                format!("(x) => x {operator} k"),
            ));
            forms.push((
                format!("(x) => x {operator} {constant} ? 'y' : 'n'"),
                format!("(x) => (x {operator} k) ? 'y' : 'n'"),
            ));
            if !matches!(
                operator,
                "<" | ">" | "<=" | ">=" | "==" | "!=" | "===" | "!=="
            ) {
                for (target, setup) in [
                    ("x", ""),
                    ("o.p", "let o = { p: x };"),
                    ("o[i]", "let i = 'p', o = { p: x };"),
                    ("o[i]", "let i = 0, o = [x];"),
                    ("c", "let c = x; (() => c)();"),
                    (
                        "o.#p",
                        "class C { #p; static f(x, k) { let o = new C(); o.#p = x; ",
                    ),
                ] {
                    let body = |right: &str| {
                        if target == "o.#p" {
                            format!(
                                "(x) => {{ {setup} o.#p {operator}= {right}; return o.#p; }} }} return C.f(x, k); }}"
                            )
                        } else {
                            format!(
                                "(x) => {{ {setup} return ({target} {operator}= {right}) === {target} || {target}; }}"
                            )
                        }
                    };
                    forms.push((body(constant), body("k")));
                }
            }
            for (fixed, variable) in forms {
                source += &format!(
                    "{{ let k = {constant}; let a = {fixed}, b = {variable};
                    for (const make of values) {{ const x = make(); const p = show(a, x), q = show(b, x);
                      if (p !== q) wrong.push(String(a) + ' of ' + typeof x + ': ' + p + ' not ' + q); }} }}\n"
                );
            }
        }
        let values: Vec<String> = VALUES
            .iter()
            .map(|value| format!("() => {value}"))
            .collect();
        let source = format!(
            "{{ const values = [{}]; {source} wrong.length + wrong.slice(0, 6).join('\\n'); }}",
            values.join(", ")
        );
        assert_eq!(
            runtime.eval(&source).expect("runs").to_js_string(),
            "0",
            "{constant}"
        );
    }
}

/// The expected results themselves, for a few that are easy to get wrong.
#[test]
fn results_of_small_constants() {
    for (source, expected) in [
        (
            "let r = []; for (let x of [5, -5, -4, 0, 4]) r.push(1 / (x % 4) > 0, x % 4); r.join()",
            "true,1,false,-1,false,0,true,0,true,0",
        ),
        (
            "var x = -1; [x >>> 0, x >>> 1, x << 31, x >> 31, x | 0, x & 255].join()",
            "4294967295,2147483647,-2147483648,-1,-1,255",
        ),
        (
            "var x = '1'; [x + 1, x - 1, x * 3, x % 1].join()",
            "11,0,3,0",
        ),
        (
            "var x = 1n; try { x + 1 } catch (e) { e.name }",
            "TypeError",
        ),
        (
            "var x = 1n; [x < 2, x > 0, x === 1, x == 1].join()",
            "true,true,false,true",
        ),
        ("let n = 0; for (let i = 0n; i < 5; i++) n++; n", "5"),
        ("let n = 0; for (let i = '3'; i < 6; i++) n += i; n", "0345"),
        (
            "let i = Number.MAX_SAFE_INTEGER + 1, n = 0; for (; n < 3; i++) n++; i",
            "9007199254740992",
        ),
        (
            "let c = 0, i = { valueOf() { c++; return 1; } }; for (; i < 4; i++); c + i",
            "6",
        ),
        (
            "function f() { try { for (let i = Symbol(); ; i++) return 'no'; } catch (e) { return 'yes'; } } f()",
            "no",
        ),
        (
            "function f() { let i = Symbol(); try { for (;; i++) { } } catch (e) { return e.name; } } f()",
            "TypeError",
        ),
        (
            "function f() { return x + 1; let x = 1; } try { f() } catch (e) { e.name }",
            "ReferenceError",
        ),
        (
            "function f() { if (x < 1) return; let x = 1; } try { f() } catch (e) { e.name }",
            "ReferenceError",
        ),
    ] {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        assert_eq!(
            runtime.eval(source).expect(source).to_js_string(),
            expected,
            "{source}"
        );
    }
}
