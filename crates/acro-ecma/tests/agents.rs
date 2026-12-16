//! Several agents, each a runtime on its own thread, sharing SharedArrayBuffer memory.
use std::thread;
use std::time::{Duration, Instant};

use acro_ecma::{Completion, Limits, Runtime, SharedMemory};

/// A runtime with a shared Int32Array `i32` of `length` elements, and the handle on its bytes.
fn main_agent(length: u32) -> (Runtime, SharedMemory) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(&format!(
            "var sab = new SharedArrayBuffer({}); var i32 = new Int32Array(sab);",
            length * 4
        ))
        .expect("allocates");
    let memory = runtime
        .global_shared_memory("sab")
        .expect("reads")
        .expect("a shared buffer");
    (runtime, memory)
}

/// Runs `script` in a new agent that sees `memory` as `i32`, on its own thread.
fn spawn_agent(
    memory: &SharedMemory,
    can_suspend: bool,
    script: &'static str,
) -> thread::JoinHandle<Completion> {
    let memory = memory.clone();
    thread::spawn(move || {
        let mut runtime = Runtime::new(Limits::default()).expect("agent starts");
        runtime.set_agent_can_suspend(can_suspend);
        runtime
            .define_shared_array_buffer("sab", &memory)
            .expect("shares");
        runtime
            .eval("var i32 = new Int32Array(sab);")
            .expect("views");
        let completion = runtime.eval(script).expect("runs");
        // An agent's event loop: settle waitAsync waiters as other agents notify them.
        let give_up = Instant::now() + Duration::from_secs(10);
        while runtime.has_async_waiters() && Instant::now() < give_up {
            runtime.wait_for_notification(Instant::now() + Duration::from_millis(50));
            runtime.run_async_wait_timeouts().expect("settles");
        }
        if completion == Completion::Undefined {
            runtime.eval("result").expect("reads the result")
        } else {
            completion
        }
    })
}

/// Waits until `i32[1]` reaches `count`, then notifies index 0 until one waiter was woken.
fn notify_one_waiter(runtime: &mut Runtime, count: i32) {
    let give_up = Instant::now() + Duration::from_secs(10);
    while runtime.eval("Atomics.load(i32, 1)").expect("loads") != Completion::Number(count.into()) {
        assert!(Instant::now() < give_up, "the agent did not start");
        thread::sleep(Duration::from_millis(1));
    }
    while runtime.eval("Atomics.notify(i32, 0, 1)").expect("notifies") != Completion::Number(1.0) {
        assert!(Instant::now() < give_up, "the agent did not wait");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_waiting_agent_is_woken_by_another_agents_notify() {
    let (mut runtime, memory) = main_agent(2);
    let agent = spawn_agent(
        &memory,
        true,
        "Atomics.add(i32, 1, 1); Atomics.wait(i32, 0, 0) + ':' + Atomics.load(i32, 0)",
    );
    runtime.eval("Atomics.store(i32, 0, 0)").expect("stores");
    notify_one_waiter(&mut runtime, 1);
    assert_eq!(
        agent.join().expect("agent ends"),
        Completion::String("ok:0".into())
    );
}

#[test]
fn an_async_waiter_is_settled_by_another_agents_notify() {
    let (mut runtime, memory) = main_agent(2);
    let agent = spawn_agent(
        &memory,
        false,
        "var result;
         var waited = Atomics.waitAsync(i32, 0, 0);
         waited.value.then(function (outcome) { result = waited.async + ':' + outcome; });
         Atomics.add(i32, 1, 1);
         undefined",
    );
    notify_one_waiter(&mut runtime, 1);
    assert_eq!(
        agent.join().expect("agent ends"),
        Completion::String("true:ok".into())
    );
}

#[test]
fn waits_time_out_and_values_compare_across_agents() {
    let (mut runtime, memory) = main_agent(2);
    runtime.eval("Atomics.store(i32, 0, 5)").expect("stores");
    let agent = spawn_agent(
        &memory,
        true,
        "[Atomics.wait(i32, 0, 4), Atomics.wait(i32, 0, 5, 20)].join()",
    );
    assert_eq!(
        agent.join().expect("agent ends"),
        Completion::String("not-equal,timed-out".into())
    );
    assert_eq!(
        runtime.eval("Atomics.notify(i32, 0)").expect("notifies"),
        Completion::Number(0.0)
    );
}

#[test]
fn read_modify_writes_of_agents_do_not_interleave() {
    let (mut runtime, memory) = main_agent(2);
    let agents: Vec<_> = (0..4)
        .map(|_| {
            spawn_agent(
                &memory,
                false,
                "for (var n = 0; n < 2000; n++) {
                   Atomics.add(i32, 0, 1);
                   var old;
                   do { old = Atomics.load(i32, 1); }
                   while (Atomics.compareExchange(i32, 1, old, old + 2) !== old);
                 }
                 'done'",
            )
        })
        .collect();
    for agent in agents {
        assert_eq!(
            agent.join().expect("agent ends"),
            Completion::String("done".into())
        );
    }
    assert_eq!(
        runtime.eval("i32[0] + ',' + i32[1]").expect("reads"),
        Completion::String("8000,16000".into())
    );
}
