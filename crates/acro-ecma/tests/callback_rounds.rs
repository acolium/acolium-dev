//! Built-ins that call one function again and again run it in one frame. Nothing may show that.

use acro_ecma::{Limits, Runtime};

fn text(heap_bytes: usize, source: &str) -> String {
    let mut runtime = Runtime::new(Limits {
        heap_bytes,
        ..Limits::default()
    })
    .expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let source = format!("const log = []; const a = [1, 2, 3, 4, 5];\n{source}");
        assert_eq!(text(16 << 20, &source), *expected, "{source}");
    }
}

#[test]
fn each_call_has_fresh_locals_and_arguments() {
    check(&[
        (
            "a.map(x => { var y; const before = y; y = x; return before === undefined ? y : 'stale'; }).join()",
            "1,2,3,4,5",
        ),
        (
            "a.map(x => { try { z; } catch { let r = x; var q; if (q) return 'stale'; q = 1; return r; } let z; }).join()",
            "1,2,3,4,5",
        ),
        (
            "a.map((x, i, all) => () => x * 10 + i + all.length).map(f => f()).join()",
            "15,26,37,48,59",
        ),
        (
            "a.map(function (x, i) { x += i; i = 9; return x; }).join()",
            "1,3,5,7,9",
        ),
        (
            "a.map(function () { return arguments.length + ':' + arguments[0] + arguments[1]; }).join()",
            "3:10,3:21,3:32,3:43,3:54",
        ),
        (
            "a.map((...rest) => rest.length + rest[0]).join()",
            "4,5,6,7,8",
        ),
        (
            "a.map((x, i, all, more) => more === undefined).join()",
            "true,true,true,true,true",
        ),
        (
            "a.map(() => 1).join() + a.map((x = 7) => x).join()",
            "1,1,1,1,11,2,3,4,5",
        ),
        (
            "a.map(function () { return this.k; }, { k: 5 }).join()",
            "5,5,5,5,5",
        ),
        (
            "a.map(function () { return typeof this + (this === globalThis); }).join()",
            "objecttrue,objecttrue,objecttrue,objecttrue,objecttrue",
        ),
        (
            "a.map(function () { return typeof this; }, 5).join()",
            "object,object,object,object,object",
        ),
        (
            "a.map(function () { 'use strict'; return typeof this; }, 5).join()",
            "number,number,number,number,number",
        ),
        (
            "a.map(function f(x) { return f === a.f || typeof f; }).join()",
            "function,function,function,function,function",
        ),
    ]);
}

#[test]
fn other_kinds_of_callbacks() {
    check(&[
        (
            "a.map(String).join('') + a.map(((x, y) => x + y).bind(null, 10)).join()",
            "1234511,12,13,14,15",
        ),
        ("a.map(new Proxy(x => x + 1, {})).join()", "2,3,4,5,6"),
        (
            "a.map(function* (x) { yield x; }).map(g => g.next().value).join()",
            "1,2,3,4,5",
        ),
        (
            "a.map(async x => x).every(p => p instanceof Promise)",
            "true",
        ),
        (
            "'use strict'; const g = (x, y) => x * 2 + y; a.map(function (x, i) { 'use strict'; return g(x, i); }).join()",
            "2,5,8,11,14",
        ),
        (
            "const h = x => x > 90 ? x : h(x + 30); a.map(h).join()",
            "91,92,93,94,95",
        ),
        (
            "try { a.map(class {}); } catch (e) { e.constructor.name }",
            "TypeError",
        ),
        (
            "a.forEach(x => [7, 8].forEach(y => a.some(z => { log.push(x * y * z); return z > 1; }))); log.join()",
            "7,14,8,16,14,28,16,32,21,42,24,48,28,56,32,64,35,70,40,80",
        ),
        (
            "a.map(x => [3, 1, 2].sort((p, q) => [p, q].reduce((s, v) => s - v, 0) + 2 * p - 2 * p + 2 * p).join('')).join().length",
            "19",
        ),
    ]);
}

