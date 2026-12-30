//! Host-defined functions: `Runtime::define_host_function`, kept callbacks and `call_handle`.
use std::cell::RefCell;
use std::rc::Rc;

use acro_ecma::{Completion, EvalError, HostError, HostHandle, HostValue, Limits, Runtime};

#[test]
fn script_calls_host_functions_with_converted_arguments() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_host_function("describe", |call| {
            let text = call.string(0)?;
            let number = call.number(1)?;
            Ok(HostValue::String(format!(
                "{text}:{number}:{}:{}",
                call.len(),
                call.is_undefined(2)
            )))
        })
        .expect("defines");
    runtime
        .define_host_function("fail", |_| Err(HostError::type_error("refused")))
        .expect("defines");
    assert_eq!(
        runtime
            .eval(
                "var d = Object.getOwnPropertyDescriptor(globalThis, 'describe');
                 var thrown;
                 try { fail(); } catch (e) { thrown = e instanceof TypeError && e.message; }
                 var coerced;
                 try { describe({ toString() { throw 7; } }); } catch (e) { coerced = e; }
                 [describe('a', '2'), d.enumerable, d.writable, thrown, coerced, typeof describe].join()"
            )
            .expect("evaluates"),
        Completion::String("a:2:2:true,false,true,refused,7,function".into())
    );
}

#[test]
fn a_kept_function_is_called_later_with_shared_memory() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let kept: Rc<RefCell<Option<HostHandle>>> = Rc::default();
    let slot = Rc::clone(&kept);
    runtime
        .define_host_function("listen", move |call| {
            *slot.borrow_mut() = Some(call.keep_function(0)?);
            Ok(HostValue::Undefined)
        })
        .expect("defines");
    runtime
        .eval(
            "var heard = [];
             listen(function (sab, id) {
               Promise.resolve().then(function () { heard.push('job'); });
               heard.push(new Int32Array(sab)[0] + ':' + id);
               return 'done';
             });
             var source = new Int32Array(new SharedArrayBuffer(8)); source[0] = 41;
             var threw = false;
             try { listen(1); } catch (e) { threw = e instanceof TypeError; }",
        )
        .expect("listens");
    // The value outlives a collection while kept.
    runtime.collect_garbage();
    let memory = {
        let mut source = Runtime::new(Limits::default()).expect("source starts");
        source
            .eval("var sab = new SharedArrayBuffer(8); new Int32Array(sab)[0] = 42;")
            .expect("allocates");
        source
            .global_shared_memory("sab")
            .expect("reads")
            .expect("shared")
    };
    let handle = kept.borrow().expect("kept");
    assert_eq!(
        runtime
            .call_handle(
                handle,
                &[HostValue::SharedMemory(memory), HostValue::Number(3.0)]
            )
            .expect("calls"),
        Completion::String("done".into())
    );
    assert_eq!(
        runtime.eval("heard.join() + ',' + threw").expect("reads"),
        Completion::String("42:3,job,true".into())
    );
    runtime.release_handle(handle);
    assert!(runtime.call_handle(handle, &[]).is_err());
}

#[test]
fn host_functions_read_shared_memory_of_buffers_and_views() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_host_function("length", |call| {
            Ok(match call.shared_memory(0)? {
                Some(memory) => HostValue::Number(memory.byte_length() as f64),
                None => HostValue::Null,
            })
        })
        .expect("defines");
    assert_eq!(
        runtime
            .eval(
                "var sab = new SharedArrayBuffer(16);
                 [length(sab), length(new Int32Array(sab, 4)), length(new ArrayBuffer(4)),
                  length(1)].join()"
            )
            .expect("evaluates"),
        Completion::String("16,16,,".into())
    );
}

/// A kept callback that the host calls from outside script runs like a script: its garbage
/// is collected, so a long allocating loop fits in a small heap.
#[test]
fn a_called_handle_collects_its_garbage() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 4 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime starts");
    let kept: Rc<RefCell<Option<HostHandle>>> = Rc::default();
    let slot = Rc::clone(&kept);
    runtime
        .define_host_function("listen", move |call| {
            *slot.borrow_mut() = Some(call.keep_function(0)?);
            Ok(HostValue::Undefined)
        })
        .expect("defines");
    runtime
        .eval(
            "listen(function (rounds) {
               var last;
               for (var i = 0; i < rounds; i++) last = { index: i, text: 'n' + i };
               return last.index;
             });",
        )
        .expect("listens");
    let handle = kept.borrow().expect("kept");
    assert_eq!(
        runtime
            .call_handle(handle, &[HostValue::Number(200_000.0)])
            .expect("collects while it runs"),
        Completion::Number(199_999.0)
    );
}

/// A runtime whose `keep(f)` keeps `f` and records its handle.
fn keeping_runtime() -> (Runtime, Rc<RefCell<Vec<HostHandle>>>) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let kept: Rc<RefCell<Vec<HostHandle>>> = Rc::default();
    let slot = Rc::clone(&kept);
    runtime
        .define_host_function("keep", move |call| {
            slot.borrow_mut().push(call.keep_function(0)?);
            Ok(HostValue::Undefined)
        })
        .expect("defines");
    (runtime, kept)
}

