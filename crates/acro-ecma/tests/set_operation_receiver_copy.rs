//! `union` and `symmetricDifference` copy the receiver after they read the iterator of the other
//! set, which can run code that changes the receiver (ECMA-262 24.2.4.16, 24.2.4.15).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn the_receiver_is_copied_after_next_is_read() {
    for method in ["union", "symmetricDifference"] {
        evaluates_to(
            &format!(
                "var set = new Set([1, 2, 3]); var other = {{ size: 0, has() {{}}, keys() {{ \
                 return {{ get next() {{ set.clear(); set.add(4); \
                 return () => ({{ done: true }}); }} }}; }} }}; [...set.{method}(other)].join()"
            ),
            "4",
        );
    }
}