#[test]
fn the_array_may_change_meanwhile() {
    check(&[
        (
            "a.forEach((x, i) => { log.push(x); if (i === 1) a.length = 3; }); log.join()",
            "1,2,3",
        ),
        (
            "a.forEach((x, i) => { log.push(x); a.push(x); }); log.join() + a.length",
            "1,2,3,4,510",
        ),
        (
            "a.forEach((x, i) => { log.push(x); delete a[i + 1]; }); log.join()",
            "1,3,5",
        ),
        (
            "a.forEach((x, i) => { log.push(x); a[i + 1] = 'n' + i; }); log.join()",
            "1,n0,n1,n2,n3",
        ),
        (
            "a.forEach((x, i) => { log.push(x); if (i === 1) Object.defineProperty(a, 3, { get() { log.push('get'); return 9; } }); }); log.join()",
            "1,2,3,get,9,5",
        ),
        (
            "a.forEach((x, i) => { log.push(x); if (i === 1) { delete a[3]; Array.prototype[3] = 'proto'; } }); delete Array.prototype[3]; log.join()",
            "1,2,3,proto,5",
        ),
        (
            "a.forEach((x, i) => { log.push(x); if (i === 1) Object.setPrototypeOf(a, null); }); log.join()",
            "1,2,3,4,5",
        ),
        (
            "a.filter((x, i) => { a[i] = 0; a[i + 1] *= 2; return true; }).join()",
            "1,4,6,8,10",
        ),
        (
            "a.reduceRight((s, x, i) => { a[i - 1] = i; return s + x; }, '')",
            "54321",
        ),
        (
            "a.find((x, i) => { a[i] = 'gone'; return x === 3; }) + a.join()",
            "3gone,gone,gone,4,5",
        ),
        (
            "a.findLast((x, i) => { log.push(x); a.length = 2; return x === undefined; }) + log.join()",
            "undefined5,",
        ),
        ("a.findLastIndex(x => x < 3) + a.findIndex(x => x > 9)", "0"),
        (
            "[, 1, , 2].map(x => x * 2).length + '' + (0 in [, 1].map(x => x))",
            "4false",
        ),
        (
            "[1, , 3].reduce((s, x) => s + x) + [, , 3].reduceRight((s, x) => s + x)",
            "7",
        ),
        (
            "const o = { length: 3, 0: 'a', 2: 'c' }; Array.prototype.map.call(o, x => x + x).join()",
            "aa,,cc",
        ),
        (
            "Array.prototype.map.call('héy', x => x + x).join()",
            "hh,éé,yy",
        ),
        (
            "a.some(x => x > 3) + '' + a.every(x => x < 3) + a.some(x => 0) + a.every(x => 'y')",
            "truefalsefalsetrue",
        ),
    ]);
}

#[test]
fn errors_leave_the_loop_where_they_should() {
    check(&[
        (
            "try { a.forEach((x, i) => { log.push(x); if (i === 2) throw 'stop'; }); } catch (e) { log.push(e); } log.join()",
            "1,2,3,stop",
        ),
        (
            "a.forEach(x => { try { if (x % 2) throw x; log.push('even'); } catch (e) { log.push(e); return; } finally { log.push('f'); } }); log.join()",
            "1,f,even,f,3,f,even,f,5,f",
        ),
        (
            "try { a.forEach((x, i) => { try { return; } finally { if (i) throw 'late'; } }); } catch (e) { e }",
            "late",
        ),
        (
            "try { [3, 2, 1].sort((p, q) => { try { return Symbol(); } catch { return 'caught'; } }); } catch (e) { e.constructor.name }",
            "TypeError",
        ),
        (
            "const deep = n => n ? [n].map(m => deep(m - 1))[0] + 1 : 0; deep(6) + ''",
            "6",
        ),
        (
            "const far = () => a.map(far); try { far(); } catch (e) { e.constructor.name }",
            "RangeError",
        ),
        (
            "a.map((x, i) => { try { return i ? null.x : x; } catch (e) { return e.constructor.name; } }).join()",
            "1,TypeError,TypeError,TypeError,TypeError",
        ),
    ]);
}

#[test]
fn sorting_compares_as_the_comparator_says() {
    let source = "
        let seed = 7; const random = n => (seed = seed * 48271 % 2147483647) % n;
        for (const size of [0, 1, 2, 3, 5, 8, 17, 64, 100, 257]) for (const range of [1, 3, 1000]) {
            const list = Array.from({ length: size }, (_, i) => ({ key: random(range), i }));
            const sorted = list.toSorted((p, q) => p.key - q.key);
            for (let i = 1; i < size; i++)
                if (sorted[i - 1].key > sorted[i].key || sorted[i - 1].key === sorted[i].key && sorted[i - 1].i > sorted[i].i) throw 'order';
            const numbers = Int32Array.from(list, o => o.key);
            if (numbers.toSorted((p, q) => q - p).join() !== [...sorted].reverse().map(o => o.key).join()) throw 'typed';
            const turned = list.map(o => o.key).sort((p, q) => ({ valueOf: () => q - p }));
            if (turned.join() !== numbers.sort().toReversed().join()) throw 'objects';
        }
        const nested = [[3, 1], [2, 9, 4], [0]].sort((p, q) => p.sort((x, y) => x - y)[0] - q.sort((x, y) => x - y)[0]);
        JSON.stringify(nested) + [3, undefined, 1, , 2].sort((x, y) => y - x).length + [2, 1].sort(() => NaN)";
    assert_eq!(text(16 << 20, source), "[[0],[1,3],[2,4,9]]52,1");
}

