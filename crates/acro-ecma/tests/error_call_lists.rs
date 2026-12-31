//! What `error.stack` and the static properties of `Error` around it give.
use acro_ecma::{EvalError, Limits, Runtime, ThrownKind};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

fn text(source: &str) -> String {
    let result = runtime().eval(source);
    result
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

#[test]
fn an_error_lists_the_calls_that_made_it() {
    assert_eq!(
        text(
            "function f() {\n  return new Error('x').stack;\n}\n\
             const o = { m() { return f(); }, get g() { return f(); } };\n\
             class A { constructor() { this.s = f(); } }\n\
             [o.m(), o.g, new A().s, [1].map(() => f())[0]].join('|')"
        ),
        "    at f (eval_script:2:14)\n    at m (eval_script:4:26)\n    at <eval> (eval_script:6:4)\n|\
         \x20   at f (eval_script:2:14)\n    at get g (eval_script:4:51)\n    at <eval> (eval_script:6:9)\n|\
         \x20   at f (eval_script:2:14)\n    at A (eval_script:5:36)\n    at <eval> (eval_script:6:18)\n|\
         \x20   at f (eval_script:2:14)\n    at <anonymous> (eval_script:6:39)\n    at map (native)\n\
         \x20   at <eval> (eval_script:6:29)\n"
    );
}

#[test]
fn an_error_of_the_engine_tells_where_it_was_thrown() {
    for (source, expected) in [
        ("null.x", "    at <eval> (<input>:1:1)\n"),
        ("\n  missing", "    at <eval> (<input>:2:3)\n"),
        (
            "'x'.repeat(-1)",
            "    at repeat (native)\n    at <eval> (<input>:1:5)\n",
        ),
        (
            "new Array(-1)",
            "    at Array (native)\n    at <eval> (<input>:1:5)\n",
        ),
        (
            "(function f(o) {\n return o.a\n  .b.c })({})",
            "    at f (<input>:2:9)\n    at <eval> (<input>:1:1)\n",
        ),
        (
            "class B extends Object { constructor() {} } new B",
            "    at B (<input>:1:1)\n    at <eval> (<input>:1:49)\n",
        ),
    ] {
        let script =
            format!("let s; try {{ (0, eval)({source:?}) }} catch (e) {{ s = e.stack }} s");
        let tail = "    at eval (native)\n    at <eval> (eval_script:1:14)\n";
        assert_eq!(text(&script), format!("{expected}{tail}"), "{source}");
    }
}

#[test]
fn a_syntax_error_tells_its_place_first() {
    assert_eq!(
        text("let s; try { JSON.parse('{\\n x') } catch (e) { s = e.stack } s"),
        "    at <input>:2:2\n    at parse (native)\n    at <eval> (eval_script:1:19)\n"
    );
    assert_eq!(
        text("let s; try { eval('1;\\n (') } catch (e) { s = e.stack } s"),
        "    at <input>:2:3\n    at <eval> (eval_script:1:14)\n"
    );
}

#[test]
fn an_error_keeps_its_first_calls() {
    assert_eq!(
        text(
            "function make() { return new Error }\n\
             const e = make(), before = e.stack;\n\
             function rethrow() { try { throw e } catch (e) { return e.stack === before } }\n\
             [rethrow(), Object.getOwnPropertyNames(e).length].join()"
        ),
        "true,0"
    );
}

#[test]
fn a_list_survives_the_code_and_collections() {
    assert_eq!(
        text(
            "const kept = [];\n\
             for (let i = 0; i < 300; i++) {\n\
               kept.push(new Function('return new Error(' + i + ')')());\n\
               try { eval('\\n'.repeat(i) + 'null.x') } catch (e) { kept.push(e) }\n\
             }\n\
             let garbage; for (let i = 0; i < 200000; i++) garbage = { i };\n\
             kept.every((e, i) => e.stack.startsWith(i & 1\n\
               ? '    at <eval> (<input>:' + ((i >> 1) + 1) + ':1)\\n    at <eval> (eval_script:4:7)\\n'\n\
               : '    at anonymous (<input>:3:12)\\n    at <eval> (eval_script:3:'))"
        ),
        "true"
    );
}

#[test]
fn the_limit_applies_to_what_follows() {
    assert_eq!(
        text(
            "function deep(n) { return n ? deep(n - 1) : new Error().stack.split('\\n').length - 1 }\n\
             const all = [Error.stackTraceLimit, deep(20)];\n\
             for (const limit of [3, 0, -1, NaN, undefined, 1000]) {\n\
               Error.stackTraceLimit = limit; all.push(deep(100));\n\
             }\n\
             all.join()"
        ),
        "10,10,3,0,0,0,0,64"
    );
}

#[test]
fn capture_leaves_out_the_calls_down_to_a_function() {
    assert_eq!(
        text(
            "function inner(t, f) { Error.captureStackTrace(t, f); return t.stack }\n\
             function outer(f) { return inner({}, f) }\n\
             const d = {}; Error.captureStackTrace(d);\n\
             const { writable, enumerable, configurable } = Object.getOwnPropertyDescriptor(d, 'stack');\n\
             let threw = false; try { Error.captureStackTrace(1) } catch (e) { threw = e instanceof TypeError }\n\
             [outer(), outer(inner), outer(outer), outer(Math.max), writable, enumerable, configurable, threw].join('|')"
        ),
        "    at inner (eval_script:1:30)\n    at outer (eval_script:2:28)\n    at <eval> (eval_script:6:2)\n|\
         \x20   at outer (eval_script:2:28)\n    at <eval> (eval_script:6:11)\n|\
         \x20   at <eval> (eval_script:6:25)\n|\
         \x20   at inner (eval_script:1:30)\n    at outer (eval_script:2:28)\n    at <eval> (eval_script:6:39)\n|\
         true|false|true|true"
    );
}

#[test]
fn a_script_can_prepare_the_list() {
    assert_eq!(
        text(
            "let calls = 0;\n\
             Error.prepareStackTrace = (error, sites) => {\n\
               calls++; new Error('no recursion');\n\
               return sites.map(s => [s.getFunctionName(), s.getFileName(), s.getLineNumber(),\n\
                 s.getColumnNumber(), s.isNative(), s.isConstructor(), typeof s.getFunction()].join(' '));\n\
             };\n\
             function F() { this.e = new Error('m') }\n\
             const made = [1].map(() => new F)[0].e.stack;\n\
             let thrown; try { undefined.x } catch (e) { thrown = e.stack }\n\
             Error.prepareStackTrace = () => { throw 1 };\n\
             const failed = new Error().stack;\n\
             [...made, ...thrown, failed, calls].join('\\n')"
        ),
        "F eval_script 7 29 false true function\n\
         <anonymous> eval_script 8 32 false false function\n\
         map    true false function\n\
         <eval> eval_script 8 18 false false undefined\n\
         <eval> eval_script 9 19 false false undefined\n\
         \n2"
    );
}

#[test]
fn preparing_during_a_throw_keeps_the_thrown_value_over_collections() {
    assert_eq!(
        text(
            "Error.prepareStackTrace = (error, sites) => {\n\
               let garbage; for (let i = 0; i < 50000; i++) garbage = { i };\n\
               return sites.length;\n\
             };\n\
             const all = [];\n\
             for (let i = 0; i < 5; i++) try { undefined['p' + i] } catch (e) { all.push(e.message.includes('p' + i) || e.message, e.stack) }\n\
             all.filter(x => x === 1).length + ' ' + all.length"
        ),
        "5 10"
    );
}

#[test]
fn call_site_methods_refuse_other_objects() {
    assert_eq!(
        text(
            "let site; Error.prepareStackTrace = (e, sites) => { site = sites[0] }; new Error;\n\
             const { getLineNumber } = site; const refused = [];\n\
             for (const other of [{}, null, new Proxy(site, {}), Object.create(site)])\n\
               try { getLineNumber.call(other); refused.push(false) } catch (e) { refused.push(e instanceof TypeError) }\n\
             [Object.prototype.toString.call(site), Reflect.ownKeys(site).length, ...refused].join()"
        ),
        "[object CallSite],0,true,true,true,true"
    );
}

#[test]
fn the_host_receives_the_list() {
    let mut runtime = runtime();
    let error = runtime
        .eval("function f() { throw new TypeError('t') }\nf()")
        .expect_err("throws");
    let EvalError::Thrown { .. } = &error else {
        panic!("{error}");
    };
    let details = runtime.thrown().expect("details").clone();
    assert_eq!(details.kind, ThrownKind::Error);
    assert_eq!(
        details.stack.expect("a stack").text,
        "    at f (eval_script:1:26)\n    at <eval> (eval_script:2:1)\n"
    );
}
