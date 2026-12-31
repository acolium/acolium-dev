//! Pinned Test262 ledger for acro-ecma.
//!
//! Runs each selected Test262 test through acro-ecma and through the frozen QuickJS-NG oracle
//! (`vendor/rquickjs`, a test-only dependency), records both verdicts, and can check that no
//! test in a committed baseline of acro-ecma passes has regressed.
//!
//! ```text
//! cargo run -p acro-ecma --release --example test262 -- \
//!     --test262 target/test262 --subset test/built-ins/Boolean \
//!     --ledger target/test262-ledger.tsv --check docs/evidence/test262-acro-pass.txt
//! ```
//!
//! `--write-baseline <path>` replaces the baseline with the current acro-ecma pass set.
//! `--check` fails when a baseline path was not run, unless `--check-scope subset` says the run
//! covers only part of the baseline on purpose. `--require-parity` fails the run when any mode
//! of any test passes in the oracle but not in acro-ecma.
//!
//! The ledger has one row per test: its path, the oracle's and acro-ecma's verdicts over all
//! its modes, the verdicts of each mode (`mode=oracle/acro`, with `+retry` when acro-ecma passed
//! only with the large limits), and a detail in which backslashes, tabs and line breaks are
//! escaped, so every row is one line of four tabs.
//! Each test runs its host prelude and harness first, as a separate sloppy script in the same
//! realm, then its own source: a script (with a "use strict" directive first in strict mode,
//! so the harness stays sloppy and the test keeps its own directive prologue), or a module.
//! Both engines load the modules that tests request from the files beside them.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use acro_ecma::{
    Completion, EvalError, HostError, HostHandle, HostValue, Limits, ModulePhase, ModuleSource,
    ModuleState, Runtime, SharedMemory, SourceErrorKind, TerminateHandle,
};

const TIMEOUT: Duration = Duration::from_secs(10);
/// The host's `print`. It appends one line to `__t262_out` for each call, with the backslashes and
/// line feeds of the message escaped, so that a message is never taken for several.
const PRINT_PRELUDE: &str = r"var __t262_out = ''; function print(s) {
    s = String(s);
    for (var i = 0; i < s.length; i++) {
        __t262_out += s[i] === '\\' ? '\\\\' : s[i] === '\n' ? '\\n' : s[i];
    }
    __t262_out += '\n';
}
";

#[derive(Default)]
struct Meta {
    flags: Vec<String>,
    features: Vec<String>,
    includes: Vec<String>,
    negative: Option<Negative>,
}

/// When a test's error arose: before evaluation, while loading and linking modules, or while
/// the test ran (INTERPRETING.md, `negative`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Parse,
    Resolution,
    Runtime,
}

/// The error a negative test expects: its phase and the name of its constructor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Negative {
    pub phase: Phase,
    pub constructor: String,
}

/// How one engine's run of one mode of a test ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TestOutcome {
    Completed,
    /// The host prelude or harness failed, before the test itself ran.
    Setup(String),
    /// The test did not parse or link, or threw: when, the name of the thrown value's
    /// constructor (not its writable `name`), and a description.
    Error {
        phase: Phase,
        constructor: String,
        detail: String,
    },
    /// Anything else: a timeout, exhausted limits, a panic, a failed asynchronous test, or a
    /// module evaluation that never settled.
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Sloppy,
    Strict,
    Raw,
    /// The harness as a script, with the test run separately as a module.
    Module,
}

/// The scripts of one mode of a test.
pub(crate) struct Prepared {
    /// The host prelude and harness includes, run first as a sloppy script; none in raw mode.
    pub setup: Option<String>,
    /// The test's own source as a script; none for a module test.
    pub script: Option<String>,
    /// The test's own source as a module.
    pub module: Option<String>,
}

/// One run of a test: its setup script, then its script or its module.
struct Run<'a> {
    setup: Option<&'a str>,
    script: Option<&'a str>,
    module: Option<&'a str>,
    /// The test file, which the modules a test requests are resolved against.
    path: &'a Path,
    is_async: bool,
    /// Whether the agent may suspend in `Atomics.wait`: true unless the test is flagged
    /// `CanBlockIsFalse`.
    can_block: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Pass,
    Fail,
    Skip,
}

struct Record {
    path: String,
    oracle: Verdict,
    acro: Verdict,
    /// The verdicts of each mode the test ran in.
    modes: Vec<ModeRecord>,
    detail: String,
}

/// The verdicts of one mode of a test.
struct ModeRecord {
    mode: Mode,
    oracle: Verdict,
    acro: Verdict,
    /// Whether acro-ecma ran the mode again with `LARGE_LIMITS` after exhausting the defaults.
    retried: bool,
}

type Outcome = TestOutcome;

struct Options {
    test262: PathBuf,
    subsets: Vec<String>,
    ledger: Option<PathBuf>,
    check: Option<PathBuf>,
    /// Whether baseline paths that this run did not include are allowed.
    check_subset: bool,
    require_parity: bool,
    write_baseline: Option<PathBuf>,
}

