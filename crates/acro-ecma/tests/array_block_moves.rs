//! unshift and splice move the elements of an ordinary array in one block.

use acro_ecma::{Limits, Runtime};

fn text(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

/// An object that is only like an array takes the general way, which has to give the same as the
/// block move for every place and count.
#[test]
fn agrees_with_the_general_algorithm() {
    let source = "
        const show = a => a.length + ':' + Array.from(a, (x, i) => i in a ? String(x) : '-').join();
        const make = (n, slow) => {
            const a = Array.from({ length: n }, (_, i) => i);
            if (n > 3) delete a[2];
            return slow ? Object.assign(Object.create(Array.prototype), a, { length: n }) : a;
        };
        const bad = [];
        for (let n = 0; n < 8; n++) for (let items = 0; items < 5; items++) {
            const more = ['a', 'b', undefined, 'd', 'e'].slice(0, items);
            const fast = make(n), slow = make(n, true);
            const got = fast.unshift(...more), want = slow.unshift(...more);
            if (got !== want || show(fast) !== show(slow)) bad.push(['unshift', n, items, show(fast), show(slow)]);
            for (let start = 0; start <= n; start++) for (let gone = 0; gone <= n - start; gone++) {
                const fast = make(n), slow = make(n, true);
                const got = show(fast.splice(start, gone, ...more)), want = show(slow.splice(start, gone, ...more));
                if (got !== want || show(fast) !== show(slow)) bad.push([n, start, gone, items, show(fast), show(slow), got, want]);
            }
        }
        bad.length ? JSON.stringify(bad.slice(0, 3)) : 'same'";
    assert_eq!(text(source), "same");
}

#[test]
fn arrays_that_are_not_ordinary() {
    for (source, expected) in [
        (
            "const a = Object.freeze([1, 2]); try { a.unshift(0); } catch (e) { e.constructor.name + a }",
            "TypeError1,2",
        ),
        (
            "const a = Object.preventExtensions([1, 2]); try { a.unshift(0); } catch (e) { e.constructor.name + a }",
            "TypeError1,2",
        ),
        (
            "const a = [1, 2]; Object.defineProperty(a, 'length', { writable: false }); try { a.splice(0, 1); } catch (e) { e.constructor.name + a }",
            "TypeError2,",
        ),
        (
            "const a = [1, , 3]; Array.prototype[1] = 'p'; const r = a.unshift(0) + a.join(); delete Array.prototype[1]; r",
            "40,1,p,3",
        ),
        (
            "const a = [1, 2, 3], log = []; Object.defineProperty(a, 1, { get: () => 'g', set: v => log.push(v), configurable: true }); a.unshift(0); log.join() + '|' + a.join()",
            "1|0,g,g,3",
        ),
        (
            "class A extends Array {} const a = A.of(1, 2, 3); a.unshift(0); a.splice(1, 1, 8, 9) instanceof A && a.join()",
            "0,8,9,2,3",
        ),
        (
            "const a = [1, 2, 3]; a.name = 'n'; a.unshift(0); a.splice(1, 2); a.join() + a.name + a.length",
            "0,3n2",
        ),
        (
            "const a = [1, 2, 3, 4]; a.constructor = { [Symbol.species]: function () { a.length = 1; return []; } }; a.splice(0, 2, 'x'); a.length + ':' + (1 in a) + a[0]",
            "3:falsex",
        ),
        (
            "const a = []; for (let i = 0; i < 5000; i++) a.unshift(i); a.length + ':' + a[0] + a[4999]",
            "5000:49990",
        ),
        (
            "const a = Array.from({ length: 5000 }, (_, i) => ({ i })); while (a.length > 10) a.splice(5, 1, ...(a.length % 7 ? [] : [])); a.map(o => o.i).join()",
            "0,1,2,3,4,4995,4996,4997,4998,4999",
        ),
    ] {
        assert_eq!(text(source), expected, "{source}");
    }
}
