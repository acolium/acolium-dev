//! Runs every benchmark workload at a small size against the QuickJS oracle, with a tick budget,
//! so a hang or a wrong checksum fails quickly instead of stalling the benchmark.

include!("../benches/support/workloads.rs");

fn quickjs(source: &str) -> String {
    let runtime = rquickjs::Runtime::new().expect("quickjs runtime");
    let context = rquickjs::Context::full(&runtime).expect("quickjs context");
    context.with(|ctx| {
        let mut options = rquickjs::context::EvalOptions::default();
        options.strict = false;
        let value: rquickjs::Value = ctx
            .eval_with_options(source, options)
            .expect("quickjs evaluates");
        let coerced: rquickjs::Coerced<String> = value.get().expect("string conversion");
        coerced.0
    })
}

#[test]
fn small_workloads_match_quickjs_within_budget() {
    for (name, template, full) in WORKLOADS {
        let iterations = if *name == "fib_recursive" {
            15
        } else {
            (full / 100).max(10)
        };
        let source = workload_source(template, iterations);
        let mut runtime = acro_ecma::Runtime::new(acro_ecma::Limits {
            tick_budget: 10_000_000,
            ..acro_ecma::Limits::default()
        })
        .expect("runtime");
        let actual = runtime
            .eval(&source)
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .to_js_string();
        assert_eq!(actual, quickjs(&source), "{name}");
    }
}
