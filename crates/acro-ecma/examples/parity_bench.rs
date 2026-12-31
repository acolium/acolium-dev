//! Human-reviewable Acro-ECMA vs frozen QuickJS-NG parity and benchmark matrix.
//!
//! cargo run --release -p acro-ecma --example parity_bench -- \
//!   --test262 target/test262 --output target/acro-parity.html
//!
//! This is a developer executable. The QuickJS oracle remains a dev dependency,
//! never part of the engine or the shipped browser.

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

#[path = "../tests/differential.rs"]
mod differential_cases;
// This file doubles as an independent `test262` example. Its standalone CLI
// functions are intentionally unused when imported for the report helpers.
#[allow(dead_code)]
#[path = "test262.rs"]
mod test262_runner;
include!("../benches/support/workloads.rs");

const DEFAULT_HEAP_BYTES: usize = 256 * 1024 * 1024;
const BENCH_TIMEOUT: Duration = Duration::from_secs(60);
const TEST262_REVISION: &str = "1ad4043dde692c50c4fe9da7501784ff1526f403";
const QUICKJS_REVISION: &str = "6d46d07d04041b40f4f49eaa7fdebe44c314c699";

struct Options {
    output: PathBuf,
    open: bool,
    samples: usize,
    test262_samples: usize,
    test262: Option<PathBuf>,
    subsets: Vec<String>,
    max_test262: Option<usize>,
    filter: Option<String>,
    scripts: Vec<PathBuf>,
    heap_bytes: usize,
    workload_percent: u32,
    timeout: Duration,
    replacement_gate: bool,
    profile_phases: bool,
    gate_evidence: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            output: PathBuf::from("target/acro-ecma-parity.html"),
            open: true,
            samples: 5,
            test262_samples: 1,
            test262: None,
            subsets: Vec::new(),
            max_test262: None,
            filter: None,
            scripts: Vec::new(),
            heap_bytes: DEFAULT_HEAP_BYTES,
            workload_percent: 100,
            timeout: BENCH_TIMEOUT,
            replacement_gate: false,
            profile_phases: false,
            gate_evidence: None,
        }
    }
}

fn usage() -> &'static str {
    "Usage: cargo run --release -p acro-ecma --example parity_bench -- [options]\n\
     --output FILE          HTML report (default target/acro-ecma-parity.html)\n\
     --no-open              Do not open the resulting HTML page in a browser\n\
     --samples N            Fresh-runtime samples per differential/workload row (default 5)\n\
     --test262 DIR          Existing Test262 checkout; not downloaded automatically\n\
     --subset PATH          Subdirectory within Test262, repeatable (default test)\n\
     --test262-samples N    Fresh-runtime samples per Test262 variant (default 1)\n\
     --max-test262 N        Limit Test262 source files (marks coverage INCOMPLETE)\n\
     --filter TEXT          Only include differential/workload cases containing TEXT\n\
     --script FILE          Benchmark one additional classic JS script, repeatable\n\
     --heap-bytes N         Acro-ECMA and QuickJS heap limit (default 268435456)\n\
     --timeout-seconds N    Deadline per non-Test262 sample (default 60)\n\
     --workload-percent N   Iteration count percent, 1..100 (default 100)\n\
     --replacement-gate     Evaluate strict full-replacement release gates; fail closed\n\
     --profile-phases       Include a separately instrumented Acro phase sample per row\n\
     --gate-evidence FILE   Independently produced host/GC/fuzz evidence and the CSV of acro-ecma-cells.py\n\
     --help                 Show this help\n\
     Report timings measure fresh runtime + compile/evaluate + result conversion.\n\
     They do NOT represent steady-state interpreter throughput."
}

fn positive_number(text: &str, flag: &str) -> Result<usize, String> {
    let n = text
        .parse::<usize>()
        .map_err(|_| format!("{flag} must be a positive integer"))?;
    if n == 0 {
        return Err(format!("{flag} must be greater than zero"));
    }
    Ok(n)
}

