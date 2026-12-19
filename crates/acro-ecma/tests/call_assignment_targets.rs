//! Annex B: in sloppy code a call expression is accepted as a simple assignment target and
//! throws a ReferenceError when the assignment runs, after the call and before the right side.
//! Strict code, logical assignment, destructuring and ImportCall keep the early SyntaxError.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn sloppy_call_targets_throw_at_runtime() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r#"var log = [];
         function f() { log.push('f'); return {}; }
         function g() { log.push('g'); return 1; }
         function t(src) { try { (0, eval)(src); return 'none'; } catch (e) { return e.name; } }
         var r = [t('f() = g()'), t('f() += g()'), t('f()++'), t('--f()'),
           t('for (f() in {a: 1}) ;'), t('for (f() of [1]) ;'), t('for (f() in {}) ;'),
           t('"use strict"; f() = 1'), t('f() &&= 1'), t('[f()] = [1]'), t("import('m')++")];
         r.join() + ' | ' + log.join('')"#;
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String(
            "ReferenceError,ReferenceError,ReferenceError,ReferenceError,ReferenceError,\
             ReferenceError,none,SyntaxError,SyntaxError,SyntaxError,SyntaxError | ffffff"
                .into()
        )
    );
}
