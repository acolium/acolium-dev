//! Names, symbols and shapes that nothing uses any more are freed, and only those.

use acro_ecma::{Limits, Runtime};

fn runtime(heap_bytes: usize) -> Runtime {
    Runtime::new(Limits {
        heap_bytes,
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

/// A stream of new names, of each kind that makes one, stays within a small heap.
#[test]
fn memory_levels_off_under_new_names() {
    for make in [
        "{ let o = {}; o['key' + i] = 1; }",
        "{ let o = { a: 1 }; o['key' + i] = 1; o['other' + i] = 2; }",
        "Symbol();",
        "Symbol('description ' + i);",
        "{ let o = { [Symbol()]: 1, [Symbol()]: 2 }; }",
        "{ let o = {}; Object.defineProperty(o, 'key' + i, { get() { return 1; } }); }",
        "{ let o = JSON.parse(`{\"key${i}\":${i}}`); }",
        "{ let o = {}; o['key' + i] = 1; delete o['key' + i]; }",
        "{ class A { #p = 1; static m() { return #p in new A(); } } A.m(); }",
        "if (i % 40 === 0) (0, eval)(`(function () { let o = { name${i}: ${i} }; return o.name${i}; })()`);",
    ] {
        // Ten times as much as fits.
        let mut runtime = runtime(3 << 20);
        for part in 0..10 {
            let source = format!("for (let i = {part}0000; i < {part}9999; i++) {make} 'done'");
            assert_eq!(text(&mut runtime, &source), "done", "{make} in part {part}");
        }
        runtime.collect_garbage();
        let used = runtime.heap_stats().used_bytes;
        assert!(used < 5 << 19, "{make}: {used} bytes");
    }
}

/// Whatever still uses a name keeps it, while names around it are freed and their places taken.
#[test]
#[cfg(feature = "intl")]
fn names_in_use_survive() {
    let mut runtime = runtime(8 << 20);
    runtime.define_intl("Intl").expect("Intl");
    let setup = "var churn = () => { for (let i = 0; i < 6000; i++) { let o = {}; o['k' + round + '_' + i] = Symbol('s' + i); } round++; };
        var round = 0;
        churn();
        var kept = {}, plain = {}; plain['plain' + 1] = 1; plain['plain' + 2] = 2;
        churn();
        var many = {}; for (var i = 0; i < 200; i++) many['m' + i] = i; delete many.m7;
        churn();
        let lexical_binding = 5;
        var symbol = Symbol('mine'), registered = Symbol.for('shared ' + 1);
        var bySymbol = { [symbol]: 1, [registered]: 2 };
        churn();
        var weak = new WeakMap([[Symbol.iterator, 1]]), key = Symbol('weak'); weak.set(key, 'w');
        var set = new Set([Symbol('in a set')]), map = new Map([[Symbol('in a map'), 1]]);
        churn();
        var closure = (() => { let secret = Symbol('secret'); return () => ({ [secret]: secret.description, only_named_in_code: 1 }); })();
        churn();
        class Private { #hidden = 3; static read(o) { return o.#hidden; } } var instance = new Private();
        churn();
        var boxed = Object(Symbol('boxed')), frozen = Object.freeze({ frozen_key: 1 });
        var generator = (function* () { let s = Symbol('suspended'); yield 1; yield { [s]: s.toString(), in_generator: 1 }; })();
        generator.next();
        churn();
        var accessor = { get computed_getter() { return 9; } };
        var proxied = new Proxy({ target_key: 1 }, {}), args = (function () { arguments.extra_name = 4; return arguments; })(1, 2);
        churn(); 0";
    assert_eq!(text(&mut runtime, setup), "0");
    let check = "churn();
        [Object.keys(plain), plain.plain2, Object.keys(many).length, many.m199, 'm7' in many, lexical_binding,
         bySymbol[symbol], bySymbol[Symbol.for('shared ' + 1)], Symbol.keyFor(registered), symbol.toString(),
         weak.get(Symbol.iterator), weak.get(key), [...set][0].description, [...map.keys()][0].description,
         Object.getOwnPropertySymbols(closure())[0].description, Object.keys(closure()), Private.read(instance),
         boxed.description, Object.keys(frozen), accessor.computed_getter, Object.keys(proxied), args.extra_name].join()";
    let expected = "plain1,plain2,2,199,199,false,5,1,2,shared 1,Symbol(mine),1,w,in a set,in a map,secret,only_named_in_code,3,boxed,frozen_key,9,target_key,4";
    for _ in 0..6 {
        assert_eq!(text(&mut runtime, check), expected);
        runtime.collect_garbage();
    }
    let last = "var last = generator.next().value; [Object.keys(last), last[Object.getOwnPropertySymbols(last)[0]]].join()";
    assert_eq!(text(&mut runtime, last), "in_generator,Symbol(suspended)");
    // The names that are left have not grown with the thousands that came and went.
    let shapes = runtime.heap_stats().shapes;
    assert!(shapes < 12_000, "{shapes} shapes");
}

/// A cached property access must not take a new shape for the freed one whose place it has.
#[test]
fn caches_stay_right_when_shapes_are_replaced() {
    let mut runtime = runtime(8 << 20);
    let source = "var read = (o) => o.x, write = (o, v) => { o.y = v; return o; }, wrong = [];
        for (let round = 0; round < 60; round++) {
            for (let i = 0; i < 1500; i++) {
                // Each object is one of few that have its layout, with `x` in a changing place.
                let o = {};
                for (let j = 0; j < i % 5; j++) o['p' + round + '_' + (i % 97) + '_' + j] = -1;
                o.x = i;
                if (read(o) !== i) wrong.push('read ' + i);
                if (write(o, i + 1).y !== i + 1 || o.x !== i) wrong.push('write ' + i);
                if (Object.keys(o).length !== i % 5 + 2) wrong.push('keys ' + i);
            }
        }
        wrong.length + wrong.slice(0, 5).join()";
    assert_eq!(text(&mut runtime, source), "0");
    assert!(runtime.heap_stats().collections > 1);
}

/// A program that does not compile forgets its names, also when freed ones are waiting for reuse.
#[test]
fn a_failed_program_after_a_sweep_leaves_the_others() {
    let mut runtime = runtime(8 << 20);
    text(
        &mut runtime,
        "for (let i = 0; i < 20000; i++) { let o = {}; o['key' + i] = 1; } var keep = { kept_name: 1 };",
    );
    runtime.collect_garbage();
    for round in 0..20 {
        let failing = format!("var a{round} = {{ b{round}: 1 }}; let twice; let twice;");
        assert!(text(&mut runtime, &failing).starts_with("threw SyntaxError"));
        let working = format!(
            "var ok{round} = {{ new{round}: {round} }}; ok{round}.new{round} + Object.keys(keep)[0]"
        );
        assert_eq!(text(&mut runtime, &working), format!("{round}kept_name"));
    }
    assert_eq!(
        text(&mut runtime, "ok3.new3 + ok19.new19 + 'a3' in globalThis"),
        "false"
    );
}

/// A script that is large enough for a collection before it runs keeps the names in its code.
#[test]
fn a_large_script_keeps_its_names_when_a_collection_comes_first() {
    let mut runtime = runtime(64 << 20);
    for round in 0..3 {
        let mut source = format!("function read_{round}(object) {{ return [");
        for index in 0..20_000 {
            source += &format!("object.new_{round}_{index},\n");
        }
        source += &format!(
            "]; }} var var_{round} = 1; let let_{round} = 2;
            var object = {{}}; object['new_{round}_' + 19999] = 5; object['new_{round}_' + 7] = 6;
            var values = read_{round}(object);
            [values[19999], values[7], values[8], var_{round}, let_{round},
             globalThis['var_' + {round}]].join()"
        );
        let before = runtime.heap_stats().collections;
        assert_eq!(text(&mut runtime, &source), "5,6,,1,2,1");
        assert!(runtime.heap_stats().collections > before);
    }
}

/// Nothing but symbols is allocated here, so they have to ask for the collection themselves.
#[test]
fn a_loop_that_creates_only_symbols_runs_on() {
    let mut runtime = runtime(2 << 20);
    for script in [
        "for (let i = 0; i < 200000; i++) Symbol(); 'done'",
        "for (let i = 0; i < 200000; i++) Symbol('described'); 'done'",
        "for (let i = 0; i < 20000; i++) (class { #hidden() {} }); 'done'",
    ] {
        assert_eq!(text(&mut runtime, script), "done", "{script}");
    }
}

/// Data with many distinct keys is loaded and dropped, and then other data needs its place. No
/// new names arrive that would ask for a sweep.
#[test]
fn dead_names_make_room_for_other_data() {
    for item in ["{ ['key' + i]: 1 }", "Symbol()", "Symbol('described ' + i)"] {
        for collect in [false, true] {
            let mut runtime = runtime(16 << 20);
            let fill = format!(
                "var keep = []; for (let i = 0; i < 60000; i++) keep.push({item}); keep = null; 0"
            );
            text(&mut runtime, &fill);
            if collect {
                runtime.collect_garbage();
                let used = runtime.heap_stats().used_bytes;
                assert!(used < 1 << 20, "{item}: {used} bytes left");
            }
            let store = "var list = [];
                for (let i = 0; i < 1250; i++) list.push(new Array(1000).fill(i));
                String(list.length)";
            assert_eq!(text(&mut runtime, store), "1250", "{item}, {collect}");
        }
    }
}

/// While most names are alive, a full heap does not make every collection look for dead ones.
#[test]
fn live_names_survive_a_full_heap() {
    let mut runtime = runtime(16 << 20);
    let script = "var keep = {}; for (let i = 0; i < 40000; i++) keep['key' + i] = i;
        var symbols = []; for (let i = 0; i < 40000; i++) symbols.push(Symbol('s' + i));
        for (let i = 0; i < 300000; i++) [i];
        let bad = 0;
        for (let i = 0; i < 40000; i++)
            if (keep['key' + i] !== i || symbols[i].description !== 's' + i) bad++;
        String(bad)";
    assert_eq!(text(&mut runtime, script), "0");
}

/// The last symbol of a script is alive when a collection comes, and must not hold the places of
/// all the dead ones before it.
#[test]
fn a_live_symbol_at_the_end_does_not_hold_the_memory_of_dead_ones() {
    for make in ["last = Symbol();", "last = { ['key' + i]: 1 };"] {
        let mut runtime = runtime(16 << 20);
        let mut most = 0;
        for part in 0..6 {
            let source = format!(
                "var last; for (let i = {part}00000; i < {part}00000 + 50000; i++) {make} 'done'"
            );
            assert_eq!(text(&mut runtime, &source), "done");
            most = most.max(runtime.heap_stats().used_bytes);
        }
        assert!(most < 5 << 20, "{make}: {most}");
    }
}

/// Names, symbols and regular expressions that script drops are freed whichever native code
/// called it, and the names that this code still uses are not.
#[test]
fn native_callers_hold_only_their_own_names() {
    let work = [
        "for (let i = 0; i < 24000; i++) { const o = {}; o['name' + i] = 1; }",
        "for (let i = 0; i < 24000; i++) Symbol('d' + i);",
        "for (let i = 0; i < 9000; i++) new RegExp('a' + i).test('a1');",
        "for (let i = 0; i < 9000; i++) JSON.parse('{\"p' + i + '\":1,\"q' + i + '\":2}');",
    ];
    let callers = [
        "(0, eval)('work()')",
        "eval('work()')",
        "({ get x() { return work(); } }).x",
        "({ set x(v) { work(); } }).x = 1",
        "+{ valueOf: work }",
        "[...(function* () { yield work(); })()]",
        "(async () => { work(); })()",
        "new Proxy({}, { get: work }).x",
        "new Proxy(work, {})()",
        "work.bind()()",
        "class A { static { work(); } }",
        "JSON.stringify({ toJSON: work })",
        "JSON.parse('[1]', work)",
        "JSON.stringify([1], work)",
        "Object.assign({}, { get x() { return work(); } })",
        "[1].forEach(work)",
        "(function* () { eval('work()'); })().next()",
    ];
    std::thread::scope(|scope| {
        for work in work {
            scope.spawn(move || {
                for caller in callers {
                    let mut runtime = runtime(3 << 20);
                    let source = format!(
                        "var ended = 0; function work() {{ {work} ended++; return 1; }} {caller}; ended > 0"
                    );
                    assert_eq!(text(&mut runtime, &source), "true", "{work} in {caller}");
                }
            });
        }
    });
}

/// Lists of keys that a built-in made itself stay valid while script churns through names.
#[test]
fn key_lists_of_built_ins_survive_name_sweeps() {
    let mut runtime = runtime(3 << 20);
    let source = "
        let round = 0;
        const churn = () => { round++; for (let i = 0; i < 9000; i++) { const o = {}; o['c' + round + '_' + i] = 1; } };
        const make = depth => {
            const o = {};
            for (let i = 0; i < 4; i++) o['k' + round + '_' + depth + '_' + i] = depth ? make(depth - 1) : i;
            return o;
        };
        const drop = o => { for (const key in o) if (o[key] instanceof Object) drop(o[key]); };
        // The keys of what the reviver and toJSON return are new, and used only by the built-in.
        const expected = JSON.stringify(make(2)).replaceAll('k0_', 'k');
        const revived = JSON.parse('{\"a\":1,\"b\":[1,2],\"c\":3}', function (key, value) {
            churn(); if (key === 'a') this.b = make(1); return value; });
        const text = JSON.stringify({ toJSON() { churn(); return make(2); } }, (key, value) => {
            if (key.endsWith('_1')) churn(); return value; });
        const source = {};
        for (let i = 0; i < 5; i++) Object.defineProperty(source, 'g' + i, { enumerable: true, configurable: true,
            get() { for (let j = 0; j < 5; j++) if (j !== i) delete source['g' + j]; churn(); return i; } });
        const target = Object.assign({}, source, { get late() { churn(); return 'late'; } });
        [text.replaceAll(/k[0-9]+_/g, 'k') === expected, Object.keys(revived.b).length,
            Object.keys(revived).join(), JSON.stringify(target)].join('|')";
    assert_eq!(
        text(&mut runtime, source),
        "true|4|a,b,c|{\"g0\":0,\"late\":\"late\"}"
    );
}
