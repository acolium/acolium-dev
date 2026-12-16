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
