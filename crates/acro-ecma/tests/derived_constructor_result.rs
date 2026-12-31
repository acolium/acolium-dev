//! [[Construct]] checks a derived constructor's result after the body completes, so a
//! `try` in the constructor cannot catch the TypeError or ReferenceError (ECMA-262 10.2.2).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

fn construct(body: &str) -> String {
    format!(
        "class A {{ constructor() {{ this.a = 2; }} }} \
         class B extends A {{ constructor() {{ {body} }} }} \
         try {{ var b = new B(); 'ok ' + b.a + ' ' + b.b }} catch (e) {{ e.name }}"
    )
}

#[test]
fn result_errors_escape_the_constructor_body() {
    evaluates_to(
        &construct("super(); try { return 0; } catch (e) { return; }"),
        "TypeError",
    );
    evaluates_to(
        &construct("try { return; } catch (e) { super(); }"),
        "ReferenceError",
    );
    evaluates_to(
        &construct("super(); try { return 1; } finally { this.b = 3; }"),
        "TypeError",
    );
}

#[test]
fn ordinary_derived_returns_still_work() {
    evaluates_to(
        &construct("super(); try { return; } finally { this.b = 3; }"),
        "ok 2 3",
    );
    evaluates_to(
        &construct("super(); { let x = 4; (() => x)(); this.b = x; }"),
        "ok 2 4",
    );
    evaluates_to(&construct("super(); return { a: 5, b: 6 };"), "ok 5 6");
}
