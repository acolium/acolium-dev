//! Defaults of parameters and patterns apply to undefined alone. Null takes a way of its own.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn only_undefined_takes_the_default() {
    let source = "(() => {
        let made = 0;
        const d = () => { made++; return 'd'; };
        const values = [undefined, null, 0, '', false, NaN, 'v'];
        const seen = [];
        const log = (value) => seen.push(String(value));
        for (const v of values) {
            (function (a = d()) { log(a); })(v);
            ((a, b = d(), c = b) => log(b + '/' + c))(1, v);
            { const { x = d() } = { x: v }; log(x); }
            { const [x = d()] = [v]; log(x); }
            { const { x: { y } = { y: 'n' } } = { x: v === null ? undefined : { y: v } }; log(y); }
            { const o = {}; ({ x: o.p = d(), y: o['q'] = d() } = { x: v, y: v }); log(o.p + '/' + o.q); }
            { let t; [t = d()] = [v]; log(t); }
        }
        (function (a = d()) { log(a); })();
        const { f = () => {} } = {};
        (function (g = function () {}) { log(f.name + g.name); })();
        let threw = false;
        try { (({ x } = {}) => x)(null); } catch (e) { threw = e instanceof TypeError; }
        return seen.join() + ';' + made + ';' + threw;
    })()";
    let each = |v: &str| format!("{v},{v}/{v},{v},{v},{v},{v}/{v},{v}");
    let mut expected = vec![
        "d,d/d,d,d,undefined,d/d,d".to_owned(),
        "null,null/null,null,null,n,null/null,null".to_owned(),
    ];
    expected.extend(["0", "", "false", "NaN", "v"].map(each));
    expected.extend(["d".to_owned(), "fg".to_owned()]);
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime.eval(source);
    assert_eq!(
        result,
        Ok(Completion::String(expected.join(",") + ";8;true"))
    );
}
