//! Collections that take what is older than the last one as alive find every reference from there
//! to something newer, without a note of which old objects changed.

use acro_ecma::{Limits, Runtime};

/// Runs `setup`, collects everything, and then `change`, garbage and `check` many times.
fn check(setup: &str, change: &str, check: &str) {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 64 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    runtime.eval(setup).expect("setup");
    runtime.collect_garbage();
    let before = runtime.heap_stats().collections;
    let source = format!(
        "(() => {{
            let garbage;
            for (let round = 0; round < 60; round++) {{
                {change}
                for (let i = 0; i < 600; i++) garbage = {{ i, text: 'text' + i, list: [i, i] }};
                if (!({check})) return 'round ' + round;
            }}
            return 'ok';
        }})()"
    );
    let result = runtime.eval(&source).expect("rounds").to_js_string();
    assert_eq!(result, "ok", "{change}");
    let collections = runtime.heap_stats().collections - before;
    assert!(collections > 5, "only {collections} collections");
}

#[test]
fn an_old_object_keeps_new_ones() {
    check(
        "var old = { a: null, b: null };",
        "old.a = { round, name: 'round ' + round }; old['new' + round] = [round];",
        "old.a.round === round && old.a.name === 'round ' + round && old['new' + round][0] === round
            && old.new0[0] === 0",
    );
}

#[test]
fn old_elements_keep_new_values() {
    check(
        "var old = Array.from({ length: 1000 }, (_, i) => i);",
        "old[round * 7] = { round }; old.push('text' + round);",
        "old[round * 7].round === round && old[0].round === 0
            && old[old.length - 1] === 'text' + round && old[1000] === 'text0'",
    );
}

#[test]
fn an_old_scope_keeps_new_values() {
    check(
        "var [one, many] = [(() => { let a; return { set: v => a = v, get: () => a }; })(),
            (() => { let a, b; return { set: v => { a = v; b = [v]; }, get: () => a === b[0] && a }; })()];",
        "one.set({ round }); many.set({ round });",
        "one.get().round === round && many.get().round === round",
    );
}

#[test]
fn an_old_dictionary_and_prototype_change() {
    check(
        "var old = {}; for (let i = 0; i < 100; i++) old['k' + i] = i; delete old.k3;
         var child = Object.create(old);",
        "old['k' + round] = { round }; old['n' + round] = 'n' + round;
         Object.setPrototypeOf(child, { round, __proto__: old });",
        "old['k' + round].round === round && child.round === round
            && child['n' + round] === 'n' + round && child.n0 === 'n0'",
    );
}

#[test]
fn an_old_object_becomes_a_dictionary() {
    check(
        "var olds = Array.from({ length: 60 }, (_, i) => ({ a: i, b: i }));",
        "delete olds[round].a; olds[round].c = { round };",
        "olds[round].c.round === round && olds[round].b === round && !('a' in olds[round])
            && olds[0].c.round === 0",
    );
}

#[test]
fn old_maps_sets_and_weak_maps_keep_new_entries() {
    check(
        "var map = new Map(), set = new Set(), weak = new WeakMap(), key = {};",
        "const own = { round }; map.set(round, own); set.add(own); weak.set(own, { round });
         weak.set(key, { round });",
        "map.get(round) === own && set.has(own) && weak.get(own).round === round
            && weak.get(key).round === round && weak.get(map.get(0)).round === 0",
    );
}

#[test]
fn old_accessors_bound_functions_and_generators() {
    check(
        "var old = {}, step = (function* () { let last; for (;;) last = yield last; })();
         step.next();",
        "const value = { round };
         Object.defineProperty(old, 'x', { get: () => value, configurable: true });
         old.bound = function () { return this; }.bind(value);
         step.next(value); const kept = [step.next(value).value];",
        "old.x.round === round && old.bound().round === round && kept[0].round === round",
    );
}

#[test]
fn an_old_string_is_joined_from_new_parts() {
    check(
        "var old = { text: '' };",
        "old.text += 'part ' + round + ';';",
        "old.text.endsWith('part ' + round + ';') && old.text.startsWith('part 0;')",
    );
}
