//! Cancellation must reach work that does not run through interpreter back-edges or calls:
//! native built-in loops.

use acro_ecma::{Completion, EvalError, InterruptReason, Limits, Runtime};

/// Builds `name` as a string of 2^`doublings` copies of `unit` without a tick-heavy loop.
fn doubled(name: &str, unit: &str, doublings: u32) -> String {
    format!(
        "var {name} = '{unit}'; for (let i = 0; i < {doublings}; i++) {{ {name} = {name} + {name}; }}"
    )
}

fn budget_runtime(tick_budget: u64) -> Runtime {
    Runtime::new(Limits {
        tick_budget,
        heap_bytes: 256 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime")
}

#[test]
fn string_search_work_counts_against_the_tick_budget() {
    let mut runtime = budget_runtime(100_000);
    runtime
        .eval(&format!(
            "{} {} n = n + 'b';",
            doubled("h", "a", 14),
            doubled("n", "a", 13)
        ))
        .expect("build strings");
    // About 8,000 windows of an 8,193-unit needle: tens of millions of comparisons.
    assert_eq!(
        runtime.eval("h.indexOf(n)"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval("h.indexOf('aab')"),
        Ok(Completion::Number(-1.0))
    );
}

#[test]
fn array_join_work_counts_against_the_tick_budget() {
    let mut runtime = budget_runtime(100_000);
    runtime
        .eval(&format!(
            "{} var a = []; for (let i = 0; i < 20000; i++) {{ a.push(s); }}",
            doubled("s", "x", 10)
        ))
        .expect("build array");
    // 20,000 elements of 1,024 units each.
    assert_eq!(
        runtime.eval("a.join('')"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval("[1, 2].join()"),
        Ok(Completion::String("1,2".into()))
    );
}

#[test]
fn array_search_work_counts_against_the_tick_budget() {
    let mut runtime = budget_runtime(10_000);
    // Ten length doublings reach 1,047,552 holes with only a handful of ticks.
    runtime
        .eval(
            "var a = []; for (let i = 0; i < 10; i++) { a.length = a.length * 2 + 1024; } a.length",
        )
        .expect("build array");
    assert_eq!(
        runtime.eval("a.indexOf(7)"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval("[5, 7].indexOf(7)"),
        Ok(Completion::Number(1.0))
    );
}
