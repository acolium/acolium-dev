//! The iterators of the built-ins, stepped by `for-of` without result objects and by script with
//! them.

use acro_ecma::{Limits, Runtime};

fn eval(code: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    match runtime.eval(code) {
        Ok(value) => value.to_js_string(),
        Err(error) => format!("{error:?}"),
    }
}

#[test]
fn next_accepts_only_iterators_of_its_own_kind() {
    let code = r#"
        const make = {
            array: () => [7].values(),
            map: () => new Map([[1, 2]]).values(),
            set: () => new Set([5]).values(),
            string: () => "ab"[Symbol.iterator](),
        };
        const out = [];
        for (const from in make) for (const on in make) {
            const next = Object.getPrototypeOf(make[from]()).next;
            try { out.push(String(next.call(make[on]()).value)); }
            catch (error) { out.push(error.name === "TypeError" ? "-" : error.name); }
        }
        for (const from in make) {
            const next = Object.getPrototypeOf(make[from]()).next;
            try { next.call(Object.create(make[from]())); out.push("inherited"); }
            catch (error) { out.push(error.name === "TypeError" ? "-" : error.name); }
        }
        out.join(" ")
    "#;
    assert_eq!(eval(code), "7 - - - - 2 - - - - 5 - - - - a - - - -");
}

#[test]
fn a_replaced_next_is_called() {
    let code = r#"
        const proto = Object.getPrototypeOf([][Symbol.iterator]());
        const original = proto.next;
        let calls = 0;
        proto.next = function () { calls++; return original.call(this); };
        let sum = 0;
        for (const value of [1, 2, 3]) sum += value;
        const [a, b] = [4, 5];
        const spread = [...[6, 7]];
        proto.next = original;
        for (const value of [1, 2, 3]) sum += value;
        [sum, a, b, spread.length, calls].join()
    "#;
    // Four steps of the loop, two of the pattern and three of the spread.
    assert_eq!(eval(code), "12,4,5,2,9");
}

#[test]
fn a_walk_sees_changes_and_getters() {
    let code = r#"
        const out = [];
        const list = [1, 2];
        for (const value of list) { out.push(value); if (list.length < 5) list.push(value * 10); }
        const map = new Map([[1, "a"], [2, "b"]]);
        for (const [key, value] of map) { out.push(key + value); map.delete(2); if (key < 4) map.set(key + 3, "c"); }
        const like = { get length() { out.push("length"); return 1; }, get 0() { let junk = []; for (let i = 0; i < 2000; i++) junk.push({}); return "zero"; } };
        for (const entry of { [Symbol.iterator]: () => Array.prototype.entries.call(like) }) out.push(entry.join(":"));
        for (const part of "a\u{1F600}\uD83D") out.push(part.length);
        out.join()
    "#;
    assert_eq!(eval(code), "1,2,10,20,100,1a,4c,length,0:zero,length,1,2,1");
}

#[test]
fn a_generator_steps_like_its_next() {
    let code = r#"
        function* inner() { try { yield 1; yield 2; } finally { out.push("closed"); } }
        function* outer() { yield* inner(); yield* { [Symbol.iterator]() { let n = 0; return { next: () => ({ get value() { out.push("get"); return n; }, done: n++ > 1 }) }; } }; return 9; }
        const out = [];
        for (const value of outer()) out.push(value);
        for (const value of inner()) { out.push(value); break; }
        const [first] = outer();
        out.push(first);
        const self = (function* () { try { for (const value of self) out.push(value); } catch (error) { out.push(error.name); } })();
        self.next();
        const tdz = (function* () { try { yield 0; later; } catch (error) { yield error.name; } let later; })();
        out.push(...tdz);
        const last = outer(); let step; while (!(step = last.next()).done); out.push(step.value);
        out.join()
    "#;
    assert_eq!(
        eval(code),
        "1,2,closed,get,1,get,2,get,1,closed,closed,1,TypeError,0,ReferenceError,closed,get,9"
    );
}

#[test]
fn an_endless_nesting_of_iterators_is_a_range_error() {
    let code = r#"
        let depth = 0;
        const like = { get length() { depth++; for (const value of iterable) ; return 0; } };
        const iterable = { [Symbol.iterator]: () => Array.prototype.values.call(like) };
        let name = "none";
        try { for (const value of iterable) ; } catch (error) { name = error.name; }
        name + (depth > 10)
    "#;
    assert_eq!(eval(code), "RangeErrortrue");
}
