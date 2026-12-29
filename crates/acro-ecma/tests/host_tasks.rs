//! A host that schedules the promise jobs itself, runs its scripts as strict code and reads what
//! a script threw: `Runtime::eval_task`, `run_one_job`, `call_handle_task` and `thrown`.
use std::cell::RefCell;
use std::rc::Rc;

use acro_ecma::{
    Completion, EvalError, HostHandle, HostValue, InterruptReason, Limits, Receiver, Runtime,
    SourceErrorKind, ThrownKind,
};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

fn text(runtime: &mut Runtime, source: &str) -> String {
    match runtime.eval_task(source, false).expect("evaluates") {
        Completion::String(text) => text,
        other => panic!("{other:?}"),
    }
}

const QUEUE: &str = "globalThis.order = [];
    Promise.resolve().then(() => {
      order.push('a');
      Promise.resolve().then(() => order.push('c'));
    });
    Promise.resolve().then(() => order.push('b'));
    7";

#[test]
fn a_task_leaves_its_jobs_to_the_host() {
    let mut runtime = runtime();
    assert!(!runtime.has_pending_jobs());
    assert_eq!(
        runtime.eval_task(QUEUE, true).expect("evaluates"),
        Completion::Number(7.0)
    );
    for (order, more) in [("a", true), ("ab", true), ("abc", false)] {
        assert!(runtime.has_pending_jobs());
        assert!(runtime.run_one_job().expect("job runs"));
        runtime.collect_garbage();
        assert_eq!(runtime.has_pending_jobs(), more);
        assert_eq!(text(&mut runtime, "order.join('')"), order);
    }
    assert!(!runtime.run_one_job().expect("queue is empty"));
    // The convenience calls still run every job, those of an earlier task included.
    runtime.eval_task(QUEUE, true).expect("evaluates");
    runtime.eval("0").expect("evaluates");
    assert!(!runtime.has_pending_jobs());
    assert_eq!(text(&mut runtime, "order.join('')"), "abc");
}

#[test]
fn a_failed_job_is_consumed_and_the_next_ones_wait() {
    let mut runtime = Runtime::new(Limits {
        tick_budget: 100_000,
        ..Limits::default()
    })
    .expect("runtime starts");
    // The resolving function of a capability is called by the job itself, so its error is the job's.
    runtime
        .eval_task(
            "globalThis.ran = '';
             class Own extends Promise {
               static get [Symbol.species]() {
                 return function (executor) {
                   executor(() => { throw new RangeError('from the job'); }, () => {});
                 };
               }
             }
             Own.resolve(1).then(() => { ran += '1'; });
             Promise.resolve().then(() => { while (true) {} });
             Promise.resolve().then(() => { ran += '3'; });",
            false,
        )
        .expect("evaluates");
    assert_eq!(
        runtime.run_one_job(),
        Err(EvalError::Thrown {
            name: "RangeError".into(),
            message: "from the job".into()
        })
    );
    assert_eq!(runtime.thrown().map(|it| it.kind), Some(ThrownKind::Error));
    assert_eq!(
        runtime.run_one_job(),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert!(runtime.thrown().is_none());
    // Each job has a budget of its own.
    assert_eq!(runtime.run_one_job(), Ok(true));
    assert_eq!(runtime.run_one_job(), Ok(false));
    assert_eq!(text(&mut runtime, "ran"), "13");
}

#[test]
fn weak_references_hold_until_the_queue_is_empty() {
    let mut runtime = runtime();
    runtime
        .eval_task(
            "var weak = new WeakRef({});
             var seen = '';
             Promise.resolve().then(() => { seen += typeof weak.deref(); });
             Promise.resolve().then(() => { seen += typeof weak.deref(); });
             0",
            false,
        )
        .expect("evaluates");
    for _ in 0..2 {
        runtime.collect_garbage();
        assert!(runtime.run_one_job().expect("job runs"));
    }
    runtime.collect_garbage();
    assert_eq!(
        text(&mut runtime, "seen + typeof weak.deref()"),
        "objectobjectundefined"
    );
}

#[test]
fn a_strict_task_is_strict_from_its_start() {
    let unbound = "__unbound = 5";
    let receiver = "(function () { return this === undefined; })()";
    let with = "globalThis.started = true; with ({}) {}";
    let directive = "'use strict'; (function () { return this === undefined; })()";
    let mut sloppy = runtime();
    assert_eq!(
        sloppy.eval_task(unbound, false),
        Ok(Completion::Number(5.0))
    );
    assert_eq!(
        sloppy.eval_task(receiver, false),
        Ok(Completion::Bool(false))
    );
    assert!(sloppy.eval_task(with, false).is_ok());
    assert_eq!(
        sloppy.eval_task("started", false),
        Ok(Completion::Bool(true))
    );
    assert_eq!(
        sloppy.eval_task(directive, false),
        Ok(Completion::Bool(true))
    );

    let mut strict = runtime();
    let refused = strict.eval_task(unbound, true);
    assert!(
        matches!(&refused, Err(EvalError::Thrown { name, .. }) if name == "ReferenceError"),
        "{refused:?}"
    );
    assert_eq!(
        strict.eval_task("typeof __unbound", true),
        Ok(Completion::String("undefined".into()))
    );
    assert_eq!(strict.eval_task(receiver, true), Ok(Completion::Bool(true)));
    let refused = strict.eval_task(with, true);
    assert!(
        matches!(&refused, Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax),
        "{refused:?}"
    );
    assert_eq!(
        strict.eval_task("typeof started", true),
        Ok(Completion::String("undefined".into()))
    );
    // Its declarations are global, as those of a script with the directive are; a direct eval
    // inherits the strictness, and an indirect eval and Function do not.
    strict
        .eval_task("var kept = 1; function named() {}", true)
        .expect("evaluates");
    assert_eq!(
        strict.eval_task(
            "[kept, typeof globalThis.named,
              eval('(function () { return this === undefined; })()'),
              (0, eval)('(function () { return this === undefined; })()'),
              Function('return this === undefined')()].join()",
            true
        ),
        Ok(Completion::String("1,function,true,false,false".into()))
    );
    let refused = strict.eval_task("#!shebang\nvar yield", true);
    assert!(
        matches!(&refused, Err(EvalError::Source(error)) if (error.line, error.column) == (2, 5)),
        "{refused:?}"
    );
}

