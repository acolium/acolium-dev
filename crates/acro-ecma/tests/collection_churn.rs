//! Maps and sets give back the places of deleted entries, and iterators under way are not misled
//! when they do.

use acro_ecma::{Limits, Runtime};

fn check(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let text = runtime.eval(source).map(|value| value.to_js_string());
    assert_eq!(text.as_deref().ok(), Some("ok"), "{text:?}");
}

/// Every operation is also made on a list of all entries ever added, which an iterator walks by
/// the place of the entry.
#[test]
fn iterators_follow_their_entries() {
    check(
        "let seed = 3; const random = n => (seed = seed * 48271 % 2147483647) % n;
        let problem = 'ok';
        for (let round = 0; round < 60; round++) {
            const isSet = round % 2 === 0, real = isSet ? new Set() : new Map();
            const model = [], walks = [], span = [5, 40, 300][round % 3];
            const add = (key, value) => {
                if (isSet) real.add(key); else real.set(key, value);
                const old = model.find(entry => entry.live && entry.key === key);
                if (old) old.value = value; else model.push({ key, value, live: true });
            };
            const drop = key => {
                const old = model.find(entry => entry.live && entry.key === key);
                if (real.delete(key) !== !!old) problem = 'delete';
                if (old) old.live = false;
            };
            for (let step = 0; step < 500; step++) {
                const what = random(100), filling = (step >> 6) % 2 === 0;
                if (what < 80) { if (filling === (what < 60)) add(random(span), step); else drop(random(span)); }
                else if (what < 82) { real.clear(); for (const entry of model) entry.live = false; }
                else if (what < 86) walks.push({ own: real.entries(), at: 0, done: false });
                else if (walks.length) {
                    const walk = walks[random(walks.length)], got = walk.own.next();
                    while (!walk.done && walk.at < model.length && !model[walk.at].live) walk.at++;
                    if (walk.at >= model.length) walk.done = true;
                    const entry = walk.done ? undefined : model[walk.at++];
                    if (got.done !== walk.done || entry && (got.value[0] !== entry.key || got.value[1] !== (isSet ? entry.key : entry.value)))
                        problem = 'walk ' + round + ' ' + step;
                }
                if (real.size !== model.filter(entry => entry.live).length) problem = 'size';
            }
            if ([...real.keys()].join() !== model.filter(entry => entry.live).map(entry => entry.key).join()) problem = 'keys';
        }
        problem",
    );
}

#[test]
fn callbacks_may_delete_and_clear() {
    check(
        "const seen = [];
        const map = new Map(Array.from({ length: 200 }, (_, i) => [i, i]));
        map.forEach((value, key) => {
            seen.push(key);
            if (key === 50) for (let i = 0; i < 190; i++) map.delete(i);
            if (key === 195) { map.clear(); map.set('new', 1); }
        });
        const set = new Set(Array.from({ length: 100 }, (_, i) => i)), asked = [];
        const kept = set.intersection({ size: 1000, keys() {}, has(key) {
            asked.push(key);
            if (key === 9) for (let i = 0; i < 95; i++) set.delete(i);
            return true;
        } });
        const expected = [...Array(51).keys(), 190, 191, 192, 193, 194, 195, 'new'];
        seen.join() !== expected.join() ? seen.join()
            : asked.join() !== '0,1,2,3,4,5,6,7,8,9,95,96,97,98,99' ? asked.join()
            : kept.size !== 15 ? 'kept' : 'ok'",
    );
}

/// The live entries stay few, so that the heap must too.
#[test]
fn churn_stays_small() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 6 << 20,
        ..Limits::default()
    })
    .expect("runtime starts");
    let source = "const map = new Map(), set = new Set(), paused = map.keys();
        map.set(-1, 0); paused.next();
        for (let i = 0; i < 100000; i++) {
            map.set(i, i); map.delete(i - 100);
            set.add(i % 50); if (i % 50 === 49) set.clear();
        }
        map.size + ' ' + set.size + ' ' + paused.next().value";
    let text = runtime.eval(source).map(|value| value.to_js_string());
    assert_eq!(text.as_deref().ok(), Some("100 0 99900"), "{text:?}");
}