fn parse_args() -> Result<Option<Options>, String> {
    let mut opts = Options::default();
    let mut args = env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--help" || flag == "-h" {
            return Ok(None);
        }
        if flag == "--no-open" {
            opts.open = false;
            continue;
        }
        if flag == "--replacement-gate" {
            opts.replacement_gate = true;
            continue;
        }
        if flag == "--profile-phases" {
            opts.profile_phases = true;
            continue;
        }
        let val = args
            .next()
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag.as_str() {
            "--output" => opts.output = PathBuf::from(val),
            "--samples" => opts.samples = positive_number(&val, &flag)?,
            "--test262" => opts.test262 = Some(PathBuf::from(val)),
            "--subset" => opts.subsets.push(val),
            "--test262-samples" => opts.test262_samples = positive_number(&val, &flag)?,
            "--max-test262" => opts.max_test262 = Some(positive_number(&val, &flag)?),
            "--filter" => opts.filter = Some(val),
            "--script" => opts.scripts.push(PathBuf::from(val)),
            "--heap-bytes" => opts.heap_bytes = positive_number(&val, &flag)?,
            "--timeout-seconds" => {
                let seconds = positive_number(&val, &flag)?;
                if seconds > 3600 {
                    return Err("timeout must be at most 3600 seconds".into());
                }
                opts.timeout = Duration::from_secs(seconds as u64);
            }
            "--workload-percent" => {
                opts.workload_percent = val.parse().map_err(|_| "invalid percent")?;
                if !(1..=100).contains(&opts.workload_percent) {
                    return Err("--workload-percent must be from 1 to 100".into());
                }
            }
            "--gate-evidence" => opts.gate_evidence = Some(PathBuf::from(val)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    // Avoid enormous accidental sample counts on an untrusted corpus.
    if opts.samples > 100 || opts.test262_samples > 100 {
        return Err("sample counts must be at most 100".into());
    }
    if opts.output.as_os_str().is_empty() {
        return Err("--output cannot be empty".into());
    }
    if opts.test262.is_none() && !opts.subsets.is_empty() {
        return Err("--subset requires --test262".into());
    }
    if opts.test262.is_none() && opts.max_test262.is_some() {
        return Err("--max-test262 requires --test262".into());
    }
    if opts.subsets.is_empty() {
        opts.subsets.push("test".into());
    }
    if opts.replacement_gate
        && (opts.test262.is_none()
            || opts.max_test262.is_some()
            || opts.filter.is_some()
            || opts.subsets.len() != 1
            || opts.subsets[0] != "test"
            || opts.workload_percent != 100
            || opts.samples < 5
            || opts.gate_evidence.is_none())
    {
        return Err("--replacement-gate requires --test262, --gate-evidence, at least 5 samples, full workload and corpus; --subset, --max-test262 and --filter are forbidden".into());
    }
    if !opts.replacement_gate && opts.gate_evidence.is_some() {
        return Err("--gate-evidence requires --replacement-gate".into());
    }
    Ok(Some(opts))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    Value(String),
    Throw(String),
    Unsupported(String),
    Error(String),
}

impl Outcome {
    fn label(&self) -> &str {
        match self {
            Self::Value(_) => "Value",
            Self::Throw(_) => "Throw",
            Self::Unsupported(_) => "Unsupported",
            Self::Error(_) => "Engine error",
        }
    }

    fn details(&self) -> &str {
        match self {
            Self::Value(value)
            | Self::Throw(value)
            | Self::Unsupported(value)
            | Self::Error(value) => value,
        }
    }

    fn valid(&self) -> bool {
        matches!(self, Self::Value(_) | Self::Throw(_))
    }
}

struct Sample<T> {
    outcome: T,
    time: Duration,
    execution: Duration,
    heap: Option<usize>,
}

struct Measurement<T> {
    outcome: T,
    median: Duration,
    execution_median: Duration,
    /// Median of per-sample time spent constructing the runtime and context.
    /// Calculated before sorting, never as the difference of independent medians.
    setup_median: Duration,
    min: Duration,
    max: Duration,
    heap: Option<usize>,
    stable: bool,
}

fn measure<T: Clone + PartialEq>(
    count: usize,
    mut run: impl FnMut() -> Sample<T>,
) -> Measurement<T> {
    let first = run();
    let mut times = vec![first.time];
    let mut executions = vec![first.execution];
    let mut setups = vec![first.time.saturating_sub(first.execution)];
    let mut stable = true;
    let mut heap = first.heap;
    for _ in 1..count {
        let sample = run();
        stable &= sample.outcome == first.outcome;
        times.push(sample.time);
        executions.push(sample.execution);
        setups.push(sample.time.saturating_sub(sample.execution));
        heap = sample.heap.or(heap);
    }
    times.sort_unstable();
    executions.sort_unstable();
    setups.sort_unstable();
    Measurement {
        outcome: first.outcome,
        median: times[times.len() / 2],
        execution_median: executions[executions.len() / 2],
        setup_median: setups[setups.len() / 2],
        min: times[0],
        max: times[times.len() - 1],
        heap,
        stable,
    }
}

/// Alternate engine order (A,B,B,A,...) within one benchmark item so
/// clock drift, CPU frequency and thermal changes are less order-dependent.
/// Samples still use isolated fresh runtimes; the existing aggregator computes
/// each engine's own medians from its own paired time/execution observations.
fn measure_paired<T: Clone + PartialEq>(
    count: usize,
    mut run_acro: impl FnMut() -> Sample<T>,
    mut run_quickjs: impl FnMut() -> Sample<T>,
) -> (Measurement<T>, Measurement<T>) {
    let mut acro_samples = Vec::with_capacity(count);
    let mut quickjs_samples = Vec::with_capacity(count);
    for index in 0..count {
        if index % 2 == 0 {
            acro_samples.push(run_acro());
            quickjs_samples.push(run_quickjs());
        } else {
            quickjs_samples.push(run_quickjs());
            acro_samples.push(run_acro());
        }
    }
    let mut acro_samples = acro_samples.into_iter();
    let mut quickjs_samples = quickjs_samples.into_iter();
    (
        measure(count, || {
            acro_samples.next().expect("one Acro sample per round")
        }),
        measure(count, || {
            quickjs_samples
                .next()
                .expect("one QuickJS sample per round")
        }),
    )
}

fn acro_sample(source: &str, heap_limit: usize, timeout: Duration) -> Sample<Outcome> {
    let start = Instant::now();
    let mut runtime = match Runtime::new(Limits {
        heap_bytes: heap_limit,
        ..Limits::default()
    }) {
        Ok(runtime) => runtime,
        Err(error) => {
            return Sample {
                outcome: Outcome::Error(format!("initialization: {error}")),
                time: start.elapsed(),
                execution: Duration::ZERO,
                heap: None,
            };
        }
    };
    runtime.set_deadline(Some(Instant::now() + timeout));
    let execution_start = Instant::now();
    let outcome = match runtime.eval(source) {
        Ok(value) => Outcome::Value(value.to_js_string()),
        Err(EvalError::Thrown { name, .. }) => Outcome::Throw(name),
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Syntax => {
            Outcome::Throw("SyntaxError".into())
        }
        Err(EvalError::Source(error)) if error.kind == SourceErrorKind::Unsupported => {
            Outcome::Unsupported(error.message.into())
        }
        Err(error) => Outcome::Error(error.to_string()),
    };
    let execution = execution_start.elapsed();
    let time = start.elapsed();
    runtime.collect_garbage();
    Sample {
        outcome,
        time,
        execution,
        heap: Some(runtime.heap_stats().used_bytes),
    }
}

fn quickjs_error(ctx: &rquickjs::Ctx<'_>, error: rquickjs::Error) -> Outcome {
    match error {
        rquickjs::Error::Exception => {
            let thrown = ctx.catch();
            let name = thrown
                .as_object()
                .and_then(|object| object.get::<_, String>("name").ok())
                .unwrap_or_else(|| "UnknownThrow".into());
            Outcome::Throw(name)
        }
        other => Outcome::Error(other.to_string()),
    }
}

fn quickjs_sample(source: &str, heap_limit: usize, timeout: Duration) -> Sample<Outcome> {
    let start = Instant::now();
    let runtime = match rquickjs::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            return Sample {
                outcome: Outcome::Error(format!("initialization: {error}")),
                time: start.elapsed(),
                execution: Duration::ZERO,
                heap: None,
            };
        }
    };
    runtime.set_memory_limit(heap_limit);
    let deadline = Instant::now() + timeout;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
    let context = match rquickjs::Context::full(&runtime) {
        Ok(context) => context,
        Err(error) => {
            return Sample {
                outcome: Outcome::Error(format!("context initialization: {error}")),
                time: start.elapsed(),
                execution: Duration::ZERO,
                heap: None,
            };
        }
    };
    let execution_start = Instant::now();
    let outcome = context.with(|ctx| {
        let mut options = rquickjs::context::EvalOptions::default();
        options.strict = false; // Both engines evaluate classic sloppy scripts.
        match ctx.eval_with_options::<rquickjs::Value, _>(source, options) {
            Ok(value) => {
                // Acro-ECMA's Runtime::eval already drains its Promise jobs.
                // QuickJS-NG needs the corresponding checkpoint explicitly;
                // otherwise async cases and timing boundaries are unequal.
                while ctx.execute_pending_job() {
                    if Instant::now() >= deadline {
                        return Outcome::Error("QuickJS Promise job deadline".into());
                    }
                }
                match value.get::<rquickjs::Coerced<String>>() {
                    Ok(value) => Outcome::Value(value.0),
                    Err(error) => quickjs_error(&ctx, error),
                }
            }
            Err(error) => quickjs_error(&ctx, error),
        }
    });
    let execution = execution_start.elapsed();
    let time = start.elapsed();
    // Keep QuickJS's global context alive through the post-GC measurement.
    // Acro-ECMA's Runtime/realm remains alive at the corresponding snapshot;
    // dropping only QuickJS's context first measured a mostly-empty runtime
    // (about 0.03 MiB in the reported run) against Acro's live realm.
    runtime.run_gc();
    let heap = usize::try_from(runtime.memory_usage().memory_used_size).ok();
    drop(context);
    Sample {
        outcome,
        time,
        execution,
        heap,
    }
}

/// A distinct diagnostic run, intentionally excluded from both engines'
/// sample distributions and from parity verdicts.
fn acro_phase_description(source: &str, opts: &Options) -> String {
    if !opts.profile_phases {
        return String::new();
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        let (mut runtime, init) = match Runtime::new_profiled(Limits {
            heap_bytes: opts.heap_bytes,
            ..Limits::default()
        }) {
            Ok(result) => result,
            Err(error) => return format!(" Acro phase profile unavailable: {error}."),
        };
        runtime.set_deadline(Some(Instant::now() + opts.timeout));
        let (result, phases) = runtime.eval_profiled(source);
        let before_gc = runtime.native_memory_stats();
        let collections_before = runtime.heap_stats().collections;
        runtime.collect_garbage();
        let gc_completed = runtime.heap_stats().collections > collections_before;
        let after_gc = runtime.native_memory_stats();
        let gc_status = if gc_completed {
            "completed"
        } else {
            "skipped/failed"
        };
        let status = if phases.completed {
            "complete"
        } else {
            "partial (early parse/compile/preflight failure)"
        };
        let error = result
            .err()
            .map_or_else(String::new, |e| format!("; result {e}"));
        format!(
            " Separate Acro diagnostic run ({status}{error}; excluded from timing medians): startup heap {:.4} ms, realm/bootstrap {:.4} ms, VM {:.4} ms (excluding deadline setup); preflight {:.4} ms, parse {:.4} ms, compile {:.4} ms, register/GC {:.4} ms, dispatch {:.4} ms, Promise jobs {:.4} ms, completion {:.4} ms. Native before/after explicit GC ({gc_status}): retained RegExp payload {} / {} bytes ({} / {} entries), compiled code {} / {} bytes, VM stack reservations {} / {} bytes, frame reservations {} / {} bytes; lookup table usable entries {} / {}. These are Acro-only phases and partial native categories, not QuickJS internal timings or process peak RSS.",
            init.heap.as_secs_f64() * 1000.0,
            init.realm.as_secs_f64() * 1000.0,
            init.vm.as_secs_f64() * 1000.0,
            phases.preflight.as_secs_f64() * 1000.0,
            phases.parse.as_secs_f64() * 1000.0,
            phases.compile.as_secs_f64() * 1000.0,
            phases.register.as_secs_f64() * 1000.0,
            phases.dispatch.as_secs_f64() * 1000.0,
            phases.jobs.as_secs_f64() * 1000.0,
            phases.completion.as_secs_f64() * 1000.0,
            before_gc.regexp_payload_bytes,
            after_gc.regexp_payload_bytes,
            before_gc.regexp_entries,
            after_gc.regexp_entries,
            before_gc.compiled_code_bytes,
            after_gc.compiled_code_bytes,
            before_gc.stack_capacity_bytes,
            after_gc.stack_capacity_bytes,
            before_gc.frame_capacity_bytes,
            after_gc.frame_capacity_bytes,
            before_gc.regexp_lookup_capacity,
            after_gc.regexp_lookup_capacity,
        )
    }));
    result.unwrap_or_else(|_| " Acro phase profile panicked (excluded from parity timings).".into())
}

fn test262_sample(
    case: &test262_runner::ReportCase,
    quickjs: bool,
    heap_bytes: usize,
) -> Sample<test262_runner::TestOutcome> {
    let start = Instant::now();
    let outcome = if quickjs {
        test262_runner::report_oracle(case, heap_bytes)
    } else {
        test262_runner::report_acro(case, heap_bytes)
    };
    Sample {
        outcome,
        time: start.elapsed(),
        execution: Duration::ZERO,
        heap: None,
    }
}

