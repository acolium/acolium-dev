//! Cancellation must reach work that does not run through interpreter back-edges or calls:
//! native built-in loops and compilation.

use std::time::{Duration, Instant};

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
fn recursive_spread_calls_and_constructors_charge_call_ticks() {
    let mut runtime = budget_runtime(100);
    assert_eq!(
        runtime.eval(
            "function recursive(n) { return n === 0 ? 1 : recursive(...[n - 1]); } recursive(300)"
        ),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval(
            "function Box(n) { if (n > 0) return new Box(...[n - 1]); this.value = 4; } new Box(...[300]).value"
        ),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval("function small(a) { return a + 1; } small(...[3])"),
        Ok(Completion::Number(4.0))
    );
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

#[test]
fn a_deadline_stops_compilation_of_many_declarations_promptly() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let names: Vec<String> = (0..100_000).map(|i| format!("v{i}")).collect();
    let source = format!("var {};", names.join(","));
    runtime.set_deadline(Some(Instant::now() + Duration::from_millis(50)));
    let start = Instant::now();
    let result = runtime.eval(&source);
    let elapsed = start.elapsed();
    assert!(
        matches!(
            result,
            Ok(_) | Err(EvalError::Interrupted(InterruptReason::Deadline))
        ),
        "{result:?}"
    );
    assert!(elapsed < Duration::from_secs(2), "took {elapsed:?}");
}

#[test]
fn large_declaration_lists_compile_without_quadratic_work() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let globals: Vec<String> = (0..100_000).map(|i| format!("g{i}")).collect();
    let locals: Vec<String> = (0..20_000).map(|i| format!("l{i} = {i}")).collect();
    let source = format!(
        "var {}; function f() {{ let {}; return l0 + l19999; }} f()",
        globals.join(","),
        locals.join(",")
    );
    let start = Instant::now();
    let result = runtime.eval(&source);
    let elapsed = start.elapsed();
    assert_eq!(result, Ok(Completion::Number(19_999.0)));
    // Debug build: the quadratic version took about a minute for the globals alone.
    assert!(elapsed < Duration::from_secs(5), "took {elapsed:?}");
}

#[test]
fn indexed_scopes_still_detect_duplicates() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let names: Vec<String> = (0..20).map(|i| format!("d{i}")).collect();
    // Duplicate var names in a large scope are merged.
    assert_eq!(
        runtime.eval(&format!(
            "var {}, d3, d17; d3 = 1; d3 + (d17 === undefined ? 10 : 0)",
            names.join(",")
        )),
        Ok(Completion::Number(11.0))
    );
    assert!(matches!(
        runtime.eval(&format!(
            "function f() {{ var {}, d3, d17; d3 = 2; return d3; }} f()",
            names.join(",")
        )),
        Ok(Completion::Number(value)) if value == 2.0
    ));
    // A duplicate let in a large scope is still a redeclaration error.
    let lets: Vec<String> = (0..20).map(|i| format!("e{i} = 0")).collect();
    assert!(matches!(
        runtime.eval(&format!("function g() {{ let {}, e12 = 1; }}", lets.join(","))),
        Err(EvalError::Source(error)) if error.message == "identifier has already been declared"
    ));
}

#[test]
fn termination_from_another_thread_stops_compilation_and_is_consumed() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let names: Vec<String> = (0..100_000).map(|i| format!("w{i}")).collect();
    let source = format!("var {};", names.join(","));
    let handle = runtime.terminate_handle();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        handle.terminate();
    });
    let start = Instant::now();
    let result = runtime.eval(&source);
    let elapsed = start.elapsed();
    stopper.join().expect("stopper thread");
    assert!(
        matches!(
            result,
            Ok(_) | Err(EvalError::Interrupted(InterruptReason::Terminated))
        ),
        "{result:?}"
    );
    assert!(elapsed < Duration::from_secs(2), "took {elapsed:?}");
    // Drain a request that arrived after a fast compile; a consumed one does not linger.
    let _ = runtime.eval("0");
    assert_eq!(runtime.eval("6 * 7"), Ok(Completion::Number(42.0)));
}

#[test]
fn dynamically_generated_source_obeys_source_byte_cap() {
    let mut runtime = Runtime::new(Limits {
        source_bytes: 256,
        ..Limits::default()
    })
    .expect("runtime");
    // The outer scripts are small; only the source generated at runtime exceeds 256 bytes.
    assert_eq!(
        runtime.eval("eval(' '.repeat(512))"),
        Err(EvalError::OutOfMemory)
    );
    assert_eq!(
        runtime.eval("Function('return ' + '1'.repeat(512))"),
        Err(EvalError::OutOfMemory)
    );
    // Resource exhaustion must not poison the runtime for later evaluations.
    assert_eq!(runtime.eval("eval('40 + 2')"), Ok(Completion::Number(42.0)));
}

#[test]
fn rope_completion_reports_oom_instead_of_a_false_empty_string() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    // The string is a short chain of ropes describing 2^25 code units. Producing its
    // flat representation would require 32 MiB, above the default 16 MiB heap cap.
    assert_eq!(
        runtime.eval("var huge = 'x'; for (var i = 0; i < 25; i++) { huge = huge + huge; } huge"),
        Err(EvalError::OutOfMemory)
    );
    assert_eq!(runtime.eval("6 * 7"), Ok(Completion::Number(42.0)));
}

#[test]
fn regexp_backtracking_charges_the_vm_budget() {
    let mut runtime = budget_runtime(1000);
    assert_eq!(
        runtime.eval("/(a|aa)*b/.test('a'.repeat(30))"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
    assert_eq!(
        runtime.eval("/^a+$/.test('a'.repeat(10000))"),
        Ok(Completion::Bool(true))
    );
}

#[test]
fn typed_array_from_array_like_charges_native_work() {
    let mut runtime = budget_runtime(1000);
    // The object has a large length but no iterator, and every absent element is
    // undefined. Collecting it must not bypass the VM budget or allocate forever.
    assert_eq!(
        runtime.eval("Uint8Array.from({ length: 1000000000 })"),
        Err(EvalError::Interrupted(InterruptReason::Budget))
    );
}
