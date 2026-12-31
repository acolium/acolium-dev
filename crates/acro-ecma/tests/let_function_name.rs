//! `let` is a BindingIdentifier in sloppy code, so it can name a function there; strict code,
//! including a body that makes the function strict, rejects it.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn let_names_sloppy_functions_only() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r#"var results = [eval('function let() { return 1; } let()'),
           eval('(function let() { return 2; })()')];
         ['"use strict"; function let() {}', 'function let() { "use strict"; }'].forEach(function (c) {
           try { eval(c); results.push('parsed'); } catch (e) { results.push(e.name); }
         });
         results.join()"#;
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("1,2,SyntaxError,SyntaxError".into())
    );
}
