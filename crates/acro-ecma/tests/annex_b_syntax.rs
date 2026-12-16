//! Annex B syntax of scripts: block-level functions that are also `var`s (B.3.2) and
//! HTML-like comments (B.1.1).

use acro_ecma::{EvalError, Limits, Runtime};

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

#[test]
fn html_like_comments_are_comments_in_scripts_only() {
    assert_eq!(text("var x = 1; <!-- x = 2;\nx"), "1");
    assert_eq!(text("var x = 1;\n--> x = 2;\nx"), "1");
    assert_eq!(text("--> first line\n3"), "3");
    assert_eq!(text("var x = 1; /*\n*/ --> x = 2;\nx"), "1");
    // Not at the start of a line, `-->` is a decrement and a comparison.
    assert_eq!(text("var x = 3; x --> 0"), "true");
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let error = runtime.eval_module("<!-- not a comment\n", "main");
    assert!(
        matches!(error, Err(EvalError::Source(_))),
        "a module has no HTML-like comments: {error:?}"
    );
}

#[test]
fn a_sloppy_for_in_var_initializer_runs_once_before_the_object() {
    assert_eq!(
        text(
            "var effects = 0, stored, keys = [];
             for (var a = (++effects, -1) in stored = a, {x: 0, y: 1}) keys.push(a);
             for (var f = function () {} in {});
             [effects, stored, keys, a, f.name].join('|')"
        ),
        "1|-1|x,y|y|f"
    );
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    for source in [
        "'use strict'; for (var a = 0 in {});",
        "for (let a = 0 in {});",
        "for (var [a] = 0 in {});",
        "for (var a = 0 of []);",
    ] {
        assert!(
            matches!(runtime.eval(source), Err(acro_ecma::EvalError::Source(_))),
            "{source}"
        );
    }
}
