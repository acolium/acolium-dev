//! An anonymous function that initializes a class field takes the field's name: a private
//! field's includes its `#`, and a computed field's comes from the key (ECMA-262 15.7.10).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn field_initializers_are_named() {
    evaluates_to(
        "class C { #f = () => 1; g() { return this.#f.name; } } new C().g()",
        "#f",
    );
    evaluates_to(
        "class C { static #field = () => 1; static n() { return C.#field.name; } } C.n()",
        "#field",
    );
    evaluates_to(
        "var k = 'kk'; class C { [k] = function () {}; } new C().kk.name",
        "kk",
    );
    evaluates_to(
        "var s = Symbol('d'); class C { static [s] = () => 0; } C[s].name",
        "[d]",
    );
}

#[test]
fn own_names_are_kept() {
    evaluates_to(
        "class C { y = function named() {}; } new C().y.name",
        "named",
    );
    evaluates_to(
        "class C { [1] = class { static name = 'q'; }; } new C()[1].name",
        "q",
    );
}
