//! The `message` of an error is not enumerable, whoever makes the error.

use acro_ecma::{Limits, Runtime};

#[test]
fn an_error_the_engine_throws_hides_its_message() {
    let throwers = [
        "null.x",
        "undefined.x = 1",
        "missing",
        "(() => { early; let early = 1; })()",
        "(void 0)()",
        "new (() => 1)()",
        "Symbol() + ''",
        "1n + 1",
        "new Array(-1)",
        "'a'.repeat(-1)",
        "(1).toFixed(101)",
        "decodeURIComponent('%')",
        "JSON.parse('{')",
        "eval('(')",
        "new Function('(')",
        "new RegExp('(')",
        "Object.defineProperty(Object.freeze({}), 'a', { value: 1 })",
        "(() => { 'use strict'; Object.freeze([1])[0] = 2; })()",
        "class A { #p; static read(o) { return o.#p; } } A.read({})",
        "(function f() { return f() + 1; })()",
        "structuredCloneMissing()",
        "[...1]",
        "new Uint8Array(-1)",
        "Reflect.construct(1)",
    ];
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    for thrower in throwers {
        let source = format!(
            "(() => {{ try {{ {thrower}; }} catch (e) {{
                let listed = []; for (let key in e) listed.push(key);
                const d = Object.getOwnPropertyDescriptor(e, 'message');
                return [Object.keys(e).length, listed.length, JSON.stringify(e),
                    typeof d.value, d.writable, d.enumerable, d.configurable].join();
            }} return 'no error'; }})()"
        );
        let result = runtime.eval(&source).expect("caught").to_js_string();
        assert_eq!(result, "0,0,{},string,true,false,true", "{thrower}");
    }
}
