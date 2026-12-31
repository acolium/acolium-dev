//! An array that cannot grow still asks its prototypes first (ECMA-262 10.1.9.2
//! OrdinarySetWithOwnDescriptor): an inherited setter, proxy or typed array takes the assignment.

use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    match runtime.eval(source) {
        Ok(Completion::String(text)) => text,
        other => format!("{other:?}"),
    }
}

const SETUP: &str = r#"
    const fixed = {
        freeze: Object.freeze,
        seal: Object.seal,
        prevent: Object.preventExtensions,
        length: a => Object.defineProperty(a, "length", { writable: false }),
    };
    const run = (proto, act) => Object.keys(fixed).map(name => {
        const log = [];
        const a = fixed[name](Object.setPrototypeOf([1, 2], proto(log)));
        let end;
        try { end = act(a); } catch (error) { end = error.name; }
        return `${name} ${end} ${log} ${a.length}`;
    }).join("; ");
"#;

#[test]
fn an_inherited_setter_or_proxy_takes_the_assignment() {
    for (proto, store, expected) in [
        (
            "log => Object.create(Array.prototype, { 5: { set(v) { log.push(v); } } })",
            "a => { 'use strict'; a[5] = 7; return 'ok'; }",
            "ok 7 2",
        ),
        (
            "log => Object.create(Array.prototype, { 5: { set(v) { log.push(v); } } })",
            "a => { 'use strict'; a[5] += 1; return 'ok'; }",
            "ok NaN 2",
        ),
        (
            "log => new Proxy([], { set(t, k, v, r) { log.push(k + v); return true; } })",
            "a => { 'use strict'; a[5] = 7; return 'ok'; }",
            "ok 57 2",
        ),
        (
            "log => new Proxy([], { set(t, k, v, r) { log.push(k + v); return false; } })",
            "a => { 'use strict'; a[5] = 7; return 'ok'; }",
            "TypeError 57 2",
        ),
        // A typed array has no such index: it ignores the value and reports success.
        (
            "log => new Uint8Array(2)",
            "a => { 'use strict'; a[5] = 7; return 'ok'; }",
            "ok  2",
        ),
        (
            "log => new Uint8Array(2)",
            "a => Reflect.set(a, 5, 7)",
            "true  2",
        ),
        // Without any of them the array refuses.
        (
            "log => Array.prototype",
            "a => { 'use strict'; a[5] = 7; return 'ok'; }",
            "TypeError  2",
        ),
        (
            "log => Array.prototype",
            "a => { a[5] = 7; return 'ok'; }",
            "ok  2",
        ),
        ("log => null", "a => Reflect.set(a, 5, 7)", "false  2"),
        (
            "log => Array.prototype",
            "a => Reflect.set({}, 5, 7, a)",
            "false  2",
        ),
        (
            "log => Object.create(Array.prototype, { 5: { value: 1 } })",
            "a => { 'use strict'; a[5] = 7; return 'ok'; }",
            "TypeError  2",
        ),
    ] {
        let all: Vec<_> = ["freeze", "seal", "prevent", "length"]
            .map(|name| format!("{name} {expected}"))
            .into();
        let source = format!("(() => {{ {SETUP} return run({proto}, {store}); }})()");
        assert_eq!(eval(&source), all.join("; "), "{proto} {store}");
    }
}

#[test]
fn array_methods_on_a_frozen_array_call_the_setter_before_they_fail() {
    for (method, expected) in [
        ("push(7)", "7 TypeError"),
        ("splice(1, 0, 7)", "7 TypeError"),
        ("unshift(7)", "1 TypeError"),
    ] {
        let source = format!(
            "(() => {{ const log = []; const a = Object.freeze(Object.setPrototypeOf([1], \
             Object.create(Array.prototype, {{ 1: {{ set(v) {{ log.push(v); }} }} }}))); \
             try {{ a.{method}; }} catch (error) {{ log.push(error.name); }} return log.join(' '); }})()"
        );
        assert_eq!(eval(&source), expected, "{method}");
    }
}
