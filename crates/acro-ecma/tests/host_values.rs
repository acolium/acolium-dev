//! Script values that a host holds, reads, changes and passes on: `HostValue::Handle`,
//! `Runtime::keep_property` and the calls next to it.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use acro_ecma::{
    Completion, EvalError, HostError, HostHandle, HostValue, Limits, Receiver, Runtime,
};

fn runtime() -> Runtime {
    Runtime::new(Limits::default()).expect("runtime starts")
}

fn string(text: &str) -> HostValue {
    HostValue::String(text.into())
}

fn text(runtime: &mut Runtime, source: &str) -> String {
    match runtime.eval_task(source, false).expect("evaluates") {
        Completion::String(text) => text,
        other => panic!("{other:?}"),
    }
}

/// A setup script returns an object of functions, which the host keeps and calls later.
#[test]
fn a_host_keeps_the_functions_of_a_returned_object() {
    let mut runtime = runtime();
    let controls = runtime
        .eval_task_kept(
            "(() => { let count = 0;
               return { add(n) { count += n; return this === undefined; },
                        self() { return this; }, get total() { return count; } }; })()",
            true,
        )
        .expect("evaluates");
    let add = runtime.keep_property(controls, "add").expect("reads");
    let itself = runtime.keep_property(controls, "self").expect("reads");
    assert_eq!(runtime.handle_value(controls), Ok(Completion::Object));
    assert_eq!(runtime.handle_value(add), Ok(Completion::Function));
    for _ in 0..3 {
        runtime.collect_garbage();
        assert_eq!(
            runtime.call_handle_task(add, Receiver::Undefined, &[HostValue::Number(2.0)]),
            Ok(Completion::Bool(true))
        );
    }
    let total = runtime.keep_property(controls, "total").expect("reads");
    assert_eq!(runtime.handle_value(total), Ok(Completion::Number(6.0)));
    let missing = runtime.keep_property(controls, "missing").expect("reads");
    assert_eq!(runtime.handle_value(missing), Ok(Completion::Undefined));
    // The receiver and the result have the identity of what the host keeps.
    let result = runtime
        .call_handle_task_kept(itself, Receiver::Handle(controls), &[])
        .expect("calls");
    let same = runtime.eval_task_kept("(a, b) => a === b", false);
    let same = same.expect("evaluates");
    let both = [HostValue::Handle(result), HostValue::Handle(controls)];
    assert_eq!(
        runtime.call_handle_task(same, Receiver::Undefined, &both),
        Ok(Completion::Bool(true))
    );
    assert_eq!(runtime.kept_handles(), 7);
    for handle in [controls, add, itself, total, missing, result, same] {
        runtime.release_handle(handle);
        runtime.release_handle(handle);
    }
    assert_eq!(runtime.kept_handles(), 0);
}

#[test]
fn a_released_handle_reaches_nothing() {
    let mut runtime = runtime();
    let gone = runtime.keep(&HostValue::Object(vec![])).expect("keeps");
    runtime.release_handle(gone);
    // This one has the slot of the released one.
    let next = runtime.keep(&string("next")).expect("keeps");
    let stale = Err(EvalError::Internal("released host handle"));
    assert_eq!(runtime.handle_value(gone), stale);
    assert_eq!(
        runtime.keep_property(gone, "a").map(drop),
        stale.clone().map(drop)
    );
    assert_eq!(
        runtime.set_property(gone, "a", &HostValue::Null),
        stale.clone().map(drop)
    );
    let global = runtime.keep_global().expect("keeps");
    assert_eq!(
        runtime.set_property(global, "a", &HostValue::Handle(gone)),
        stale.clone().map(drop)
    );
    let function = runtime
        .eval_task_kept("(x) => x", false)
        .expect("evaluates");
    assert_eq!(
        runtime.call_handle_task(function, Receiver::Handle(gone), &[]),
        stale
    );
    runtime.release_handle(gone);
    let mut other = Runtime::new(Limits::default()).expect("runtime starts");
    assert_eq!(other.handle_value(next), stale);
    other.release_handle(next);
    assert_eq!(
        runtime.handle_value(next),
        Ok(Completion::String("next".into()))
    );
}

