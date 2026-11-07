//! Human-reviewable Acro-ECMA vs frozen QuickJS-NG parity and benchmark matrix.
//!
//! cargo run --release -p acro-ecma --example parity_bench -- \
//!   --test262 target/test262 --output target/acro-parity.html
//!
//! This is a developer executable. The QuickJS oracle remains a dev dependency,
//! never part of the engine or the shipped browser.

use std::env;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::panic::{self, AssertUnwindSafe};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use acro_ecma::{EvalError, Limits, Runtime, SourceErrorKind};

#[path = "../tests/differential.rs"]
mod differential_cases;
#[path = "test262.rs"]
mod test262_runner;
include!("../benches/support/workloads.rs");

const DEFAULT_HEAP_BYTES: usize = 256 * 1024 * 1024;
const BENCH_TIMEOUT: Duration = Duration::from_secs(60);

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
        }
    }
}

fn usage() -> &'static str {
    "Usage: cargo run --release -p acro-ecma --example parity_bench -- [options]\n\
     --output FILE          HTML report (default target/acro-ecma-parity.html)\n\
     --no-open              Do not open the resulting HTML page in a browser\n\
     --samples N            Fresh-runtime samples per differential/workload row (default 5)\n\
     --test262 DIR          Test262 checkout; default: no Test262 rows (INCOMPLETE)\n\
     --subset PATH          Subdirectory within Test262, repeatable (default test)\n\
     --test262-samples N    Fresh-runtime samples per Test262 variant (default 1)\n\
     --max-test262 N        Limit Test262 source files (marks coverage INCOMPLETE)\n\
     --filter TEXT          Only include differential/workload cases containing TEXT\n\
     --script FILE          Benchmark one additional classic JS script, repeatable\n\
     --heap-bytes N         Acro-ECMA and QuickJS heap limit (default 268435456)\n\
     --timeout-seconds N    Deadline per non-Test262 sample (default 60)\n\
     --workload-percent N   Iteration count percent, 1..100 (default 100)\n\
     --help                 Show this help\n\
     Report timings measure fresh runtime + compile/evaluate + result conversion.\n\
     They do NOT represent steady-state interpreter throughput."
}

fn positive_number(text: &str, flag: &str) -> Result<usize, String> {
    let n = text.parse::<usize>().map_err(|_| format!("{flag} must be a positive integer"))?;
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
        let val = args.next().ok_or_else(|| format!("{flag} requires a value"))?;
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
                if seconds > 3600 { return Err("timeout must be at most 3600 seconds".into()); }
                opts.timeout = Duration::from_secs(seconds as u64);
            }
            "--workload-percent" => {
                opts.workload_percent = val.parse().map_err(|_| "invalid percent")?;
                if !(1..=100).contains(&opts.workload_percent) {
                    return Err("--workload-percent must be from 1 to 100".into());
                }
            }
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
            Self::Value(value) | Self::Throw(value) | Self::Unsupported(value) | Self::Error(value) => {
                value
            }
        }
    }

    fn valid(&self) -> bool {
        matches!(self, Self::Value(_) | Self::Throw(_))
    }
}

struct Sample<T> {
    outcome: T,
    time: Duration,
    heap: Option<usize>,
}

struct Measurement<T> {
    outcome: T,
    median: Duration,
    min: Duration,
    max: Duration,
    heap: Option<usize>,
    stable: bool,
}

fn measure<T: Clone + PartialEq>(count: usize, mut run: impl FnMut() -> Sample<T>) -> Measurement<T> {
    let first = run();
    let mut times = vec![first.time];
    let mut stable = true;
    let mut heap = first.heap;
    for _ in 1..count {
        let sample = run();
        stable &= sample.outcome == first.outcome;
        times.push(sample.time);
        heap = sample.heap.or(heap);
    }
    times.sort_unstable();
    Measurement {
        outcome: first.outcome,
        median: times[times.len() / 2],
        min: times[0],
        max: times[times.len() - 1],
        heap,
        stable,
    }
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
                heap: None,
            };
        }
    };
    runtime.set_deadline(Some(Instant::now() + timeout));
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
    let time = start.elapsed();
    runtime.collect_garbage();
    Sample {
        outcome,
        time,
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
                heap: None,
            };
        }
    };
    runtime.set_memory_limit(heap_limit);
    let deadline = Instant::now() + timeout;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
    let outcome = match rquickjs::Context::full(&runtime) {
        Ok(context) => context.with(|ctx| {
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
        }),
        Err(error) => Outcome::Error(format!("initialization: {error}")),
    };
    let time = start.elapsed();
    runtime.run_gc();
    Sample {
        outcome,
        time,
        heap: usize::try_from(runtime.memory_usage().memory_used_size).ok(),
    }
}

