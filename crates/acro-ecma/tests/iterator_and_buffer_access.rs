//! Which properties built-ins read and which iterators they close.

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("threw {error}"),
    }
}

#[test]
fn group_by_closes_the_iterator_when_a_key_fails() {
    for (call, expected) in [
        ("Object.groupBy(items, () => { throw 'own'; })", "own,1"),
        ("Map.groupBy(items, () => { throw 'own'; })", "own,1"),
        (
            "Object.groupBy(items, () => ({ toString() { throw 'own'; } }))",
            "own,1",
        ),
    ] {
        let source = format!(
            "let closed = 0; let caught;
             const items = {{ [Symbol.iterator]: () => ({{
                 next: () => ({{ value: 1, done: false }}),
                 return() {{ closed++; throw 'close'; }},
             }}) }};
             try {{ {call}; }} catch (error) {{ caught = error; }}
             [caught, closed].join()"
        );
        assert_eq!(eval(&source), expected, "{call}");
    }
}

#[test]
fn dropped_results_and_a_single_element_are_not_read() {
    let source = "const read = []; let count = 0;
        const iterator = Iterator.from({ next: () => {
            const n = ++count;
            return { done: false, get value() { read.push(n); return n; } };
        } });
        iterator.drop(2).next(); read.join()";
    assert_eq!(eval(source), "3");
    let source = "let reads = 0;
        Array.prototype.sort.call({ length: 1, get 0() { reads++; } }); reads";
    assert_eq!(eval(source), "0");
}

#[test]
fn a_view_out_of_bounds_is_empty() {
    let source = "const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const fixed = new DataView(buffer, 1, 2), auto = new DataView(buffer, 1);
        const state = () => [fixed.byteOffset, fixed.byteLength, auto.byteOffset, auto.byteLength];
        const seen = [state()];
        for (const length of [2, 0, 8]) { buffer.resize(length); seen.push(state()); }
        buffer.transfer(); seen.push(state());
        let error; try { auto.getInt8(0); } catch (thrown) { error = thrown.name; }
        seen.join('|') + '|' + error";
    assert_eq!(
        eval(source),
        "1,2,1,3|0,0,1,1|0,0,0,0|1,2,1,7|0,0,0,0|TypeError"
    );
}

#[test]
fn a_dropped_result_that_a_generator_passes_on_is_not_read() {
    let source = "const read = []; let count = 0;
        const inner = { [Symbol.iterator]: () => ({ next: () => {
            const n = ++count;
            return { done: n > 4, get value() { read.push(n); return n; } };
        } }) };
        function* outer() { yield* inner; }
        const values = [];
        for (const value of outer().drop(2)) values.push(value);
        read.join() + '|' + values.join()";
    assert_eq!(eval(source), "3,4,5|3,4");
}
