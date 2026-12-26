//! An optional chain that ends in a plain member is still a reference: `delete` removes its
//! property, and a parenthesized call keeps its receiver (ECMA-262 13.3.9, 13.5.1.2).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn delete_removes_the_property_at_the_end_of_a_chain() {
    evaluates_to(
        "var o = { a: { b: 1, c: 2 } }; (delete o?.a.b) + ' ' + Object.keys(o.a)",
        "true c",
    );
    evaluates_to(
        "var o = { a: { b: 1, c: 2 } }; (delete o?.a['b']) + ' ' + Object.keys(o.a)",
        "true c",
    );
    evaluates_to(
        "var o = Object.freeze({ b: 1 }); delete ({ o })?.o.b",
        "false",
    );
}

#[test]
fn delete_is_true_when_any_link_is_nullish() {
    for script in [
        "delete ({}).a?.b?.b",
        "delete ({}).a?.b.c.d",
        "delete ({}).a?.['b']?.['b']",
        "delete undefined?.x[missing + 1]",
        "delete ({ a: { b: undefined } }).a?.b?.b",
    ] {
        evaluates_to(script, "true");
    }
}

#[test]
fn delete_still_reads_a_missing_middle_link() {
    evaluates_to(
        "try { delete ({ a: {} }).a?.b.c; 'no error' } catch (e) { e.name }",
        "TypeError",
    );
}

#[test]
fn a_parenthesized_chain_keeps_its_receiver() {
    let object = "var o = { a: { n: 4, f() { return this && this.n; } } };";
    for call in ["(o?.a.f)()", "(o?.a['f'])()", "(o?.a?.f)()", "o?.a.f()"] {
        evaluates_to(&format!("{object} {call}"), "4");
    }
    evaluates_to(
        "class A { n = 5; #f() { return this.n; } static t(o) { return (o?.a.#f)(); } } \
         A.t({ a: new A() })",
        "5",
    );
    evaluates_to(
        "try { (undefined?.a.f)(); 'no error' } catch (e) { e.name }",
        "TypeError",
    );
}
