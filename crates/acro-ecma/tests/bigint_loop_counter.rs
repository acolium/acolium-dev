//! `++` and `--` on a register-allocated local apply ToNumeric, so a BigInt counter steps by 1n.

use acro_ecma::{Limits, Runtime};

#[test]
fn a_bigint_loop_counter_steps_by_one_n() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "const out = [];
             for (let i = 10n; i < 12; i++) out.push(typeof i + ':' + i);
             for (let i = 3n; i > 1n; i--) out.push(i);
             (function () { let k = 1n; k++; ++k; out.push(k); })();
             out.join()",
        )
        .expect("script runs");
    assert_eq!(result.to_js_string(), "bigint:10,bigint:11,3,2,3");
}