fn test262_sample(
    case: &test262_runner::ReportCase,
    quickjs: bool,
    heap_bytes: usize,
) -> Sample<Result<(), String>> {
    let start = Instant::now();
    let outcome = if quickjs {
        test262_runner::report_oracle(case, heap_bytes)
    } else {
        test262_runner::report_acro(case, heap_bytes)
    };
    Sample {
        outcome,
        time: start.elapsed(),
        heap: None,
    }
}

fn guarded_sample<T>(
    run: impl FnOnce() -> Sample<T>,
    on_panic: T,
) -> Sample<T> {
    let start = Instant::now();
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Sample {
        outcome: on_panic,
        time: start.elapsed(),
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
}

impl Summary {
    fn add(&mut self, status: Status, test262: bool) {
        self.total += 1;
        if test262 {
            self.test262_rows += 1;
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

fn compare_test262(
    case: &test262_runner::ReportCase,
    a: &Measurement<Result<(), String>>,
    q: &Measurement<Result<(), String>>,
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
    bytes.map_or_else(|| "n/a".into(), |bytes| format!("{:.2} MiB", bytes as f64 / 1048576.0))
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
<div class="warning"><b>Not a browser-engine replacement certificate.</b>
Matching the selected cases cannot prove complete ECMAScript/Web API parity.
Modules and unsupported Test262 cases, browser host bindings, DOM/event-loop integration,
GC/OOM safety, runtime memory and latency gates must also be proven before replacing QuickJS-NG.</div>
<p>Time is measured as <b>fresh runtime creation + compile/evaluate + outcome conversion</b>
for both engines. Per-item min/median/max are available by hovering the times.
Managed heap figures are post-GC and use each engine's distinct accounting model;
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
<th>Acro heap</th><th>QuickJS heap</th><th>Parity</th></tr></thead><tbody>"#,
        opts.samples,
        opts.test262_samples,
        opts.heap_bytes,
        opts.workload_percent,
        opts.timeout.as_secs(),
        if opts.test262.is_some() { "provided" } else { "NOT PROVIDED" },
    )
}

fn write_footer(out: &mut impl Write, summary: &Summary, opts: &Options, full: bool) -> io::Result<()> {
    let reason = if opts.test262.is_none() {
        "No Test262 checkout supplied; only the built-in differential and workload suites ran."
    } else if !full {
        "A Test262 subset or source-file limit was used; this is not full conformance coverage."
    } else if summary.skipped > 0 {
        "Test262 has skipped or unsupported cases; full conformance has not been demonstrated."
    } else {
        "Engine-level tests cannot establish browser host integration or all production gates."
    };
    writeln!(
        out,
        r#"</tbody></table></div><footer><h2>Completed report</h2>
<p><b>Selected cases:</b> {}. <b>Pass:</b> {}. <b>Different:</b> {}.
<b>Acro failures:</b> {}. <b>Oracle failures:</b> {}.
<b>Skipped:</b> {}. <b>Unstable:</b> {}.
<b>Test262 variants:</b> {} across {} source files.</p>
<div class="warning"><b>Full replacement readiness: NOT ESTABLISHED.</b> {}<br>
Browser integration and production switch gates remain separate from this engine-only report.</div>
<p>Report generated offline. Failures and skips are preserved; no implicit skips count as passes.</p></footer>
<script>
const rows=Array.from(document.querySelectorAll("tbody tr"));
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
</script></body></html>"#,
        summary.total, summary.pass, summary.mismatch, summary.engine_fail,
        summary.oracle_fail, summary.skipped, summary.unstable, summary.test262_rows,
        summary.test262_source_files, escape(reason),
        summary.total, summary.pass, summary.mismatch, summary.engine_fail,
        summary.oracle_fail, summary.skipped, summary.unstable,
        if summary.selected_clean() {
            "Selected rows agree, but replacement readiness is NOT ESTABLISHED."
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
        eprintln!("Could not open {}: {error}. Use the file path directly.", file.display());
    }
}

fn run(opts: &Options) -> Result<Summary, String> {
    // Validate the external corpus before touching any previous report.
    let test262_paths = match &opts.test262 {
        Some(root) => Some(test262_runner::report_paths(root, &opts.subsets)?),
        None => None,
    };
    let scripts = opts.scripts.iter().map(|path| {
        fs::read_to_string(path)
            .map(|source| (path, source))
            .map_err(|error| format!("script {}: {error}", path.display()))
    }).collect::<Result<Vec<_>, _>>()?;
    if let Some(parent) = opts.output.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| format!("create report directory: {error}"))?;
    }
    let file = File::create(&opts.output).map_err(|error| format!("report: {error}"))?;
    let mut out = BufWriter::new(file);
    write_header(&mut out, opts).map_err(|error| format!("HTML header: {error}"))?;
    let mut summary = Summary::default();
    let filtered = |name: &str| opts.filter.as_deref().is_none_or(|f| name.contains(f));

    for (i, source) in differential_cases::PROGRAMS.iter().enumerate() {
        let name = format!("Differential #{:03}", i + 1);
        if !filtered(&name) && !filtered(source) {
            continue;
        }
        let acro = measure(opts.samples, || guarded_acro(source, opts.heap_bytes, opts.timeout));
        let quickjs = measure(opts.samples, || guarded_quickjs(source, opts.heap_bytes, opts.timeout));
        let status = compare(&acro, &quickjs);
        summary.add(status, false);
        write_row(&mut out, &Item {
            suite: "differential",
            name: &name,
            description: "Exact completion string or thrown exception type; isolated classic script.",
            script: source,
            acro: format!("{}: {}", acro.outcome.label(), acro.outcome.details()),
            oracle: format!("{}: {}", quickjs.outcome.label(), quickjs.outcome.details()),
            a_time: acro.median, q_time: quickjs.median,
            a_min: acro.min, a_max: acro.max, q_min: quickjs.min, q_max: quickjs.max,
            a_heap: acro.heap, q_heap: quickjs.heap, status,
        }, summary.total).map_err(|error| error.to_string())?;
        println!("{}  {}  {}", status.label(), name, ratio(acro.median, quickjs.median));
    }

    for (name, template, iterations) in WORKLOADS {
        if !filtered(name) {
            continue;
        }
        let count = (u64::from(*iterations) * u64::from(opts.workload_percent) / 100).max(1);
        let count = u32::try_from(count).map_err(|_| "workload size overflow")?;
        let source = workload_source(template, count);
        let acro = measure(opts.samples, || guarded_acro(&source, opts.heap_bytes, opts.timeout));
        let quickjs = measure(opts.samples, || guarded_quickjs(&source, opts.heap_bytes, opts.timeout));
        let status = compare(&acro, &quickjs);
        summary.add(status, false);
        let description = format!(
            "Shared engine_vs_quickjs workload. {count} iterations, {}% of the reference size; returns a checksum.",
            opts.workload_percent,
        );
        write_row(&mut out, &Item {
            suite: "workload", name, description: &description, script: &source,
            acro: format!("{}: {}", acro.outcome.label(), acro.outcome.details()),
            oracle: format!("{}: {}", quickjs.outcome.label(), quickjs.outcome.details()),
            a_time: acro.median, q_time: quickjs.median,
            a_min: acro.min, a_max: acro.max, q_min: quickjs.min, q_max: quickjs.max,
            a_heap: acro.heap, q_heap: quickjs.heap, status,
        }, summary.total).map_err(|error| error.to_string())?;
        println!("{}  {}  {}", status.label(), name, ratio(acro.median, quickjs.median));
    }

    for (path, source) in &scripts {
        let name = path.display().to_string();
        let acro = measure(opts.samples, || guarded_acro(source, opts.heap_bytes, opts.timeout));
        let quickjs = measure(opts.samples, || guarded_quickjs(source, opts.heap_bytes, opts.timeout));
        let status = compare(&acro, &quickjs);
        summary.add(status, false);
        write_row(&mut out, &Item {
            suite: "custom", name: &name,
            description: "User-supplied classic JavaScript file, isolated fresh runtime per sample.",
            script: source,
            acro: format!("{}: {}", acro.outcome.label(), acro.outcome.details()),
            oracle: format!("{}: {}", quickjs.outcome.label(), quickjs.outcome.details()),
            a_time: acro.median, q_time: quickjs.median,
            a_min: acro.min, a_max: acro.max, q_min: quickjs.min, q_max: quickjs.max,
            a_heap: acro.heap, q_heap: quickjs.heap, status,
        }, summary.total).map_err(|error| error.to_string())?;
        println!("{}  {}  {}", status.label(), name, ratio(acro.median, quickjs.median));
    }

    let mut full_test262 = false;
    if let (Some(root), Some(paths)) = (&opts.test262, test262_paths) {
        // A source-file limit makes coverage partial even when the selected
        // files all pass. A folder subset is never full Test262 coverage.
        full_test262 = opts.subsets.len() == 1
            && opts.subsets[0] == "test"
            && opts.max_test262.is_none();
        for path in paths.iter().take(opts.max_test262.unwrap_or(usize::MAX)) {
            summary.test262_source_files += 1;
            match test262_runner::report_cases(root, path) {
                Ok(cases) => for case in cases {
                    let acro = measure(opts.test262_samples, || {
                        test262_sample(&case, false, opts.heap_bytes)
                    });
                    let quickjs = measure(opts.test262_samples, || {
                        test262_sample(&case, true, opts.heap_bytes)
                    });
                    let status = compare_test262(&case, &acro, &quickjs);
                    summary.add(status, true);
                    write_row(&mut out, &Item {
                        suite: "Test262", name: &case.name, description: &case.description,
                        script: &case.display_source,
                        acro: format!("{:?}", acro.outcome),
                        oracle: format!("{:?}", quickjs.outcome),
                        a_time: acro.median, q_time: quickjs.median,
                        a_min: acro.min, a_max: acro.max, q_min: quickjs.min, q_max: quickjs.max,
                        a_heap: None, q_heap: None, status,
                    }, summary.total).map_err(|error| error.to_string())?;
                },
                Err(reason) => {
                    summary.add(Status::Skipped, true);
                    write_row(&mut out, &Item {
                        suite: "Test262", name: path, description: &reason,
                        script: "", acro: "skipped".into(), oracle: "skipped".into(),
                        a_time: Duration::ZERO, q_time: Duration::ZERO,
                        a_min: Duration::ZERO, a_max: Duration::ZERO,
                        q_min: Duration::ZERO, q_max: Duration::ZERO,
                        a_heap: None, q_heap: None, status: Status::Skipped,
                    }, summary.total).map_err(|error| error.to_string())?;
                }
            }
            if summary.test262_source_files % 1000 == 0 {
                println!("Test262: {} source files, {} variants", summary.test262_source_files, summary.test262_rows);
                out.flush().map_err(|error| format!("flush report: {error}"))?;
            }
        }
    }
    write_footer(&mut out, &summary, opts, full_test262)
        .map_err(|error| format!("HTML footer: {error}"))?;
    out.flush().map_err(|error| format!("write report: {error}"))?;
    Ok(summary)
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(Some(options)) => options,
        Ok(None) => { println!("{}", usage()); return ExitCode::SUCCESS; }
        Err(error) => { eprintln!("{error}\n{}", usage()); return ExitCode::from(2); }
    };
    match run(&options) {
        Ok(summary) => {
            println!(
                "Report: {} | {} pass / {} selected ({} skipped, {} oracle failures)",
                options.output.display(), summary.pass, summary.total,
                summary.skipped, summary.oracle_fail
            );
            println!("Full QuickJS-NG replacement readiness is NOT established by this report.");
            if options.open {
                open_report(&options.output);
            }
            if summary.selected_clean() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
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

    #[test]
    fn html_escaping_does_not_expose_script_markup() {
        assert_eq!(escape("<script a=\"b\">&'</script>"),
            "&lt;script a=&quot;b&quot;&gt;&amp;&#39;&lt;/script&gt;");
    }

    #[test]
    fn comparison_rejects_matching_engine_failures() {
        let a = Measurement {
            outcome: Outcome::Error("OOM".into()), median: Duration::ZERO,
            min: Duration::ZERO, max: Duration::ZERO, heap: None, stable: true,
        };
        let q = Measurement {
            outcome: Outcome::Error("OOM".into()), median: Duration::ZERO,
            min: Duration::ZERO, max: Duration::ZERO, heap: None, stable: true,
        };
        assert!(matches!(compare(&a, &q), Status::OracleFail));
    }

    #[test]
    fn test262_negative_error_type_is_compared_without_message() {
        let case = test262_runner::ReportCase {
            name: "negative".into(),
            description: "".into(),
            script: "".into(),
            display_source: "".into(),
            is_async: false,
            negative: Some("TypeError".into()),
        };
        let a = Measurement {
            outcome: Err("TypeError: acro detail".into()), median: Duration::ZERO,
            min: Duration::ZERO, max: Duration::ZERO, heap: None, stable: true,
        };
        let q = Measurement {
            outcome: Err("TypeError: oracle detail".into()), median: Duration::ZERO,
            min: Duration::ZERO, max: Duration::ZERO, heap: None, stable: true,
        };
        assert!(matches!(compare_test262(&case, &a, &q), Status::Pass));
    }

    #[test]
    fn different_values_are_not_parity() {
        let a = Measurement {
            outcome: Outcome::Value("10".into()), median: Duration::ZERO,
            min: Duration::ZERO, max: Duration::ZERO, heap: None, stable: true,
        };
        let q = Measurement {
            outcome: Outcome::Value("20".into()), median: Duration::ZERO,
            min: Duration::ZERO, max: Duration::ZERO, heap: None, stable: true,
        };
        assert!(matches!(compare(&a, &q), Status::Mismatch));
    }
}
