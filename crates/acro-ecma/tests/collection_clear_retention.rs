//! A cleared strong collection must release both halves of each entry, while
//! preserving the insertion-order positions observed by existing iterators.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn map_clear_releases_key_value_and_nested_value_graph() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
        var map = new Map();
        var weakKey;
        var weakValue;
        var weakChild;
        (function () {
            const key = { id: 1 };
            const child = { payload: 'nested' };
            const value = { child };
            weakKey = new WeakRef(key);
            weakValue = new WeakRef(value);
            weakChild = new WeakRef(child);
            map.set(key, value);
        })();
        map.clear();
    "#,
        )
        .expect("clear map");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval(
                r#"
        map.size === 0 &&
        weakKey.deref() === undefined &&
        weakValue.deref() === undefined &&
        weakChild.deref() === undefined
    "#
            )
            .expect("verify released references"),
        Completion::Bool(true)
    );
}

#[test]
fn set_clear_releases_duplicate_member_value_slot() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
        var set = new Set();
        var weakMember;
        (function () {
            const member = { child: { buffer: 'retained?' } };
            weakMember = new WeakRef(member);
            set.add(member);
        })();
        set.clear();
    "#,
        )
        .expect("clear set");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("set.size === 0 && weakMember.deref() === undefined")
            .expect("verify released member"),
        Completion::Bool(true)
    );
}

#[test]
fn iterators_continue_after_clear_and_subsequent_insertions() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    assert_eq!(
        runtime
            .eval(
                r#"
        const map = new Map([['old', { child: 1 }]]);
        const mapIter = map.entries();
        map.clear();
        map.set('fresh', 3);
        const first = mapIter.next();
        const mapDone = mapIter.next();
        const set = new Set(['old']);
        const setIter = set.values();
        set.clear();
        set.add('fresh');
        const second = setIter.next();
        const setDone = setIter.next();
        first.value[0] === 'fresh' && first.value[1] === 3 &&
        !first.done && mapDone.done &&
        second.value === 'fresh' && !second.done && setDone.done
    "#
            )
            .expect("iterator after clear"),
        Completion::Bool(true)
    );
}
