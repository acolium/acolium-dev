//! A realm is freed once nothing alive belongs to it, and only then.

use acro_ecma::{Limits, ModuleSource, Runtime};

fn runtime() -> Runtime {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_realm_creator("createRealm", "globalThis")
        .expect("realm creator");
    runtime
}

fn text(runtime: &mut Runtime, source: &str) -> String {
    runtime.eval(source).expect("no exception").to_js_string()
}

fn used(runtime: &mut Runtime) -> (usize, usize) {
    // The second collection frees the strings that code freed by the first one named.
    runtime.collect_garbage();
    runtime.collect_garbage();
    let stats = runtime.heap_stats();
    (stats.used_bytes, stats.objects)
}

#[test]
fn discarded_realms_take_no_memory() {
    for create in [
        "new ShadowRealm(); 0",
        "createRealm(); 0",
        "new ShadowRealm().evaluate('globalThis.f = () => f; 1')",
        "var { evaluate } = ShadowRealm.prototype; evaluate.call(new ShadowRealm(), '() => 1')(); 0",
        // A cycle between two realms.
        "{ let a = createRealm(), b = createRealm(); a.b = b; b.a = a; } 0",
    ] {
        let mut runtime = runtime();
        for _ in 0..3 {
            runtime.eval(create).expect("creates");
        }
        let (bytes, objects) = used(&mut runtime);
        for _ in 0..30 {
            runtime.eval(create).expect("creates");
        }
        let (after, objects_after) = used(&mut runtime);
        assert_eq!(objects_after, objects, "{create}");
        // Each realm took 78 KB. The arenas may keep some room for the next cycle.
        assert!(
            after < bytes + bytes / 2,
            "{create}: {bytes} to {after} bytes"
        );
    }
}

#[test]
fn thousands_of_realms_can_come_and_go() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 8 << 20,
        ..Limits::default()
    })
    .expect("runtime starts");
    let source = "let sum = 0;
        for (let i = 0; i < 700; i++) sum += new ShadowRealm().evaluate(`${i}`);
        sum";
    assert_eq!(text(&mut runtime, source), "244650");
}

/// One function, object or class of a realm keeps all of it, amid siblings that are freed and
/// whose places new realms take.
#[test]
fn whatever_belongs_to_a_realm_keeps_it() {
    let mut runtime = runtime();
    runtime
        .eval(
            "var kept = {};
            var churn = () => { for (let i = 0; i < 5; i++) { new ShadowRealm(); createRealm(); } };
            churn();
            kept.wrapper = new ShadowRealm().evaluate(
                '() => Object.getOwnPropertyNames(globalThis).length > 50 && [1].map((x) => x + 1).join()');
            churn();
            kept.shadow = new ShadowRealm(); kept.shadow.evaluate('var n = 1');
            churn();
            kept.global = createRealm();
            kept.native = createRealm().Array;
            churn();
            kept.closure = createRealm().eval('(function () { return globalThis.Math.max(1, 2) })');
            kept.regexp = createRealm().eval('/a(b)/');
            kept.instance = createRealm().eval('new (class A { m() { return typeof globalThis } })');
            kept.bound = createRealm().Array.prototype.slice.bind([1, 2, 3], 1);
            kept.proxy = new Proxy(createRealm().eval('(() => new Map([[1, 2]]).get(1))'), {});
            kept.generator = createRealm().eval('(function* () { yield 1; yield new Date(0).getTime() })()');
            kept.generator.next();
            // A realm that only another realm's function refers to.
            var outer = createRealm();
            outer.inner = createRealm().eval('() => String(new Set([4]).size)');
            kept.chain = outer.eval('() => inner()');
            outer = null;
            churn(); 0",
        )
        .expect("setup");
    let check = "churn();
        [(0, kept.wrapper)(), kept.shadow.evaluate('n++'), typeof kept.global.JSON.parse,
         new kept.native(3).length, new kept.native() instanceof Array, kept.closure(),
         kept.regexp.exec('ab')[1], kept.instance.m(), kept.bound().join(), kept.proxy(),
         kept.chain()].join(' ')";
    for round in 1..12 {
        let expected = format!("2 {round} function 3 false 2 b object 2,3 2 1");
        assert_eq!(text(&mut runtime, check), expected);
        runtime.collect_garbage();
    }
    assert_eq!(text(&mut runtime, "kept.generator.next().value"), "0");

    // Once they are dropped, so are their realms.
    runtime.eval("kept = null; 0").expect("drops");
    let (_, objects) = used(&mut runtime);
    runtime.eval("churn(); 0").expect("churns");
    assert_eq!(used(&mut runtime).1, objects);
}

