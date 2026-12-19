//! `using` and `await using` declarations (ECMA-262 14.3.1, explicit resource management).

use acro_ecma::{EvalError, Limits, Runtime};

fn text(source: &str) -> String {
    let mut rt = Runtime::new(Limits::default()).expect("runtime starts");
    rt.eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

const PRELUDE: &str = "var log = [];\
    function r(n) { return { [Symbol.dispose]() { log.push('d' + n); } }; }";

#[test]
fn block_disposes_in_reverse_order() {
    let source = format!("{PRELUDE} {{ using a = r(1), b = r(2); log.push('body'); }} log.join()");
    assert_eq!(text(&source), "body,d2,d1");
}

#[test]
fn every_exit_disposes() {
    let source = format!(
        "{PRELUDE}\
         function f() {{ using d = r('ret'); return 'x'; }} f();\
         for (const z of [1]) {{ using q = r('cont'); continue; }}\
         L: for (const z of [1]) {{ using q = r('break'); break L; }}\
         try {{ using q = r('throw'); throw 0; }} catch {{}}\
         log.join()"
    );
    assert_eq!(text(&source), "dret,dcont,dbreak,dthrow");
}

#[test]
fn for_of_disposes_each_value() {
    let source = format!("{PRELUDE} for (using x of [r(1), r(2)]) log.push('it'); log.join()");
    assert_eq!(text(&source), "it,d1,it,d2");
}

#[test]
fn errors_chain_as_suppressed_errors() {
    let source = "try {\
          using c = { [Symbol.dispose]() { throw new Error('e2'); } };\
          throw new Error('e1');\
        } catch (e) { e.constructor.name + ':' + e.error.message + '/' + e.suppressed.message }";
    assert_eq!(text(source), "SuppressedError:e2/e1");
}

#[test]
fn null_and_undefined_are_skipped_but_other_primitives_throw() {
    assert_eq!(text("{ using a = null, b = undefined; } 'ok'"), "ok");
    let mut rt = Runtime::new(Limits::default()).expect("runtime starts");
    match rt.eval("{ using a = 1; }") {
        Err(EvalError::Thrown { name, .. }) => assert_eq!(name, "TypeError"),
        other => panic!("expected a TypeError, got {other:?}"),
    }
}

#[test]
fn await_using_awaits_disposal() {
    let source = "var log = [];\
        (async function () {\
          { await using a = { async [Symbol.asyncDispose]() { log.push('async'); } },\
                        b = { [Symbol.dispose]() { log.push('sync'); } };\
            log.push('body'); }\
          log.push('after');\
        })();\
        log.push('outside');";
    let mut rt = Runtime::new(Limits::default()).expect("runtime starts");
    rt.eval(source).expect("script runs");
    // Disposal runs in reverse order: `b`'s sync method runs at once and its completion is
    // awaited, so `a`'s async method runs in a job after the script ends.
    let log = rt.eval("log.join()").expect("log reads").to_js_string();
    assert_eq!(log, "body,sync,outside,async,after");
}

#[test]
fn using_is_rejected_where_not_allowed() {
    let mut rt = Runtime::new(Limits::default()).expect("runtime starts");
    for source in [
        "using x = null;",
        "if (true) using x = null;",
        "{ using { a } = null; }",
        "for (using x in {}) ;",
        "switch (0) { case 0: using x = null; }",
    ] {
        assert!(
            matches!(rt.eval(source), Err(EvalError::Source(_))),
            "{source} should be a SyntaxError"
        );
    }
}
