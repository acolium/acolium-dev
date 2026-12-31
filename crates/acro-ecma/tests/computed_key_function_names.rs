//! SetFunctionName for property definitions (ECMA-262 10.2.9, 13.2.5.5, 15.4.4): functions under
//! computed keys take the key's name, symbols as `[description]`, and accessors are prefixed.
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn computed_keys_name_anonymous_functions() {
    let cases = [
        (
            "var s = Symbol('t'); ({[s]: function () {}})[s].name",
            "[t]",
        ),
        (
            "var s = Symbol(); JSON.stringify(({[s]: () => 1})[s].name)",
            "\"\"",
        ),
        ("({[1 + 1]: () => 1})[2].name", "2"),
        ("var s = Symbol('t'); ({[s]() {}})[s].name", "[t]"),
        ("({['n']: class {}}).n.name", "n"),
        (
            "({['n']: class { static name() { return 5; } }}).n.name()",
            "5",
        ),
        ("({['x']: function f() {}}).x.name", "f"),
        (
            "var s = Symbol('m'); class C { [s]() {} } C.prototype[s].name",
            "[m]",
        ),
    ];
    for (script, expected) in cases {
        evaluates_to(script, expected);
    }
}

#[test]
fn accessors_are_prefixed() {
    let cases = [
        (
            "Object.getOwnPropertyDescriptor({get x() {}}, 'x').get.name",
            "get x",
        ),
        (
            "Object.getOwnPropertyDescriptor({set x(v) {}}, 'x').set.name",
            "set x",
        ),
        (
            "var s = Symbol('t'); class C { static get [s]() {} } \
             Object.getOwnPropertyDescriptor(C, s).get.name",
            "get [t]",
        ),
        (
            "class C { set [1](v) {} } Object.getOwnPropertyDescriptor(C.prototype, 1).set.name",
            "set 1",
        ),
    ];
    for (script, expected) in cases {
        evaluates_to(script, expected);
    }
}

#[test]
fn computed_keys_convert_before_the_value_is_evaluated() {
    evaluates_to(
        "var log = []; \
         ({[{toString() { log.push('k'); return 'a'; }}]: (log.push('v'), 1)}); log.join()",
        "k,v",
    );
}