/// Collections between the rounds move the array, the callback, its scope and the result.
#[test]
fn garbage_of_the_callback_is_collected_between_rounds() {
    let source = "
        const junk = Array.from({ length: 500 }, (_, i) => ({ i }));
        const list = Array.from({ length: 30000 }, (_, i) => i);
        const mapped = list.map(x => ({ x, more: [x, x + 1], text: 'number ' + x }));
        let sum = 0; for (const o of mapped) sum += o.x + o.more[1] + o.text.length;
        const kept = list.filter(x => { const o = { x: [x] }; return o.x[0] % 1000 === 0; });
        const joined = list.reduce((s, x) => ({ n: s.n + x, last: [x] }), { n: 0 });
        const sorted = list.slice(0, 5000).sort((p, q) => { const o = [q, p]; return o[0] - o[1]; });
        [sum, kept.length, kept[7], joined.n, joined.last[0], sorted[0], junk[499].i].join()";
    assert_eq!(
        text(12 << 20, source),
        "900348890,30,7000,449985000,29999,4999,499"
    );
}

#[test]
fn a_loop_without_an_end_can_be_stopped() {
    let mut runtime = Runtime::new(Limits {
        tick_budget: 20_000,
        ..Limits::default()
    })
    .expect("runtime starts");
    let result = runtime.eval("const a = Array(3e6).fill(0); a.forEach(() => 0); 'ended'");
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn maps_and_sets_may_change_meanwhile() {
    check(&[
        (
            "const m = new Map(a.map(x => [x, 'v' + x])); m.forEach((v, k, all) => log.push(v + k + (all === m))); log.join()",
            "v11true,v22true,v33true,v44true,v55true",
        ),
        (
            "const s = new Set(a); s.forEach(function (v, k) { log.push(v + k + this.n); if (v === 1 && s.has(2)) { s.delete(2); s.add(9); s.delete(1); s.add(1); } }, { n: 1 }); log.join()",
            "3,7,9,11,19,3",
        ),
        (
            "const s = new Set(a); s.forEach(v => { log.push(v); if (v === 2) s.clear(), s.add(7); }); log.join()",
            "1,2,7",
        ),
        (
            "const s = new Set(); for (let i = 0; i < 200; i++) s.add(i); s.forEach(v => { if (v < 190) s.delete(v); log.push(v); if (v === 150) for (let i = 1000; i < 1100; i++) s.add(i); }); log.length + ':' + log.slice(-2) + ':' + s.size",
            "300:1098,1099:110",
        ),
        (
            "const m = new Map([[1, 2], [3, 4]]); m.forEach((v, k) => m.forEach((w, l) => log.push(v * w + k * l))); log.join()",
            "5,11,11,25",
        ),
        (
            "try { new Set(a).forEach(v => { log.push(v); if (v === 3) throw 'stop'; }); } catch (e) { log.push(e); } log.join()",
            "1,2,3,stop",
        ),
        (
            "new Map(a.map(x => [x, x])).forEach(String) + ''",
            "undefined",
        ),
    ]);
}

#[test]
fn typed_arrays() {
    check(&[
        (
            "const t = Int8Array.of(1, 2, 300); t.map((x, i, all) => x * 100 + i + all.length).join()",
            "103,-52,53",
        ),
        (
            "const t = Int8Array.of(1, 2, 3); t.map((x, i) => i === 1 ? { valueOf() { log.push('v'); return 7; } } : '4').join() + log",
            "4,7,4v",
        ),
        (
            "try { Int8Array.of(1, 2).map((x, i) => i ? 5n : 5); } catch (e) { e.constructor.name }",
            "TypeError",
        ),
        (
            "BigInt64Array.of(1n, 2n, 3n).map(x => x * x).join() + BigInt64Array.of(5n, 6n).reduce((s, x) => s + x, 0n)",
            "1,4,911",
        ),
        (
            "try { BigInt64Array.of(1n, 2n).map((x, i) => i ? x : 5); } catch (e) { e.constructor.name }",
            "TypeError",
        ),
        (
            "const t = Int32Array.from(a); t.forEach((x, i) => { log.push(x); t[i + 1] *= 2; }); log.join()",
            "1,4,6,8,10",
        ),
        (
            "const t = Int32Array.from(a); t.forEach((x, i) => { log.push(x); if (i === 2) t.buffer.transfer(); }); log.join() + t.length",
            "1,2,3,,0",
        ),
        (
            "const b = new ArrayBuffer(8, { maxByteLength: 16 }); const t = new Uint16Array(b); t.map((x, i) => { log.push(x); if (i === 1) b.resize(4); return i; }).join() + log.join()",
            "0,1,2,30,0,,",
        ),
        (
            "const t = Float64Array.from(a); [t.every(x => x < 9), t.every(x => x < 3), t.some(x => x > 3), t.some(x => x > 9), t.find(x => x > 2), t.findIndex(x => x > 9), t.findLast(x => x < 4), t.findLastIndex(x => x < 4), t.filter(x => x % 2).join('+'), t.reduce((s, x) => s + x), t.reduceRight((s, x) => s + '' + x)].join()",
            "true,false,true,false,3,-1,3,2,1+3+5,15,54321",
        ),
        (
            "try { Int8Array.from(a).forEach((x, i) => { log.push(x); if (i) throw 'stop'; }); } catch (e) { log.push(e); } log.join()",
            "1,2,stop",
        ),
    ]);
}
