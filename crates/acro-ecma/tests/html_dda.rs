//! An object with an [[IsHTMLDDA]] slot (Annex B), which the host defines: it converts to
//! false, its typeof is "undefined" and it loosely equals null and undefined, but it is still
//! an object for strict equality, `??`, `?.` and destructuring defaults, and a call returns null.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn html_dda_object_is_undetectable() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_html_dda("dda").expect("defines IsHTMLDDA");
    let source = r#"var r = [typeof dda, !dda, dda ? 'truthy' : 'falsy', dda == null, dda == undefined,
           null != dda, dda === undefined, dda === null, dda == 0, dda == dda, (dda ?? 1) === dda,
           dda?.x, dda(), dda(''), typeof Object(dda), Boolean(dda),
           (function ([x = 1]) { return x === dda; })([dda])];
         r.join()"#;
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String(
            "undefined,true,falsy,true,true,false,false,false,false,true,true,,,,undefined,\
             false,true"
                .into()
        )
    );
}