fn main() -> ExitCode {
    match run() {
        Ok(clean) if clean => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("test262: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let options = parse_args()?;
    let root = options.test262.clone();
    if !root.join("harness/assert.js").is_file() {
        return Err(format!("{} is not a Test262 checkout", root.display()));
    }
    let mut files = BTreeSet::new();
    for subset in &options.subsets {
        collect(&root, &root.join(subset), &mut files)
            .map_err(|error| format!("{subset}: {error}"))?;
    }
    let files: Vec<String> = files.into_iter().collect();
    panic::set_hook(Box::new(|_| {}));
    let mut records = execute(&root, &files);
    records.sort_by(|a, b| a.path.cmp(&b.path));

    let summary = summarize(&records);
    println!("{summary}");

    if let Some(path) = &options.ledger {
        fs::write(path, ledger_text(&records)).map_err(|error| format!("ledger: {error}"))?;
    }
    if let Some(path) = &options.write_baseline {
        let passes: Vec<&str> = records
            .iter()
            .filter(|record| record.acro == Verdict::Pass)
            .map(|record| record.path.as_str())
            .collect();
        let text = passes
            .iter()
            .map(|path| format!("{path}\n"))
            .collect::<String>();
        fs::write(path, text).map_err(|error| format!("baseline: {error}"))?;
    }
    let mut clean = true;
    if options.require_parity {
        let gaps = mode_parity_gaps(&records);
        if gaps > 0 {
            println!("parity: {gaps} modes pass in the oracle but not in acro-ecma");
            clean = false;
        }
    }
    if let Some(path) = &options.check {
        let text = fs::read_to_string(path).map_err(|error| format!("check: {error}"))?;
        let by_path: std::collections::BTreeMap<&str, &Record> = records
            .iter()
            .map(|record| (record.path.as_str(), record))
            .collect();
        let mut omitted = 0usize;
        let mut regressions = Vec::new();
        let mut not_run = Vec::new();
        let mut seen = BTreeSet::new();
        let mut duplicates = 0usize;
        let mut compared = 0usize;
        for line in text.lines().filter(|line| !line.is_empty()) {
            if !seen.insert(line) {
                duplicates += 1;
                continue;
            }
            match by_path.get(line) {
                Some(record) if record.acro == Verdict::Pass => compared += 1,
                Some(record) if record.detail == NEEDS_OMITTED => omitted += 1,
                Some(_) => {
                    compared += 1;
                    regressions.push(line);
                }
                None => not_run.push(line),
            }
        }
        println!(
            "baseline: {} regressions, {compared} compared, {} baseline paths not in this run, \
             {duplicates} duplicate lines, {omitted} need a feature that this build omits",
            regressions.len(),
            not_run.len()
        );
        for path in regressions.iter().take(20) {
            println!("  regressed: {path}");
        }
        // Outside an intentional subset, a baseline path that did not run is a test that the
        // corpus or the runner lost, which must not pass silently.
        if !options.check_subset {
            for path in not_run.iter().take(20) {
                println!("  not run: {path}");
            }
        }
        let scope_ok = options.check_subset || not_run.is_empty();
        clean &= regressions.is_empty() && scope_ok && duplicates == 0 && compared > 0;
    }
    Ok(clean)
}

fn parse_args() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let mut options = Options {
        test262: PathBuf::new(),
        subsets: Vec::new(),
        ledger: None,
        check: None,
        check_subset: false,
        require_parity: false,
        write_baseline: None,
    };
    while let Some(flag) = args.next() {
        if flag == "--require-parity" {
            options.require_parity = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--test262" => options.test262 = PathBuf::from(value),
            "--subset" => options.subsets.push(value),
            "--ledger" => options.ledger = Some(PathBuf::from(value)),
            "--check" => options.check = Some(PathBuf::from(value)),
            "--check-scope" => {
                options.check_subset = match value.as_str() {
                    "all" => false,
                    "subset" => true,
                    other => return Err(format!("--check-scope {other}: expected all or subset")),
                }
            }
            "--write-baseline" => options.write_baseline = Some(PathBuf::from(value)),
            other => return Err(format!("unknown flag {other}")),
        }
    }
    if options.test262.as_os_str().is_empty() || options.subsets.is_empty() {
        return Err(
            "usage: --test262 <dir> --subset <relative dir> [--ledger f] \
                    [--check f [--check-scope all|subset]] [--require-parity] \
                    [--write-baseline f]"
                .into(),
        );
    }
    Ok(options)
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeSet<String>) -> std::io::Result<()> {
    if dir.is_file() {
        let relative = dir.strip_prefix(root).unwrap_or(dir);
        out.insert(relative.to_string_lossy().replace('\\', "/"));
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(root, &path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "js")
            && !path.to_string_lossy().ends_with("_FIXTURE.js")
        {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            out.insert(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

fn execute(root: &Path, files: &[String]) -> Vec<Record> {
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    let next = AtomicUsize::new(0);
    // Workers get a large stack: the matcher recurses per step, and a deep pattern would otherwise
    // abort the whole run instead of failing one test.
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                std::thread::Builder::new()
                    .stack_size(256 << 20)
                    .spawn_scoped(scope, || {
                        let mut local = Vec::new();
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            let Some(path) = files.get(index) else { break };
                            local.push(run_test(root, path));
                        }
                        local
                    })
                    .expect("worker thread")
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("worker thread"))
            .collect()
    })
}

fn run_test(root: &Path, relative: &str) -> Record {
    let skip = |detail: String| Record {
        path: relative.to_owned(),
        oracle: Verdict::Skip,
        acro: Verdict::Skip,
        modes: Vec::new(),
        detail,
    };
    let source = match fs::read_to_string(root.join(relative)) {
        Ok(source) => source,
        Err(error) => return skip(format!("read: {error}")),
    };
    let meta = match parse_meta(&source) {
        Ok(meta) => meta,
        // Not a skip: the expectations of the test are unknown, so nothing can pass.
        Err(error) => {
            return Record {
                path: relative.to_owned(),
                oracle: Verdict::Fail,
                acro: Verdict::Fail,
                modes: Vec::new(),
                detail: format!("metadata: {error}"),
            };
        }
    };
    if needs_omitted_feature(relative, &meta) {
        return skip(NEEDS_OMITTED.into());
    }
    let is_async = has_flag(&meta, "async");
    let path = root.join(relative);
    let mut oracle = Verdict::Pass;
    let mut acro = Verdict::Pass;
    let mut detail = String::new();
    let mut mode_records = Vec::new();
    for mode in modes(&meta) {
        let prepared = match prepare(root, &meta, &source, mode) {
            Ok(prepared) => prepared,
            Err(error) => return skip(error),
        };
        let run = Run {
            setup: prepared.setup.as_deref(),
            script: prepared.script.as_deref(),
            module: prepared.module.as_deref(),
            path: &path,
            is_async,
            can_block: !has_flag(&meta, "CanBlockIsFalse"),
        };
        let (acro_result, retried) = panic::catch_unwind(AssertUnwindSafe(|| acro_outcome(&run)))
            .unwrap_or_else(|_| (TestOutcome::Failed("panic".into()), false));
        let oracle_result = guarded(|| oracle_outcome(&run));
        let acro_pass = verdict(meta.negative.as_ref(), &acro_result);
        let oracle_pass = verdict(meta.negative.as_ref(), &oracle_result);
        let as_verdict = |pass: bool| if pass { Verdict::Pass } else { Verdict::Fail };
        mode_records.push(ModeRecord {
            mode,
            oracle: as_verdict(oracle_pass),
            acro: as_verdict(acro_pass),
            retried,
        });
        if !acro_pass && acro == Verdict::Pass {
            acro = Verdict::Fail;
            detail = format!("acro {}: {}", mode_name(mode), describe(&acro_result));
        }
        if !oracle_pass && oracle == Verdict::Pass {
            oracle = Verdict::Fail;
            detail = format!(
                "{detail} oracle {}: {}",
                mode_name(mode),
                describe(&oracle_result)
            );
        }
    }
    Record {
        path: relative.to_owned(),
        oracle,
        acro,
        modes: mode_records,
        detail: detail.trim().to_owned(),
    }
}

/// Why a test did not run in a build without the features `intl` or `temporal`.
const NEEDS_OMITTED: &str = "needs a feature that this build omits";

/// Whether a test declares that it needs Intl or Temporal and this build is without it. The
/// verdict of the test plays no part, so any other failure still counts.
fn needs_omitted_feature(path: &str, meta: &Meta) -> bool {
    let declares = |name: &str| {
        meta.features
            .iter()
            .any(|feature| feature.starts_with(name))
    };
    let intl = path.starts_with("test/intl402/") || declares("Intl") || declares("intl-");
    !cfg!(feature = "intl") && intl || !cfg!(feature = "temporal") && declares("Temporal")
}

fn guarded(run: impl FnOnce() -> Outcome) -> Outcome {
    panic::catch_unwind(AssertUnwindSafe(run))
        .unwrap_or_else(|_| TestOutcome::Failed("panic".into()))
}

fn describe(outcome: &Outcome) -> String {
    let text = match outcome {
        TestOutcome::Completed => "completed".into(),
        TestOutcome::Setup(detail) => format!("setup: {detail}"),
        TestOutcome::Error { phase, detail, .. } => {
            format!("{} {detail}", phase_name(*phase))
        }
        TestOutcome::Failed(detail) => detail.clone(),
    };
    text.chars().take(400).collect()
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Parse => "parse",
        Phase::Resolution => "resolution",
        Phase::Runtime => "runtime",
    }
}

/// Whether `outcome` passes: a test without `negative` completes, and a negative test fails in
/// its phase with an error of its constructor.
fn verdict(expected: Option<&Negative>, outcome: &Outcome) -> bool {
    match (expected, outcome) {
        (None, outcome) => *outcome == TestOutcome::Completed,
        (
            Some(expected),
            TestOutcome::Error {
                phase, constructor, ..
            },
        ) => *phase == expected.phase && *constructor == expected.constructor,
        (Some(_), _) => false,
    }
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Sloppy => "sloppy",
        Mode::Strict => "strict",
        Mode::Raw => "raw",
        Mode::Module => "module",
    }
}

fn has_flag(meta: &Meta, flag: &str) -> bool {
    meta.flags.iter().any(|candidate| candidate == flag)
}

fn modes(meta: &Meta) -> Vec<Mode> {
    if has_flag(meta, "module") {
        vec![Mode::Module]
    } else if has_flag(meta, "raw") {
        vec![Mode::Raw]
    } else if has_flag(meta, "onlyStrict") {
        vec![Mode::Strict]
    } else if has_flag(meta, "noStrict") {
        vec![Mode::Sloppy]
    } else {
        vec![Mode::Sloppy, Mode::Strict]
    }
}

