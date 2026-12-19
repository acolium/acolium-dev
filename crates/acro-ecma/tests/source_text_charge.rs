//! Source text kept for `Function.prototype.toString` counts against the heap limit: each
//! compiled unit's text is charged once, however many functions keep a range of it, and the
//! charge is released when the last of them is collected.
use acro_ecma::{EvalError, Limits, Runtime};

const COMMENT_BYTES: usize = 800_000;

fn padded(script: &str) -> String {
    format!("{script} /*{}*/", "x".repeat(COMMENT_BYTES))
}

#[test]
fn retained_functions_charge_their_whole_source_text() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval("var keep = []").expect("evaluates");
    // 24 units of 800 kB exceed the 16 MiB default limit once their functions are retained.
    let mut failed = None;
    for index in 0..24 {
        if let Err(error) = runtime.eval(&padded("keep.push(() => 1);")) {
            failed = Some((index, error));
            break;
        }
    }
    let (index, error) = failed.expect("the retained text reaches the heap limit");
    assert!(matches!(error, EvalError::OutOfMemory), "{error}");
    assert!(index > 10, "failed early, at unit {index}");
}

#[test]
fn a_shared_text_is_charged_once_and_released_with_its_last_function() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval("var keep = []").expect("evaluates");
    runtime.collect_garbage();
    let before = runtime.native_memory_stats().compiled_code_bytes;
    let functions: String = (0..100)
        .map(|index| format!("keep.push(function f{index}() {{ return {index}; }});"))
        .collect();
    runtime.eval(&padded(&functions)).expect("evaluates");
    runtime.collect_garbage();
    let retained = runtime.native_memory_stats().compiled_code_bytes - before;
    assert!(retained > COMMENT_BYTES, "text not charged: {retained}");
    assert!(
        retained < 2 * COMMENT_BYTES,
        "text charged more than once: {retained}"
    );
    assert_eq!(
        runtime
            .eval("keep[99].toString()")
            .expect("evaluates")
            .to_js_string(),
        "function f99() { return 99; }"
    );
    // Dropping all but one function keeps the text; dropping the last releases it.
    runtime.eval("keep = [keep[7]]").expect("evaluates");
    runtime.collect_garbage();
    let one = runtime.native_memory_stats().compiled_code_bytes - before;
    assert!(one > COMMENT_BYTES, "text released early: {one}");
    runtime.eval("keep = []").expect("evaluates");
    runtime.collect_garbage();
    let none = runtime.native_memory_stats().compiled_code_bytes;
    assert!(
        none < before + COMMENT_BYTES / 10,
        "text not released: {none} vs {before}"
    );
}
