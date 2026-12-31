//! Proper tail calls in strict code (ECMA-262 15.10 Tail Position Calls).
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(source).expect("evaluates")
}

#[test]
fn tail_positions_reuse_the_frame() {
    // Each form recurses far deeper than the frame limit allows without tail calls.
    for body in [
        "return n === 0 ? 'done' : f(n - 1);",
        "if (n === 0) return 'done'; return f(n - 1);",
        "return n === 0 ? 'done' : (0, f(n - 1));",
        "return n === 0 ? 'done' : true && f(n - 1);",
        "return n === 0 ? 'done' : false || f(n - 1);",
        "return n === 0 ? 'done' : null ?? f(n - 1);",
        "{ return n === 0 ? 'done' : o.f(n - 1); }",
        "switch (n) { case 0: return 'done'; default: return f(n - 1); }",
        "while (true) { return n === 0 ? 'done' : f(n - 1); }",
        "return n === 0 ? 'done' : t`${n - 1}`;",
    ] {
        let source = format!(
            "'use strict'; var o = {{ f: f }};
             function t(strings, n) {{ return f(n); }}
             function f(n) {{ n = +n; {body} }}
             f(100000)"
        );
        assert_eq!(eval(&source), Completion::String("done".into()), "{body}");
    }
}

#[test]
fn calls_with_pending_work_keep_their_frames() {
    for body in [
        "try { return f(n - 1); } catch (e) { return 'caught'; }",
        "try { return f(n - 1); } finally { }",
        "for (const x of [0]) return f(n - 1);",
    ] {
        let source = format!(
            "'use strict';
             function f(n) {{ if (n === 0) throw 1; {body} }}
             f(3)"
        );
        let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
        let result = runtime.eval(&source);
        if body.contains("catch") {
            assert_eq!(result.expect("caught"), Completion::String("caught".into()));
        } else {
            assert!(result.is_err(), "{body}");
        }
    }
}

#[test]
fn constructs_native_entries_and_bound_callees_still_return_their_values() {
    assert_eq!(
        eval(
            "function g() { return 2; }
             function C() { 'use strict'; this.a = 1; return g(); }
             var c = new C(); c.a + [1].map(function (x) { 'use strict'; return g(); })[0]"
        ),
        Completion::Number(3.0)
    );
    assert_eq!(
        eval(
            "'use strict'; function g(n) { return n === 0 ? 'e' : h(n - 1); }
             var h = g.bind(null); g(10)"
        ),
        Completion::String("e".into())
    );
}