#[test]
fn a_host_builds_objects_and_arrays() {
    let mut runtime = runtime();
    let value = HostValue::Object(vec![
        ("node".into(), HostValue::Number(4.0)),
        ("7".into(), HostValue::Null),
        ("node".into(), HostValue::Number(5.0)),
        ("__proto__".into(), HostValue::Bool(true)),
        (
            "list".into(),
            HostValue::Array(vec![
                string("é"),
                HostValue::Array(vec![]),
                HostValue::Undefined,
            ]),
        ),
    ]);
    let global = runtime.keep_global().expect("keeps");
    // What script defines on the prototype does not see the new properties.
    runtime
        .eval_task(
            "var seen = 0; Object.defineProperty(Object.prototype, 'node', { set() { seen++; } });",
            false,
        )
        .expect("evaluates");
    runtime.set_property(global, "made", &value).expect("sets");
    assert_eq!(
        text(
            &mut runtime,
            "JSON.stringify([made, Object.keys(made), seen, made.list.length,
               Object.getPrototypeOf(made) === Object.prototype, Array.isArray(made.list),
               JSON.stringify(Object.getOwnPropertyDescriptor(made, 'node'))])"
        ),
        r#"[{"7":null,"node":5,"__proto__":true,"list":["é",[],null]},["7","node","__proto__","list"],0,3,true,true,"{\"value\":5,\"writable\":true,\"enumerable\":true,\"configurable\":true}"]"#
    );
}

#[test]
fn property_errors_are_those_of_strict_code() {
    let mut runtime = runtime();
    let object = runtime
        .eval_task_kept(
            "Object.freeze({ get bad() { throw new RangeError('no'); }, fixed: 1 })",
            false,
        )
        .expect("evaluates");
    let error = runtime.keep_property(object, "bad").expect_err("throws");
    assert!(matches!(error, EvalError::Thrown { name, .. } if name == "RangeError"));
    let error = runtime
        .set_property(object, "fixed", &HostValue::Null)
        .expect_err("throws");
    assert!(matches!(error, EvalError::Thrown { name, .. } if name == "TypeError"));
    let nothing = runtime.keep(&HostValue::Undefined).expect("keeps");
    let error = runtime.keep_property(nothing, "x").expect_err("throws");
    assert!(matches!(error, EvalError::Thrown { name, .. } if name == "TypeError"));
    let error = runtime
        .call_handle_task(object, Receiver::Undefined, &[])
        .expect_err("throws");
    assert!(matches!(error, EvalError::Thrown { name, .. } if name == "TypeError"));
    assert_eq!(runtime.kept_handles(), 2);
}

/// A bridge as a page has it: the host returns the same wrapper for the same node.
#[test]
fn host_functions_return_kept_objects_and_read_arguments_as_they_are() {
    let mut runtime = runtime();
    let wrapper: Rc<Cell<Option<HostHandle>>> = Rc::default();
    let slot = Rc::clone(&wrapper);
    let remember = runtime
        .keep_host_function(move |call| {
            if let Some(old) = slot.replace(Some(call.keep(0)?)) {
                call.release(old);
            }
            Ok(HostValue::Undefined)
        })
        .expect("keeps");
    let slot = Rc::clone(&wrapper);
    let lookup = runtime
        .keep_host_function(move |_| Ok(slot.get().map_or(HostValue::Null, HostValue::Handle)))
        .expect("keeps");
    let describe = runtime
        .keep_host_function(|call| {
            let value = call.value(0)?;
            let node = call.property(1, "node")?;
            Ok(HostValue::String(format!("{value:?} {node:?}")))
        })
        .expect("keeps");
    let global = runtime.keep_global().expect("keeps");
    for (name, function) in [
        ("remember", remember),
        ("lookup", lookup),
        ("describe", describe),
    ] {
        let function = HostValue::Handle(function);
        runtime.set_property(global, name, &function).expect("sets");
    }
    assert_eq!(
        text(
            &mut runtime,
            "var results = [lookup()]; let node = { id: 1 }; remember({}); remember(node);
             for (let i = 0; i < 50000; i++) ({ i });
             results.push(lookup() === node, lookup() === lookup());
             results.push(describe({ toString() { throw 1; } }, { node: 3 }));
             try { describe(0, null); } catch (e) { results.push(e.name); }
             try { describe(0, { get node() { throw 'own'; } }); } catch (e) { results.push(e); }
             results.join()"
        ),
        ",true,true,Object Number(3.0),TypeError,own"
    );
    assert_eq!(runtime.kept_handles(), 5);
}

