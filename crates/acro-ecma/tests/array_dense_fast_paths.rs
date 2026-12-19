//! Dense-array fast paths are valid only for an existing own data element.
//! Indexed accessors, holes, proxies and generic array-like length getters
//! must keep observable ECMAScript property operations.

use acro_ecma::{Completion, Limits, Runtime};

fn check(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    assert_eq!(
        runtime.eval(script).expect("evaluate"),
        Completion::Bool(true)
    );
}

#[test]
fn packed_array_read_write_push_and_length() {
    check(
        r#"
        const a = [1, 2, 3];
        a[1] = 9;
        a.push(4, 5);
        a[0] === 1 && a[1] === 9 && a[4] === 5 && a.length === 5
    "#,
    );
}

#[test]
fn ordinary_object_numeric_properties_remain_correct() {
    check(
        r#"
        const obj = { 0: 3, 1: 5 };
        obj[0] = 11;
        obj[2] = 7;
        obj[0] === 11 && obj[1] === 5 && obj[2] === 7
    "#,
    );
}

#[test]
fn holes_still_observe_inherited_indexed_accessors() {
    check(
        r#"
        let read = 0, written = 0;
        const parent = Object.create(Array.prototype);
        Object.defineProperty(parent, '1', {
            get() { read++; return 71; },
            set(value) { written = value; }, configurable: true
        });
        const a = [4, , 6];
        Object.setPrototypeOf(a, parent);
        const value = a[1];
        a[1] = 31;
        value === 71 && read === 1 && written === 31 && !a.hasOwnProperty('1')
    "#,
    );
}

#[test]
fn named_index_descriptor_is_not_a_dense_data_slot() {
    check(
        r#"
        let reads = 0, written = 0;
        const a = [10];
        Object.defineProperty(a, '0', {
            get() { reads++; return 14; },
            set(value) { written = value; }, configurable: true
        });
        const value = a[0];
        a[0] = 27;
        value === 14 && reads === 1 && written === 27 && a.length === 1
    "#,
    );
}

#[test]
fn proxy_indexed_get_and_set_traps_remain_observable() {
    check(
        r#"
        let reads = 0, writes = 0;
        const target = [8];
        const proxy = new Proxy(target, {
            get(obj, key, receiver) {
                if (key === '0') reads++;
                return Reflect.get(obj, key, receiver);
            },
            set(obj, key, value, receiver) {
                if (key === '0') writes++;
                return Reflect.set(obj, key, value, receiver);
            }
        });
        const value = proxy[0];
        proxy[0] = 17;
        value === 8 && target[0] === 17 && reads === 1 && writes === 1
    "#,
    );
}

#[test]
fn push_on_proxy_array_still_observes_length_and_set_traps() {
    check(
        r#"
        let lengthReads = 0, indexedWrites = 0;
        const target = [];
        const proxy = new Proxy(target, {
            get(obj, key, receiver) {
                if (key === 'length') lengthReads++;
                return Reflect.get(obj, key, receiver);
            },
            set(obj, key, value, receiver) {
                if (key === '0') indexedWrites++;
                return Reflect.set(obj, key, value, receiver);
            }
        });
        Array.prototype.push.call(proxy, 12);
        lengthReads >= 1 && indexedWrites === 1 && target[0] === 12 && target.length === 1
    "#,
    );
}

#[test]
fn array_push_on_generic_array_like_still_reads_length_getter() {
    check(
        r#"
        let reads = 0, length = 0;
        const obj = {
            get length() { reads++; return length; },
            set length(value) { length = value; }
        };
        Array.prototype.push.call(obj, 11);
        reads === 1 && length === 1 && obj[0] === 11
    "#,
    );
}

#[test]
fn read_only_array_length_still_refuses_push() {
    check(
        r#"
        const a = [1];
        Object.defineProperty(a, 'length', { writable: false });
        let threw = false;
        try { a.push(2); } catch (e) { threw = e.name === 'TypeError'; }
        threw && a.length === 1 && a[0] === 1
    "#,
    );
}

#[test]
fn repeated_packed_appends_keep_values_and_length() {
    check(
        r#"
        const array = [];
        for (let i = 0; i < 2048; i++) array.push(i);
        array.length === 2048 && array[0] === 0 &&
            array[255] === 255 && array[1023] === 1023 &&
            array[2047] === 2047
    "#,
    );
}

#[test]
fn adding_inherited_indexed_setter_after_fast_push_invalidates_guard() {
    check(
        r#"
        const array = [];
        array.push(12);
        let observed = 0;
        Object.defineProperty(Array.prototype, '1', {
            set(value) { observed = value; }, configurable: true
        });
        const returned = array.push(27);
        returned === 2 && observed === 27 &&
            !Object.prototype.hasOwnProperty.call(array, '1') && array.length === 2
    "#,
    );
}

