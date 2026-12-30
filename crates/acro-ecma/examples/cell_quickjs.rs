//! Measures one script in QuickJS-NG alone. `scripts/acro-ecma-cells.py` compares it with
//! `cell_acro`. Build both with `scripts/acro-ecma-matched.sh`, or QuickJS-NG has its assertions.

include!("../benches/support/cell.rs");

use rquickjs::context::intrinsic;

/// The objects of `Context::full` without `atob`, `btoa` and `performance`, which acro-ecma does
/// not have, so that QuickJS-NG does not spend time and memory on them.
type Matched = (
    intrinsic::Date,
    intrinsic::Eval,
    intrinsic::RegExp,
    intrinsic::Json,
    intrinsic::Proxy,
    intrinsic::MapSet,
    intrinsic::TypedArrays,
    intrinsic::Promise,
    intrinsic::WeakRef,
);

fn main() {
    cell_main(|source| {
        let start = Instant::now();
        let runtime = rquickjs::Runtime::new().expect("runtime");
        runtime.set_memory_limit(HEAP_BYTES);
        let context = rquickjs::Context::custom::<Matched>(&runtime).expect("context");
        let setup = start.elapsed();
        let start = Instant::now();
        let value = context.with(|ctx| {
            let mut options = rquickjs::context::EvalOptions::default();
            options.strict = false; // classic scripts, as in acro-ecma
            let value: rquickjs::Result<rquickjs::Coerced<String>> =
                ctx.eval_with_options(source, options);
            // acro-ecma's `eval` runs the promise jobs too.
            while ctx.execute_pending_job() {}
            match value {
                Ok(value) => value.0,
                Err(error) => format!("error: {error}"),
            }
        });
        (value, setup, start.elapsed())
    });
}
