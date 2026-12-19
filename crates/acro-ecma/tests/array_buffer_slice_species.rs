//! `ArrayBuffer.prototype.slice` creates its result with the species constructor and checks
//! it (ECMA-262 25.1.6.7), so a subclass's slices are subclass instances.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn slices_use_the_species_constructor() {
    evaluates_to(
        "class AB extends ArrayBuffer {} var s = new AB(4).slice(0, 1); \
         (s instanceof AB) + ' ' + s.byteLength",
        "true 1",
    );
    evaluates_to(
        "var a = new ArrayBuffer(4); new Uint8Array(a).set([1, 2, 3, 4]); \
         Array.from(new Uint8Array(a.slice(1, 3))).join()",
        "2,3",
    );
    evaluates_to(
        "var ab = new ArrayBuffer(4); ab.constructor = { [Symbol.species]: \
         function (n) { return new ArrayBuffer(n + 3); } }; ab.slice(0, 2).byteLength",
        "5",
    );
}

#[test]
fn bad_species_results_throw() {
    for species in [
        "function () { return ab; }",
        "function () { return new ArrayBuffer(1); }",
        "function () { return {}; }",
    ] {
        evaluates_to(
            &format!(
                "var ab = new ArrayBuffer(4); ab.constructor = {{ [Symbol.species]: {species} }}; \
                 try {{ ab.slice(0, 2); 'no' }} catch (e) {{ e.name }}"
            ),
            "TypeError",
        );
    }
}
