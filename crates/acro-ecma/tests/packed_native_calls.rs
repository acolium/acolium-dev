//! Fast native Array.prototype.push/pop must retain all observable generic fallbacks.

use acro_ecma::{Completion, Limits, Runtime};

fn passes(source: &str) {
    assert_eq!(
        Runtime::new(Limits::default())
            .expect("runtime")
            .eval(source)
            .expect("evaluation"),
        Completion::Bool(true),
    );
}

#[test]
fn repeated_builtin_push_and_pop_match_array_semantics() {
    passes(
        r#"
        const a = [];
        for (let i = 0; i < 3000; i++) {
            if (a.push(i) !== i + 1) throw Error('push length');
        }
        let sum = 0;
        for (let i = 0; i < a.length; i++) sum += a[i];
        const last = a.pop();
        const previous = a.pop();
        sum === 4498500 && last === 2999 && previous === 2998 &&
        a.length === 2998 && a[2998] === undefined
        "#,
    );
}

#[test]
fn changed_method_and_generic_receiver_remain_observable() {
    passes(
        r#"
        const a = [];
        let calls = 0;
        const nativePush = a.push;
        a.push = function(x) { calls++; return x * 10; };
        const replacement = a.push(7);
        delete a.push;
        const actual = a.push(9);
        const other = { length: 0 };
        const generic = nativePush.call(other, 12);
        replacement === 70 && calls === 1 && actual === 1 &&
        a[0] === 9 && other[0] === 12 && other.length === 1 && generic === 1
        "#,
    );
}

#[test]
fn nonwritable_length_and_sparse_holes_take_generic_paths() {
    passes(
        r#"
        const fixed = [1];
        Object.defineProperty(fixed, 'length', { writable: false });
        let refused = false;
        try { fixed.push(2); } catch (e) { refused = e instanceof TypeError; }
        const sparse = [];
        sparse.length = 3;
        sparse[2] = 17;
        const popped = sparse.pop();
        const missing = sparse.pop();
        refused && fixed.length === 1 && fixed[0] === 1 &&
        popped === 17 && missing === undefined && sparse.length === 1
        "#,
    );
}

#[test]
fn custom_prototype_setter_cannot_be_bypassed() {
    passes(
        r#"
        let observed = 0;
        const proto = Object.create(Array.prototype);
        Object.defineProperty(proto, '0', {
            set(value) { observed += value; },
            configurable: true
        });
        const a = [];
        Object.setPrototypeOf(a, proto);
        const result = a.push(11);
        result === 1 && a.length === 1 && !Object.prototype.hasOwnProperty.call(a, '0') &&
        observed === 11
        "#,
    );
}

#[test]
fn indexed_accessor_is_not_treated_as_packed_storage() {
    passes(
        r#"
        const a = [3];
        let reads = 0;
        Object.defineProperty(a, '0', {
            get() { reads++; return 29; },
            configurable: true
        });
        const result = a.pop();
        result === 29 && reads === 1 && a.length === 0 &&
        !Object.prototype.hasOwnProperty.call(a, '0')
        "#,
    );
}
