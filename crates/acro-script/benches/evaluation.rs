use std::{hint::black_box, time::Instant};

use acro_script::{ScriptLimits, ScriptRuntime};

const FIXTURE: &str =
    "(() => { let sum = 0; for (let i = 0; i < 64; i++) sum += i; return sum; })()";
const WARMUP_ITERATIONS: usize = 256;
const MEASURED_ITERATIONS: usize = 4096;

fn main() {
    let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
    for _ in 0..WARMUP_ITERATIONS {
        black_box(
            runtime
                .evaluate(black_box(FIXTURE))
                .expect("fixture evaluates"),
        );
    }

    let start = Instant::now();
    for _ in 0..MEASURED_ITERATIONS {
        black_box(
            runtime
                .evaluate(black_box(FIXTURE))
                .expect("fixture evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let nanos_per_evaluation = elapsed.as_nanos() / MEASURED_ITERATIONS as u128;

    println!(
        "evaluations={MEASURED_ITERATIONS} elapsed_ns={} ns_per_evaluation={nanos_per_evaluation}",
        elapsed.as_nanos()
    );
}
