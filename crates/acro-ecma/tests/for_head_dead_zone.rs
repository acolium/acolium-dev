//! The head expression of a `for`-`in` or `for`-`of` loop with a lexical declaration is
//! evaluated with the declared names in their temporal dead zone (ECMA-262 14.7.5.6).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn head_reads_of_the_loop_names_throw() {
    evaluates_to(
        "let x = 1; try { for (let x of [x]) {} 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
    evaluates_to(
        "let x = 1; try { for (const [x] in { a: x }) {} 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
    evaluates_to(
        "let x = 'o'; var probe; for (let x in { i: probe = function () { typeof x; } }) ; \
         try { probe(); 'no' } catch (e) { e.name }",
        "ReferenceError",
    );
}

#[test]
fn other_names_and_bodies_are_unaffected() {
    evaluates_to("let y = [5]; var r; for (let [z] of [y]) r = z; r", "5");
    evaluates_to("let s = 0; for (const v of [1, 2, 3]) s += v; s", "6");
    evaluates_to("var x = [7]; var r; for (x of x) r = x; r", "7");
}