fn guarded_sample<T>(run: impl FnOnce() -> Sample<T>, on_panic: T) -> Sample<T> {
    let start = Instant::now();
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Sample {
        outcome: on_panic,
        time: start.elapsed(),
        execution: Duration::ZERO,
        heap: None,
    })
}

fn guarded_acro(source: &str, heap_bytes: usize, timeout: Duration) -> Sample<Outcome> {
    guarded_sample(
        || acro_sample(source, heap_bytes, timeout),
        Outcome::Error("Rust panic in Acro-ECMA".into()),
    )
}

fn guarded_quickjs(source: &str, heap_bytes: usize, timeout: Duration) -> Sample<Outcome> {
    guarded_sample(
        || quickjs_sample(source, heap_bytes, timeout),
        Outcome::Error("Rust panic in QuickJS-NG wrapper".into()),
    )
}

#[derive(Clone, Copy)]
enum Status {
    Pass,
    Mismatch,
    EngineFail,
    OracleFail,
    Skipped,
    Unstable,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Mismatch => "DIFFERENT",
            Self::EngineFail => "ACRO FAIL",
            Self::OracleFail => "ORACLE FAIL",
            Self::Skipped => "SKIPPED",
            Self::Unstable => "UNSTABLE",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Mismatch | Self::EngineFail => "fail",
            Self::OracleFail | Self::Skipped | Self::Unstable => "warn",
        }
    }
}

#[derive(Default)]
struct Summary {
    total: usize,
    pass: usize,
    mismatch: usize,
    engine_fail: usize,
    oracle_fail: usize,
    skipped: usize,
    unstable: usize,
    test262_rows: usize,
    test262_source_files: usize,
    non_test262_failures: usize,
    /// Variants that acro-ecma passes, those that QuickJS-NG fails included.
    test262_acro_passes: usize,
    workload_speedups: Vec<f64>,
    /// The speedups with the creation of the runtime.
    workload_total_speedups: Vec<f64>,
    gate: Option<GateReport>,
}

impl Summary {
    fn add(&mut self, status: Status, test262: bool) {
        self.total += 1;
        if test262 {
            self.test262_rows += 1;
        } else if !matches!(status, Status::Pass) {
            self.non_test262_failures += 1;
        }
        match status {
            Status::Pass => self.pass += 1,
            Status::Mismatch => self.mismatch += 1,
            Status::EngineFail => self.engine_fail += 1,
            Status::OracleFail => self.oracle_fail += 1,
            Status::Skipped => self.skipped += 1,
            Status::Unstable => self.unstable += 1,
        }
    }

    fn selected_clean(&self) -> bool {
        self.total > 0 && self.pass == self.total
    }
}

struct GateCheck {
    name: &'static str,
    passed: bool,
    detail: String,
}

#[derive(Default)]
struct GateReport {
    checks: Vec<GateCheck>,
}

impl GateReport {
    fn check(&mut self, name: &'static str, passed: bool, detail: impl Into<String>) {
        self.checks.push(GateCheck {
            name,
            passed,
            detail: detail.into(),
        });
    }

    fn passed(&self) -> bool {
        !self.checks.is_empty() && self.checks.iter().all(|check| check.passed)
    }
}

// Evidence is produced by separately audited integration, fuzz and memory
// runners, not inferred from the script-level differential test. Its integrity
// and underlying test coverage must be reviewed before accepting a PASS.
fn read_evidence(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let bytes = fs::read(path).map_err(|error| format!("evidence {}: {error}", path.display()))?;
    if bytes.len() > 65_536 {
        return Err("gate evidence exceeds 64 KiB".into());
    }
    let content = String::from_utf8(bytes).map_err(|error| format!("evidence UTF-8: {error}"))?;
    parse_evidence(&content)
}

fn parse_evidence(content: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (index, line) in content.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("evidence line {}: expected key=value", index + 1))?;
        if key.is_empty()
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            || value.trim().is_empty()
            || map
                .insert(key.to_string(), value.trim().to_string())
                .is_some()
        {
            return Err(format!(
                "evidence line {}: invalid or duplicate key",
                index + 1
            ));
        }
    }
    Ok(map)
}

/// The evidence that hosts, fuzzers and memory runners produce, by key and by the check it serves.
const EVIDENCE_CHECKS: [(&str, &str); 6] = [
    ("module_parity", "Module, import and export parity"),
    (
        "browser_host",
        "Acro-powered browser host binding integration",
    ),
    (
        "event_loop",
        "HTML event-loop, microtask and cleanup integration",
    ),
    (
        "gc_oom",
        "Weak references, compaction and OOM fault injection",
    ),
    ("fuzz", "Differential fuzzing and crash resistance"),
    (
        "browser_latency",
        "Browser workload latency and responsiveness",
    ),
];

/// Refuses evidence that no run could make pass: a missing field, or a revision other than the
/// one that the gate compares with. The values themselves are judged by the gate.
fn validate_evidence(evidence: &BTreeMap<String, String>) -> Result<(), String> {
    for (key, wanted) in [
        ("schema", "acro-replacement-v2"),
        ("quickjs_revision", QUICKJS_REVISION),
        ("test262_revision", TEST262_REVISION),
    ] {
        let found = evidence.get(key).map(String::as_str);
        if found != Some(wanted) {
            return Err(format!(
                "gate evidence: {key} must be {wanted}, not {found:?}"
            ));
        }
    }
    let required = ["acro_revision", "runner", "cells"];
    for key in required
        .into_iter()
        .chain(EVIDENCE_CHECKS.map(|(key, _)| key))
    {
        if !evidence.contains_key(key) {
            return Err(format!("gate evidence: {key} is missing"));
        }
    }
    Ok(())
}

/// Peaks of acro-ecma and of QuickJS-NG, by cell and metric.
type Cells = BTreeMap<(String, String), (f64, f64)>;

/// The peaks that `scripts/acro-ecma-cells.py --csv` wrote. A row that is malformed, or there twice, is an error.
fn parse_cells(content: &str) -> Result<Cells, String> {
    let mut lines = content.lines();
    if lines.next() != Some("cell,metric,first,second,ratio") {
        return Err("cells: unknown columns".into());
    }
    let mut cells = BTreeMap::new();
    for line in lines {
        let fields: Vec<&str> = line.split(',').collect();
        let [cell, metric, first, second, _] = fields[..] else {
            return Err(format!("cells: malformed row {line}"));
        };
        let value = |text: &str| {
            (text.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value > 0.0)
                .ok_or_else(|| format!("cells: malformed row {line}"))
        };
        let pair = (value(first)?, value(second)?);
        let key = (cell.to_owned(), metric.to_owned());
        if cells.insert(key, pair).is_some() {
            return Err(format!("cells: {cell} has two rows of {metric}"));
        }
    }
    Ok(cells)
}

/// Whether acro-ecma's peak of `metric` is at most QuickJS-NG's in every workload, and which
/// workloads fail that or have no row.
fn compare_peaks(cells: &Cells, metric: &str) -> (bool, String) {
    let mut failures = Vec::new();
    for (name, ..) in WORKLOADS {
        match cells.get(&((*name).to_owned(), metric.to_owned())) {
            None => failures.push(format!("{name}: missing")),
            Some((acro, quickjs)) if acro > quickjs => {
                failures.push(format!("{name}: {acro} > {quickjs} MiB"));
            }
            Some(_) => {}
        }
    }
    let passed = failures.is_empty() && !WORKLOADS.is_empty();
    let count = WORKLOADS.len();
    (
        passed,
        format!(
            "workloads: {count}; failures: {}: {}",
            failures.len(),
            failures.join(", ")
        ),
    )
}

fn git_revision(dir: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .args(["-C"])
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|error| format!("git revision {}: {error}", dir.display()))?;
    if !output.status.success() {
        return Err(format!("git revision failed for {}", dir.display()));
    }
    String::from_utf8(output.stdout)
        .map(|value| value.trim().to_string())
        .map_err(|error| format!("git revision output: {error}"))
}

fn git_clean(dir: &Path) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain", "--untracked-files=all"])
        .output()
        .is_ok_and(|output| output.status.success() && output.stdout.is_empty())
}

