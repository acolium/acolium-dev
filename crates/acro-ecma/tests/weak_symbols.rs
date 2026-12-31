//! A symbol that only weak references hold is collected like an object.

use acro_ecma::{Limits, Runtime};

fn runtime() -> Runtime {
    Runtime::new(Limits {
        tick_budget: u64::MAX,
        ..Limits::default()
    })
    .expect("runtime starts")
}

fn text(runtime: &mut Runtime, source: &str) -> String {
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn unreachable_symbol_keys_free_their_entries() {
    for (collection, add) in [
        ("new WeakMap", "weak.set(Symbol(), {})"),
        ("new WeakSet", "weak.add(Symbol('described'))"),
    ] {
        let mut runtime = runtime();
        text(&mut runtime, &format!("var weak = {collection}; 0"));
        let mut most = 0;
        for _ in 0..30 {
            let script = format!("for (let i = 0; i < 10000; i++) {add}; 'done'");
            assert_eq!(text(&mut runtime, &script), "done", "{add}");
            most = most.max(runtime.heap_stats().used_bytes);
        }
        assert!(most < 8 << 20, "{add}: {most}");
    }
}

#[test]
fn a_registry_reports_a_dead_symbol() {
    let mut runtime = runtime();
    let script = "var log = [], kept = Symbol('kept'), registry = new FinalizationRegistry(held => log.push(held));
        registry.register(Symbol(), 'dead', Symbol('token')); registry.register(kept, 'kept', kept); 0";
    assert_eq!(text(&mut runtime, script), "0");
    runtime.collect_garbage();
    assert!(runtime.has_pending_finalization_cleanup());
    assert_eq!(runtime.run_finalization_cleanup_task(64), Ok(1));
    runtime.collect_garbage();
    assert!(!runtime.has_pending_finalization_cleanup());
    assert_eq!(
        text(&mut runtime, "log.join() + registry.unregister(kept)"),
        "deadtrue"
    );
}

/// Every way to reach a symbol other than a weak one keeps its entry.
#[test]
fn reachable_symbol_keys_keep_their_entries() {
    let mut runtime = runtime();
    let setup = "
        var map = new WeakMap(), refs = [], live = {};
        function add(name) { const s = Symbol(name); map.set(s, { name }); refs.push([name, new WeakRef(s)]); return s; }
        live.element = [add('element')];
        live.key = { [add('key')]: 1 };
        live.dictionary = {};
        for (let i = 0; i < 100; i++) live.dictionary['x' + i] = i;
        live.dictionary[add('dictionary key')] = 1;
        live.accessor = Object.defineProperty({}, add('accessor'), { get() {} });
        live.wrapper = Object(add('wrapper'));
        live.closure = (s => () => s)(add('closure'));
        live.bound = (() => {}).bind(null, add('bound'));
        live.generator = (function* (s) { yield 1; yield s; })(add('generator')); live.generator.next();
        live.strongMap = new Map([[add('map key'), add('map value')]]);
        live.computed = class { static [add('static')]() {} };
        { const chain = Array.from({ length: 50 }, (_, i) => add('chain' + i));
        for (let i = 0; i < 49; i++) map.set(chain[i], chain[i + 1]);
        live.chain = chain[0]; }
        let lexical = add('lexical');
        add('dead'); for (let i = 0; i < 5; i++) { const s = add('dead cycle'); map.set(s, s); map.set(s, [s]); }
        map.set(Symbol.iterator, 'well-known');
        0";
    assert_eq!(text(&mut runtime, setup), "0");
    for _ in 0..3 {
        runtime.collect_garbage();
        let dead =
            "refs.filter(([, ref]) => ref.deref() === undefined).map(([name]) => name).join()
            + ' ' + refs.filter(([, ref]) => ref.deref() && !map.has(ref.deref())).length
            + ' ' + map.get(Symbol.iterator) + ' ' + map.get(live.element[0]).name";
        assert_eq!(
            text(&mut runtime, dead),
            "dead,dead cycle,dead cycle,dead cycle,dead cycle,dead cycle 0 well-known element"
        );
    }
    // The end of the chain dies with its beginning.
    text(&mut runtime, "live.chain = null; 0");
    runtime.collect_garbage();
    let left =
        "String(refs.filter(([name, ref]) => name.startsWith('chain') && ref.deref()).length)";
    assert_eq!(text(&mut runtime, left), "0");
}

/// The charge stays under the limit, also when a collection counts all names again.
#[test]
fn symbols_are_charged_in_full() {
    let mut runtime = runtime();
    text(&mut runtime, "var symbols = []; 0");
    loop {
        let result =
            runtime.eval("for (let i = 0; i < 1000; i++) symbols.push(Symbol('s' + i)); 0");
        let stats = runtime.heap_stats();
        assert!(stats.used_bytes <= stats.limit_bytes);
        if result.is_err() {
            break;
        }
    }
    runtime.collect_garbage();
    let stats = runtime.heap_stats();
    assert!(stats.used_bytes <= stats.limit_bytes, "{stats:?}");
}