/// A realm that waits for a call into another one is not freed, whatever became of the way to it.
#[test]
fn a_waiting_caller_keeps_its_realm() {
    let mut runtime = runtime();
    let source = "var log = [];
        var a = createRealm(), b = createRealm();
        a.b = b; b.log = log; b.main = globalThis;
        // The caller drops every reference to its own realm, then lets the callee make garbage.
        a.eval(`(function () {
            const work = b.eval('(function (count) { const kept = [];'
                + 'for (let i = 0; i < count; i++) kept[i % 10] = { i, a: [i] };'
                + 'log.push(kept.length); })');
            main = b.main;
            main.a = main.b = null;
            work(60000);
            [3, 1, 2].sort(() => { work(5000); return 0; });
            return [typeof Array, [1].concat(2) instanceof Array].join();
        })`)() + ',' + log.length";
    assert_eq!(
        text(&mut runtime, source)
            .split(',')
            .take(2)
            .collect::<Vec<_>>(),
        ["function", "true"]
    );
    assert!(runtime.heap_stats().collections > 0);
}

#[test]
fn a_module_keeps_its_realm() {
    let mut runtime = runtime();
    runtime.set_module_loader(Box::new(|specifier, _| {
        Ok(ModuleSource {
            key: specifier.to_owned(),
            source: b"let n = 0; export const next = () => [++n].concat([Math.abs(-1)]).join('')"
                .to_vec(),
        })
    }));
    runtime
        .eval("var next; new ShadowRealm().importValue('m', 'next').then((f) => { next = f; }); 0")
        .expect("imports");
    for round in 1..4 {
        runtime.collect_garbage();
        runtime.eval("new ShadowRealm(); 0").expect("creates");
        assert_eq!(text(&mut runtime, "next()"), format!("{round}1"));
    }
}

/// Modules of a realm go with it, also when they form a cycle, have failed or still wait.
#[test]
fn modules_are_freed_with_their_realm() {
    let mut runtime = runtime();
    runtime.set_module_loader(Box::new(|specifier, _| {
        let source = match specifier {
            "plain" => "export const x = 1, f = () => x;",
            "cycle" => "import { b } from 'other'; export let a = 1; export const f = () => a + b;",
            "other" => "import { a } from 'cycle'; export let b = 2; export const g = () => a;",
            "waits" => "export let x = 1; await new Promise(() => {}); x = 2;",
            "defers" => "import defer * as ns from 'plain'; export const f = () => ns.x;",
            "throws" => "export let x; throw new Error('failed');",
            "data" => "[1, 2]",
            _ => "import * as ns from 'cycle'; export const f = () => Object.keys(ns).join();",
        };
        Ok(ModuleSource {
            key: specifier.to_owned(),
            source: source.as_bytes().to_vec(),
        })
    }));
    for (specifier, name) in [
        ("plain", "f"),
        ("cycle", "f"),
        ("waits", "x"),
        ("defers", "f"),
        ("throws", "x"),
        ("namespace", "f"),
        ("missing name", "nope"),
    ] {
        let import = format!(
            "new ShadowRealm().importValue('{specifier}', '{name}').then(() => {{}}, () => {{}}); 0"
        );
        for _ in 0..3 {
            runtime.eval(&import).expect("imports");
        }
        let (bytes, objects) = used(&mut runtime);
        for _ in 0..30 {
            runtime.eval(&import).expect("imports");
        }
        let (after, objects_after) = used(&mut runtime);
        assert_eq!(objects_after, objects, "{specifier}");
        assert!(after < bytes + bytes / 2, "{specifier}: {bytes} to {after}");
    }
    // Amid all that, a module that is still in use, and the main realm's own.
    runtime
        .eval(
            "var kept = {}, main;
            new ShadowRealm().importValue('namespace', 'f').then((f) => { kept.names = f; });
            new ShadowRealm().importValue('defers', 'f').then((f) => { kept.deferred = f; });
            import('cycle').then((ns) => { main = ns; }); 0",
        )
        .expect("imports");
    for _ in 0..4 {
        runtime
            .eval("for (let i = 0; i < 3; i++) new ShadowRealm().importValue('plain', 'f'); 0")
            .expect("imports");
        runtime.collect_garbage();
        assert_eq!(
            text(
                &mut runtime,
                "[(0, kept.names)(), (0, kept.deferred)(), main.f(), main.a].join()"
            ),
            "a,f,1,3,1"
        );
    }
}

/// A module in a realm that is not running keeps the symbol it threw, while others are freed.
#[test]
fn a_failed_module_keeps_a_thrown_symbol() {
    let mut runtime = runtime();
    runtime.set_module_loader(Box::new(|specifier, _| {
        Ok(ModuleSource {
            key: specifier.to_owned(),
            source: b"export let x; throw Symbol('mine');".to_vec(),
        })
    }));
    let source = "var other = new ShadowRealm(), said = '';
        var load = `import('m').catch((error) => { globalThis.said = typeof error + error.description; }); 0`;
        other.evaluate(load); 0";
    runtime.eval(source).expect("loads");
    runtime
        .eval("for (let i = 0; i < 20000; i++) Symbol('other ' + i); 0")
        .expect("makes symbols");
    runtime.collect_garbage();
    runtime
        .eval("for (let i = 0; i < 500; i++) Symbol('new ' + i); other.evaluate('said = 0'); other.evaluate(load); 0")
        .expect("loads again");
    assert_eq!(text(&mut runtime, "other.evaluate('said')"), "symbolmine");
}
