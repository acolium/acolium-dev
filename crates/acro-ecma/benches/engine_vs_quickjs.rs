//! Compares `acro-ecma` against the frozen QuickJS-NG baseline on identical scripts.
//!
//! Each workload returns a checksum, so both engines must compute the same result. Both run
//! classic (sloppy) scripts. Run with `cargo bench -p acro-ecma --bench engine_vs_quickjs`;
//! pass a workload name to run only that workload.

use std::hint::black_box;
use std::io::Write;
use std::time::{Duration, Instant};

include!("support/workloads.rs");

/// Samples per engine and workload; `BENCH_RUNS` overrides it, e.g. for profiling.
fn runs() -> usize {
    std::env::var("BENCH_RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok())
        .filter(|&runs| runs > 0)
        .unwrap_or(5)
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn run_acro(source: &str) -> (String, Duration, usize) {
    let mut samples = Vec::new();
    let mut result = String::new();
    let mut heap = 0;
    for _ in 0..runs() {
        let mut runtime = acro_ecma::Runtime::new(acro_ecma::Limits {
            heap_bytes: 256 * 1024 * 1024,
            ..acro_ecma::Limits::default()
        })
        .expect("runtime");
        let start = Instant::now();
        let value = runtime
            .eval(black_box(source))
            .expect("acro-ecma evaluates");
        samples.push(start.elapsed());
        result = value.to_js_string();
        runtime.collect_garbage();
        heap = runtime.heap_stats().used_bytes;
    }
    (result, median(samples), heap)
}

fn run_quickjs(source: &str) -> (String, Duration, usize) {
    let mut samples = Vec::new();
    let mut result = String::new();
    let mut heap = 0;
    for _ in 0..runs() {
        let runtime = rquickjs::Runtime::new().expect("quickjs runtime");
        runtime.set_memory_limit(256 * 1024 * 1024);
        let context = rquickjs::Context::full(&runtime).expect("quickjs context");
        let start = Instant::now();
        let value: String = context.with(|ctx| {
            // Classic browser scripts are sloppy; rquickjs evaluates strictly by default.
            let mut options = rquickjs::context::EvalOptions::default();
            options.strict = false;
            let value: rquickjs::Value = ctx
                .eval_with_options(black_box(source), options)
                .expect("quickjs evaluates");
            let coerced: rquickjs::Coerced<String> = value.get().expect("string conversion");
            coerced.0
        });
        samples.push(start.elapsed());
        result = value;
        runtime.run_gc();
        heap = usize::try_from(runtime.memory_usage().memory_used_size).unwrap_or(0);
    }
    (result, median(samples), heap)
}

fn main() {
    let filter: Option<String> = std::env::args().skip(1).find(|arg| !arg.starts_with('-'));
    println!(
        "{:<22} {:>12} {:>12} {:>8} {:>14} {:>14}",
        "workload", "acro-ecma", "quickjs-ng", "speedup", "acro heap B", "qjs heap B"
    );
    let mut log_sum = 0.0;
    let mut count = 0;
    for (name, template, iterations) in WORKLOADS {
        if filter
            .as_deref()
            .is_some_and(|filter| !name.contains(filter))
        {
            continue;
        }
        let source = workload_source(template, *iterations);
        let (acro_result, acro_time, acro_heap) = run_acro(&source);
        print!("{:<22} {:>10.2}ms", name, acro_time.as_secs_f64() * 1e3);
        let _ = std::io::stdout().flush();
        // `BENCH_ENGINE=acro` skips the oracle, for profiling acro-ecma alone.
        if std::env::var("BENCH_ENGINE").is_ok_and(|engine| engine == "acro") {
            println!();
            continue;
        }
        let (qjs_result, qjs_time, qjs_heap) = run_quickjs(&source);
        assert_eq!(acro_result, qjs_result, "{name}: engines disagree");
        let speedup = qjs_time.as_secs_f64() / acro_time.as_secs_f64();
        log_sum += speedup.ln();
        count += 1;
        println!(
            " {:>10.2}ms {:>7.2}x {:>14} {:>14}",
            qjs_time.as_secs_f64() * 1e3,
            speedup,
            acro_heap,
            qjs_heap
        );
        // Optional exact-time output for the offline production-switch gate. The regular
        // display rounds to two decimals and must never decide boundary passes.
        if std::env::var_os("BENCH_GATE_METRICS").is_some() {
            println!(
                "GATE_METRIC {name} {} {}",
                acro_time.as_nanos(),
                qjs_time.as_nanos()
            );
        }
    }
    if count > 0 {
        println!(
            "geometric-mean speedup: {:.2}x over {count} workloads ({} runs each, median)",
            (log_sum / f64::from(count)).exp(),
            runs(),
        );
    }
}
