//! ShadowRealm: evaluation in a separate realm, the boundary that only primitives and wrapped
//! callables cross, TypeErrors of the receiving realm in place of foreign exceptions, and
//! importValue with a module instance of the evaluation realm.
use std::collections::HashMap;

use acro_ecma::{Completion, Limits, ModuleSource, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

#[test]
fn evaluate_runs_in_a_separate_realm_with_eval_declarations() {
    let source = r#"var r = new ShadowRealm();
        var out = [r.evaluate('globalThis.x = 1; typeof Array'), typeof x,
          r.evaluate('[] instanceof Array'), r.evaluate('Object.getPrototypeOf([]) === Array.prototype'),
          r.evaluate('const c = 1; c'), r.evaluate('const c = 2; c'),
          r.evaluate('var v = 3; Object.getOwnPropertyDescriptor(globalThis, "v").configurable'),
          r.evaluate('x'), r.evaluate('typeof ShadowRealm'), r.evaluate('1n + 1n') === 2n,
          typeof r.evaluate('Symbol()')];
        out.join()"#;
    assert_eq!(
        eval(source),
        "function,undefined,true,true,1,2,true,1,function,true,symbol"
    );
}

#[test]
fn the_boundary_refuses_objects_and_replaces_exceptions() {
    let source = r#"var r = new ShadowRealm();
        function name(f) { try { f(); return 'none'; } catch (e) { return (e.constructor === TypeError ? 'TypeError' : e.name); } }
        [name(() => r.evaluate('({})')), name(() => r.evaluate('throw new RangeError("x")')),
         name(() => r.evaluate('let ok = ')), name(() => r.evaluate(1)),
         name(() => ShadowRealm()), name(() => ShadowRealm.prototype.evaluate.call({}, '1')),
         name(() => r.evaluate('(function () { throw 1; })')()),
         name(() => r.evaluate('(x) => x')({})),
         name(() => r.evaluate('() => ({})')())].join()"#;
    assert_eq!(
        eval(source),
        "TypeError,TypeError,SyntaxError,TypeError,TypeError,TypeError,TypeError,TypeError,TypeError"
    );
}

#[test]
fn wrapped_functions_copy_name_and_length_and_cross_both_ways() {
    let source = r#"var r = new ShadowRealm();
        var f = r.evaluate('function add(a, b, c) { return a + b + (typeof c); } add');
        var proto = Object.getPrototypeOf(f) === Function.prototype;
        var calls = r.evaluate('(cb) => cb(20, 22)')((a, b) => a + b);
        var echo = r.evaluate('(fn) => fn');
        var rewrapped = echo(f) !== f && typeof echo(f) === 'function';
        var notNew; try { new f(); notNew = 'none'; } catch (e) { notNew = e.constructor === TypeError; }
        // A sloppy target boxes the primitive `this` it receives.
        var thisSeen = r.evaluate('(function () { return typeof this; })').call(5);
        [f.name, f.length, f(1, 2, () => 0), proto, calls, rewrapped, notNew, thisSeen,
         Object.getOwnPropertyNames(f).join('|'), 'prototype' in f].join()"#;
    assert_eq!(
        eval(source),
        "add,3,3function,true,42,true,true,object,length|name,false"
    );
}

#[test]
fn import_value_loads_a_module_instance_of_the_evaluation_realm() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let files: HashMap<&str, &str> = HashMap::from([
        (
            "counter",
            "globalThis.loads = (globalThis.loads || 0) + 1; export const loads = globalThis.loads; \
             export function double(x) { return x * 2; } export const obj = {};",
        ),
        ("broken", "throw new Error('boom');"),
    ]);
    runtime.set_module_loader(Box::new(move |specifier, _referrer| {
        files
            .get(specifier)
            .map(|source| ModuleSource {
                key: specifier.to_owned(),
                source: source.as_bytes().to_vec(),
            })
            .ok_or_else(|| format!("cannot find module '{specifier}'"))
    }));
    runtime
        .eval(
            r#"var out = [];
        var r = new ShadowRealm();
        import('counter').then((ns) => out.push('main:' + ns.loads));
        r.importValue('counter', 'loads').then((v) => out.push('shadow:' + v));
        r.importValue('counter', 'double').then((f) => out.push('double:' + f(21)));
        r.importValue('counter', 'obj').catch((e) => out.push('obj:' + (e.constructor === TypeError)));
        r.importValue('counter', 'missing').catch((e) => out.push('missing:' + (e.constructor === TypeError)));
        r.importValue('broken', 'x').catch((e) => out.push('broken:' + (e.constructor === TypeError)));"#,
        )
        .expect("evaluates");
    // The module ran once in each realm, against that realm's own global object.
    let result = runtime
        .eval("out.sort().join() + ';' + globalThis.loads + ',' + r.evaluate('globalThis.loads')")
        .expect("evaluates");
    assert_eq!(
        result,
        Completion::String(
            "broken:true,double:42,main:1,missing:true,obj:true,shadow:1;1,1".into()
        )
    );
}

#[test]
fn jobs_of_every_realm_share_one_queue_across_checkpoints() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.set_module_loader(Box::new(|specifier, _referrer| {
        Ok(ModuleSource {
            key: specifier.to_owned(),
            source: b"export const answer = 42;".to_vec(),
        })
    }));
    let steps = [
        "var r = new ShadowRealm(); var out = [];
         r.evaluate('globalThis.n = 0; Promise.resolve().then(() => n++); 0')",
        "out.push(r.evaluate('n')); r.evaluate('Promise.resolve().then(() => n++); 0')",
        "out.push(r.evaluate('n')); Promise.resolve().then(() => out.push('main'))",
        "r.evaluate('Promise.resolve().then(() => Promise.resolve().then(() => n++)); 0')",
        "out.push(r.evaluate('n')); Promise.resolve().then(() => 0)",
        "r.importValue('m', 'answer').then((v) => out.push(v))",
    ];
    for step in steps {
        runtime.eval(step).expect("evaluates");
    }
    assert_eq!(
        runtime.eval("out.join()").expect("evaluates"),
        Completion::String("1,2,main,3,42".into())
    );
}
