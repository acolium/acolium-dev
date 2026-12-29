//! The typed array operations that work on whole words of a buffer: every type and offset gives
//! what a loop over the elements gives, and nothing outside the view changes.

use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    match runtime.eval(source) {
        Ok(Completion::String(text)) => text,
        other => format!("{other:?}"),
    }
}

const TYPES: &str = "const types = [Int8Array, Uint8Array, Uint8ClampedArray, Int16Array,
    Uint16Array, Int32Array, Uint32Array, Float32Array, Float64Array, BigInt64Array,
    BigUint64Array];
    const value = (T, n) => T.name.startsWith('Big') ? BigInt(n) : n;
    const make = (T, offset, length, Buffer = ArrayBuffer) => {
        const size = T.BYTES_PER_ELEMENT;
        const buffer = new Buffer((offset + length) * size + 9);
        const bytes = new Uint8Array(buffer);
        for (let i = 0; i < bytes.length; i++) bytes[i] = i * 37 + 11 & 63;
        return new T(buffer, offset * size, length);
    };
    const dump = a => { let s = ''; for (const b of new Uint8Array(a.buffer)) s += b + ' '; return s; };
    const same = (x, y, what) => { if (x !== y) throw new Error(what + ': ' + x + ' / ' + y); };";

#[test]
fn copies_fills_and_reversals_equal_a_loop() {
    let source = format!(
        "{TYPES}
        for (const Buffer of [ArrayBuffer, SharedArrayBuffer])
        for (const T of types) for (let offset = 0; offset < 5; offset++)
        for (const length of [0, 1, 2, 3, 7, 8, 9, 17]) {{
            const name = T.name + ' ' + offset + ' ' + length;
            for (const [to, from, count] of [[0, 1, length], [1, 0, length], [0, 3, 2], [5, 1, 9],
                    [2, 2, 4], [0, 0, length]]) {{
                const a = make(T, offset, length, Buffer), b = make(T, offset, length, Buffer);
                const old = []; for (let i = 0; i < length; i++) old[i] = b[i];
                a.copyWithin(to, from, from + count);
                for (let i = 0; i < count; i++)
                    if (from + i < length && to + i < length) b[to + i] = old[from + i];
                same(dump(a), dump(b), name + ' copyWithin ' + to + from + count);
            }}
            for (const [start, end] of [[0, length], [1, length - 1], [2, 3], [3, 12]]) {{
                const a = make(T, offset, length, Buffer), b = make(T, offset, length, Buffer);
                a.fill(value(T, 9), start, end);
                for (let i = start; i < (end < 0 ? length + end : end) && i < length; i++)
                    b[i] = value(T, 9);
                same(dump(a), dump(b), name + ' fill ' + start + end);
            }}
            const a = make(T, offset, length, Buffer), b = make(T, offset, length, Buffer);
            a.reverse();
            const old = Array.from(b); for (let i = 0; i < length; i++) b[length - 1 - i] = old[i];
            same(dump(a), dump(b), name + ' reverse');
            same(b.toReversed().join(), old.join(), name + ' toReversed');
            same(b.slice(1).join(), Array.from(b).slice(1).join(), name + ' slice');
            same([...b].join(), b.join(), name + ' spread');
            b.toSorted().forEach((x, i, s) => {{ if (i && s[i - 1] > x) throw new Error(name); }});
            same(dump(b.toSorted()), dump(new T(Array.from(b).sort((x, y) => x < y ? -1 : x > y ? 1 : 0))),
                name + ' toSorted');
            for (let i = 0; i < length; i++) {{
                same(b.indexOf(b[i]), Array.from(b).indexOf(b[i]), name + ' indexOf');
                same(b.lastIndexOf(b[i]), Array.from(b).lastIndexOf(b[i]), name + ' lastIndexOf');
                if (!b.includes(b[i], i)) throw new Error(name + ' includes');
            }}
        }}
        'done'"
    );
    assert_eq!(eval(&source), "done");
}

