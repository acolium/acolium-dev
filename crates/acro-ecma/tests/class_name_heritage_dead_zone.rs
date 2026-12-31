//! A class's own name binding is in its temporal dead zone while the heritage and computed keys
//! are evaluated (ECMA-262 15.7.14).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn early_reads_of_the_class_name_throw() {
    evaluates_to(
        "try { class x extends x {} 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
    evaluates_to(
        "try { (class y extends (0, y) {}); 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
    evaluates_to(
        "try { (class z { [z]() {} }); 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
}

#[test]
fn later_reads_see_the_class() {
    evaluates_to("class z { m() { return z; } } new z().m() === z", "true");
    evaluates_to("var r = class w { static s = w; }; r.s === r", "true");
}
