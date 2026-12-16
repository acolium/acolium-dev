//! Annex B syntax of scripts: block-level functions that are also `var`s (B.3.2).

use acro_ecma::{Limits, Runtime};

fn text(source: &str) -> String {
    Runtime::new(Limits::default())
        .expect("runtime starts")
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

#[test]
fn a_sloppy_block_function_is_also_a_var_of_the_enclosing_body() {
    assert_eq!(
        text(
            "var out = [typeof f];
             { function f() { return 1; } }
             out.push(typeof f);
             (function () { out.push(typeof g); { function g() {} } out.push(typeof g); })();
             eval('out.push(typeof h); { function h() {} } out.push(typeof h);');
             out.push(typeof h);
             switch (1) { case 1: function s() {} }
             out.push(typeof s);
             out.join()"
        ),
        "undefined,function,undefined,function,undefined,function,function,function"
    );
    // Evaluating the declaration copies the block binding's current value to the `var`.
    assert_eq!(
        text("var before = typeof f; { f = 1; function f() {} } before + ',' + typeof f"),
        "undefined,number"
    );
}

#[test]
fn a_block_function_is_not_a_var_where_one_would_be_an_error() {
    // An enclosing lexical binding, a parameter, strict code and generators all keep the
    // function in its block.
    assert_eq!(
        text("let r = []; { let f = 1; { function f() {} } r.push(f); } r.join()"),
        "1"
    );
    assert_eq!(
        text("(function (f) { { function f() {} } return f; })(2)"),
        "2"
    );
    assert_eq!(
        text("(function () { 'use strict'; { function f() {} } return typeof f; })()"),
        "undefined"
    );
    assert_eq!(text("{ function* g() {} } typeof g"), "undefined");
}