/// A release gate must consume the pinned corpus, not silently treat a
/// missing, misplaced or arbitrarily newer checkout as passing coverage.
/// Diagnosing this before creating the HTML avoids spending hours on a run
/// which cannot satisfy the release gate.
fn validate_test262_checkout(root: &Path, replacement_gate: bool) -> Result<(), String> {
    if !root.join("harness/assert.js").is_file() || !root.join("test").is_dir() {
        let reason = if !root.exists() {
            "the directory does not exist"
        } else if !root.is_dir() {
            "the path is not a directory"
        } else {
            "harness/assert.js or the test/ directory is missing"
        };
        return Err(format!(
            "Test262 checkout {} is invalid: {reason}.\n\
             --test262 must name the checkout root (containing harness/assert.js and test/).\n\
             To prepare the required pinned checkout from the repository root,\n\
             use an empty destination and run:\n\
               git clone https://github.com/tc39/test262.git target/test262\n\
               git -C target/test262 checkout {TEST262_REVISION}\n\
             If the destination already exists, select a different empty path\n\
             and pass that path to --test262. The benchmark never downloads a corpus automatically.",
            root.display()
        ));
    }
    if replacement_gate {
        let revision = git_revision(root).map_err(|error| {
            format!(
                "--replacement-gate requires a Git checkout of pinned Test262 at {}: {error}",
                root.display()
            )
        })?;
        if revision != TEST262_REVISION {
            return Err(format!(
                "Test262 checkout {} is at revision {revision}, but the replacement gate requires\n\
                 {TEST262_REVISION}. Check out that exact commit before rerunning the gate:\n\
                   git -C {} checkout {TEST262_REVISION}",
                root.display(),
                root.display()
            ));
        }
    }
    Ok(())
}

fn evaluate_gate(
    opts: &Options,
    summary: &Summary,
    all_test262_paths: usize,
    evidence: Result<BTreeMap<String, String>, String>,
) -> GateReport {
    let mut gate = GateReport::default();
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let acro_revision = git_revision(&repository);
    let corpus_revision = opts.test262.as_ref().map(|root| git_revision(root));
    let corpus_clean = opts.test262.as_ref().is_some_and(|root| git_clean(root));
    gate.check(
        "Complete pinned Test262 corpus",
        corpus_revision
            .as_ref()
            .is_some_and(|rev| rev.as_ref().is_ok_and(|rev| rev == TEST262_REVISION))
            && corpus_clean
            && summary.test262_source_files == all_test262_paths
            && all_test262_paths > 0,
        format!(
            "revision: {:?}; no changed or extra files: {corpus_clean}; enumerated: {all_test262_paths}; processed: {}",
            corpus_revision, summary.test262_source_files
        ),
    );
    gate.check(
        "Every QuickJS-passing Test262 variant passes Acro",
        summary.test262_rows > 0
            && summary.skipped == 0
            && summary.engine_fail == 0
            && summary.mismatch == 0
            && summary.unstable == 0,
        format!(
            "variants: {}; engine failures: {}; skipped: {}; unstable: {}",
            summary.test262_rows, summary.engine_fail, summary.skipped, summary.unstable
        ),
    );
    gate.check(
        "Every Test262 variant passes Acro, whatever QuickJS does",
        summary.test262_rows > 0 && summary.test262_acro_passes == summary.test262_rows,
        format!(
            "variants: {}; passed by Acro: {}",
            summary.test262_rows, summary.test262_acro_passes
        ),
    );
    gate.check(
        "Differential and workload parity",
        summary.non_test262_failures == 0 && summary.total > summary.test262_rows,
        format!("non-Test262 failures: {}", summary.non_test262_failures),
    );
    let expected_workloads = WORKLOADS.len();
    let geo = if summary.workload_speedups.len() == expected_workloads
        && summary
            .workload_speedups
            .iter()
            .all(|ratio| ratio.is_finite() && *ratio > 0.0)
    {
        Some(
            (summary
                .workload_speedups
                .iter()
                .map(|ratio| ratio.ln())
                .sum::<f64>()
                / expected_workloads as f64)
                .exp(),
        )
    } else {
        None
    };
    gate.check(
        "Throughput: >=1.3x geomean, no regression",
        geo.is_some_and(|value| value >= 1.3)
            && summary.workload_speedups.iter().all(|ratio| *ratio >= 1.0),
        format!(
            "geomean: {geo:?}; measured workloads: {}/{}; speedups: {:?}",
            summary.workload_speedups.len(),
            expected_workloads,
            summary.workload_speedups
        ),
    );
    gate.check(
        "Runtime creation included: no regression",
        summary.workload_total_speedups.len() == expected_workloads
            && (summary.workload_total_speedups.iter()).all(|ratio| *ratio >= 1.0),
        format!("speedups: {:?}", summary.workload_total_speedups),
    );
    gate.check(
        "Clean, identifiable source revision",
        acro_revision.is_ok() && git_clean(&repository),
        format!(
            "revision: {acro_revision:?}; no changed or extra files: {}",
            git_clean(&repository)
        ),
    );

    let evidence = match evidence {
        Ok(evidence) => evidence,
        Err(error) => {
            gate.check("Independent evidence readable", false, error);
            return gate;
        }
    };
    gate.check(
        "Evidence identifies the exact runners and revisions",
        evidence
            .get("schema")
            .is_some_and(|value| value == "acro-replacement-v2")
            && evidence.get("acro_revision") == acro_revision.as_ref().ok()
            && evidence
                .get("quickjs_revision")
                .is_some_and(|rev| rev == QUICKJS_REVISION)
            && evidence
                .get("test262_revision")
                .is_some_and(|rev| rev == TEST262_REVISION)
            && evidence
                .get("runner")
                .is_some_and(|runner| runner.len() >= 8),
        format!(
            "runner: {:?}; Acro: {:?}; QuickJS: {:?}; Test262: {:?}",
            evidence.get("runner"),
            evidence.get("acro_revision"),
            evidence.get("quickjs_revision"),
            evidence.get("test262_revision")
        ),
    );
    for (key, name) in EVIDENCE_CHECKS {
        gate.check(
            name,
            evidence.get(key).is_some_and(|value| value == "pass"),
            format!("independent evidence {key}: {:?}", evidence.get(key)),
        );
    }
    let cells = evidence
        .get("cells")
        .ok_or_else(|| "cells: missing".to_owned())
        .and_then(|path| {
            let folder = (opts.gate_evidence.as_deref()).and_then(Path::parent);
            let path = folder.unwrap_or(Path::new("")).join(path);
            fs::read_to_string(&path).map_err(|error| format!("cells {}: {error}", path.display()))
        })
        .and_then(|content| parse_cells(&content));
    for (metric, name) in [
        ("heap", "Peak heap <= QuickJS-NG in every workload"),
        (
            "rss",
            "Peak resident memory <= QuickJS-NG in every workload",
        ),
    ] {
        let (passed, detail) = match &cells {
            Ok(cells) => compare_peaks(cells, metric),
            Err(error) => (false, error.clone()),
        };
        gate.check(name, passed, detail);
    }
    gate
}

fn compare(a: &Measurement<Outcome>, q: &Measurement<Outcome>) -> Status {
    if !a.stable || !q.stable {
        Status::Unstable
    } else if !q.outcome.valid() {
        Status::OracleFail
    } else if !a.outcome.valid() {
        Status::EngineFail
    } else if a.outcome == q.outcome {
        Status::Pass
    } else {
        Status::Mismatch
    }
}

/// A workload must complete: the same exception in both engines is not a result.
fn compare_workload(a: &Measurement<Outcome>, q: &Measurement<Outcome>) -> Status {
    let completed = |side: &Measurement<Outcome>| matches!(&side.outcome, Outcome::Value(value) if !matches!(&**value, "" | "undefined" | "NaN"));
    match compare(a, q) {
        Status::Pass if !completed(a) => Status::EngineFail,
        status => status,
    }
}

