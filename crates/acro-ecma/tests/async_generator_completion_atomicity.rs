//! Async-generator request completion must remain FIFO even when resolving the
//! result Promise observes a user-defined then getter that re-enters the generator.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn reentrant_then_getter_cannot_resume_a_request_before_completion() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.g = (async function* () { yield 10; yield 20; })();
            globalThis.firstSeen = -1;
            globalThis.secondSeen = -1;
            globalThis.getterCalls = 0;
            Object.defineProperty(Object.prototype, "then", {
                configurable: true,
                get: function () {
                    if (this.done === false && this.value === 10) {
                        getterCalls++;
                        if (getterCalls === 1) {
                            g.next().then(function (result) { secondSeen = result.value; });
                        }
                    }
                    return undefined;
                }
            });
            // Yield awaits its operand. Its result is resolved in a later job,
            // after this script has returned. Keep the getter installed until
            // that resolution so the reentrant call actually occurs.
            g.next().then(function (result) {
                firstSeen = result.value;
                delete Object.prototype.then;
            });
            "#,
        )
        .expect("reentrant completion");
    assert_eq!(
        runtime.eval("getterCalls").expect("getter"),
        Completion::Number(1.0)
    );
    assert_eq!(
        runtime.eval("firstSeen").expect("first"),
        Completion::Number(10.0)
    );
    assert_eq!(
        runtime.eval("secondSeen").expect("second"),
        Completion::Number(20.0)
    );
}

#[test]
fn reentrant_return_from_then_getter_preserves_yield_then_return() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.g = (async function* () { yield 1; yield 2; })();
            globalThis.yielded = -1;
            globalThis.returned = -1;
            globalThis.returnDone = false;
            globalThis.reentered = false;
            Object.defineProperty(Object.prototype, "then", {
                configurable: true,
                get: function () {
                    if (this.done === false && this.value === 1 && !reentered) {
                        reentered = true;
                        g.return(99).then(function (result) {
                            returned = result.value;
                            returnDone = result.done;
                        });
                    }
                    return undefined;
                }
            });
            g.next().then(function (result) {
                yielded = result.value;
                delete Object.prototype.then;
            });
            "#,
        )
        .expect("reentrant return");
    assert_eq!(
        runtime.eval("yielded").expect("yield"),
        Completion::Number(1.0)
    );
    assert_eq!(
        runtime.eval("reentered").expect("getter"),
        Completion::Bool(true)
    );
    assert_eq!(
        runtime.eval("returned").expect("return"),
        Completion::Number(99.0)
    );
    assert_eq!(
        runtime.eval("returnDone").expect("done"),
        Completion::Bool(true)
    );
}
