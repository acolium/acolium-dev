//! Waiter records of a shared block belong to one agent: removing one agent's waiter (on
//! timeout) leaves other agents' waiters alone, a dropped runtime withdraws its waiters, and a
//! finite timeout too large for `Duration` waits without a deadline instead of panicking.
use acro_ecma::{Completion, Limits, Runtime, SharedMemory};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

fn owner() -> (Runtime, SharedMemory) {
    let mut runtime = runtime();
    runtime
        .eval("var s = new SharedArrayBuffer(8), view = new Int32Array(s)")
        .expect("evaluates");
    let memory = runtime
        .global_shared_memory("s")
        .expect("reads s")
        .expect("s is shared");
    (runtime, memory)
}

fn client(memory: &SharedMemory, wait: &str) -> Runtime {
    let mut runtime = runtime();
    runtime
        .define_shared_array_buffer("s", memory)
        .expect("defines s");
    runtime
        .eval("var view = new Int32Array(s), result = 'pending'")
        .expect("evaluates");
    runtime.eval(wait).expect("waits");
    runtime
}

fn result(runtime: &mut Runtime) -> Completion {
    runtime.run_async_wait_timeouts().expect("settles waiters");
    runtime.eval("result").expect("evaluates")
}

#[test]
fn a_timeout_removes_only_its_own_agents_waiter() {
    for first_index in [0, 1] {
        let (mut owner, memory) = owner();
        let mut first = client(
            &memory,
            &format!("Atomics.waitAsync(view, {first_index}, 0).value.then(x => result = x)"),
        );
        let mut second = client(
            &memory,
            "Atomics.waitAsync(view, 1, 0, 1).value.then(x => result = x)",
        );
        std::thread::sleep(std::time::Duration::from_millis(15));
        assert_eq!(result(&mut second), Completion::String("timed-out".into()));
        assert_eq!(
            owner
                .eval(&format!("Atomics.notify(view, {first_index}, 1)"))
                .expect("notifies"),
            Completion::Number(1.0)
        );
        assert_eq!(result(&mut first), Completion::String("ok".into()));
        assert_eq!(
            owner.eval("Atomics.notify(view, 0) + Atomics.notify(view, 1)"),
            Ok(Completion::Number(0.0))
        );
    }
}

#[test]
fn a_dropped_runtime_withdraws_its_waiters() {
    let (mut owner, memory) = owner();
    drop(client(&memory, "Atomics.waitAsync(view, 0, 0)"));
    let mut survivor = client(
        &memory,
        "Atomics.waitAsync(view, 0, 0).value.then(x => result = x)",
    );
    assert_eq!(
        owner.eval("Atomics.notify(view, 0, 1)").expect("notifies"),
        Completion::Number(1.0)
    );
    assert_eq!(result(&mut survivor), Completion::String("ok".into()));
}

#[test]
fn an_unrepresentable_timeout_does_not_panic() {
    let mut runtime = runtime();
    let source = "var a = new Int32Array(new SharedArrayBuffer(4));
        var w = Atomics.waitAsync(a, 0, 1, Number.MAX_VALUE);
        var p = Atomics.waitAsync(a, 0, 0, Number.MAX_VALUE);
        [w.async, w.value, p.async, Atomics.notify(a, 0)].join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("false,not-equal,true,1".into())
    );
}