/// A cache that drops its oldest entry for each new one. If every new iterator passed the entries
/// removed before, this would look at billions of them.
#[test]
fn the_oldest_entry_is_found_at_once() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.set_deadline(Some(
        std::time::Instant::now() + std::time::Duration::from_secs(30),
    ));
    let source = "const map = new Map(), set = new Set(), size = 50000;
        for (let i = 0; i < size; i++) { map.set(i, i); set.add(i); }
        const paused = map.keys(); paused.next();
        let sum = 0;
        for (let i = size; i < 3 * size; i++) {
            map.set(i, i); set.add(i);
            const oldest = map.keys().next().value;
            for (const key of set) { sum += oldest - key; set.delete(key); break; }
            map.delete(oldest);
        }
        [sum, map.size, set.size, [...map.keys()][0], [...set][0], paused.next().value].join(' ')";
    let text = runtime.eval(source).map(|value| value.to_js_string());
    let expected = "0 50000 50000 100000 100000 100000";
    assert_eq!(text.as_deref().ok(), Some(expected), "{text:?}");
}

/// Entries leave from the start, the middle and all at once, and come back, against a plain list.
#[test]
fn new_iterators_start_at_the_first_live_entry() {
    check(
        "let seed = 7, bad = '';
        const next = (n) => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
        const map = new Map(), set = new Set();
        let list = [], serial = 0;
        for (let step = 0; step < 6000 && !bad; step++) {
            const what = next(100);
            if (what < 45 || !list.length) {
                list.push(++serial); map.set(serial, -serial); set.add(serial);
            } else if (what < 99) {
                const at = what < 80 ? 0 : next(list.length);
                const [key] = list.splice(at, 1);
                map.delete(key); set.delete(key);
                if (what % 7 === 0) { list.push(key); map.set(key, -key); set.add(key); }
            } else if (next(8) === 0) { list = []; map.clear(); set.clear(); }
            const first = list[0];
            if (map.keys().next().value !== first || set.values().next().value !== first
                || map.values().next().value !== (first && -first)) bad = 'first ' + step;
            if (step % 50 === 0 && ([...map.keys()].join() !== list.join()
                || [...set].join() !== list.join())) bad = 'all ' + step;
        }
        bad || 'ok'",
    );
}

/// Without an iterator the live entries stay in the same arrays.
#[test]
fn entries_move_together_without_an_iterator() {
    check(
        "let problem = 'ok';
        const kinds = [i => i, i => 'key' + i, i => ({ i }), i => 2n ** 80n + BigInt(i), i => i % 2 ? i : 'key' + i];
        for (const make of kinds) for (const kept of [3, 20, 64, 100, 300]) {
            const map = new Map(), set = new Set(), weak = new WeakMap(), keys = [];
            for (let i = 0; i < 2000; i++) {
                const key = make(i);
                keys.push(key); map.set(key, i); set.add(key);
                if (typeof key === 'object') weak.set(key, i);
                if (i % 7 === 0) { map.set(key, -i); map.delete(key); map.set(key, i); }
                if (i >= kept) {
                    const old = keys[i - kept];
                    if (!map.delete(old) || !set.delete(old) || map.has(old) || set.has(old)) problem = 'delete';
                    if (typeof old === 'object' && !weak.delete(old)) problem = 'weak delete';
                }
                if (i % 50 === 0) for (let j = Math.max(0, i - kept + 1); j <= i; j++) {
                    if (map.get(keys[j]) !== j || !set.has(keys[j])) problem = 'get ' + j;
                    if (typeof keys[j] === 'object' && weak.get(keys[j]) !== j) problem = 'weak ' + j;
                }
            }
            if ([...map.values()].join() !== Array.from({ length: kept }, (_, i) => 2000 - kept + i).join()) problem = 'order';
            if (map.size !== kept || set.size !== kept) problem = 'size';
        }
        problem",
    );
}

#[test]
fn keys_of_all_kinds_are_found_after_each_growth() {
    check(
        "const keys = [];
        for (let i = 0; i < 3000; i++) {
            keys.push(i, -i - 0.5, 'k' + i, 'é\\u4e00' + i, BigInt(i), 10n ** 40n + BigInt(i), {}, Symbol(i));
        }
        keys.push(NaN, undefined, null, true, false, '', Infinity);
        const map = new Map(), set = new Set();
        keys.forEach((key, index) => { map.set(key, index); set.add(key); });
        if (map.size !== keys.length || set.size !== keys.length) throw new Error('size');
        const check = (from) => keys.forEach((key, index) => {
            const found = index % 3 >= from;
            if (map.get(key) !== (found ? index : undefined)) throw new Error('get ' + index);
            if (set.has(key) !== found) throw new Error('has ' + index);
        });
        check(0);
        for (const from of [1, 2]) {
            keys.forEach((key, index) => {
                if (index % 3 < from) { map.delete(key); set.delete(key); }
            });
            check(from);
        }
        if (map.get('k' + 1) !== undefined && map.get('k' + 1) !== 10) throw new Error('text');
        if (map.has(-0) !== map.has(0)) throw new Error('zero'); 'ok'",
    );
}