/// The host-defined `$262` object that Test262 tests may use (INTERPRETING.md), for both
/// engines. `detachArrayBuffer` detaches through the original `ArrayBuffer.prototype.transfer`;
/// a detached buffer stays detached. The main agent can report the time and sleep, and it has no
/// other agents, so it never receives a report. Members that need host support neither engine is
/// given here (`createRealm`, starting and broadcasting to agents) are left out rather than
/// approximated. `evalScript` is the host function an engine defines as `__hostEvalScript`, and
/// `AbstractModuleSource` the intrinsic it defines as `__hostAbstractModuleSource`, and
/// `IsHTMLDDA` the object with an [[IsHTMLDDA]] slot it defines as `__hostIsHTMLDDA`.
/// The specifier Test262 resolves to a module with a module source object.
const MODULE_SOURCE_SPECIFIER: &str = "<module source>";

const HOST_PRELUDE: &str = "var $262 = (function () {
  var apply = Reflect.apply;
  var transfer = ArrayBuffer.prototype.transfer;
  var detached = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'detached').get;
  var evalScript = globalThis.__hostEvalScript;
  delete globalThis.__hostEvalScript;
  var abstractModuleSource = globalThis.__hostAbstractModuleSource;
  delete globalThis.__hostAbstractModuleSource;
  var createRealm = globalThis.__hostCreateRealm;
  delete globalThis.__hostCreateRealm;
  var htmlDda = globalThis.__hostIsHTMLDDA;
  delete globalThis.__hostIsHTMLDDA;
  var agentStart = globalThis.__agentStart;
  var agentBroadcast = globalThis.__agentBroadcast;
  var agentGetReport = globalThis.__agentGetReport;
  var agentSleep = globalThis.__agentSleep;
  delete globalThis.__agentStart;
  delete globalThis.__agentBroadcast;
  delete globalThis.__agentGetReport;
  delete globalThis.__agentSleep;
  var host = {
    global: globalThis,
    gc: function () {},
    detachArrayBuffer: function (buffer) {
      if (!apply(detached, buffer, [])) {
        apply(transfer, buffer, []);
      }
      return null;
    },
    agent: {
      getReport: agentGetReport || function () { return null; },
      monotonicNow: function () { return Date.now(); },
      sleep: agentSleep || function (ms) {
        var end = Date.now() + ms;
        while (Date.now() < end) {}
      }
    }
  };
  if (agentStart) {
    host.agent.start = agentStart;
    host.agent.broadcast = agentBroadcast;
  }
  if (evalScript) {
    host.evalScript = evalScript;
  }
  if (abstractModuleSource) {
    host.AbstractModuleSource = abstractModuleSource;
  }
  if (createRealm) {
    host.createRealm = createRealm;
  }
  // An IsHTMLDDA object converts to false, so it is tested against undefined.
  if (htmlDda !== undefined) {
    host.IsHTMLDDA = htmlDda;
  }
  return host;
})();
";

/// The `$262` of an agent that `$262.agent.start` runs (INTERPRETING.md).
const AGENT_PRELUDE: &str = "var $262 = { agent: {
  receiveBroadcast: __agentReceiveBroadcast,
  report: __agentReport,
  leaving: function () {},
  sleep: __agentSleep,
  monotonicNow: function () { return Date.now(); }
} };
";

/// What the main agent shares with the agents it starts: their mailboxes and termination
/// handles, and the reports they send back.
#[derive(Default)]
struct AgentHub {
    reports: Mutex<VecDeque<String>>,
    agents: Mutex<Vec<AgentLink>>,
}

/// A broadcast: the shared memory, the number sent with it, and where the agent acknowledges it.
type Broadcast = (SharedMemory, f64, mpsc::Sender<()>);

