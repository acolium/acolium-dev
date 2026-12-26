//! Reads that take a short way: methods of primitives, keys of `for-in`, and typed arrays.

use acro_ecma::{Limits, Runtime};

fn eval(code: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    match runtime.eval(code) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("{error:?}"),
    }
}

#[test]
fn a_cached_method_of_a_primitive_follows_its_prototype() {
    let code = r#"
        const out = [];
        for (let i = 0; i < 4; i++) {
            if (i === 2) String.prototype.at = () => "mine";
            out.push("xyz".at(1));
        }
        for (const value of ["ab", 12, { at() { return "own"; } }, [7]]) {
            try { out.push(value.at(0)); } catch (error) { out.push(error.name); }
        }
        Object.defineProperty(String.prototype, "kind", { get() { "use strict"; return typeof this; } });
        for (let i = 0; i < 2; i++) out.push("s".kind, "s".absent);
        out.join()
    "#;
    assert_eq!(
        eval(code),
        "y,y,mine,mine,mine,TypeError,own,7,string,,string,"
    );
}

#[test]
fn for_in_skips_what_was_deleted_and_lists_what_is_inherited() {
    let code = r#"
        const out = [];
        const list = (object, visit) => {
            const keys = [];
            for (const key in object) { keys.push(typeof key === "string" ? key : typeof key); if (visit) visit(object, key); }
            out.push(keys.join(""));
        };
        list({ b: 1, a: 2, 3: 1, 1: 1 });
        list({ a: 1, b: 2, c: 3, 5: 1, 7: 1 }, (o) => { delete o[7]; delete o.b; o.z = 1; });
        list({ a: 1, b: 2 }, (o, key) => { if (key === "a") { delete o.b; Object.setPrototypeOf(o, { b: 9 }); } });
        list([1, 2, 3], (a) => a.pop());
        list(Object.create({ p: 1, q: 2 }, { p: { value: 1 }, r: { value: 1, enumerable: true } }));
        Object.prototype.z = 1; list({ y: 1 }); delete Object.prototype.z; list({ y: 1 });
        const many = {}; for (let i = 0; i < 100; i++) many["k" + i] = i;
        let sum = 0; for (const key in many) { sum += many[key]; delete many["k" + (many[key] + 1)]; }
        out.push(sum);
        out.join()
    "#;
    assert_eq!(eval(code), "13ba,5ac,ab,01,rq,yz,y,2450");
}

#[test]
fn a_typed_array_reads_and_writes_only_its_window() {
    let code = r#"
        const buffer = new ArrayBuffer(16, { maxByteLength: 32 });
        const fixed = new Uint16Array(buffer, 4, 4), tracking = new Uint16Array(buffer, 4);
        tracking[5] = 7; fixed[3] = 9; fixed[4] = 1; fixed[-1] = 1;
        const out = [fixed[3], tracking[5], fixed[4], fixed[-1]];
        buffer.resize(10); fixed[0] = 5;
        out.push(fixed[0], tracking[2]);
        buffer.resize(32); out.push(fixed[0], fixed[3], tracking[13]);
        buffer.transfer(); fixed[0] = 1; out.push(fixed[0]);
        const clamped = new Uint8ClampedArray(1), bytes = new Int8Array(1), floats = new Float32Array(1);
        for (const value of [2.5, 300, -1e10, NaN, "7"]) { clamped[0] = value; bytes[0] = value; floats[0] = value; out.push(clamped[0], bytes[0], floats[0]); }
        const big = new BigInt64Array(1); big[0] = -5n;
        try { big[0] = 1; } catch (error) { out.push(error.name); }
        out.push(big[0]); out.join()
    "#;
    assert_eq!(
        eval(code),
        "9,7,,,,0,0,0,0,,2,2,2.5,255,44,300,0,0,-10000000000,0,0,NaN,7,7,7,TypeError,-5"
    );
}
