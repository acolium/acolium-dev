//! `Symbol` has a [[Construct]] slot, so it is a valid class heritage and a valid
//! `newTarget`, but constructing it throws (ECMA-262 20.4.1.1 step 1).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn symbol_may_be_extended_but_not_constructed() {
    evaluates_to("class S extends Symbol {} typeof S", "function");
    evaluates_to(
        "class S extends Symbol {} try { new S(); 'no' } catch (e) { e.name }",
        "TypeError",
    );
    evaluates_to(
        "try { new Symbol(); 'no' } catch (e) { e.name }",
        "TypeError",
    );
    evaluates_to(
        "Reflect.construct(function () {}, [], Symbol) instanceof Object",
        "true",
    );
    evaluates_to("typeof Symbol('x')", "symbol");
}