struct AgentLink {
    mailbox: mpsc::Sender<Broadcast>,
    terminate: Option<TerminateHandle>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl AgentHub {
    fn has_agents(&self) -> bool {
        !lock(&self.agents).is_empty()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Ends a test's agents with it: closes their mailboxes, interrupts them and joins them.
struct AgentGuard(Arc<AgentHub>);

impl Drop for AgentGuard {
    fn drop(&mut self) {
        let agents = std::mem::take(&mut *lock(&self.0.agents));
        let mut threads = Vec::new();
        for mut agent in agents {
            if let Some(terminate) = &agent.terminate {
                terminate.terminate();
            }
            drop(agent.mailbox);
            threads.extend(agent.thread.take());
        }
        for thread in threads {
            let _ = thread.join();
        }
    }
}

/// Defines the main agent's `$262.agent` hooks, which start agents on their own threads.
fn define_agent_hooks(
    runtime: &mut Runtime,
    hub: &Arc<AgentHub>,
    heap_bytes: usize,
    deadline: Instant,
) -> Result<(), EvalError> {
    let start_hub = Arc::clone(hub);
    runtime.define_host_function("__agentStart", move |call| {
        let source = call.string(0)?;
        let (mailbox, inbox) = mpsc::channel();
        let (terminate_tx, terminate_rx) = mpsc::channel();
        let hub = Arc::clone(&start_hub);
        let thread = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || run_agent(&source, &hub, &inbox, &terminate_tx, heap_bytes, deadline))
            .map_err(|_| HostError::type_error("cannot start an agent"))?;
        let terminate = terminate_rx.recv().ok();
        lock(&start_hub.agents).push(AgentLink {
            mailbox,
            terminate,
            thread: Some(thread),
        });
        Ok(HostValue::Undefined)
    })?;
    let broadcast_hub = Arc::clone(hub);
    runtime.define_host_function("__agentBroadcast", move |call| {
        let Some(memory) = call.shared_memory(0)? else {
            return Err(HostError::type_error("broadcast needs a SharedArrayBuffer"));
        };
        let id = if call.is_undefined(1) {
            0.0
        } else {
            call.number(1)?
        };
        let (ack, acks) = mpsc::channel();
        let mut sent = 0;
        for agent in lock(&broadcast_hub.agents).iter() {
            if agent
                .mailbox
                .send((memory.clone(), id, ack.clone()))
                .is_ok()
            {
                sent += 1;
            }
        }
        drop(ack);
        // Returns once every agent has received the broadcast.
        for _ in 0..sent {
            let wait = deadline.saturating_duration_since(Instant::now());
            if acks.recv_timeout(wait).is_err() {
                break;
            }
        }
        Ok(HostValue::Undefined)
    })?;
    let report_hub = Arc::clone(hub);
    runtime.define_host_function("__agentGetReport", move |_| {
        Ok(match lock(&report_hub.reports).pop_front() {
            Some(report) => HostValue::String(report),
            None => HostValue::Null,
        })
    })?;
    runtime.define_host_function("__agentSleep", agent_sleep)?;
    Ok(())
}

fn agent_sleep(call: &mut acro_ecma::HostCall<'_>) -> Result<HostValue, HostError> {
    let ms = call.number(0)?;
    // Never sleep past the test's own deadline; a timeout too large for `Duration` is clamped.
    if ms > 0.0 {
        let ms = ms.min(TIMEOUT.as_secs_f64() * 1000.0);
        std::thread::sleep(Duration::from_secs_f64(ms / 1000.0));
    }
    Ok(HostValue::Undefined)
}

/// An agent: runs `source`, then calls its `receiveBroadcast` callback for each broadcast and
/// settles its `Atomics.waitAsync` waiters, until the main agent's test ends.
fn run_agent(
    source: &str,
    hub: &Arc<AgentHub>,
    inbox: &mpsc::Receiver<Broadcast>,
    terminate_tx: &mpsc::Sender<TerminateHandle>,
    heap_bytes: usize,
    deadline: Instant,
) {
    let Ok(mut runtime) = Runtime::new(Limits {
        heap_bytes,
        ..Limits::default()
    }) else {
        return;
    };
    runtime.set_deadline(Some(deadline));
    runtime.set_agent_can_suspend(true);
    let _ = terminate_tx.send(runtime.terminate_handle());
    let callback: Rc<RefCell<Option<HostHandle>>> = Rc::default();
    let slot = Rc::clone(&callback);
    let report_hub = Arc::clone(hub);
    let defined = runtime
        .define_host_function("__agentReceiveBroadcast", move |call| {
            *slot.borrow_mut() = Some(call.keep_function(0)?);
            Ok(HostValue::Undefined)
        })
        .and_then(|()| {
            runtime.define_host_function("__agentReport", move |call| {
                let report = call.string(0)?;
                lock(&report_hub.reports).push_back(report);
                Ok(HostValue::Undefined)
            })
        })
        .and_then(|()| runtime.define_host_function("__agentSleep", agent_sleep));
    if defined.is_err() || runtime.eval(&format!("{AGENT_PRELUDE}{source}")).is_err() {
        return;
    }
    let mut open = true;
    while Instant::now() < deadline {
        if open {
            match inbox.recv_timeout(Duration::from_millis(5)) {
                Ok((memory, id, ack)) => {
                    let _ = ack.send(());
                    let handle = *callback.borrow();
                    if let Some(handle) = handle {
                        let args = [HostValue::SharedMemory(memory), HostValue::Number(id)];
                        if let Err(EvalError::Interrupted(_)) = runtime.call_handle(handle, &args) {
                            return;
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => open = false,
            }
        } else if runtime.has_async_waiters() {
            let until = runtime
                .next_async_wait_timeout()
                .map_or(deadline, |due| due.min(deadline));
            runtime.wait_for_notification(until.min(Instant::now() + Duration::from_millis(10)));
        } else {
            return;
        }
        if runtime.has_async_waiters() && runtime.run_async_wait_timeouts().is_err() {
            return;
        }
    }
}

/// The scripts of `test` in `mode`. The harness is a script of its own, evaluated before the
/// test in the same realm (INTERPRETING.md): prefixing it to the test would make the harness
/// strict in strict mode, and would push a noStrict test's own "use strict" out of its
/// directive prologue.
fn prepare(root: &Path, meta: &Meta, test: &str, mode: Mode) -> Result<Prepared, String> {
    let setup = if mode == Mode::Raw {
        None
    } else {
        let mut setup = String::from(HOST_PRELUDE);
        // Every host provides `print` (INTERPRETING.md); async tests report through it.
        setup.push_str(PRINT_PRELUDE);
        let is_async = has_flag(meta, "async");
        let mut names = vec!["assert.js".to_owned(), "sta.js".to_owned()];
        if is_async {
            names.push("doneprintHandle.js".to_owned());
        }
        names.extend(meta.includes.iter().cloned());
        for name in names {
            let text = fs::read_to_string(root.join("harness").join(&name))
                .map_err(|_| format!("missing harness {name}"))?;
            setup.push_str(&text);
            setup.push('\n');
        }
        Some(setup)
    };
    let (script, module) = match mode {
        Mode::Module => (None, Some(test.to_owned())),
        Mode::Strict => (Some(format!("\"use strict\";\n{test}")), None),
        Mode::Sloppy | Mode::Raw => (Some(test.to_owned()), None),
    };
    Ok(Prepared {
        setup,
        script,
        module,
    })
}

/// The metadata of a test, from its YAML frontmatter (CONTRIBUTING.md). Only the keys that decide
/// how the test runs are read. A layout of theirs that this reader does not know is an error,
/// since a dropped expectation would change the verdict.
fn parse_meta(source: &str) -> Result<Meta, String> {
    let mut meta = Meta::default();
    let Some(start) = source.find("/*---") else {
        return Ok(meta);
    };
    let body = start + "/*---".len();
    let Some(length) = source[body..].find("---*/") else {
        return Err("unterminated frontmatter".into());
    };
    // YAML breaks lines at CR as well as LF and CRLF; some tests use bare CRs throughout.
    let text = source[body..body + length]
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let is_content = |line: &&str| !without_comment(line).is_empty();
    let first = text.lines().find(is_content).unwrap_or_default();
    if first.starts_with(char::is_whitespace) && first.trim_start().starts_with(['{', '-'])
        || first.starts_with('{')
    {
        return Err("unsupported layout of the frontmatter".into());
    }
    // The keys may be indented, all by the same spaces.
    let indent = &first[..first.len() - first.trim_start().len()];
    let mut lines = Vec::new();
    for line in text.lines() {
        match line.strip_prefix(indent) {
            Some(line) => lines.push(line),
            None if is_content(&line) => {
                return Err("unsupported indentation of the frontmatter".into());
            }
            None => lines.push(""),
        }
    }
    let mut lines = lines.into_iter().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with(char::is_whitespace) || line.starts_with('#') {
            continue;
        }
        if line.starts_with("? ") {
            return Err("unsupported key notation".into());
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let key = scalar(name).unwrap_or_default();
        let key = key.as_str();
        let known = ["features", "flags", "includes", "negative"];
        if !known.contains(&key) {
            // A tag, an escape or another notation around one of the names would hide it.
            if key.is_empty()
                && (name.contains('\\') || known.iter().any(|known| name.contains(known)))
            {
                return Err(format!("unsupported key `{name}`"));
            }
            continue;
        }
        // The value: what follows the key, and the lines that belong to it, without comments.
        let mut parts = vec![without_comment(value)];
        while let Some(line) = lines.next_if(|line| {
            let content = line.trim_start();
            line.starts_with(char::is_whitespace)
                || content.is_empty()
                || content.starts_with('#')
                || content == "-"
                || content.starts_with("- ")
        }) {
            parts.push(without_comment(line));
        }
        parts.retain(|part| !part.is_empty());
        let unsupported = || format!("unsupported layout of `{key}`");
        match key {
            "flags" => {
                meta.flags = list_value(&parts).ok_or_else(unsupported)?;
                if let Some(flag) = meta.flags.iter().find(|flag| !FLAGS.contains(&&***flag)) {
                    return Err(format!("unknown flag `{flag}`"));
                }
            }
            "features" => meta.features = list_value(&parts).ok_or_else(unsupported)?,
            "includes" => meta.includes = list_value(&parts).ok_or_else(unsupported)?,
            _ => meta.negative = Some(negative_value(&parts).ok_or_else(unsupported)??),
        }
    }
    Ok(meta)
}

/// The flags INTERPRETING.md defines.
const FLAGS: [&str; 9] = [
    "onlyStrict",
    "noStrict",
    "module",
    "raw",
    "async",
    "generated",
    "CanBlockIsFalse",
    "CanBlockIsTrue",
    "non-deterministic",
];

/// A line of a value without its comment and the space around it.
fn without_comment(line: &str) -> &str {
    let line = line.trim();
    if line.starts_with('#') {
        return "";
    }
    line.split_once(" #")
        .map_or(line, |(value, _)| value.trim())
}

/// A plain or quoted scalar, or `None` for text of another kind.
fn scalar(text: &str) -> Option<String> {
    let text = text.trim();
    let quoted = |quote: char| text.strip_prefix(quote)?.strip_suffix(quote);
    let text = quoted('"').or_else(|| quoted('\'')).unwrap_or(text);
    let plain = |unit: char| unit.is_ascii_alphanumeric() || "-_./$".contains(unit);
    (!text.is_empty() && text.chars().all(plain)).then(|| text.to_owned())
}

/// The entries of a flow collection such as `[a, b]`, which may span lines, or `None` when
/// `parts` is not one.
fn flow_entries(parts: &[&str], open: char, close: char) -> Option<Vec<String>> {
    let text = parts.join(" ");
    let inner = text.strip_prefix(open)?.strip_suffix(close)?.trim();
    let inner = inner.strip_suffix(',').unwrap_or(inner);
    if inner.is_empty() {
        return Some(Vec::new());
    }
    Some(inner.split(',').map(str::to_owned).collect())
}

/// A list of scalars, as `[a, b]` or as one `- a` a line.
fn list_value(parts: &[&str]) -> Option<Vec<String>> {
    if let Some(entries) = flow_entries(parts, '[', ']') {
        return entries.iter().map(|entry| scalar(entry)).collect();
    }
    let entries = parts.iter().map(|part| part.strip_prefix("- "));
    entries.map(|entry| scalar(entry?)).collect()
}

/// The error a negative test expects, from a mapping in either notation; `None` for an unknown
/// layout, and an error for an unknown or missing phase or type.
fn negative_value(parts: &[&str]) -> Option<Result<Negative, String>> {
    let entries = flow_entries(parts, '{', '}')
        .unwrap_or_else(|| parts.iter().map(|part| (*part).to_owned()).collect());
    let mut phase = None;
    let mut constructor = None;
    for entry in &entries {
        let (key, value) = entry.split_once(':')?;
        let slot = match key.trim() {
            "phase" => &mut phase,
            "type" => &mut constructor,
            _ => return None,
        };
        if slot.replace(scalar(value)?).is_some() {
            return None;
        }
    }
    let phase = match phase.as_deref() {
        Some("parse") => Phase::Parse,
        Some("resolution") => Phase::Resolution,
        Some("runtime") => Phase::Runtime,
        Some(other) => return Some(Err(format!("unknown phase `{other}`"))),
        None => return Some(Err("negative without a phase".into())),
    };
    Some(
        constructor
            .map(|constructor| Negative { phase, constructor })
            .ok_or_else(|| "negative without a type".into()),
    )
}

/// Limits for a second run of a test that exhausted the embedder defaults: some tests evaluate
/// megabytes of source or build strings of tens of megabytes, which the default budget of an
/// embedding refuses by design. Only such a test is run again, so the rest keep the defaults.
const LARGE_LIMITS: Limits = Limits {
    heap_bytes: 512 * 1024 * 1024,
    stack_values: 128 * 1024,
    frames: 10_000,
    native_depth: 10_000,
    native_stack_bytes: 1024 * 1024,
    tick_budget: 1 << 32,
    source_bytes: 64 * 1024 * 1024,
};

/// The outcome of `run` in acro-ecma, and whether it ran again with `LARGE_LIMITS` after
/// exhausting the defaults.
fn acro_outcome(run: &Run<'_>) -> (Outcome, bool) {
    let outcome = acro_outcome_with_limits(run, Limits::default());
    match &outcome {
        TestOutcome::Failed(error) if error == "OutOfMemory" || error == "SourceTooLarge" => {
            (acro_outcome_with_limits(run, LARGE_LIMITS), true)
        }
        _ => (outcome, false),
    }
}

/// The file that `specifier` names relative to the module or script file `base`. Only relative
/// specifiers name files.
fn resolve_module(base: &Path, specifier: &str) -> Option<PathBuf> {
    if !(specifier.starts_with("./") || specifier.starts_with("../")) {
        return None;
    }
    let mut path = base.parent()?.to_path_buf();
    for part in specifier.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    Some(path)
}

fn acro_outcome_with_limits(run: &Run<'_>, limits: Limits) -> Outcome {
    match acro_run(run, limits) {
        Ok(outcome) | Err(outcome) => outcome,
    }
}

fn acro_run(run: &Run<'_>, limits: Limits) -> Result<Outcome, Outcome> {
    let setup = |error: String| TestOutcome::Setup(error);
    let heap_bytes = limits.heap_bytes;
    let mut runtime = Runtime::new(limits).map_err(|error| setup(format!("{error:?}")))?;
    let deadline = Instant::now() + TIMEOUT;
    runtime.set_deadline(Some(deadline));
    runtime.set_agent_can_suspend(run.can_block);
    runtime
        .define_script_evaluator("__hostEvalScript")
        .map_err(|error| setup(format!("{error:?}")))?;
    runtime
        .define_abstract_module_source("__hostAbstractModuleSource")
        .map_err(|error| setup(format!("{error:?}")))?;
    runtime
        .define_html_dda("__hostIsHTMLDDA")
        .map_err(|error| setup(format!("{error:?}")))?;
    #[cfg(feature = "temporal")]
    runtime
        .define_temporal("Temporal")
        .map_err(|error| setup(format!("{error:?}")))?;
    #[cfg(feature = "intl")]
    runtime
        .define_intl("Intl")
        .map_err(|error| setup(format!("{error:?}")))?;
    // `$262.createRealm()` runs the same prelude in the new realm and returns its `$262`.
    runtime
        .define_realm_creator("__hostCreateRealm", &format!("{HOST_PRELUDE}$262;"))
        .map_err(|error| setup(format!("{error:?}")))?;
    // `<module source>` names a module that provides a module source object (INTERPRETING.md).
    runtime
        .define_module_source(MODULE_SOURCE_SPECIFIER, "ModuleSource")
        .map_err(|error| setup(format!("{error:?}")))?;
    let test_path = run.path.to_path_buf();
    runtime.set_module_loader(Box::new(move |specifier, referrer| {
        if specifier == MODULE_SOURCE_SPECIFIER {
            return Ok(ModuleSource {
                key: MODULE_SOURCE_SPECIFIER.to_owned(),
                source: Vec::new(),
            });
        }
        let base = referrer.map_or_else(|| test_path.clone(), PathBuf::from);
        let path = resolve_module(&base, specifier)
            .ok_or_else(|| format!("cannot resolve module '{specifier}'"))?;
        let source = fs::read(&path)
            .map_err(|error| format!("cannot load module '{specifier}': {error}"))?;
        Ok(ModuleSource {
            key: path.to_string_lossy().into_owned(),
            source,
        })
    }));
    let hub = Arc::new(AgentHub::default());
    let _agents = AgentGuard(Arc::clone(&hub));
    define_agent_hooks(&mut runtime, &hub, heap_bytes, deadline)
        .map_err(|error| setup(format!("{error:?}")))?;
    if let Some(source) = run.setup {
        runtime
            .eval(source)
            .map_err(|error| setup(describe(&acro_error(&runtime, &error, Phase::Runtime))))?;
    }
    if let Some(script) = run.script {
        runtime
            .eval(script)
            .map_err(|error| acro_error(&runtime, &error, Phase::Runtime))?;
    }
    let mut pending = None;
    if let Some(module) = run.module {
        let state = runtime
            .eval_module_phased(module, &run.path.to_string_lossy())
            .map_err(|(phase, error)| {
                let phase = match phase {
                    ModulePhase::Parse => Phase::Parse,
                    ModulePhase::Link => Phase::Resolution,
                    ModulePhase::Evaluate => Phase::Runtime,
                };
                acro_error(&runtime, &error, phase)
            })?;
        if let ModuleState::Pending(evaluation) = state {
            pending = Some(evaluation);
        }
    }
    // The host's event loop: settle `Atomics.waitAsync` waiters as their timeouts fall due or,
    // while agents run, as they notify them.
    while runtime.has_async_waiters() && Instant::now() < deadline {
        let due = runtime.next_async_wait_timeout();
        let until = match due {
            Some(due) if due <= deadline => due,
            _ if hub.has_agents() => deadline,
            _ => break,
        };
        runtime.wait_for_notification(until);
        runtime
            .run_async_wait_timeouts()
            .map_err(|error| acro_error(&runtime, &error, Phase::Runtime))?;
    }
    // The event loop may have settled a module that was waiting.
    let settled = match pending {
        Some(evaluation) => {
            runtime
                .module_state(evaluation)
                .map_err(|error| acro_error(&runtime, &error, Phase::Runtime))?
                == ModuleState::Fulfilled
        }
        None => true,
    };
    if !run.is_async {
        // A module whose top-level await never settles has not completed.
        if !settled {
            return Err(TestOutcome::Failed(
                "module evaluation never settled".into(),
            ));
        }
        return Ok(TestOutcome::Completed);
    }
    match runtime.eval("__t262_out") {
        Ok(Completion::String(text)) => Ok(async_outcome(&text, settled)),
        Ok(_) => Err(TestOutcome::Failed("async:no-output".into())),
        Err(error) => Err(acro_error(&runtime, &error, Phase::Runtime)),
    }
}

/// The outcome of an acro-ecma error that arose in `phase`. A source error of a script is a
/// parse error.
fn acro_error(runtime: &Runtime, error: &EvalError, phase: Phase) -> Outcome {
    match error {
        EvalError::Source(source) => match source.kind {
            SourceErrorKind::Syntax => TestOutcome::Error {
                phase: if phase == Phase::Runtime {
                    Phase::Parse
                } else {
                    phase
                },
                constructor: "SyntaxError".into(),
                detail: format!(
                    "SyntaxError: {} at {}:{}",
                    source.message, source.line, source.column
                ),
            },
            SourceErrorKind::Unsupported => TestOutcome::Failed(format!(
                "Unsupported: {} at {}:{}",
                source.message, source.line, source.column
            )),
        },
        EvalError::Thrown { name, message } => TestOutcome::Error {
            phase,
            constructor: runtime.last_thrown_constructor().to_owned(),
            detail: format!("{name}: {message}"),
        },
        other => TestOutcome::Failed(format!("{other:?}").chars().take(60).collect()),
    }
}

fn oracle_outcome(run: &Run<'_>) -> Outcome {
    oracle_outcome_with_limit(run, None)
}

/// Resolves the modules that the oracle's tests request against the requesting file, or the test
/// file for a request from a script.
struct OracleResolver(PathBuf);

impl rquickjs::loader::Resolver for OracleResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &rquickjs::Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        let base_path = Path::new(base);
        let base_path = if base_path.is_file() {
            base_path.to_path_buf()
        } else {
            self.0.clone()
        };
        resolve_module(&base_path, name)
            .map(|path| path.to_string_lossy().into_owned())
            .ok_or_else(|| rquickjs::Error::new_resolving(base, name))
    }
}

struct OracleLoader;

impl rquickjs::loader::Loader for OracleLoader {
    fn load<'js>(
        &mut self,
        ctx: &rquickjs::Ctx<'js>,
        name: &str,
        attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        let source = fs::read_to_string(name).map_err(|_| rquickjs::Error::new_loading(name))?;
        let json = attributes
            .and_then(|attributes| attributes.get_type().ok().flatten())
            .is_some_and(|kind| kind == "json");
        let source = if json {
            let literal: String = source
                .encode_utf16()
                .map(|unit| format!("\\u{unit:04x}"))
                .collect();
            format!("export default JSON.parse(\"{literal}\");")
        } else {
            source
        };
        rquickjs::Module::declare(ctx.clone(), name, source)
    }
}

fn oracle_outcome_with_limit(run: &Run<'_>, heap_bytes: Option<usize>) -> Outcome {
    match oracle_run(run, heap_bytes) {
        Ok(outcome) | Err(outcome) => outcome,
    }
}

fn oracle_run(run: &Run<'_>, heap_bytes: Option<usize>) -> Result<Outcome, Outcome> {
    let setup = |error: String| TestOutcome::Setup(error);
    let runtime = rquickjs::Runtime::new().map_err(|error| setup(error.to_string()))?;
    if let Some(heap_bytes) = heap_bytes {
        runtime.set_memory_limit(heap_bytes);
    }
    runtime.set_loader(OracleResolver(run.path.to_path_buf()), OracleLoader);
    let deadline = Instant::now() + TIMEOUT;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
    let context = rquickjs::Context::full(&runtime).map_err(|error| setup(error.to_string()))?;
    context.with(|ctx| {
        let options = || {
            let mut options = rquickjs::context::EvalOptions::default();
            options.strict = false;
            options.filename = Some(run.path.to_string_lossy().into_owned());
            options
        };
        if let Some(source) = run.setup {
            if let Err(error) = ctx.eval_with_options::<rquickjs::Value, _>(source, options()) {
                return Err(setup(describe(&oracle_error(
                    &ctx,
                    error,
                    OraclePhase::Script,
                ))));
            }
        }
        if let Some(script) = run.script {
            if let Err(error) = ctx.eval_with_options::<rquickjs::Value, _>(script, options()) {
                return Err(oracle_error(&ctx, error, OraclePhase::Script));
            }
        }
        let mut evaluation = None;
        if let Some(module) = run.module {
            let name = run.path.to_string_lossy().into_owned();
            let declared = rquickjs::Module::declare(ctx.clone(), name.clone(), module)
                .map_err(|error| oracle_error(&ctx, error, OraclePhase::Declare(&name)))?;
            let (_, promise) = declared.eval().map_err(|error| {
                oracle_error(&ctx, error, OraclePhase::Known(Phase::Resolution))
            })?;
            evaluation = Some(promise);
        }
        // Both engines must reach the same job checkpoint even when a test
        // does not opt into Test262's explicit async completion protocol.
        while ctx.execute_pending_job() {
            if Instant::now() >= deadline {
                return Err(TestOutcome::Failed(
                    "Timeout: QuickJS-NG Promise job deadline".into(),
                ));
            }
        }
        let mut pending = false;
        if let Some(promise) = evaluation {
            match promise.result::<rquickjs::Value>() {
                Some(Err(error)) => {
                    return Err(oracle_error(
                        &ctx,
                        error,
                        OraclePhase::Known(Phase::Runtime),
                    ));
                }
                Some(Ok(_)) => {}
                None => pending = true,
            }
        }
        if !run.is_async {
            if pending {
                return Err(TestOutcome::Failed(
                    "module evaluation never settled".into(),
                ));
            }
            return Ok(TestOutcome::Completed);
        }
        match ctx.eval::<String, _>("__t262_out") {
            Ok(text) => Ok(async_outcome(&text, !pending)),
            Err(error) => Err(oracle_error(&ctx, error, OraclePhase::Script)),
        }
    })
}

/// Where a QuickJS-NG error arose, as far as the runner knows.
enum OraclePhase<'a> {
    Known(Phase),
    /// Evaluating a script. QuickJS-NG gives an error it raises while compiling a stack with only
    /// a location (`at t.js:2:14`), or an empty one for some early errors such as invalid
    /// regular expression literals and undeclared private names, while every evaluated function,
    /// the script's own code included, adds a frame `at <name> (<location>)`. A thrown value
    /// with no stack at all, such as a `Test262Error`, was thrown by running code.
    Script,
    /// Declaring the module with this name, which also loads and parses what it imports: an
    /// error located in another module is a resolution error of this one.
    Declare(&'a str),
}

fn oracle_phase(stack: Option<&str>, hint: OraclePhase<'_>) -> Phase {
    match (hint, stack) {
        (OraclePhase::Known(phase), _) => phase,
        (OraclePhase::Script, None) => Phase::Runtime,
        (OraclePhase::Script, Some(stack)) => {
            let framed = stack
                .lines()
                .any(|line| line.trim_start().starts_with("at ") && line.contains(" ("));
            if framed { Phase::Runtime } else { Phase::Parse }
        }
        (OraclePhase::Declare(name), stack) => {
            let location = stack
                .and_then(|stack| stack.lines().next())
                .and_then(|line| line.trim_start().strip_prefix("at "));
            match location {
                Some(location) if !location.starts_with(&format!("{name}:")) => Phase::Resolution,
                _ => Phase::Parse,
            }
        }
    }
}

/// The outcome of a QuickJS-NG error that arose where `hint` says.
fn oracle_error(ctx: &rquickjs::Ctx<'_>, error: rquickjs::Error, hint: OraclePhase<'_>) -> Outcome {
    let rquickjs::Error::Exception = error else {
        return TestOutcome::Failed(format!("oracle {error}"));
    };
    let thrown = ctx.catch();
    let Some(object) = thrown.as_object() else {
        let detail = thrown
            .as_string()
            .and_then(|text| text.to_string().ok())
            .unwrap_or_else(|| "a primitive".into());
        return TestOutcome::Error {
            phase: oracle_phase(None, hint),
            constructor: String::new(),
            detail: format!("threw {detail}"),
        };
    };
    let constructor = object
        .get::<_, rquickjs::Object>("constructor")
        .and_then(|constructor| constructor.get::<_, String>("name"))
        .unwrap_or_default();
    let name = object
        .get::<_, String>("name")
        .unwrap_or_else(|_| constructor.clone());
    let message = object.get::<_, String>("message").unwrap_or_default();
    let stack = object.get::<_, Option<String>>("stack").ok().flatten();
    let phase = oracle_phase(stack.as_deref(), hint);
    TestOutcome::Error {
        phase,
        constructor,
        detail: format!("{name}: {message}"),
    }
}

/// The outcome of an asynchronous test from the messages it printed, one a line (`PRINT_PRELUDE`):
/// it completed when one is exactly the completion marker and none reports a failure. The test's
/// module, when it is one, must also have settled.
fn async_outcome(text: &str, settled: bool) -> Outcome {
    let mut messages = text.split('\n');
    let completed = messages
        .clone()
        .any(|message| message == "Test262:AsyncTestComplete");
    let failed = messages.any(|message| message.starts_with("Test262:AsyncTestFailure:"));
    if completed && !failed && !settled {
        TestOutcome::Failed("module evaluation never settled".into())
    } else if completed && !failed {
        TestOutcome::Completed
    } else {
        TestOutcome::Failed(format!(
            "async:{}",
            text.trim().chars().take(60).collect::<String>()
        ))
    }
}

fn summarize(records: &[Record]) -> String {
    let total = records.len();
    let skipped = records
        .iter()
        .filter(|record| record.oracle == Verdict::Skip && record.acro == Verdict::Skip)
        .count();
    let oracle_pass = records
        .iter()
        .filter(|record| record.oracle == Verdict::Pass)
        .count();
    let acro_pass = records
        .iter()
        .filter(|record| record.acro == Verdict::Pass)
        .count();
    let gap = records
        .iter()
        .filter(|record| record.oracle == Verdict::Pass && record.acro != Verdict::Pass)
        .count();
    let acro_only = records
        .iter()
        .filter(|record| record.acro == Verdict::Pass && record.oracle != Verdict::Pass)
        .count();
    let modes: Vec<&ModeRecord> = records.iter().flat_map(|record| &record.modes).collect();
    let mode_acro_only = modes
        .iter()
        .filter(|mode| mode.acro == Verdict::Pass && mode.oracle != Verdict::Pass)
        .count();
    let retried = modes.iter().filter(|mode| mode.retried).count();
    format!(
        "tests {total} (skipped {skipped}); oracle pass {oracle_pass}; acro-ecma pass {acro_pass}; \
         parity gap (oracle pass, acro-ecma not) {gap}; acro-ecma only {acro_only}\n\
         modes {}; mode parity gap {}; acro-ecma only modes {mode_acro_only}; \
         acro-ecma modes retried with large limits {retried}",
        modes.len(),
        mode_parity_gaps(records)
    )
}

/// How many modes of all tests pass in the oracle but not in acro-ecma. A file can hide one:
/// an oracle failure in strict mode does not excuse an acro-ecma failure in sloppy mode.
fn mode_parity_gaps(records: &[Record]) -> usize {
    records
        .iter()
        .flat_map(|record| &record.modes)
        .filter(|mode| mode.oracle == Verdict::Pass && mode.acro != Verdict::Pass)
        .count()
}

fn ledger_text(records: &[Record]) -> String {
    let mut text = String::from("path\toracle\tacro\tmodes\tdetail\n");
    for record in records {
        let modes = record
            .modes
            .iter()
            .map(|mode| {
                format!(
                    "{}={}/{}{}",
                    mode_name(mode.mode),
                    verdict_name(mode.oracle),
                    verdict_name(mode.acro),
                    if mode.retried { "+retry" } else { "" }
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        text.push_str(&format!(
            "{}\t{}\t{}\t{modes}\t{}\n",
            escape_field(&record.path),
            verdict_name(record.oracle),
            verdict_name(record.acro),
            escape_field(&record.detail)
        ));
    }
    text
}

/// `text` with backslashes, tabs and line breaks escaped, so that it is one ledger field.
fn escape_field(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\u{2028}' => escaped.push_str("\\u2028"),
            '\u{2029}' => escaped.push_str("\\u2029"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn verdict_name(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Pass => "pass",
        Verdict::Fail => "fail",
        Verdict::Skip => "skip",
    }
}

// This interface is shared with the user-facing parity report. Keep Test262
// metadata, modes, harness includes, async completion and oracle semantics in
// one place: the HTML report must not silently use a different test harness.
#[allow(dead_code)]
pub(crate) struct ReportCase {
    pub name: String,
    pub description: String,
    /// The scripts that the standalone runner runs for this mode.
    pub prepared: Prepared,
    /// Only the actual test source is displayed in the HTML, not duplicated
    /// copies of the large Test262 harness included in each execution script.
    pub display_source: String,
    pub is_async: bool,
    pub can_block: bool,
    pub negative: Option<Negative>,
    /// The test file, which the modules a test requests are resolved against.
    pub path: PathBuf,
}

#[allow(dead_code)]
pub(crate) fn report_paths(root: &Path, subsets: &[String]) -> Result<Vec<String>, String> {
    if !root.join("harness/assert.js").is_file() {
        return Err(format!("{} is not a Test262 checkout", root.display()));
    }
    let mut files = BTreeSet::new();
    for subset in subsets {
        collect(root, &root.join(subset), &mut files)
            .map_err(|error| format!("{subset}: {error}"))?;
    }
    Ok(files.into_iter().collect())
}

#[allow(dead_code)]
pub(crate) fn report_cases(root: &Path, relative: &str) -> Result<Vec<ReportCase>, String> {
    let source =
        fs::read_to_string(root.join(relative)).map_err(|error| format!("read: {error}"))?;
    let meta = parse_meta(&source).map_err(|error| format!("metadata: {error}"))?;
    let mut cases = Vec::new();
    for mode in modes(&meta) {
        cases.push(ReportCase {
            name: format!("{relative} [{}]", mode_name(mode)),
            description: format!(
                "Test262; flags: [{}]; includes: [{}]; expected error: {}",
                meta.flags.join(", "),
                meta.includes.join(", "),
                meta.negative.as_ref().map_or_else(
                    || "none".into(),
                    |negative| format!("{} {}", phase_name(negative.phase), negative.constructor)
                ),
            ),
            prepared: prepare(root, &meta, &source, mode)?,
            display_source: source.clone(),
            is_async: has_flag(&meta, "async"),
            can_block: !has_flag(&meta, "CanBlockIsFalse"),
            negative: meta.negative.clone(),
            path: root.join(relative),
        });
    }
    Ok(cases)
}

#[allow(dead_code)]
pub(crate) fn report_acro(case: &ReportCase, heap_bytes: usize) -> TestOutcome {
    let run = Run {
        setup: case.prepared.setup.as_deref(),
        script: case.prepared.script.as_deref(),
        module: case.prepared.module.as_deref(),
        path: &case.path,
        is_async: case.is_async,
        can_block: case.can_block,
    };
    guarded(|| {
        acro_outcome_with_limits(
            &run,
            Limits {
                heap_bytes,
                ..Limits::default()
            },
        )
    })
}

#[allow(dead_code)]
pub(crate) fn report_oracle(case: &ReportCase, heap_bytes: usize) -> TestOutcome {
    let run = Run {
        setup: case.prepared.setup.as_deref(),
        script: case.prepared.script.as_deref(),
        module: case.prepared.module.as_deref(),
        path: &case.path,
        is_async: case.is_async,
        can_block: case.can_block,
    };
    guarded(|| oracle_outcome_with_limit(&run, Some(heap_bytes)))
}

#[allow(dead_code)]
pub(crate) fn report_pass(case: &ReportCase, outcome: &TestOutcome) -> bool {
    verdict(case.negative.as_ref(), outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(modes: &[(Mode, Verdict, Verdict, bool)]) -> Record {
        Record {
            path: "test/a.js".into(),
            oracle: Verdict::Pass,
            acro: Verdict::Pass,
            modes: modes
                .iter()
                .map(|&(mode, oracle, acro, retried)| ModeRecord {
                    mode,
                    oracle,
                    acro,
                    retried,
                })
                .collect(),
            detail: String::new(),
        }
    }

    #[test]
    fn ledger_fields_stay_on_one_line() {
        assert_eq!(
            escape_field("a\\b\tc\nd\re\u{2028}"),
            "a\\\\b\\tc\\nd\\re\\u2028"
        );
        let mut detail = record(&[]);
        detail.detail = "line 1\nline 2\tdetail".into();
        let text = ledger_text(&[detail]);
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().all(|line| line.split('\t').count() == 5));
    }

    #[test]
    fn oracle_phases_follow_quickjs_stacks() {
        let script = |stack| oracle_phase(stack, OraclePhase::Script);
        assert_eq!(script(Some("    at t.js:2:14\n")), Phase::Parse);
        assert_eq!(script(Some("")), Phase::Parse);
        assert_eq!(script(Some("    at <eval> (t.js:2:11)\n")), Phase::Runtime);
        assert_eq!(script(None), Phase::Runtime);
        let declare = |stack| oracle_phase(stack, OraclePhase::Declare("dir/root.js"));
        assert_eq!(declare(Some("    at dir/root.js:2:5\n")), Phase::Parse);
        assert_eq!(
            declare(Some("    at dir/dep_FIXTURE.js:1:5\n")),
            Phase::Resolution
        );
        assert_eq!(declare(None), Phase::Parse);
        assert_eq!(
            oracle_phase(None, OraclePhase::Known(Phase::Resolution)),
            Phase::Resolution
        );
    }

    #[test]
    fn a_strict_oracle_failure_does_not_hide_a_sloppy_acro_failure() {
        use Verdict::{Fail, Pass};
        let records = [record(&[
            (Mode::Sloppy, Pass, Fail, false),
            (Mode::Strict, Fail, Pass, true),
        ])];
        assert_eq!(mode_parity_gaps(&records), 1);
        let ledger = ledger_text(&records);
        assert!(ledger.contains("sloppy=pass/fail;strict=fail/pass+retry"));
        assert!(summarize(&records).contains("mode parity gap 1"));
    }

    #[test]
    fn metadata_layouts() {
        let meta = |text: &str| parse_meta(&format!("/*---\n{text}\n---*/"));
        let expected = Some(Negative {
            phase: Phase::Runtime,
            constructor: "TypeError".into(),
        });
        for text in [
            "negative:\n  phase: runtime\n  type: TypeError",
            "negative:\n\n  phase: runtime # when\n\n  # why\n  type: TypeError\nflags: []",
            "negative: {phase: runtime, type: TypeError}",
            "negative: {\n  type: 'TypeError',\n  phase: runtime,\n  }",
            "info: |\n  negative:\n    phase: parse\nnegative:\n  type: TypeError\n  phase: runtime",
            "\"negative\": {phase: runtime, type: TypeError}",
            "'negative' :\n  phase: runtime\n  type: TypeError",
            "  # why\n\n  negative:\n    phase: runtime\n    type: TypeError\n  flags: []",
            " info: |\n   negative:\n negative: {phase: runtime,\n   type: TypeError}",
        ] {
            let meta = meta(text).expect(text);
            assert_eq!(meta.negative, expected, "{text}");
        }
        for text in [
            "flags: [async, module]",
            "flags: [async,\n  module]",
            "flags:\n  - async\n\n  - module",
            "flags:\n- async\n- module",
            "  \"flags\":\n  - async\n  - module",
        ] {
            assert_eq!(meta(text).expect(text).flags, ["async", "module"], "{text}");
        }
        for text in [
            "negative:",
            "negative: TypeError",
            "negative:\n  type: TypeError",
            "negative:\n  phase: runtime",
            "negative:\n  phase: early\n  type: TypeError",
            "negative: {phase: runtime, type: TypeError",
            "negative:\n  phase: runtime\n  type: TypeError\n  message: no",
            "flags: async",
            "flags: [asink]",
            "includes: [a.js",
            "{negative: {phase: runtime, type: TypeError}}",
            "!!str negative: {phase: runtime, type: TypeError}",
            "? negative\n: {phase: runtime, type: TypeError}",
            "\"neg\\u0061tive\": {phase: runtime, type: TypeError}",
            "  info: a\nnegative: {phase: runtime, type: TypeError}",
        ] {
            assert!(meta(text).is_err(), "{text}");
        }
        assert!(parse_meta("/*---\nflags: [async]").is_err());
        assert!(parse_meta("1;").is_ok());
    }

    /// Both engines' outcomes of a test in `mode` without harness files.
    fn outcomes(script: &str, module: bool, is_async: bool) -> [Outcome; 2] {
        let run = Run {
            setup: Some(PRINT_PRELUDE),
            script: (!module).then_some(script),
            module: module.then_some(script),
            path: Path::new("test.js"),
            is_async,
            can_block: true,
        };
        [acro_outcome(&run).0, oracle_outcome(&run)]
    }

    #[test]
    fn an_async_test_completes_with_a_message_of_its_own() {
        const DONE: &str = "print('Test262:AsyncTestComplete');";
        let completes = |script: &str, expected: bool| {
            for outcome in outcomes(script, false, true) {
                assert_eq!(outcome == TestOutcome::Completed, expected, "{script}");
            }
        };
        completes(DONE, true);
        completes(&format!("print('first\\nsecond\\\\'); {DONE}"), true);
        completes("", false);
        completes("print('a\\nTest262:AsyncTestComplete\\nb');", false);
        completes("print('Test262:AsyncTestComplete\\n');", false);
        completes("print('Test262:AsyncTestComplete\\r');", false);
        let failure = "print('Test262:AsyncTestFailure:Test262Error: no');";
        completes(&format!("{DONE} {failure}"), false);
        completes(&format!("{failure} {DONE}"), false);
    }

    #[test]
    fn an_async_module_completes_only_once_it_has_settled() {
        const DONE: &str = "print('Test262:AsyncTestComplete');";
        for (rest, expected) in [
            ("", true),
            ("await 1;", true),
            ("await new Promise(() => {});", false),
            ("throw new TypeError('no');", false),
            ("await 1; throw new TypeError('no');", false),
        ] {
            for outcome in outcomes(&format!("{DONE} {rest}"), true, true) {
                assert_eq!(outcome == TestOutcome::Completed, expected, "{rest}");
            }
        }
    }

    #[test]
    fn a_module_that_the_event_loop_settles_has_completed() {
        let wait = "const cell = new Int32Array(new SharedArrayBuffer(4));
            await Atomics.waitAsync(cell, 0, 0, 5).value;";
        let acro = |script: &str| {
            let [acro, _] = outcomes(script, true, false);
            acro
        };
        assert_eq!(acro(wait), TestOutcome::Completed);
        let rejects = acro(&format!("{wait} throw new TypeError('late');"));
        assert!(
            matches!(&rejects, TestOutcome::Error { phase: Phase::Runtime, constructor, .. }
                if constructor == "TypeError"),
            "{}",
            describe(&rejects)
        );
        assert!(matches!(
            acro("await new Promise(() => {});"),
            TestOutcome::Failed(_)
        ));
    }
}