#[test]
fn object_prototype_indexed_setter_disables_fast_append() {
    check(
        r#"
        let observed = 0;
        Object.defineProperty(Object.prototype, '0', {
            set(value) { observed = value; }, configurable: true
        });
        const array = [];
        const length = array.push(43);
        observed === 43 && length === 1 && array.length === 1 &&
            !Object.prototype.hasOwnProperty.call(array, '0')
    "#,
    );
}

#[test]
fn non_extensible_array_rejects_packed_append() {
    check(
        r#"
        const array = [1];
        Object.preventExtensions(array);
        let threw = false;
        try { array.push(2); } catch (e) { threw = e.name === 'TypeError'; }
        threw && array.length === 1 && array[0] === 1
    "#,
    );
}

#[test]
fn zero_argument_push_still_sets_length() {
    check(
        r#"
        const array = [];
        Object.defineProperty(array, 'length', { writable: false });
        let threw = false;
        try { array.push(); } catch (e) { threw = e.name === 'TypeError'; }
        threw && array.length === 0
    "#,
    );
}

#[test]
fn packed_array_pop_releases_last_index_and_reuses_space() {
    check(
        r#"
        const a = [];
        for (let i = 0; i < 100; i++) a.push(i);
        const last = a.pop();
        const previous = a.pop();
        a.push(999);
        last === 99 && previous === 98 && a.length === 99 &&
            a[97] === 97 && a[98] === 999 &&
            !Object.prototype.hasOwnProperty.call(a, '99')
    "#,
    );
}

#[test]
fn pop_trailing_hole_observes_inherited_getter() {
    check(
        r#"
        let reads = 0;
        Object.defineProperty(Array.prototype, '1', {
            get() { reads++; return 77; }, configurable: true
        });
        const a = [10, ,];
        const value = a.pop();
        value === 77 && reads === 1 && a.length === 1 && a[0] === 10
    "#,
    );
}

#[test]
fn pop_nonconfigurable_element_still_throws() {
    check(
        r#"
        const a = [7];
        Object.defineProperty(a, '0', { configurable: false });
        let threw = false;
        try { a.pop(); } catch (e) { threw = e.name === 'TypeError'; }
        threw && a.length === 1 && a[0] === 7
    "#,
    );
}

#[test]
fn pop_read_only_length_preserves_partial_effects() {
    check(
        r#"
        const a = [5];
        Object.defineProperty(a, 'length', { writable: false });
        let threw = false;
        try { a.pop(); } catch (e) { threw = e.name === 'TypeError'; }
        threw && a.length === 1 && !Object.prototype.hasOwnProperty.call(a, '0')
    "#,
    );
}

#[test]
fn pop_proxy_still_invokes_get_and_delete_traps() {
    check(
        r#"
        let reads = 0, deletes = 0;
        const target = [42];
        const proxy = new Proxy(target, {
            get(obj, key, receiver) {
                if (key === '0') reads++;
                return Reflect.get(obj, key, receiver);
            },
            deleteProperty(obj, key) {
                if (key === '0') deletes++;
                return Reflect.deleteProperty(obj, key);
            }
        });
        const value = Array.prototype.pop.call(proxy);
        value === 42 && reads === 1 && deletes === 1 && target.length === 0
    "#,
    );
}

#[test]
fn packed_shift_moves_suffix_without_changing_index_semantics() {
    check(
        r#"
        const a = [3, 5, 7, 9];
        const first = a.shift();
        const second = a.shift();
        first === 3 && second === 5 && a.length === 2 &&
            a[0] === 7 && a[1] === 9 && !('2' in a)
    "#,
    );
}

#[test]
fn shifting_dense_holes_preserves_absence() {
    check(
        r#"
        const a = [1, , 3];
        const first = a.shift();
        first === 1 && a.length === 2 && !('0' in a) && a[1] === 3
    "#,
    );
}

#[test]
fn shifting_named_index_accessor_observes_getter() {
    check(
        r#"
        let reads = 0;
        const a = [1, 2];
        Object.defineProperty(a, '1', {
            get() { reads++; return 81; }, configurable: true
        });
        const first = a.shift();
        first === 1 && reads === 1 && a.length === 1 && a[0] === 81
    "#,
    );
}

#[test]
fn shifting_nonextensible_array_hole_still_throws() {
    check(
        r#"
        const a = [, 11];
        Object.preventExtensions(a);
        let threw = false;
        try { a.shift(); } catch (e) { threw = e.name === 'TypeError'; }
        threw && a.length === 2 && !('0' in a) && a[1] === 11
    "#,
    );
}