fn compare_test262(
    case: &test262_runner::ReportCase,
    a: &Measurement<test262_runner::TestOutcome>,
    q: &Measurement<test262_runner::TestOutcome>,
) -> Status {
    if !a.stable || !q.stable {
        Status::Unstable
    } else if !test262_runner::report_pass(case, &q.outcome) {
        Status::OracleFail
    } else if !test262_runner::report_pass(case, &a.outcome) {
        Status::EngineFail
    } else {
        Status::Pass
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn time_html(duration: Duration, min: Duration, max: Duration) -> String {
    format!(
        "<span title=\"min {} ns; median {} ns; max {} ns\">{:.3} ms</span>",
        min.as_nanos(),
        duration.as_nanos(),
        max.as_nanos(),
        duration.as_secs_f64() * 1_000.0
    )
}

fn ratio(a: Duration, q: Duration) -> String {
    if a.is_zero() {
        return "—".into();
    }
    format!("{:.2}×", q.as_secs_f64() / a.as_secs_f64())
}

fn heap_html(bytes: Option<usize>) -> String {
    bytes.map_or_else(
        || "n/a".into(),
        |bytes| format!("{:.2} MiB", bytes as f64 / 1048576.0),
    )
}

struct Item<'a> {
    suite: &'a str,
    name: &'a str,
    description: &'a str,
    script: &'a str,
    acro: String,
    oracle: String,
    a_time: Duration,
    q_time: Duration,
    a_min: Duration,
    a_max: Duration,
    q_min: Duration,
    q_max: Duration,
    a_heap: Option<usize>,
    q_heap: Option<usize>,
    status: Status,
}

fn write_row(out: &mut impl Write, item: &Item<'_>, row: usize) -> io::Result<()> {
    let acro_time = if matches!(item.status, Status::Skipped) {
        "not run".to_owned()
    } else {
        time_html(item.a_time, item.a_min, item.a_max)
    };
    let oracle_time = if matches!(item.status, Status::Skipped) {
        "not run".to_owned()
    } else {
        time_html(item.q_time, item.q_min, item.q_max)
    };
    writeln!(
        out,
        "<tr data-suite=\"{}\" data-status=\"{}\"><td class=\"num\">{row}</td>\
         <td><small>{}</small><div class=\"case\">{}</div><p>{}</p>\
         <details><summary>Source and full results</summary><pre>{}</pre>\
         <p><b>Acro-ECMA:</b> {}</p><p><b>QuickJS-NG:</b> {}</p></details></td>\
         <td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>\
         <td><span class=\"badge {}\">{}</span></td></tr>",
        escape(item.suite),
        item.status.class(),
        escape(item.suite),
        escape(item.name),
        escape(item.description),
        escape(item.script),
        escape(&item.acro),
        escape(&item.oracle),
        acro_time,
        oracle_time,
        ratio(item.a_time, item.q_time),
        heap_html(item.a_heap),
        heap_html(item.q_heap),
        item.status.class(),
        item.status.label(),
    )
}

fn write_header(out: &mut impl Write, opts: &Options) -> io::Result<()> {
    writeln!(
        out,
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Acro-ECMA / QuickJS-NG parity matrix</title>
<style>
:root{{color-scheme:light;font:15px/1.55 system-ui, sans-serif;background:#f3f6fa;color:#18263a}}
body{{margin:0 auto;max-width:1900px;padding:28px 24px}}
h1{{letter-spacing:-.035em;font-size:2.1rem;margin:0}}
.sub{{color:#53677d}}.banner{{background:white;border:1px solid #dce5ef;padding:20px 24px;border-radius:14px;margin:20px 0}}
.warning{{border-left:5px solid #dc8b19;background:#fff7e9;padding:12px 16px;margin:14px 0}}
.stats{{display:flex;flex-wrap:wrap;gap:14px}}.stat{{border:1px solid #dce5ef;border-radius:10px;background:#fff;padding:10px 18px;min-width:120px}}
.stat b{{display:block;font-size:1.65rem}}.toolbar{{display:flex;gap:12px;align-items:center;flex-wrap:wrap;margin:22px 0}}
input,select{{font:inherit;border:1px solid #aec1d5;border-radius:8px;padding:10px;max-width:100%}}
input{{width:380px}}.table-wrap{{overflow:auto;background:white;border:1px solid #dce5ef;border-radius:12px}}
table{{border-collapse:collapse;width:100%;min-width:1100px}}th,td{{padding:11px 12px;text-align:left;vertical-align:top;border-bottom:1px solid #e9edf2}}
th{{position:sticky;top:0;background:#eaf0f7;z-index:1;white-space:nowrap}}
tr:hover{{background:#f7faff}}td:nth-child(n+3){{white-space:nowrap;font-variant-numeric:tabular-nums}}
.num{{color:#65788e}}small{{font-weight:650;color:#53677d}}.case{{font-weight:650;max-width:650px;overflow-wrap:anywhere}}
td p{{color:#53677d;margin:5px 0;max-width:700px}}details{{margin:8px 0}}details pre{{white-space:pre-wrap;overflow-wrap:anywhere;max-height:320px;overflow-y:auto;background:#f2f5f9;padding:12px;border-radius:8px}}
.badge{{display:inline-block;padding:3px 9px;border-radius:20px;font-size:.77rem;font-weight:750;white-space:nowrap}}
.badge.pass{{background:#dcfce7;color:#12613a}}.badge.fail{{background:#fee2e2;color:#991b1b}}.badge.warn{{background:#fef3c7;color:#92400e}}
footer{{margin:20px 0;color:#53677d}}code{{background:#edf1f7;padding:1px 4px;border-radius:3px}}
</style></head><body><h1>Acro-ECMA <span class="sub">vs</span> QuickJS-NG</h1>
<p class="sub">Differential parity, Test262 conformance and fresh-runtime timing matrix. Frozen QuickJS-NG is the oracle.</p>
<section class="banner"><h2>Review verdict</h2>
<p id="tested">Running selected cases: see completion summary below.</p>
<div class="warning"><b>Replacement must pass every declared release gate.</b>
Selected-case agreement alone cannot establish complete ECMAScript/Web API parity.
Use <code>--replacement-gate</code> with complete pinned Test262 coverage and independent
browser/GC/fuzz/peak-memory evidence. A gate PASS remains conditional on auditing that evidence.</div>
<p>Time is measured as <b>fresh runtime creation + compile/evaluate + outcome conversion</b>
for both engines. Differential, workload and custom-script samples alternate engine order
(Acro/QuickJS, then QuickJS/Acro) to reduce systematic clock drift; Test262 variants
are measured separately. Per-item min/median/max are available by hovering the times.
The strict throughput gate separately measures evaluate + outcome conversion, excluding runtime/context setup.
Managed heap figures are post-GC with both engines' global contexts still alive,
and use each engine's distinct accounting model;
they are <b>not directly comparable RSS measurements</b>.</p>
<p><b>Samples:</b> {} per differential/workload, {} per Test262 variant.
<b>Heap cap:</b> {} bytes. <b>Workload size:</b> {}%.
<b>Non-Test262 timeout:</b> {} s (Test262 harness: 10 s).
<b>Test262:</b> {}.</p></section>
<div class="stats" id="stats"></div>
<div class="toolbar"><input id="search" placeholder="Find case, path, feature or result" aria-label="Filter cases">
<select id="suite"><option value="">All suites</option><option value="differential">Differential</option>
<option value="workload">Workload</option><option value="custom">Custom JS</option>
<option value="Test262">Test262</option></select>
<select id="status"><option value="">All statuses</option><option value="pass">Passed</option>
<option value="fail">Failed</option><option value="warn">Inconclusive/skipped</option></select>
<span id="shown"></span></div>
<div class="table-wrap"><table><thead><tr><th>#</th><th>Item and review details</th>
<th>Acro-ECMA</th><th>QuickJS-NG</th><th>QJS / Acro</th>
<th>Acro heap</th><th>QuickJS heap</th><th>Parity</th></tr></thead><tbody id="matrix-rows">"#,
        opts.samples,
        opts.test262_samples,
        opts.heap_bytes,
        opts.workload_percent,
        opts.timeout.as_secs(),
        if opts.test262.is_some() {
            "provided"
        } else {
            "NOT PROVIDED"
        },
    )
}

fn write_footer(
    out: &mut impl Write,
    summary: &Summary,
    opts: &Options,
    full: bool,
) -> io::Result<()> {
    let reason = if summary.gate.as_ref().is_some_and(GateReport::passed) {
        "All declared release checks passed; independent evidence must still be audited before the browser switch."
    } else if opts.test262.is_none() {
        "No Test262 checkout supplied; only the built-in differential and workload suites ran."
    } else if !full {
        "A Test262 subset or source-file limit was used; this is not full conformance coverage."
    } else if summary.skipped > 0 {
        "Test262 has skipped or unsupported cases; full conformance has not been demonstrated."
    } else {
        "Engine-level tests cannot establish browser host integration or all production gates."
    };
    let mut gate_html = String::new();
    let verdict = if let Some(gate) = &summary.gate {
        gate_html.push_str("<section class=\"banner\"><h2>Full replacement gate</h2><table><thead><tr><th>Required check</th><th>Verdict</th><th>Evidence</th></tr></thead><tbody>");
        for check in &gate.checks {
            let state = if check.passed { "PASS" } else { "BLOCKED" };
            gate_html.push_str(&format!(
                "<tr><td>{}</td><td><span class=\"badge {}\">{state}</span></td><td>{}</td></tr>",
                escape(check.name),
                if check.passed { "pass" } else { "fail" },
                escape(&check.detail)
            ));
        }
        gate_html.push_str("</tbody></table><p>External evidence is an auditable input, not a cryptographic proof: reviewers must validate the runner, coverage and raw logs. A gate PASS establishes readiness against the declared release policy, not formal equivalence for all possible programs.</p></section>");
        if gate.passed() {
            "RELEASE GATES PASSED (subject to evidence audit)"
        } else {
            "BLOCKED"
        }
    } else {
        "NOT ESTABLISHED"
    };
    writeln!(
        out,
        // The embedded selector `"#matrix-rows tr"` contains the terminator
        // of an r#"..."# literal. Use two hashes so the JavaScript is kept
        // verbatim instead of being parsed as Rust source.
        r##"</tbody></table></div><footer><h2>Completed report</h2>
<p><b>Selected cases:</b> {}. <b>Pass:</b> {}. <b>Different:</b> {}.
<b>Acro failures:</b> {}. <b>Oracle failures:</b> {}.
<b>Skipped:</b> {}. <b>Unstable:</b> {}.
<b>Test262 variants:</b> {} across {} source files.</p>
<div class="warning"><b>Full replacement readiness: {}.</b> {}<br>
In gate mode, passing all required checks supports a controlled QuickJS-NG replacement decision, subject to independent verification of the evidence.</div>
{}
<p>Report generated offline. Failures and skips are preserved; no implicit skips count as passes.</p></footer>
<script>
const rows=Array.from(document.querySelectorAll("#matrix-rows tr"));
const search=document.getElementById("search"),suite=document.getElementById("suite"),
status=document.getElementById("status"),shown=document.getElementById("shown");
const stats=[["Items",{}],["Passed",{}],["Different",{}],["Acro fails",{}],
["Oracle fails",{}],["Skipped",{}],["Unstable",{}]];
document.getElementById("stats").innerHTML=stats.map(([label,value])=>
  '<div class="stat"><b>'+value+'</b>'+label+'</div>').join('');
document.getElementById("tested").textContent={:?};
function filter(){{
 const q=search.value.toLowerCase(),s=suite.value,k=status.value;
 let n=0;
 for(const row of rows){{
  const show=(!q||row.textContent.toLowerCase().includes(q))
    &&(!s||row.dataset.suite===s)&&(!k||row.dataset.status===k);
  row.hidden=!show;if(show)n++;
 }}
 shown.textContent=n+' of '+rows.length+' rows visible';
}}
let pending; search.addEventListener("input",()=>{{clearTimeout(pending);pending=setTimeout(filter,150)}});
suite.addEventListener("change",filter);status.addEventListener("change",filter);filter();
</script></body></html>"##,
        summary.total,
        summary.pass,
        summary.mismatch,
        summary.engine_fail,
        summary.oracle_fail,
        summary.skipped,
        summary.unstable,
        summary.test262_rows,
        summary.test262_source_files,
        verdict,
        escape(reason),
        gate_html,
        summary.total,
        summary.pass,
        summary.mismatch,
        summary.engine_fail,
        summary.oracle_fail,
        summary.skipped,
        summary.unstable,
        if summary.gate.as_ref().is_some_and(GateReport::passed) {
            "All declared replacement gates passed. Review the independent evidence before switching."
        } else if summary.selected_clean() {
            "Selected rows agree; full replacement requirements remain unproven."
        } else {
            "Selected rows include failures or incomplete verdicts. Replacement readiness is NOT ESTABLISHED."
        },
    )
}

fn open_report(path: &Path) {
    let file = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let opened = if cfg!(target_os = "macos") {
        Command::new("open").arg(&file).spawn()
    } else if cfg!(target_os = "windows") {
        Command::new("explorer.exe").arg(&file).spawn()
    } else {
        Command::new("xdg-open").arg(&file).spawn()
    };
    if let Err(error) = opened {
        eprintln!(
            "Could not open {}: {error}. Use the file path directly.",
            file.display()
        );
    }
}

fn run(opts: &Options) -> Result<Summary, String> {
    // Validate the external corpus before touching any previous report.
    let test262_paths = match &opts.test262 {
        Some(root) => {
            validate_test262_checkout(root, opts.replacement_gate)?;
            Some(test262_runner::report_paths(root, &opts.subsets)?)
        }
        None => None,
    };
    // Evidence that cannot pass is refused before the corpus, which takes far longer, runs.
    let evidence = match (&opts.gate_evidence, opts.replacement_gate) {
        (Some(path), true) => {
            let evidence = read_evidence(path)?;
            validate_evidence(&evidence)?;
            Some(evidence)
        }
        _ => None,
    };
    let scripts = opts
        .scripts
        .iter()
        .map(|path| {
            fs::read_to_string(path)
                .map(|source| (path, source))
                .map_err(|error| format!("script {}: {error}", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(parent) = opts
        .output
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| format!("create report directory: {error}"))?;
    }
    let file = File::create(&opts.output).map_err(|error| format!("report: {error}"))?;
    let mut out = BufWriter::new(file);
    write_header(&mut out, opts).map_err(|error| format!("HTML header: {error}"))?;
    let mut summary = Summary::default();
    let all_test262_paths = test262_paths.as_ref().map_or(0, Vec::len);
    let filtered = |name: &str| opts.filter.as_deref().is_none_or(|f| name.contains(f));

    for (i, source) in differential_cases::PROGRAMS.iter().enumerate() {
        let name = format!("Differential #{:03}", i + 1);
        if !filtered(&name) && !filtered(source) {
            continue;
        }
        let (acro, quickjs) = measure_paired(
            opts.samples,
            || guarded_acro(source, opts.heap_bytes, opts.timeout),
            || guarded_quickjs(source, opts.heap_bytes, opts.timeout),
        );
        let status = compare(&acro, &quickjs);
        summary.add(status, false);
        let mut description = format!(
            "Exact completion string or thrown exception type; isolated classic script. Evaluate+conversion median: Acro {:.3} ms; QuickJS {:.3} ms. Paired runtime/context setup median: Acro {:.3} ms; QuickJS {:.3} ms. Setup includes runtime construction and deadline/interrupt configuration; both medians are taken from matching individual samples.",
            acro.execution_median.as_secs_f64() * 1000.0,
            quickjs.execution_median.as_secs_f64() * 1000.0,
            acro.setup_median.as_secs_f64() * 1000.0,
            quickjs.setup_median.as_secs_f64() * 1000.0,
        );
        description.push_str(&acro_phase_description(source, opts));
        write_row(
            &mut out,
            &Item {
                suite: "differential",
                name: &name,
                description: &description,
                script: source,
                acro: format!("{}: {}", acro.outcome.label(), acro.outcome.details()),
                oracle: format!("{}: {}", quickjs.outcome.label(), quickjs.outcome.details()),
                a_time: acro.median,
                q_time: quickjs.median,
                a_min: acro.min,
                a_max: acro.max,
                q_min: quickjs.min,
                q_max: quickjs.max,
                a_heap: acro.heap,
                q_heap: quickjs.heap,
                status,
            },
            summary.total,
        )
        .map_err(|error| error.to_string())?;
        println!(
            "{}  {}  {}",
            status.label(),
            name,
            ratio(acro.median, quickjs.median)
        );
    }

    for (name, template, iterations) in WORKLOADS {
        if !filtered(name) {
            continue;
        }
        let count = (u64::from(*iterations) * u64::from(opts.workload_percent) / 100).max(1);
        let count = u32::try_from(count).map_err(|_| "workload size overflow")?;
        let source = workload_source(template, count);
        let (acro, quickjs) = measure_paired(
            opts.samples,
            || guarded_acro(&source, opts.heap_bytes, opts.timeout),
            || guarded_quickjs(&source, opts.heap_bytes, opts.timeout),
        );
        let status = compare_workload(&acro, &quickjs);
        summary.add(status, false);
        let speedup_of = |acro: Duration, quickjs: Duration| {
            if matches!(status, Status::Pass) && !acro.is_zero() {
                quickjs.as_secs_f64() / acro.as_secs_f64()
            } else {
                f64::NAN
            }
        };
        let speedup = speedup_of(acro.execution_median, quickjs.execution_median);
        summary.workload_speedups.push(speedup);
        (summary.workload_total_speedups).push(speedup_of(acro.median, quickjs.median));
        let mut description = format!(
            "Shared engine_vs_quickjs workload. {count} iterations, {}% of the reference size; returns a checksum. Evaluate+conversion median: Acro {:.3} ms; QuickJS {:.3} ms; speedup {:.3}x (distinct from the fresh-runtime time columns).",
            opts.workload_percent,
            acro.execution_median.as_secs_f64() * 1000.0,
            quickjs.execution_median.as_secs_f64() * 1000.0,
            speedup,
        );
        description.push_str(&acro_phase_description(&source, opts));
        write_row(
            &mut out,
            &Item {
                suite: "workload",
                name,
                description: &description,
                script: &source,
                acro: format!("{}: {}", acro.outcome.label(), acro.outcome.details()),
                oracle: format!("{}: {}", quickjs.outcome.label(), quickjs.outcome.details()),
                a_time: acro.median,
                q_time: quickjs.median,
                a_min: acro.min,
                a_max: acro.max,
                q_min: quickjs.min,
                q_max: quickjs.max,
                a_heap: acro.heap,
                q_heap: quickjs.heap,
                status,
            },
            summary.total,
        )
        .map_err(|error| error.to_string())?;
        println!(
            "{}  {}  {}",
            status.label(),
            name,
            ratio(acro.median, quickjs.median)
        );
    }

    for (path, source) in &scripts {
        let name = path.display().to_string();
        let (acro, quickjs) = measure_paired(
            opts.samples,
            || guarded_acro(source, opts.heap_bytes, opts.timeout),
            || guarded_quickjs(source, opts.heap_bytes, opts.timeout),
        );
        let status = compare(&acro, &quickjs);
        summary.add(status, false);
        let description = format!(
            "User-supplied classic JavaScript file, isolated fresh runtime per sample.{}",
            acro_phase_description(source, opts),
        );
        write_row(
            &mut out,
            &Item {
                suite: "custom",
                name: &name,
                description: &description,
                script: source,
                acro: format!("{}: {}", acro.outcome.label(), acro.outcome.details()),
                oracle: format!("{}: {}", quickjs.outcome.label(), quickjs.outcome.details()),
                a_time: acro.median,
                q_time: quickjs.median,
                a_min: acro.min,
                a_max: acro.max,
                q_min: quickjs.min,
                q_max: quickjs.max,
                a_heap: acro.heap,
                q_heap: quickjs.heap,
                status,
            },
            summary.total,
        )
        .map_err(|error| error.to_string())?;
        println!(
            "{}  {}  {}",
            status.label(),
            name,
            ratio(acro.median, quickjs.median)
        );
    }

    let mut full_test262 = false;
    if let (Some(root), Some(paths)) = (&opts.test262, test262_paths) {
        // A source-file limit makes coverage partial even when the selected
        // files all pass. A folder subset is never full Test262 coverage.
        full_test262 =
            opts.subsets.len() == 1 && opts.subsets[0] == "test" && opts.max_test262.is_none();
        for path in paths.iter().take(opts.max_test262.unwrap_or(usize::MAX)) {
            summary.test262_source_files += 1;
            match test262_runner::report_cases(root, path) {
                Ok(cases) => {
                    for case in cases {
                        let acro = measure(opts.test262_samples, || {
                            test262_sample(&case, false, opts.heap_bytes)
                        });
                        let quickjs = measure(opts.test262_samples, || {
                            test262_sample(&case, true, opts.heap_bytes)
                        });
                        let status = compare_test262(&case, &acro, &quickjs);
                        summary.add(status, true);
                        summary.test262_acro_passes += usize::from(
                            acro.stable && test262_runner::report_pass(&case, &acro.outcome),
                        );
                        write_row(
                            &mut out,
                            &Item {
                                suite: "Test262",
                                name: &case.name,
                                description: &case.description,
                                script: &case.display_source,
                                acro: format!("{:?}", acro.outcome),
                                oracle: format!("{:?}", quickjs.outcome),
                                a_time: acro.median,
                                q_time: quickjs.median,
                                a_min: acro.min,
                                a_max: acro.max,
                                q_min: quickjs.min,
                                q_max: quickjs.max,
                                a_heap: None,
                                q_heap: None,
                                status,
                            },
                            summary.total,
                        )
                        .map_err(|error| error.to_string())?;
                    }
                }
                Err(reason) => {
                    summary.add(Status::Skipped, true);
                    write_row(
                        &mut out,
                        &Item {
                            suite: "Test262",
                            name: path,
                            description: &reason,
                            script: "",
                            acro: "skipped".into(),
                            oracle: "skipped".into(),
                            a_time: Duration::ZERO,
                            q_time: Duration::ZERO,
                            a_min: Duration::ZERO,
                            a_max: Duration::ZERO,
                            q_min: Duration::ZERO,
                            q_max: Duration::ZERO,
                            a_heap: None,
                            q_heap: None,
                            status: Status::Skipped,
                        },
                        summary.total,
                    )
                    .map_err(|error| error.to_string())?;
                }
            }
            if summary.test262_source_files % 1000 == 0 {
                println!(
                    "Test262: {} source files, {} variants",
                    summary.test262_source_files, summary.test262_rows
                );
                out.flush()
                    .map_err(|error| format!("flush report: {error}"))?;
            }
        }
    }
    if opts.replacement_gate {
        let evidence = evidence.ok_or("the replacement gate has no evidence");
        summary.gate = Some(evaluate_gate(
            opts,
            &summary,
            all_test262_paths,
            evidence.map_err(str::to_owned),
        ));
    }
    write_footer(&mut out, &summary, opts, full_test262)
        .map_err(|error| format!("HTML footer: {error}"))?;
    out.flush()
        .map_err(|error| format!("write report: {error}"))?;
    Ok(summary)
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{}", usage());
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("{error}\n{}", usage());
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(summary) => {
            println!(
                "Report: {} | {} pass / {} selected ({} skipped, {} oracle failures)",
                options.output.display(),
                summary.pass,
                summary.total,
                summary.skipped,
                summary.oracle_fail
            );
            match &summary.gate {
                Some(gate) => {
                    let passed = gate.checks.iter().filter(|check| check.passed).count();
                    println!(
                        "Replacement gate: {passed}/{} checks passed; {}",
                        gate.checks.len(),
                        if gate.passed() {
                            "RELEASE GATES PASSED (evidence audit required)"
                        } else {
                            "BLOCKED"
                        }
                    );
                }
                None => println!(
                    "Full QuickJS-NG replacement readiness is NOT established by this report."
                ),
            }
            if options.open {
                open_report(&options.output);
            }
            if summary.gate.as_ref().is_some_and(GateReport::passed)
                || (summary.gate.is_none() && summary.selected_clean())
            {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("parity_bench: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence_lines() -> String {
        let mut lines = format!(
            "# Made for this test\nschema=acro-replacement-v2\nquickjs_revision={QUICKJS_REVISION}\n\
             test262_revision={TEST262_REVISION}\nacro_revision=0\nrunner=a test runner\ncells=cells.csv\n"
        );
        for (key, _) in EVIDENCE_CHECKS {
            lines.push_str(&format!("{key}=pass\n"));
        }
        lines
    }

    #[test]
    fn gate_evidence_accepts_required_revision_and_rejects_invalid_lines() {
        let entry = format!("test262_revision={TEST262_REVISION}\n");
        let map = parse_evidence(&entry).expect("required key must be accepted");
        assert_eq!(
            map.get("test262_revision").map(String::as_str),
            Some(TEST262_REVISION)
        );
        assert!(parse_evidence(&entry.repeat(2)).is_err());
        for bad in ["=x", "a=", "a-b=x", "A=x", "key only", "a b=x"] {
            assert!(parse_evidence(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn gate_evidence_without_any_one_field_is_refused() {
        let lines = evidence_lines();
        let whole = parse_evidence(&lines).expect("parses");
        assert_eq!(validate_evidence(&whole), Ok(()));
        for key in whole.keys() {
            let mut partial = whole.clone();
            partial.remove(key);
            assert!(validate_evidence(&partial).is_err(), "{key}");
        }
        for key in ["schema", "quickjs_revision", "test262_revision"] {
            let mut stale = whole.clone();
            stale.insert(key.into(), "stale".into());
            assert!(validate_evidence(&stale).is_err(), "{key}");
        }
    }

    #[test]
    fn peaks_need_a_row_of_every_workload() {
        let header = "cell,metric,first,second,ratio\n";
        let mut rows = String::from(header);
        for (name, ..) in WORKLOADS {
            rows.push_str(&format!("{name},heap,1,2,0.5\n{name},rss,2,1,2\n"));
        }
        let cells = parse_cells(&rows).expect("parses");
        assert!(compare_peaks(&cells, "heap").0);
        assert!(!compare_peaks(&cells, "rss").0);
        assert!(!compare_peaks(&cells, "other").0);
        let mut partial = cells.clone();
        partial.remove(&(WORKLOADS[0].0.to_owned(), "heap".to_owned()));
        assert!(!compare_peaks(&partial, "heap").0);
        for bad in [
            "a,heap,1,2,1\na,heap,1,2,1",
            "a,heap,1,2",
            "a,heap,0,2,1",
            "a,heap,NaN,2,1",
        ] {
            assert!(parse_cells(&format!("{header}{bad}")).is_err(), "{bad}");
        }
        assert!(parse_cells("").is_err());
    }

    #[test]
    fn a_workload_that_throws_in_both_engines_is_no_pass() {
        let measured = |outcome: Outcome| {
            measure(1, || Sample {
                outcome: outcome.clone(),
                time: Duration::from_millis(1),
                execution: Duration::from_millis(1),
                heap: None,
            })
        };
        let thrown = measured(Outcome::Throw("TypeError".into()));
        assert!(matches!(compare(&thrown, &thrown), Status::Pass));
        assert!(!matches!(compare_workload(&thrown, &thrown), Status::Pass));
        let value = measured(Outcome::Value("7".into()));
        assert!(matches!(compare_workload(&value, &value), Status::Pass));
    }

    #[test]
    fn setup_median_uses_paired_samples_not_difference_of_medians() {
        let mut samples = [
            (Duration::from_millis(9), Duration::from_millis(1)),
            (Duration::from_millis(20), Duration::from_millis(19)),
            (Duration::from_millis(30), Duration::from_millis(29)),
        ]
        .into_iter();
        let measured = measure(3, || {
            let (time, execution) = samples.next().expect("three samples");
            Sample {
                outcome: (),
                time,
                execution,
                heap: None,
            }
        });
        assert_eq!(measured.median, Duration::from_millis(20));
        assert_eq!(measured.execution_median, Duration::from_millis(19));
        assert_eq!(measured.setup_median, Duration::from_millis(1));
        // The median total minus median execution happens to equal 1 here,
        // but the first sample proves setup is recorded before sorting.
        let mut skewed = [
            (Duration::from_millis(10), Duration::from_millis(9)),
            (Duration::from_millis(20), Duration::from_millis(1)),
            (Duration::from_millis(30), Duration::from_millis(29)),
        ]
        .into_iter();
        let measured = measure(3, || {
            let (time, execution) = skewed.next().expect("three samples");
            Sample {
                outcome: (),
                time,
                execution,
                heap: None,
            }
        });
        assert_eq!(measured.setup_median, Duration::from_millis(1));
        assert_eq!(
            measured.median.saturating_sub(measured.execution_median),
            Duration::from_millis(11)
        );
    }

    #[test]
    fn paired_samples_alternate_order_without_mixing_engine_statistics() {
        let order = std::cell::RefCell::new(Vec::new());
        let (acro, quickjs) = measure_paired(
            5,
            || {
                order.borrow_mut().push('A');
                Sample {
                    outcome: Outcome::Value("acro".into()),
                    time: Duration::from_micros(110),
                    execution: Duration::from_micros(10),
                    heap: Some(42),
                }
            },
            || {
                order.borrow_mut().push('Q');
                Sample {
                    outcome: Outcome::Value("quickjs".into()),
                    time: Duration::from_micros(90),
                    execution: Duration::from_micros(5),
                    heap: Some(24),
                }
            },
        );
        assert_eq!(
            order.into_inner(),
            vec!['A', 'Q', 'Q', 'A', 'A', 'Q', 'Q', 'A', 'A', 'Q']
        );
        assert_eq!(acro.median, Duration::from_micros(110));
        assert_eq!(acro.setup_median, Duration::from_micros(100));
        assert_eq!(quickjs.median, Duration::from_micros(90));
        assert_eq!(quickjs.setup_median, Duration::from_micros(85));
        assert_eq!(acro.heap, Some(42));
        assert_eq!(quickjs.heap, Some(24));
    }

    #[test]
    fn phase_diagnostics_are_opt_in_and_separate_from_measured_samples() {
        let mut opts = Options::default();
        assert!(acro_phase_description("1 + 2", &opts).is_empty());
        opts.profile_phases = true;
        let detail = acro_phase_description("1 + 2", &opts);
        assert!(detail.contains("Separate Acro diagnostic run (complete"));
        assert!(detail.contains("startup heap "));
        assert!(detail.contains("realm/bootstrap "));
        assert!(detail.contains("VM "));
        assert!(detail.contains("parse "));
        assert!(detail.contains("Promise jobs "));
        assert!(detail.contains("excluded from timing medians"));
        assert!(
            detail.contains("explicit GC (completed)"),
            "the diagnostic must establish whether GC actually completed"
        );
    }

    #[test]
    fn oracle_context_is_material_to_the_memory_snapshot() {
        let runtime = rquickjs::Runtime::new().expect("oracle runtime");
        let context = rquickjs::Context::full(&runtime).expect("oracle context");
        runtime.run_gc();
        let with_context = runtime.memory_usage().memory_used_size;
        drop(context);
        runtime.run_gc();
        let after_context_drop = runtime.memory_usage().memory_used_size;
        assert!(
            with_context > after_context_drop,
            "the benchmark must not measure the oracle only after destroying its context"
        );
    }

    #[test]
    fn footer_keeps_javascript_selector_in_the_html() {
        let mut html = Vec::new();
        write_footer(&mut html, &Summary::default(), &Options::default(), false)
            .expect("write footer");
        let html = String::from_utf8(html).expect("utf-8 report");
        assert!(html.contains("document.querySelectorAll(\"#matrix-rows tr\")"));
        assert!(html.contains("function filter(){"));
    }

    #[test]
    fn invalid_test262_root_explains_pinned_checkout_setup() {
        // The crate root contains `tests/`, not the Test262 `test/` tree.
        let error = validate_test262_checkout(Path::new(env!("CARGO_MANIFEST_DIR")), true)
            .expect_err("a crate is not a Test262 checkout");
        assert!(error.contains("harness/assert.js"));
        assert!(error.contains("git clone https://github.com/tc39/test262.git"));
        assert!(error.contains(TEST262_REVISION));
    }

    #[test]
    fn html_escaping_does_not_expose_script_markup() {
        assert_eq!(
            escape("<script a=\"b\">&'</script>"),
            "&lt;script a=&quot;b&quot;&gt;&amp;&#39;&lt;/script&gt;"
        );
    }

    #[test]
    fn comparison_rejects_matching_engine_failures() {
        let a = Measurement {
            outcome: Outcome::Error("OOM".into()),
            median: Duration::ZERO,
            execution_median: Duration::ZERO,
            setup_median: Duration::ZERO,
            min: Duration::ZERO,
            max: Duration::ZERO,
            heap: None,
            stable: true,
        };
        let q = Measurement {
            outcome: Outcome::Error("OOM".into()),
            median: Duration::ZERO,
            execution_median: Duration::ZERO,
            setup_median: Duration::ZERO,
            min: Duration::ZERO,
            max: Duration::ZERO,
            heap: None,
            stable: true,
        };
        assert!(matches!(compare(&a, &q), Status::OracleFail));
    }

    #[test]
    fn test262_negative_error_type_is_compared_without_message() {
        let case = test262_runner::ReportCase {
            name: "negative".into(),
            description: "".into(),
            prepared: test262_runner::Prepared {
                setup: None,
                script: Some(String::new()),
                module: None,
            },
            display_source: "".into(),
            is_async: false,
            can_block: true,
            negative: Some(test262_runner::Negative {
                phase: test262_runner::Phase::Runtime,
                constructor: "TypeError".into(),
            }),
            path: PathBuf::new(),
        };
        let a = Measurement {
            outcome: test262_runner::TestOutcome::Error {
                phase: test262_runner::Phase::Runtime,
                constructor: "TypeError".into(),
                detail: "TypeError: acro detail".into(),
            },
            median: Duration::ZERO,
            execution_median: Duration::ZERO,
            setup_median: Duration::ZERO,
            min: Duration::ZERO,
            max: Duration::ZERO,
            heap: None,
            stable: true,
        };
        let q = Measurement {
            outcome: test262_runner::TestOutcome::Error {
                phase: test262_runner::Phase::Runtime,
                constructor: "TypeError".into(),
                detail: "TypeError: oracle detail".into(),
            },
            median: Duration::ZERO,
            execution_median: Duration::ZERO,
            setup_median: Duration::ZERO,
            min: Duration::ZERO,
            max: Duration::ZERO,
            heap: None,
            stable: true,
        };
        assert!(matches!(compare_test262(&case, &a, &q), Status::Pass));
    }

    #[test]
    fn different_values_are_not_parity() {
        let a = Measurement {
            outcome: Outcome::Value("10".into()),
            median: Duration::ZERO,
            execution_median: Duration::ZERO,
            setup_median: Duration::ZERO,
            min: Duration::ZERO,
            max: Duration::ZERO,
            heap: None,
            stable: true,
        };
        let q = Measurement {
            outcome: Outcome::Value("20".into()),
            median: Duration::ZERO,
            execution_median: Duration::ZERO,
            setup_median: Duration::ZERO,
            min: Duration::ZERO,
            max: Duration::ZERO,
            heap: None,
            stable: true,
        };
        assert!(matches!(compare(&a, &q), Status::Mismatch));
    }

    #[test]
    fn replacement_gate_fails_closed_if_any_required_evidence_is_missing() {
        let mut gate = GateReport::default();
        assert!(!gate.passed());
        gate.check("all conformance tests", true, "pinned corpus");
        assert!(gate.passed());
        gate.check("browser integration", false, "no host adapter");
        assert!(!gate.passed());
    }

    #[test]
    fn workload_gate_requires_geomean_and_no_regressions() {
        let strong = [1.4_f64, 1.4, 1.4];
        let geomean = (strong.iter().map(|ratio| ratio.ln()).sum::<f64>() / 3.0).exp();
        assert!(geomean >= 1.3 && strong.iter().all(|ratio| *ratio >= 1.0));
        let regressed = [0.99_f64, 2.0, 2.0];
        assert!(!regressed.iter().all(|ratio| *ratio >= 1.0));
    }
}