#[test]
fn conversions_between_types_equal_a_loop() {
    let source = format!(
        "{TYPES}
        const numbers = [0, -0, 1.5, -1, 127.5, 128, 255.5, 256, -129, 40000, 65536, 3e9, -3e9, 1e20,
            NaN, Infinity, -Infinity, 0.1, 16777217];
        const list = T => T.name.startsWith('Big')
            ? [0n, 1n, -1n, 2n ** 63n, 2n ** 64n - 1n, -(2n ** 70n)] : numbers;
        for (const T of types) for (const U of types) {{
            if (T.name.startsWith('Big') !== U.name.startsWith('Big')) continue;
            const from = new T(list(T)), loop = new U(from.length);
            for (let i = 0; i < from.length; i++) loop[i] = from[i];
            const set = new U(from.length + 2); set.set(from, 1);
            for (const got of [new U(from), set.subarray(1, -1), U.from(from), new U(Array.from(from))])
                for (let i = 0; i < from.length; i++)
                    if (!Object.is(got[i], loop[i]))
                        throw new Error([T.name, U.name, i, got[i], loop[i]].join());
        }}
        'done'"
    );
    assert_eq!(eval(&source), "done");
}

#[test]
fn numbers_are_sorted_and_searched_by_the_rules_of_their_type() {
    assert_eq!(
        eval(
            "const a = new Float64Array([3, NaN, -0, 0, -1, -Infinity, 0, -0, NaN, 1e300]);
             const show = v => Object.is(v, -0) ? '-0' : String(v);
             const r = [Array.from(a.toSorted(), show).join(), a.indexOf(NaN), a.includes(NaN),
               a.lastIndexOf(NaN), a.indexOf(0), a.lastIndexOf(-0), a.indexOf('3'), a.includes(undefined),
               new Float32Array([0.1]).indexOf(0.1), new Uint8Array([1]).indexOf(257),
               new BigInt64Array([5n, -3n, 2n]).sort().join(),
               new BigUint64Array([5n, -3n, 2n]).sort().join()];
             r.join(' ')"
        ),
        "-Infinity,-1,-0,-0,0,0,3,1e+300,NaN,NaN -1 true -1 2 7 -1 false -1 -1 -3,2,5 \
         2,5,18446744073709551613"
    );
}

#[test]
fn elements_that_run_script_are_stored_one_by_one() {
    assert_eq!(
        eval(
            "const a = new Uint8Array(6), log = [];
             const source = [1, 2, '3', { valueOf() { log.push(a.join('')); source[5] = 9; return 4; } }, 5, 6];
             a.set(source);
             const b = new Uint8Array({ length: 3, 0: 7, get 1() { return a[0]; }, 2: true });
             [a, b, log].join(' ')"
        ),
        "1,2,3,4,5,9 7,1,1 123000"
    );
}

#[test]
fn a_loop_sees_what_its_body_does_to_the_buffer() {
    assert_eq!(
        eval(
            "const buffer = new ArrayBuffer(4, { maxByteLength: 8 }), a = new Uint8Array(buffer);
             const seen = [];
             for (const x of a) { seen.push(x); a[seen.length] = seen.length * 2;
               if (seen.length === 2) buffer.resize(6); }
             let error; try { for (const x of a) buffer.transfer(); } catch (e) { error = e.name; }
             seen.join() + ' ' + error"
        ),
        "0,2,4,6,8,10 TypeError"
    );
}

#[test]
fn an_argument_may_make_the_buffer_smaller() {
    assert_eq!(
        eval(
            "for (const TA of [Uint8Array, Int16Array, Float64Array])
             for (let size = 0; size <= 4; size++) for (let start = 0; start <= 4; start++) {
               const width = TA.BYTES_PER_ELEMENT;
               const buffer = new ArrayBuffer(4 * width, { maxByteLength: 4 * width });
               const array = new TA(buffer).fill(7);
               const shrink = { valueOf() { buffer.resize(size * width); return start; } };
               const expected = Array.from({ length: 4 - start }, (_, i) => start + i < size ? 7 : 0);
               const found = array.slice(shrink);
               if (found.join() !== expected.join()) throw new Error([TA.name, size, start, found]);
               if (array.length !== size) throw new Error('length');
               array.copyWithin(shrink, 1); array.fill(9, shrink); array.subarray(shrink);
             }
             'done'"
        ),
        "done"
    );
}
