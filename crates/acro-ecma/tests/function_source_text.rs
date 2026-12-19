//! `Function.prototype.toString` returns the source text of functions compiled from source:
//! declarations, expressions, arrows, methods and accessors from their first token, and a class
//! constructor shows its whole class. Dynamic functions show the synthesized `anonymous` source,
//! which does not bind that name, and other functions keep the native form.
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(source).expect("evaluates")
}

#[test]
fn script_functions_show_their_source_text() {
    let source = "async function f(a, /* b */ c) { await a; }
         var arrow = async x => /}/.test(x), tpl = () => `${1}}`;
         var o = { get p() { return 1; }, *[ 'g' ] () {} };
         class C extends Object { static async m() {} }
         [f, arrow, tpl, Object.getOwnPropertyDescriptor(o, 'p').get, o.g, C, C.m].map(String).join('|')";
    assert_eq!(
        eval(source),
        Completion::String(
            "async function f(a, /* b */ c) { await a; }|async x => /}/.test(x)|() => `${1}}`|\
             get p() { return 1; }|*[ 'g' ] () {}|class C extends Object { static async m() {} }|\
             async m() {}"
                .into()
        )
    );
}

#[test]
fn dynamic_and_native_functions() {
    let source = "var F = Function('a', 'return typeof anonymous');
         [String(F), F(), String(Math.max), String(F.bind(null))].join('|')";
    assert_eq!(
        eval(source),
        Completion::String(
            "function anonymous(a\n) {\nreturn typeof anonymous\n}|undefined|\
             function max() { [native code] }|function () { [native code] }"
                .into()
        )
    );
}

#[test]
fn eval_code_functions_keep_their_source() {
    let source = "var g = eval('(function (x) { return 1 + \"\" + (x + 1); })');
         var h = (0, eval)('(' + g + ')');
         [String(h), h(1)].join('|')";
    assert_eq!(
        eval(source),
        Completion::String("function (x) { return 1 + \"\" + (x + 1); }|12".into())
    );
}