#[test]
fn a_timer_callback_has_the_global_receiver_and_leaves_its_jobs() {
    let mut runtime = runtime();
    let kept: Rc<RefCell<Option<HostHandle>>> = Rc::default();
    let slot = Rc::clone(&kept);
    runtime
        .define_host_function("setTimeout", move |call| {
            *slot.borrow_mut() = Some(call.keep_function(0)?);
            Ok(HostValue::Undefined)
        })
        .expect("defines");
    runtime
        .eval_task(
            "globalThis.trace = [];
             setTimeout(function () {
               trace.push(this === globalThis ? 'global' : typeof this);
               Promise.resolve().then(() => trace.push('job'));
             }, 0);",
            true,
        )
        .expect("evaluates");
    let callback = kept.borrow_mut().take().expect("callback is kept");
    assert_eq!(text(&mut runtime, "trace.join()"), "");
    runtime
        .call_handle_task(callback, Receiver::Global, &[])
        .expect("calls");
    assert_eq!(text(&mut runtime, "trace.join()"), "global");
    assert_eq!(runtime.run_one_job(), Ok(true));
    assert_eq!(text(&mut runtime, "trace.join()"), "global,job");
    runtime
        .call_handle_task(callback, Receiver::Undefined, &[])
        .expect("calls");
    assert_eq!(text(&mut runtime, "trace[2]"), "undefined");
    runtime.release_handle(callback);
}

#[test]
fn reading_what_was_thrown_runs_no_script() {
    let mut runtime = runtime();
    let source = "globalThis.reads = 0;
        const count = { configurable: true, get() { ++reads; return 'unexpected'; } };
        const err = new TypeError('hidden');
        for (const field of ['name', 'message', 'stack', 'constructor']) {
          Object.defineProperty(err, field, count);
        }
        throw err;";
    assert_eq!(
        runtime.eval_task(source, true),
        Err(EvalError::Thrown {
            name: String::new(),
            message: String::new()
        })
    );
    let details = runtime.thrown().expect("something was thrown");
    assert_eq!(details.kind, ThrownKind::Error);
    assert_eq!(
        (&details.name, &details.message, &details.stack),
        (&None, &None, &None)
    );
    assert_eq!(runtime.last_thrown_constructor(), "");

    let proxied = "var proxied = new Error('own');
        delete proxied.message;
        Object.setPrototypeOf(proxied, new Proxy({ name: 'behind', message: 'behind' }, {
          get() { ++reads; }, getOwnPropertyDescriptor() { ++reads; }, getPrototypeOf() { ++reads; }
        }));
        throw proxied;";
    assert!(runtime.eval_task(proxied, true).is_err());
    let details = runtime.thrown().expect("something was thrown");
    assert_eq!((&details.name, &details.message), (&None, &None));
    assert_eq!(
        runtime.eval_task("reads", true),
        Ok(Completion::Number(0.0))
    );
    assert!(runtime.thrown().is_none());
}

#[test]
fn thrown_text_is_bounded() {
    let mut runtime = runtime();
    let source = "const e = new RangeError('m'.repeat(1023) + '\\u{1F600}');
        e.name = 'n'.repeat(128);
        e.stack = 's'.repeat(4097);
        throw e;";
    assert!(runtime.eval_task(source, true).is_err());
    let details = runtime.thrown().expect("something was thrown").clone();
    let name = details.name.expect("name");
    assert_eq!((name.text.len(), name.truncated), (128, false));
    let message = details.message.expect("message");
    assert_eq!((message.text.len(), message.truncated), (1023, true));
    let stack = details.stack.expect("stack");
    assert_eq!((stack.text.len(), stack.truncated), (4096, true));

    let mut chain = String::from("var deep = new Error('x'); delete deep.message; var at = deep;");
    chain.push_str(
        "for (let i = 0; i < DEPTH; i++) { const next = {}; Object.setPrototypeOf(at, next); at = next; }
         at.message = 'inherited'; throw deep;",
    );
    for (depth, found) in [(8, true), (9, false)] {
        let source = chain.replace("DEPTH", &depth.to_string());
        assert!(runtime.eval_task(&source, false).is_err());
        let details = runtime.thrown().expect("something was thrown");
        assert_eq!(details.message.is_some(), found, "{depth} prototypes");
    }

    for (thrown, kind, message) in [
        ("'text'", ThrownKind::String, Some("text")),
        ("4", ThrownKind::Number, None),
        ("true", ThrownKind::Boolean, None),
        ("null", ThrownKind::Null, None),
        ("undefined", ThrownKind::Undefined, None),
        ("4n", ThrownKind::BigInt, None),
        ("Symbol('s')", ThrownKind::Symbol, None),
        ("({ message: 'm' })", ThrownKind::Object, None),
        ("(() => 0)", ThrownKind::Object, None),
    ] {
        assert!(runtime.eval_task(&format!("throw {thrown}"), true).is_err());
        let details = runtime.thrown().expect("something was thrown");
        assert_eq!(details.kind, kind, "{thrown}");
        let text = details.message.as_ref().map(|message| &*message.text);
        assert_eq!(text, message, "{thrown}");
    }
}
