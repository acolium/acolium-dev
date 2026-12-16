//! A settled Promise must not retain callbacks for its impossible outcome.
//! Explicit GC is an engine-test mechanism; JavaScript has no GC timing guarantee.

use acro_ecma::{Completion, Limits, Runtime};

fn check_settlement_releases_losing_closure(rejected: bool) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let selected = if rejected {
        "rejectLater('done')"
    } else {
        "resolveLater('done')"
    };
    let reactions = if rejected {
        "saved.then(makeNested(), function () { globalThis.invoked++; });"
    } else {
        "saved.then(function () { globalThis.invoked++; }, makeNested());"
    };
    let source = format!(
        r#"
        globalThis.invoked = 0;
        globalThis.saved = new Promise(function (resolve, reject) {{
            globalThis.resolveLater = resolve;
            globalThis.rejectLater = reject;
        }});
        (function () {{
            const payload = {{ marker: 37, child: {{ nested: true }} }};
            globalThis.probe = new WeakRef(payload);
            function makeNested() {{
                return function outer() {{
                    return function middle() {{ return payload.child.nested; }};
                }}();
            }}
            {reactions}
        }})();
        {selected};
    "#
    );
    runtime.eval(&source).expect("settle and drain jobs");
    assert_eq!(
        runtime.eval("invoked").expect("winning callback"),
        Completion::Number(1.0)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval("probe.deref() === undefined")
            .expect("weak probe"),
        Completion::Bool(true)
    );
}

#[test]
fn fulfilled_promise_drops_unreachable_rejection_closure() {
    check_settlement_releases_losing_closure(false);
}

#[test]
fn rejected_promise_drops_unreachable_fulfilment_closure() {
    check_settlement_releases_losing_closure(true);
}

#[test]
fn long_nested_microtask_chain_rebases_without_replaying_callbacks() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let script = r#"
        globalThis.jobsCompleted = 0;
        (function () {
            const shared = { nested: { marker: 1 } };
            function step() {
                jobsCompleted += shared.nested.marker;
                if (jobsCompleted < 3000) Promise.resolve().then(step);
            }
            Promise.resolve().then(step);
        })();
    "#;
    runtime.eval(script).expect("drain chained microtasks");
    assert_eq!(
        runtime.eval("jobsCompleted").expect("result"),
        Completion::Number(3000.0)
    );
    runtime.collect_garbage();
    assert_eq!(
        runtime.eval("jobsCompleted").expect("stable"),
        Completion::Number(3000.0)
    );
}

/// A long chain of short jobs has no interpreter loop to reach a safepoint, so the
/// job queue itself must let the collector reclaim each finished job's garbage.
#[test]
fn long_job_chain_collects_between_jobs() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 4 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.count = 0;
            const p = Promise.resolve();
            function step() {
                if (++globalThis.count < 100000) p.then(step);
            }
            p.then(step);
        "#,
        )
        .expect("chain of jobs fits in a small heap");
    assert_eq!(
        runtime.eval("count").expect("count"),
        Completion::Number(100_000.0)
    );
}

/// A single reaction handler that allocates in a loop collects as it runs, and its derived
/// promise still settles afterwards; so does a thenable job's.
#[test]
fn a_long_reaction_handler_collects_its_garbage() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 4 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.out = [];
            function churn() {
                var last;
                for (var i = 0; i < 200000; i++) last = { index: i, text: 'n' + i };
                return last.index;
            }
            Promise.resolve().then(churn).then(function (value) { out.push(value); });
            Promise.resolve({ then(resolve) { churn(); resolve('thenable'); } })
                .then(function (value) { out.push(value); });
        "#,
        )
        .expect("handlers fit in a small heap");
    assert_eq!(
        runtime.eval("out.join()").expect("results"),
        Completion::String("199999,thenable".into())
    );
}

/// An async function body resumed by an await reaction runs from the job loop, so a long
/// allocating loop after an `await` collects as it runs; a throw still rejects its promise.
#[test]
fn an_async_body_after_await_collects_its_garbage() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 4 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime");
    runtime
        .eval(
            r#"
            globalThis.out = [];
            (async function () {
                await 0;
                var last;
                for (var i = 0; i < 200000; i++) last = { index: i, text: 'n' + i };
                return last.index;
            })().then(function (value) { out.push(value); });
            (async function () {
                try { await Promise.reject('no'); } catch (e) { out.push('caught ' + e); }
                await null;
                throw 'late';
            })().catch(function (e) { out.push('rejected ' + e); });
        "#,
        )
        .expect("async bodies fit in a small heap");
    assert_eq!(
        runtime.eval("out.join()").expect("results"),
        Completion::String("caught no,199999,rejected late".into())
    );
}
