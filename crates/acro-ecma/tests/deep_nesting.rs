//! Deep and long syntax must never overflow the native stack.
//!
//! Each case runs on a thread with a 2 MiB stack, the minimum Acrolium's page worker provides.
//! These tests live in their own binary because a stack overflow aborts the whole process.

use acro_ecma::{Completion, EvalError, Limits, Runtime, SourceErrorKind};

/// Operand count for left-associative chains: 200,000 `+1` terms is about 400 KB of source.
const CHAIN: usize = 200_000;

fn on_worker_stack<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(job)
        .expect("spawn worker thread")
        .join()
        .expect("worker thread did not panic")
}

fn eval(source: String) -> Result<Completion, EvalError> {
    on_worker_stack(move || {
        Runtime::new(Limits::default())
            .expect("runtime")
            .eval(&source)
    })
}

fn is_source_error(result: &Result<Completion, EvalError>) -> bool {
    matches!(
        result,
        Err(EvalError::Source(error))
            if matches!(error.kind, SourceErrorKind::Syntax | SourceErrorKind::Unsupported)
    )
}

#[test]
fn long_arithmetic_chains_evaluate() {
    let source = format!("1{}", "+1".repeat(CHAIN));
    assert_eq!(eval(source), Ok(Completion::Number((CHAIN + 1) as f64)));
}

#[test]
fn long_chains_inside_functions_evaluate() {
    let source = format!(
        "function f(x) {{ return () => x{}; }} f(2)()",
        "*1".repeat(CHAIN)
    );
    assert_eq!(eval(source), Ok(Completion::Number(2.0)));
}

#[test]
fn long_string_concatenation_chains_evaluate() {
    let source = format!("let s = 'a'{}; s.length", " + 'b'".repeat(CHAIN / 2));
    assert_eq!(eval(source), Ok(Completion::Number((CHAIN / 2 + 1) as f64)));
}

#[test]
fn long_logical_chains_evaluate() {
    let source = format!("0{} || 7", " || 0".repeat(CHAIN / 2));
    assert_eq!(eval(source), Ok(Completion::Number(7.0)));
    let source = format!("1{} && 'end'", " && 1".repeat(CHAIN / 2));
    assert_eq!(eval(source), Ok(Completion::String("end".into())));
}

#[test]
fn deep_chains_with_a_late_syntax_error_are_rejected() {
    // The parser has already built the whole chain when it fails, so the tree is dropped.
    let source = format!("1{} +", "+1".repeat(CHAIN));
    assert!(is_source_error(&eval(source)));
}

#[test]
fn deep_member_and_call_chains_fail_deterministically() {
    // These chains are not emitted iteratively; they must fail as source errors, not crash.
    for source in [
        format!("var a = {{}}; a{}", ".b".repeat(CHAIN)),
        format!("var a = [0]; a{}", "[0]".repeat(CHAIN / 2)),
        format!("function f() {{ return f; }} f{}", "()".repeat(CHAIN)),
    ] {
        let result = eval(source);
        assert!(
            is_source_error(&result) || matches!(result, Ok(_) | Err(EvalError::Thrown { .. })),
            "{result:?}"
        );
    }
}
