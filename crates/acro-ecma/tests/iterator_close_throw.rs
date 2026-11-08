//! IteratorClose must preserve the original abrupt completion even when the
//! iterator's user-defined cleanup itself throws or allocates.
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
}

#[test]
fn map_set_failure_wins_over_throwing_return() {
    assert_eq!(
        eval(
            r#"
            const original = { kind: 'set' };
            const iterable = {
                [Symbol.iterator]() {
                    return {
                        next() { return { done: false, value: [1, 2] }; },
                        return() { throw new TypeError('ignore cleanup failure'); }
                    };
                }
            };
            const old = Map.prototype.set;
            Map.prototype.set = function () { throw original; };
            let caught;
            try { new Map(iterable); } catch (error) { caught = error; }
            finally { Map.prototype.set = old; }
            caught === original;
            "#
        )
        .to_js_string(),
        "true"
    );
}

#[test]
fn map_set_failure_wins_over_throwing_return_getter() {
    assert_eq!(
        eval(
            r#"
            const original = { kind: 'set' };
            let cleanups = 0;
            const iterable = {
                [Symbol.iterator]() {
                    return {
                        next() { return { done: false, value: [1, 2] }; },
                        get return() {
                            cleanups++;
                            throw new TypeError('ignore cleanup getter');
                        }
                    };
                }
            };
            const old = Map.prototype.set;
            Map.prototype.set = function () { throw original; };
            let caught;
            try { new Map(iterable); } catch (error) { caught = error; }
            finally { Map.prototype.set = old; }
            caught === original && cleanups === 1;
            "#
        )
        .to_js_string(),
        "true"
    );
}

#[test]
fn set_add_failure_wins_over_throwing_return() {
    assert_eq!(
        eval(
            r#"
            const original = { kind: 'add' };
            const iterable = {
                [Symbol.iterator]() {
                    return {
                        next() { return { done: false, value: 1 }; },
                        return() { throw new RangeError('ignore cleanup failure'); }
                    };
                }
            };
            const old = Set.prototype.add;
            Set.prototype.add = function () { throw original; };
            let caught;
            try { new Set(iterable); } catch (error) { caught = error; }
            finally { Set.prototype.add = old; }
            caught === original;
            "#
        )
        .to_js_string(),
        "true"
    );
}