#[test]
fn a_host_function_calls_back_into_script() {
    let mut runtime = runtime();
    runtime
        .define_host_function("twice", |call| {
            let function = call.keep_function(0)?;
            let this = call.keep(1)?;
            let mut run = || -> Result<HostValue, HostError> {
                call.call(function, Receiver::Handle(this), &[HostValue::Number(1.0)])?;
                let args = [HostValue::Array(vec![HostValue::Handle(this)])];
                Ok(match call.call(function, Receiver::Global, &args)? {
                    Completion::String(text) => HostValue::String(text),
                    _ => HostValue::Null,
                })
            };
            let result = run();
            call.release(function);
            call.release(this);
            result
        })
        .expect("defines");
    assert_eq!(
        text(
            &mut runtime,
            "var log = []; let target = {};
             function each(x) { log.push(this === target, this === globalThis, x === 1);
               let made = []; for (let i = 0; i < 20000; i++) made.push({ i });
               Promise.resolve().then(() => log.push('job'));
               return Array.isArray(x) && String(x[0] === target); }
             log.push(twice(each, target));
             try { twice(() => { throw target; }, 0); } catch (e) { log.push(e === target); }
             log.join()"
        ),
        "true,false,true,false,true,false,true,true"
    );
    assert_eq!(runtime.kept_handles(), 0);
    while runtime.run_one_job().expect("runs") {}
    assert_eq!(text(&mut runtime, "String(log.length)"), "10");
}

/// What a page leaves behind does not grow: a hundred of them keep and release their handles.
#[test]
fn released_handles_do_not_retain_memory() {
    let mut runtime = runtime();
    let kept: Rc<RefCell<Vec<HostHandle>>> = Rc::default();
    let list = Rc::clone(&kept);
    runtime
        .define_host_function("listen", move |call| {
            list.borrow_mut().push(call.keep_function(0)?);
            Ok(HostValue::Undefined)
        })
        .expect("defines");
    let mut sizes = Vec::new();
    for _ in 0..100 {
        runtime
            .eval_task(
                "(() => { for (let i = 0; i < 100; i++) { let data = [i, i, i, i]; listen(() => data); } })()",
                false,
            )
            .expect("evaluates");
        assert_eq!(runtime.kept_handles(), 100);
        for handle in kept.borrow_mut().drain(..) {
            runtime.release_handle(handle);
        }
        runtime.collect_garbage();
        sizes.push(runtime.heap_stats().objects);
    }
    assert_eq!(runtime.kept_handles(), 0);
    assert_eq!(sizes[10], sizes[99]);
}

/// Building a value that does not fit in the heap is an error, not an abort, and the runtime
/// goes on.
#[test]
fn a_value_that_is_too_large_is_refused() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime starts");
    let row = || HostValue::Object(vec![("text".into(), HostValue::String("x".repeat(1000)))]);
    let large = HostValue::Array((0..4000).map(|_| row()).collect());
    assert_eq!(runtime.keep(&large).map(drop), Err(EvalError::OutOfMemory));
    assert_eq!(runtime.kept_handles(), 0);
    runtime.collect_garbage();
    let small = HostValue::Array((0..10).map(|_| row()).collect());
    let small = runtime.keep(&small).expect("keeps");
    let length = runtime.keep_property(small, "length").expect("reads");
    assert_eq!(runtime.handle_value(length), Ok(Completion::Number(10.0)));
}

#[test]
fn a_kept_name_outlives_every_use_of_it() {
    let mut runtime = runtime();
    let name = runtime.keep_name("onlyTheHostKnowsThis").expect("keeps");
    let index = runtime.keep_name("7").expect("keeps");
    let read = runtime
        .keep_shared_host_function(move |call| {
            let first = call.named_property(0, name)?;
            let second = call.named_property(0, index)?;
            assert_eq!((first, second), (Completion::Number(1.0), Completion::Null));
            Ok(HostValue::Object(vec![
                (name.into(), HostValue::Number(2.0)),
                (index.into(), HostValue::Number(3.0)),
                ("text".into(), HostValue::Number(4.0)),
            ]))
        })
        .expect("keeps");
    let global = runtime.keep_global().expect("keeps");
    let read = HostValue::Handle(read);
    runtime.set_property(global, "read", &read).expect("sets");
    for round in 0..3 {
        // New names take the places of those that a sweep frees.
        let source = format!(
            "for (let i = 0; i < 5000; i++) globalThis['n{round}_' + i] = 0;
             for (const key of Object.keys(globalThis)) if (key[0] === 'n') delete globalThis[key];"
        );
        runtime.eval_task(&source, false).expect("evaluates");
        runtime.collect_garbage();
        assert_eq!(
            text(
                &mut runtime,
                "JSON.stringify(read({ get onlyTheHostKnowsThis() { return 1; }, 7: null }))"
            ),
            r#"{"7":3,"onlyTheHostKnowsThis":2,"text":4}"#
        );
    }
    let mut other = self::runtime();
    let value = HostValue::Object(vec![(name.into(), HostValue::Null)]);
    assert!(matches!(other.keep(&value), Err(EvalError::Internal(_))));
}
