//! An allocation that does not fit is tried again once garbage has been collected.

use acro_ecma::{Limits, Runtime};

const HEAP: usize = 4 << 20;

fn runtime() -> Runtime {
    Runtime::new(Limits {
        heap_bytes: HEAP,
        tick_budget: u64::MAX,
        ..Limits::default()
    })
    .expect("runtime")
}

#[test]
fn large_values_one_after_the_other() {
    for percent in [40, 70] {
        for make in [
            "new Uint8Array(S)",
            "new ArrayBuffer(S)",
            "new Array(S >> 3).fill(0)",
            "'x'.repeat(S)",
            "'x'.padEnd(S)",
            "Array(1000).fill('x'.repeat(S / 1000 | 0)).join('')",
            "new ArrayBuffer(8, { maxByteLength: S }).resize(S)",
        ] {
            let size = HEAP / 100 * percent;
            let code = format!(
                "const S = {size}; let n = 0; \
                 for (let i = 0; i < 4; i++) {{ let b = {make}; n++; b = null }} n"
            );
            let result = runtime().eval(&code).map(|value| value.to_js_string());
            assert_eq!(result.as_deref(), Ok("4"), "{make} at {percent}%");
        }
    }
}

#[test]
fn a_copy_replaces_garbage() {
    for make in [
        "a.slice()",
        "a.concat([1])",
        "a.with(0, 1)",
        "a.toReversed()",
        "[a, 1].flat()",
        "new Float64Array(a)",
        "new Float64Array(a).slice()",
        "Object.keys(a)",
    ] {
        let code = format!(
            "const a = new Array(37500).fill(7); let n = 0; \
             for (let i = 0; i < 20; i++) {{ let b = {make}; n += b.length; b = null }} n"
        );
        let result = runtime().eval(&code).map(|value| value.to_js_string());
        assert!(result.is_ok(), "{make}: {result:?}");
    }
}

#[test]
fn dropped_data_makes_room() {
    for fill in [
        "for (let i = 0; i < 37500; i++) k.push({ key: 1 })",
        "for (let i = 0; i < 9; i++) k.push(new Array(31250).fill(i))",
        "for (let i = 0; i < 15000; i++) k.push({ ['key' + i]: 1 })",
    ] {
        let code = format!("var k = []; {fill}; k = null; new Uint8Array(1.5e6).length");
        let result = runtime().eval(&code).map(|value| value.to_js_string());
        assert_eq!(result.as_deref(), Ok("1500000"), "{fill}");
    }
}

#[test]
fn an_array_grows_when_its_double_does_not_fit() {
    for step in ["a.push(i)", "a[i] = i"] {
        let code = format!(
            "const a = []; for (let i = 0; i < 375000; i++) {step}; a.length + a[374999]"
        );
        let result = runtime().eval(&code).map(|value| value.to_js_string());
        assert_eq!(result.as_deref(), Ok("749999"), "{step}");
    }
}

/// The first attempt has run script, so the call is not made again.
#[test]
fn a_call_that_ran_script_is_not_repeated() {
    let mut runtime = runtime();
    let code = "var runs = 0; const big = { valueOf() { runs++; return 3e6 } }; \
                let k = new Uint8Array(2e6); new ArrayBuffer(big)";
    assert!(runtime.eval(code).is_err());
    assert_eq!(runtime.eval("runs").expect("runs").to_js_string(), "1");
}

/// What does not fit at all fails, and what fits afterwards works.
#[test]
fn too_much_still_fails() {
    let mut runtime = runtime();
    assert!(runtime.eval("new Uint8Array(4.3e6)").is_err());
    assert!(
        runtime
            .eval("var k = new Uint8Array(2.25e6); new Uint8Array(2.25e6)")
            .is_err()
    );
    assert!(
        runtime
            .eval("k = null; new Uint8Array(3.7e6).length")
            .is_ok()
    );
}
