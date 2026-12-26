//! SetData traversal stays live when set-like callbacks mutate the receiver.
use acro_ecma::{Limits, Runtime};

fn run(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

#[test]
fn disjoint_checks_appended_entries() {
    assert_eq!(
        run(r#"
            const set = new Set([1]);
            const visited = [];
            const other = {
                size: 10,
                has(key) {
                    visited.push(key);
                    if (key === 1) { set.delete(1); set.add(2); }
                    return key === 2;
                },
                keys() { throw Error("wrong branch"); }
            };
            String(set.isDisjointFrom(other)) + ":" + visited.join(",")
        "#),
        "false:1,2"
    );
}

#[test]
fn subset_checks_appended_entries() {
    assert_eq!(
        run(r#"
            const set = new Set([1]);
            const visited = [];
            const other = {
                size: 10,
                has(key) {
                    visited.push(key);
                    if (key === 1) { set.delete(1); set.add(2); }
                    return true;
                },
                keys() { throw Error("wrong branch"); }
            };
            String(set.isSubsetOf(other)) + ":" + visited.join(",")
        "#),
        "true:1,2"
    );
}

#[test]
fn disjoint_skips_removed_entries() {
    assert_eq!(
        run(r#"
            const set = new Set([1, 2]);
            const visited = [];
            const other = {
                size: 10,
                has(key) {
                    visited.push(key);
                    set.delete(2);
                    return false;
                },
                keys() { throw Error("wrong branch"); }
            };
            String(set.isDisjointFrom(other)) + ":" + visited.join(",")
        "#),
        "true:1"
    );
}