#[test]
fn released_and_foreign_handles_never_reach_other_values() {
    let (mut a, kept_a) = keeping_runtime();
    let (mut b, kept_b) = keeping_runtime();
    a.eval("keep(() => 11)").expect("keeps");
    b.eval("keep(() => 33)").expect("keeps");
    let old = kept_a.borrow()[0];
    assert_eq!(a.call_handle(old, &[]), Ok(Completion::Number(11.0)));
    // A handle of runtime A names nothing in runtime B, even where B uses the same slot.
    assert!(b.call_handle(old, &[]).is_err());
    b.release_handle(old);
    let foreign = kept_b.borrow()[0];
    assert_eq!(b.call_handle(foreign, &[]), Ok(Completion::Number(33.0)));
    // Once released, the old handle stays dead after its slot is reused and the heap moves.
    a.release_handle(old);
    a.eval("keep(() => 22)").expect("keeps");
    a.collect_garbage();
    let new = kept_a.borrow()[1];
    assert!(a.call_handle(old, &[]).is_err());
    a.release_handle(old);
    assert_eq!(a.call_handle(new, &[]), Ok(Completion::Number(22.0)));
    a.release_handle(new);
    assert!(a.call_handle(new, &[]).is_err());
}

#[test]
fn a_shared_function_can_be_called_while_it_runs() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let calls = Rc::new(std::cell::Cell::new(0));
    let counted = Rc::clone(&calls);
    let function = runtime
        .keep_shared_host_function(move |call| {
            counted.set(counted.get() + 1);
            Ok(HostValue::Number(call.number(0)? + 1.0))
        })
        .expect("keeps");
    let global = runtime.keep_global().expect("keeps");
    runtime
        .set_property(global, "next", &HostValue::Handle(function))
        .expect("sets");
    let result = runtime.eval("next({ valueOf() { return next(40); } })");
    assert_eq!(result, Ok(Completion::Number(42.0)));
    assert_eq!(calls.get(), 2);
}

#[test]
fn a_host_function_throws_a_plain_error() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_host_function("fail", |_| Err(HostError::error("no")))
        .expect("defines");
    let result = runtime.eval(
        "try { fail(); } catch (error) { `${error}|${Object.getPrototypeOf(error) === Error.prototype}|${Error.isError(error)}`; }",
    );
    assert_eq!(result, Ok(Completion::String("Error: no|true|true".into())));
}

#[test]
fn a_tick_budget_can_be_set_for_each_entry() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let turns = "let sum = 0; for (let i = 0; i < 10000; i++) sum += i; sum";
    runtime.set_tick_budget(100);
    assert!(matches!(
        runtime.eval(&format!("{{ {turns} }}")),
        Err(EvalError::Interrupted(_))
    ));
    runtime.set_tick_budget(1 << 20);
    assert_eq!(
        runtime.eval(&format!("{{ {turns} }}")),
        Ok(Completion::Number(49_995_000.0))
    );
}

#[test]
fn a_queued_call_runs_in_turn_and_reports_what_it_throws() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval_task(
            "var order = []; Promise.resolve().then(() => order.push('first'));",
            false,
        )
        .expect("runs");
    let fails = runtime
        .eval_task_kept(
            "() => { order.push('second'); throw new TypeError('no'); }",
            false,
        )
        .expect("keeps");
    runtime.queue_call(fails).expect("queues");
    runtime.release_handle(fails);
    runtime
        .eval_task("Promise.resolve().then(() => order.push('third'));", false)
        .expect("runs");
    runtime.collect_garbage();
    assert_eq!(runtime.run_one_job(), Ok(true));
    let thrown = runtime.run_one_job();
    assert!(matches!(thrown, Err(EvalError::Thrown { name, .. }) if name == "TypeError"));
    assert_eq!(runtime.run_one_job(), Ok(true));
    assert_eq!(runtime.run_one_job(), Ok(false));
    assert_eq!(
        runtime.eval("order.join()"),
        Ok(Completion::String("first,second,third".into()))
    );
}

#[test]
fn a_host_can_tell_a_lone_surrogate_from_a_replacement_character() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_host_function("lone", |call| {
            Ok(HostValue::Bool(call.has_lone_surrogate(0)?))
        })
        .expect("defines");
    let source = r"[lone('\uFFFD'), lone('\uD800'), lone('a\uDC00\uD800'), lone('\u{1F600}'), lone(1)].join()";
    assert_eq!(
        runtime.eval(source),
        Ok(Completion::String("false,true,true,false,false".into()))
    );
    let kept = runtime
        .eval_task_kept(r"'\uD83D' + 'x'", false)
        .expect("keeps");
    assert_eq!(runtime.has_lone_surrogate(kept), Ok(true));
}
