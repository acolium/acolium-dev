//! Built-ins that join texts keep to the memory and work limits of the runtime.

use acro_ecma::{Completion, EvalError, Limits, Runtime};

fn run(source: &str, heap_bytes: usize) -> Result<Completion, EvalError> {
    let limits = Limits {
        heap_bytes,
        ..Limits::default()
    };
    Runtime::new(limits).unwrap().eval(source)
}

fn eval(source: &str) -> String {
    match run(source, Limits::default().heap_bytes) {
        Ok(Completion::String(text)) => text,
        other => format!("{other:?}"),
    }
}

#[test]
fn the_joined_text_is_limited() {
    // Each would be 100 GB long.
    for source in [
        "new Array(100000).join(long)",
        "new Uint8Array(100000).join(long)",
        "new Array(100000).values().join(long)",
        "Number.prototype.toLocaleString = () => long; new Array(100000).fill(1).toLocaleString()",
        "Number.prototype.toLocaleString = () => long; new Uint8Array(100000).toLocaleString()",
    ] {
        let source = format!("const long = 'x'.repeat(1000000); {source}");
        let result = run(&source, 16 << 20);
        assert!(
            matches!(result, Err(EvalError::OutOfMemory)),
            "{source}: {result:?}"
        );
    }
}

#[test]
fn numbers_join_as_their_text() {
    let numbers = "0, -0, 1, -1, 255, 1.5, -0.1, 1e21, 1e-7, 123456789012, NaN, Infinity, 2 ** 53";
    let expected = "0;0;1;-1;255;1.5;-0.1;1e+21;1e-7;123456789012;NaN;Infinity;9007199254740992";
    for make in ["", ".values()"] {
        assert_eq!(eval(&format!("[{numbers}]{make}.join(';')")), expected);
    }
    assert_eq!(
        eval(&format!("new Float64Array([{numbers}]).join(';')")),
        expected
    );
    assert_eq!(eval("new BigInt64Array([1n, -2n]).join('é€')"), "1é€-2");
    assert_eq!(
        eval("['€', 1, 'é', , null, [2, [3]], 4].join()"),
        "€,1,é,,,2,3,4"
    );
}

#[test]
fn an_element_may_change_the_array_while_it_is_joined() {
    assert_eq!(
        eval(
            "const a = [1, { toString() { a.length = 3; a[2] = 'new'; return 'x'; } }, 3, 4, 5];
             Array.prototype[4] = 'inherited'; const r = a.join(); delete Array.prototype[4]; r"
        ),
        "1,x,new,,inherited"
    );
    assert_eq!(
        eval(
            "const a = new Uint8Array([1, 2, 3]); a.join({ toString() { a[2] = 9; return '-'; } })"
        ),
        "1-2-9"
    );
}
