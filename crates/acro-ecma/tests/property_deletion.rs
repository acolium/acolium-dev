//! Deleting named properties: its cost, and what the object looks like afterwards.

use acro_ecma::{Limits, Runtime};

fn text(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

/// Each deletion costs the same however many properties remain. With a cost for each of them,
/// this would take minutes.
#[test]
fn a_large_object_is_emptied_quickly() {
    for order in ["i", "59999 - i", "(i * 7919) % 60000"] {
        let source = format!(
            "const d = {{}};
             for (let i = 0; i < 60000; i++) d['k' + i] = i;
             for (let i = 0; i < 60000; i++) {{ const n = {order}; if (d['k' + n] !== n || !delete d['k' + n] || 'k' + n in d) throw n; }}
             for (let i = 0; i < 60000; i++) {{ d['again' + i] = i; delete d['again' + i]; }}
             Object.keys(d).length"
        );
        assert_eq!(text(&source), "0", "{order}");
    }
}

#[test]
fn the_rest_keeps_its_order_and_attributes() {
    let source = "
        const log = [];
        const seen = o => log.push(Object.keys(o).join('') + JSON.stringify(o));
        const o = { a: 1, b: 2, c: 3 };
        delete o.c; seen(o); o.c = 4; seen(o); delete o.b; seen(o); o.b = 5; seen(o);
        delete o.b; delete o.c; delete o.a; seen(o); o.a = 6; seen(o);
        const f = function () {}; const g = function () {};
        delete f.name; log.push(Object.getOwnPropertyNames(f).join() + g.name + f.name);
        const p = {}; for (let i = 0; i < 100; i++) p['n' + i] = i;
        Object.defineProperty(p, 'n50', { enumerable: false });
        for (let i = 0; i < 100; i++) if (i % 9) delete p['n' + i];
        seen(p); p.n1 = 'new'; seen(p);
        const met = []; for (const key in p) { met.push(key); delete p[key]; delete p.n1; p['more' + key] = 1; }
        log.push(met.join());
        class A { get x() { return 1 } } class B extends A {}
        const b = new B(); const read = () => b.x + '';
        read(); Object.defineProperty(B.prototype, 'x', { value: 2, configurable: true }); log.push(read());
        delete B.prototype.x; log.push(read()); delete A.prototype.x; log.push(read());
        log.join('\\n')";
    let expected = "ab{\"a\":1,\"b\":2}
abc{\"a\":1,\"b\":2,\"c\":4}
ac{\"a\":1,\"c\":4}
acb{\"a\":1,\"c\":4,\"b\":5}
{}
a{\"a\":6}
length,prototypeg
n0n9n18n27n36n45n54n63n72n81n90n99{\"n0\":0,\"n9\":9,\"n18\":18,\"n27\":27,\"n36\":36,\"n45\":45,\"n54\":54,\"n63\":63,\"n72\":72,\"n81\":81,\"n90\":90,\"n99\":99}
n0n9n18n27n36n45n54n63n72n81n90n99n1{\"n0\":0,\"n9\":9,\"n18\":18,\"n27\":27,\"n36\":36,\"n45\":45,\"n54\":54,\"n63\":63,\"n72\":72,\"n81\":81,\"n90\":90,\"n99\":99,\"n1\":\"new\"}
n0,n9,n18,n27,n36,n45,n54,n63,n72,n81,n90,n99
2
1
undefined";
    assert_eq!(text(source), expected);
}
