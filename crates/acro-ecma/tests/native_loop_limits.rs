//! A built-in that loops as long as script says can still be stopped, and what it collects on the
//! way counts against the limit of the heap although the heap does not hold it yet.
use std::time::{Duration, Instant};

use acro_ecma::{EvalError, InterruptReason, Limits, Runtime};

const HUGE: &str = "const huge = Array(4294967295);";
const ENDLESS: &str = "const endless = v => ({ [Symbol.iterator]() { return { next: () => ({ done: false, value: v }) }; } });";

fn runtime() -> Runtime {
    Runtime::new(Limits {
        heap_bytes: 8 * 1024 * 1024,
        tick_budget: u64::MAX,
        ..Limits::default()
    })
    .expect("runtime starts")
}

#[test]
fn a_deadline_ends_the_loops_of_built_ins() {
    for source in [
        "new Set(huge)",
        "new WeakSet(huge.keys())",
        "AggregateError(huge.values())",
        "Iterator.from(huge).drop(4294967290).next()",
        "Math.max(...huge)",
        "JSON.stringify({ a: huge.map(x => x) })",
    ] {
        let mut runtime = runtime();
        runtime.eval(HUGE).expect("holes take no memory");
        let start = Instant::now();
        runtime.set_deadline(Some(start + Duration::from_millis(100)));
        let result = runtime.eval(source);
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{source}: {result:?}"
        );
        assert!(
            matches!(
                result,
                Err(EvalError::Interrupted(InterruptReason::Deadline)
                    | EvalError::OutOfMemory
                    | EvalError::Thrown { .. })
            ),
            "{source}: {result:?}"
        );
        runtime.set_deadline(None);
        assert_eq!(
            runtime.eval("1 + 1").expect("it goes on").to_js_string(),
            "2"
        );
    }
}

#[test]
fn lists_of_built_ins_end_at_the_heap_limit() {
    for source in [
        "huge.toLocaleString()",
        "huge.join('-')",
        "JSON.stringify(huge)",
        "huge.toReversed()",
        "const part = Array(1e5).fill(1); Array(1e5).fill(part).flat()",
        "String.raw({ raw: { length: 4294967295 } }) + String.raw({ raw: endlessLength })",
        "Math.sumPrecise(endless(1))",
        "AggregateError(endless(1))",
        "new Set([1]).union({ size: 1, has: () => true, keys: () => { let n = 0; return { next: () => ({ done: false, value: n++ }) }; } })",
        "JSON.stringify({}, { __proto__: Array.prototype, length: 1 }, endless); JSON.stringify([1], Array.from(endless('a')))",
        "const part = Array(1000).fill('x'.repeat(1000)); JSON.stringify(Array(1000).fill(part))",
        "Iterator.zip(endless([1]))",
        "'a'.repeat(4e6).replace(/a/g, 'bcdefghijk')",
        "'a'.repeat(4e6).replaceAll('a', 'bcdefghijk')",
    ] {
        let mut runtime = runtime();
        runtime.eval(HUGE).expect("holes take no memory");
        runtime.eval(ENDLESS).expect("a function");
        runtime
            .eval("const endlessLength = { get length() { return 2 ** 53 - 1; }, get 0() { return 'x'.repeat(1e6); }, get 1() { return this[0]; } };")
            .expect("an object");
        runtime.set_deadline(Some(Instant::now() + Duration::from_secs(180)));
        let result = runtime.eval(source);
        assert!(
            matches!(
                result,
                Err(EvalError::OutOfMemory | EvalError::Thrown { .. })
            ),
            "{source}: {result:?}"
        );
    }
}

#[test]
fn a_deadline_ends_a_script_that_keeps_the_heap_full() {
    let mut runtime = runtime();
    let start = Instant::now();
    runtime.set_deadline(Some(start + Duration::from_millis(200)));
    let result = runtime.eval(
        "const kept = []; try { for (;;) kept.push({}); } catch {} for (;;) { kept.pop(); kept.push({ a: [] }); }",
    );
    assert!(result.is_err());
    assert!(start.elapsed() < Duration::from_secs(10));
}
