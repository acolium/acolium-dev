//! The default order of a sort is that of the code units, and equal texts keep their order.

use acro_ecma::{Limits, Runtime};

#[test]
fn code_unit_order() {
    let source = "
        let seed = 11; const random = n => (seed = seed * 48271 % 2147483647) % n;
        const letters = ['', '\\0', 'a', 'b', '\\u00ff', '\\u0100', '\\ud83d', '\\ude00', '\\uffff'];
        const order = (p, q) => { p = String(p); q = String(q);
            for (let i = 0; i < p.length && i < q.length; i++) if (p.charCodeAt(i) !== q.charCodeAt(i)) return p.charCodeAt(i) - q.charCodeAt(i);
            return p.length - q.length; };
        const bad = [];
        for (const kinds of [5, 9]) for (const most of [3, 7, 9, 14]) for (const other of [false, true]) {
            const list = Array.from({ length: 300 }, () => {
                let text = ''; for (let n = random(most + 1); n > 0; n--) text += letters[random(kinds)];
                return other && random(3) === 0 ? [random(50), null, true, -1.5, { toString: () => text }][random(5)] : text;
            });
            const byHand = [...list].sort(order), own = [...list].sort();
            if (!byHand.every((value, i) => value === own[i])) bad.push([kinds, most, other]);
        }
        const ropes = [3, 1, 2].map(n => 'x'.repeat(100) + n + 'y'.repeat(100)).sort().map(t => t[100]).join('');
        const holes = [undefined, 'b', , 'a', undefined].sort();
        JSON.stringify(bad) + ropes + holes.length + (4 in holes) + holes.slice(0, 2)
            + [10, 9, 1, -1, 80].sort() + [1n, 2n ** 64n, 'x'].sort()";
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let text = runtime.eval(source).map(|value| value.to_js_string());
    assert_eq!(
        text.as_deref().ok(),
        Some("[]1235falsea,b-1,1,10,80,91,18446744073709551616,x"),
        "{text:?}"
    );
}
