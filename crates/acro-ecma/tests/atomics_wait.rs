//! Atomics.wait, Atomics.waitAsync and Atomics.notify in a single agent (ECMA-262 25.4.3.14).
use std::time::Instant;

use acro_ecma::{Completion, Limits, Runtime};

fn runtime() -> Runtime {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval("var i32a = new Int32Array(new SharedArrayBuffer(16)); var log = [];")
        .expect("prelude");
    runtime
}

fn text(runtime: &mut Runtime, source: &str) -> String {
    match runtime.eval(source).expect("evaluates") {
        Completion::String(text) => text,
        other => panic!("expected a string, got {other:?}"),
    }
}

#[test]
fn wait_throws_unless_the_agent_can_suspend() {
    let mut runtime = runtime();
    let error = runtime
        .eval("Atomics.wait(i32a, 0, 0, 0)")
        .expect_err("a main thread may not block");
    assert!(format!("{error:?}").contains("TypeError"), "{error:?}");
    runtime.set_agent_can_suspend(true);
    assert_eq!(
        text(&mut runtime, "Atomics.wait(i32a, 0, 0, 1)"),
        "timed-out"
    );
    assert_eq!(
        text(&mut runtime, "Atomics.wait(i32a, 0, 1, 1)"),
        "not-equal"
    );
}

#[test]
fn wait_async_reports_immediate_outcomes_synchronously() {
    let mut runtime = runtime();
    assert_eq!(
        text(
            &mut runtime,
            "var a = Atomics.waitAsync(i32a, 0, 1); var b = Atomics.waitAsync(i32a, 0, 0, 0);
             [a.async, a.value, b.async, b.value].join()"
        ),
        "false,not-equal,false,timed-out"
    );
    assert_eq!(runtime.next_async_wait_timeout(), None);
}

#[test]
fn notify_wakes_async_waiters_in_order_up_to_the_count() {
    let mut runtime = runtime();
    runtime
        .eval(
            "for (let i = 0; i < 3; i++) {
               Atomics.waitAsync(i32a, 1, 0).value.then(v => log.push(i + ':' + v));
             }
             Atomics.waitAsync(i32a, 2, 0).value.then(v => log.push('other:' + v));
             log.push(Atomics.notify(i32a, 1, 2));",
        )
        .expect("waits");
    assert_eq!(text(&mut runtime, "log.join()"), "2,0:ok,1:ok");
    assert_eq!(
        text(&mut runtime, "String(Atomics.notify(i32a, 1)) + log.length"),
        "13"
    );
    assert_eq!(text(&mut runtime, "log.join()"), "2,0:ok,1:ok,2:ok");
    // A waiter on a non-shared buffer cannot exist, so notify reports none.
    assert_eq!(
        text(&mut runtime, "String(Atomics.notify(new Int32Array(4), 0))"),
        "0"
    );
}

#[test]
fn async_waiters_time_out_through_the_host_loop() {
    let mut runtime = runtime();
    runtime
        .eval("Atomics.waitAsync(i32a, 0, 0, 5).value.then(v => log.push(v));")
        .expect("waits");
    let due = runtime
        .next_async_wait_timeout()
        .expect("a timeout is pending");
    std::thread::sleep(due.saturating_duration_since(Instant::now()));
    runtime.run_async_wait_timeouts().expect("settles");
    assert_eq!(runtime.next_async_wait_timeout(), None);
    assert_eq!(text(&mut runtime, "log.join()"), "timed-out");
}

#[test]
fn index_is_checked_against_the_length_before_coercion() {
    let mut runtime = runtime();
    assert_eq!(
        text(
            &mut runtime,
            "var gsab = new SharedArrayBuffer(0, { maxByteLength: 4 });
             var ta = new Int32Array(gsab);
             try {
               Atomics.notify(ta, { valueOf() { gsab.grow(4); return 0; } });
               'no error';
             } catch (e) { e.constructor.name + gsab.byteLength }"
        ),
        "RangeError4"
    );
}
