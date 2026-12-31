// Shared by the `cell_acro` and `cell_quickjs` examples via `include!`. Each of the two links one
// engine only, so that the memory of its process is that of the engine it measures.
//
//     cell_acro SCRIPT|gate:NAME|--idle [SECONDS] [MAX_RUNS]
//
// Every run has a fresh runtime. The program repeats runs for SECONDS (0 runs once) and prints one
// line: result, runs, median set-up, median evaluation, peak resident KiB, tab-separated.

use std::time::{Duration, Instant};

include!("workloads.rs");

const HEAP_BYTES: usize = 256 * 1024 * 1024;

fn peak_resident_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    line.and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
        .unwrap_or(0)
}

fn median(mut times: Vec<Duration>) -> u128 {
    times.sort_unstable();
    times[times.len() / 2].as_nanos()
}

/// Runs `run(source)`, which returns the result as text and the times of set-up and evaluation.
fn cell_main(run: impl Fn(&str) -> (String, Duration, Duration)) {
    let mut args = std::env::args().skip(1);
    let script = args.next().expect("a script, gate:NAME or --idle");
    let mut number = |default: f64| args.next().map_or(default, |text| text.parse().expect("a number"));
    let (seconds, max_runs) = (number(0.0), number(1e9));
    let source = if script == "--idle" {
        String::new()
    } else if let Some(name) = script.strip_prefix("gate:") {
        let (_, template, size) = WORKLOADS
            .iter()
            .find(|(workload, ..)| *workload == name)
            .expect("a known workload");
        workload_source(template, *size)
    } else {
        std::fs::read_to_string(&script).expect("a readable script")
    };
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    let (mut setups, mut evaluations) = (Vec::new(), Vec::new());
    let mut result: Option<String> = None;
    loop {
        let (value, setup, evaluation) = run(&source);
        if let Some(first) = &result {
            assert_eq!(*first, value, "every run gives the same result");
        }
        result = Some(value);
        setups.push(setup);
        evaluations.push(evaluation);
        if Instant::now() >= end || evaluations.len() as f64 >= max_runs {
            break;
        }
    }
    let peak = peak_resident_kib();
    println!(
        "{}\t{}\t{}\t{}\t{}",
        result.unwrap_or_default().replace(['\t', '\n'], " "),
        evaluations.len(),
        median(setups),
        median(evaluations),
        peak
    );
}
