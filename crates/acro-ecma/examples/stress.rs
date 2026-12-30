//! Looks for scripts that end the process, break an invariant of the engine, or cannot be stopped.
//!
//! ```text
//! stress --corpus DIR [--cases N] [--seed N] [--jobs N] [--save DIR]
//! ```
//!
//! A third of the cases are changed scripts of the corpus: parts are removed, repeated, moved and
//! taken from other files. Another third call the built-ins that can be reached from the global
//! object with values that are rarely expected. The others are functions that call each other in
//! all ways the language has, whose result is known. Each case has its own limits of memory, stack and
//! time, on a thread with no more stack than the limits ask for, and uses the runtime again after
//! an error. A case depends on the seed and its number only, so that it can be repeated.
//!
//! It fails when a case panics, reports [`EvalError::Internal`], has a wrong result, or runs on for more than two
//! seconds after its deadline. When the process itself ends, the last file of each worker in the
//! `--save` directory is the script. `scripts/acro-ecma-stress.sh` builds this with checks of
//! arithmetic, forced collections and failing allocations.

use std::fmt::Write as _;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use acro_ecma::{Completion, EvalError, Limits, Runtime};

const DEADLINE: Duration = Duration::from_millis(1500);
const GRACE: Duration = Duration::from_secs(2);
const MAX_FILE: u64 = 24 * 1024;

/// xorshift64*, so that a case is the same on every machine.
struct Random(u64);

impl Random {
    fn new(seed: u64, case: u64) -> Self {
        let mixed =
            (seed ^ case.wrapping_mul(0x9e37_79b9_7f4a_7c15)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        Self((mixed ^ (mixed >> 32)) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count.max(1) as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

const NUMBERS: &[&str] = &[
    "0",
    "-0",
    "1",
    "-1",
    "0.5",
    "2",
    "3",
    "7",
    "8",
    "15",
    "16",
    "31",
    "32",
    "33",
    "63",
    "64",
    "65",
    "127",
    "128",
    "255",
    "256",
    "1023",
    "1024",
    "65535",
    "65536",
    "1e5",
    "2147483647",
    "2147483648",
    "-2147483648",
    "4294967294",
    "4294967295",
    "4294967296",
    "9007199254740991",
    "9007199254740992",
    "1e21",
    "1e308",
    "-1e308",
    "5e-324",
    "NaN",
    "Infinity",
    "-Infinity",
    "0n",
    "-1n",
    "1n",
    "18446744073709551616n",
    "(2n**200n)",
    "8.64e15",
    "-8.64e15",
    "8640000000000001",
];

const PIECES: &[&str] = &[
    "''",
    "'a'",
    "'\\u{1F600}'",
    "'\\uD800'",
    "'\\uDC00x'",
    "'x'.repeat(5000)",
    "null",
    "undefined",
    "true",
    "[]",
    "[1,,3]",
    "({})",
    "Symbol()",
    "(()=>1)",
    "(function*(){yield 1})()",
    "new Proxy({},{})",
    "new Proxy([],{})",
    "new ArrayBuffer(8,{maxByteLength:64})",
    "new Uint8Array(9)",
    "/(a*)*b/",
    "/(?<=a)\\p{L}+/gu",
    "new Map([[1,2]])",
    "new WeakMap",
    "new Date(0)",
    "Promise.resolve(1)",
    "globalThis",
    "arguments",
    "this",
    "super.x",
    "new.target",
    "await 0",
    "yield",
    "...x",
    "?.a",
    "`${1}`",
    "class{static #a=1;static{this.#a++}}",
];

fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start = 0;
    let mut kind = 0;
    for (at, character) in text.char_indices() {
        let next = if character.is_alphanumeric() || matches!(character, '_' | '$' | '#' | '.') {
            1
        } else if character.is_whitespace() {
            2
        } else {
            3
        };
        if at > start && (next != kind || next == 3) {
            words.push(&text[start..at]);
            start = at;
        }
        kind = next;
    }
    words.push(&text[start..]);
    words
}

fn mutated(random: &mut Random, files: &[String]) -> String {
    let base = random.pick(files);
    let other = random.pick(files);
    let mut parts: Vec<&str> = words(base);
    let others = words(other);
    for _ in 0..1 + random.below(6) {
        let at = random.below(parts.len());
        let len = (1 + random.below(24)).min(parts.len() - at);
        match random.below(8) {
            0 => {
                parts.drain(at..at + len);
            }
            1 => {
                let copy = parts[at..at + len].to_vec();
                let to = random.below(parts.len());
                parts.splice(to..to, copy);
            }
            2 => {
                let from = random.below(others.len());
                let end = (from + len).min(others.len());
                parts.splice(at..at, others[from..end].iter().copied());
            }
            3 | 4 => {
                // A number becomes another one.
                let found = (0..parts.len())
                    .map(|step| (at + step) % parts.len())
                    .find(|&index| parts[index].starts_with(|first: char| first.is_ascii_digit()));
                if let Some(index) = found {
                    parts[index] = random.pick::<&str>(NUMBERS);
                }
            }
            5 => parts[at] = random.pick::<&str>(PIECES),
            6 => parts[at] = random.pick::<&str>(NUMBERS),
            _ => {
                let to = random.below(parts.len());
                parts.swap(at, to);
            }
        }
        if parts.is_empty() {
            parts.push(";");
        }
    }
    parts.concat()
}

/// Calls whatever can be reached from the global object, with values that are rarely expected.
const CALLER: &str = r#"
(() => {
let state = SEED;
const next = () => (state = (Math.imul(state, 1103515245) + 12345) >>> 0) >>> 8;
const pick = a => a[next() % a.length];
const own = Reflect.ownKeys, get = Reflect.getOwnPropertyDescriptor, up = Reflect.getPrototypeOf;
const functions = [], seen = new Set(), things = [];
(function walk(o, depth) {
  if (o === null || (typeof o !== 'object' && typeof o !== 'function') || seen.has(o) || depth > 6) return;
  seen.add(o);
  if (typeof o === 'function') functions.push(o); else things.push(o);
  for (const k of own(o)) {
    const d = get(o, k);
    if (!d) continue;
    walk(d.value, depth + 1); walk(d.get, depth + 1); walk(d.set, depth + 1);
  }
  walk(up(o), depth + 1);
})(globalThis, 0);
const numbers = [NUMBERS];
const shrink = () => { const b = new ArrayBuffer(64, { maxByteLength: 256 }); const t = new (pick([Uint8Array, Float64Array, BigInt64Array, Int16Array]))(b);
  return [t, { valueOf() { b.resize(next() % 200); return next() % 9; } }]; };
const list = () => { const a = Array.from({ length: next() % 40 }, (_, i) => i % 3 ? i : { i });
  if (next() % 3 === 0) delete a[next() % 40];
  if (next() % 5 === 0) a.length = next() % 100000;
  return a; };
const changer = a => ({ valueOf() { a.length = next() % 5; a[next() % 50] = 1; return next() % 60; }, toString() { a.length = 0; return pick(['a', '1', 'length']); } });
let last = [];
const value = depth => {
  switch (next() % 26) {
    case 0: case 1: case 2: case 3: return pick(numbers);
    case 4: return pick(['', 'a', '\ud800', '\udc00b', 'length', '__proto__', '2020-02-30', 'P1Y', 'en-u-ca-chinese', 'UTC', 'x'.repeat(next() % 3000), '\u0130\u1e9e\ufb03', '0x1g', '[u-ca=hebrew]', '(a|b)*\\1', '+275760-09-13T00:00Z', 'aß中'.repeat(next() % 200)]);
    case 5: return null;
    case 6: return undefined;
    case 7: return pick([true, false, Symbol.iterator, Symbol(), Symbol.species]);
    case 8: case 9: return last = list();
    case 10: return changer(last);
    case 11: { const [t, v] = shrink(); last = t; return pick([t, v, t.buffer]); }
    case 12: return new (pick([Uint8Array, Uint8ClampedArray, Float32Array, Int32Array, BigUint64Array]))(next() % 70);
    case 13: return pick(functions);
    case 14: return pick(things);
    case 15: return { length: pick(numbers), 0: 1, 5: 2, [Symbol.iterator]: pick([undefined, function* () { yield 1; yield value(0); }]) };
    case 16: return new Proxy(pick([{}, [], function () {}]), pick([{}, { get: (t, k, r) => next() % 4 ? Reflect.get(t, k, r) : value(9) }, { ownKeys: () => ['a', 'a'] }]));
    case 17: return pick([new Map([[1, 2], [NaN, 3]]), new Set('abc'), new WeakMap(), new WeakSet(), new Date(pick(numbers.filter(n => typeof n === 'number')))]);
    case 18: return pick([/a*?(b|)+/g, /(?<n>.)\k<n>/u, /[\p{L}--[a-z]]/v, /^(?:a+)+$/y, new RegExp(next() % 2 ? '(?:x{0,99}){0,99}' : '(?<!a)b', 'dgi')]);
    case 19: return (function () { return arguments; })(1, value(9), 3);
    case 20: return pick([Promise.resolve(1), (async () => 1)(), (function* () { yield* [1, 2]; })(), [1, 2].values(), new Map([[1, 2]]).entries()]);
    case 21: return { valueOf() { throw new Error('v'); } };
    case 22: return (...a) => a.length ? pick([a[0], a[1], next() % 3 - 1, a]) : value(9);
    case 23: return depth > 2 ? 1 : { roundingMode: 'floor', smallestUnit: pick(['day', 'hour', 'nanosecond', 'year']), roundingIncrement: pick(numbers), style: 'currency', currency: 'JPY', minimumFractionDigits: pick(numbers), years: value(3), months: pick(numbers), days: pick(numbers), day: pick(numbers), month: pick(numbers), year: pick(numbers), hour: pick(numbers), timeZone: 'Europe/Berlin', calendar: 'chinese', relativeTo: '2020-01-31' };
    case 24: { const a = []; a[pick([5, 1000, 4294967294, 70000])] = 1; return last = a; }
    default: return last;
  }
};
const made = [];
const avoid = new Set([Atomics.wait]);
for (let i = 0; i < ROUNDS; i++) {
  const f = pick(functions);
  if (avoid.has(f)) continue;
  const args = Array.from({ length: next() % 5 }, () => next() % 6 === 0 && made.length ? pick(made) : value(0));
  try {
    let r;
    if (next() % 3 === 0) r = Reflect.construct(f, args);
    else r = Reflect.apply(f, made.length && next() % 2 ? pick(made) : value(0), args);
    if (r !== null && typeof r === 'object') {
      made.length < 60 ? made.push(r) : made[next() % 60] = r;
      if (next() % 4 === 0) { const p = up(r); if (p) { const k = pick(own(p)); const m = r[k]; if (typeof m === 'function') Reflect.apply(m, r, args); } }
      if (next() % 16 === 0 && typeof r.next === 'function') for (let j = 0; j < 5; j++) r.next(j);
    }
    if (next() % 32 === 0) String(r);
  } catch (e) { if (next() % 16 === 0) String(e && e.stack); }
}
})()
"#;

fn caller(random: &mut Random) -> String {
    CALLER
        .replacen("SEED", &(random.next() as u32).to_string(), 1)
        .replacen("NUMBERS", &NUMBERS.join(","), 1)
        .replacen("ROUNDS", &(20 + random.below(400)).to_string(), 1)
}

/// Ways to call the function `F`, which takes and gives a number, with `x`.
const CALLS: [&str; 26] = [
    "F(x)",
    "F(...[x])",
    "F(x, ...[1, 2, 3])",
    "F.call(null, x)",
    "F.apply(null, [x])",
    "F.bind(null, x)()",
    "Reflect.apply(F, null, [x])",
    "({ get v() { return F(x); } }).v",
    "((o) => { o.v = x; return o.r; })({ set v(y) { this.r = F(y); } })",
    "({ m(y) { return F(y); } }).m(x)",
    "({ __proto__: { m(y) { return F(y); } }, m(y) { return super.m(y); } }).m(x)",
    "new (function (y) { this.v = F(y); })(x).v",
    "new (function (y) { this.v = F(y); })(...[x]).v",
    "new (class extends (class { constructor(y) { this.v = F(y); } }) {})(x).v",
    "new (class { v = F(x); })().v",
    "[x].map(F)[0]",
    "[0].reduce((a) => F(a), x)",
    "[3, 1, 2].sort((a, b) => (F(x), a - b)).length - 3 + F(x)",
    "(function* () { yield F(x); })().next().value",
    "[...(function* (y) { yield F(y); })(x)][0]",
    "(([y = F(x)]) => y)([])",
    "((y, ...rest) => F(y + rest.length - 2))(x, 1, 2)",
    "(function () { return F(arguments[1]); })(0, x)",
    "(() => { try { throw F(x); } catch (y) { return y; } })()",
    "+{ valueOf() { return F(x); } }",
    "((s, y) => F(y))`${x}`",
];

/// Ways to give `y`, with more or fewer registers in use around it.
fn padded(random: &mut Random, value: &str) -> String {
    let count = random.below(70);
    let list = |count: usize| (0..count).map(|n| n.to_string()).collect::<Vec<_>>();
    match random.below(5) {
        0 => value.to_owned(),
        1 => format!("((...all) => all[{count}])({})", {
            let mut all = list(count);
            all.push(value.to_owned());
            all.extend(list(random.below(20)));
            all.join(", ")
        }),
        2 => format!("[{}{value}].at(-1)", "0, ".repeat(count)),
        3 => format!("{}{value}{}", "(0 + ".repeat(count), ")".repeat(count)),
        _ => format!(
            "{value} + ((...all) => all.length - {count})({})",
            list(count).join(", ")
        ),
    }
}

/// Functions that call each other. Each gives its argument and a number of its own. The result is
/// "right" if all of the sums are.
fn calls(random: &mut Random) -> String {
    let count = 2 + random.below(8);
    let mut text = String::from("(() => {\nconst f0 = (x) => x + 1;\n");
    let mut sums = vec![1_u64];
    for index in 1..=count {
        let (mut body, mut sum) = (String::new(), 0);
        for step in 0..1 + random.below(3) {
            let callee = random.below(index);
            sum += sums[callee];
            let call = random.pick(&CALLS).replace('F', &format!("f{callee}"));
            let value = padded(random, &call);
            let _ = write!(body, "const y{step} = {value}; x = y{step}; ");
        }
        let _ = writeln!(text, "const f{index} = function (x) {{ {body}return x; }};");
        sums.push(sum);
    }
    let rounds = 1 + random.below(300);
    let expected = sums[count];
    let _ = write!(
        text,
        "for (let i = 0; i < {rounds}; i++) {{ const y = f{count}(i); if (y !== i + {expected}) return `wrong: ${{y}} for ${{i}}, not ${{i + {expected}}}`; }}\nreturn \"right\"; }})()"
    );
    text
}

/// What went wrong with the script of [`calls`], for which there is room and time enough.
fn check_calls(source: &str) -> Option<String> {
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
        let limits = Limits {
            stack_values: 8_000,
            ..Limits::default()
        };
        Runtime::new(limits).and_then(|mut runtime| runtime.eval(source))
    }));
    match outcome {
        Err(_) => Some("panic".to_owned()),
        Ok(Ok(Completion::String(text))) if text == "right" => None,
        // Only the runs without memory end so.
        Ok(Err(EvalError::OutOfMemory)) => None,
        Ok(other) => Some(format!("{other:?}")),
    }
}

fn limits(random: &mut Random) -> Limits {
    Limits {
        heap_bytes: *random.pick(&[1 << 20, 2 << 20, 4 << 20, 16 << 20, 64 << 20]),
        native_stack_bytes: *random.pick(&[128 << 10, 256 << 10, 1 << 20]),
        frames: *random.pick(&[50, 1000, 10_000]),
        stack_values: *random.pick(&[2000, 128 * 1024]),
        tick_budget: *random.pick(&[20_000, 1 << 24, 1 << 32]),
        ..Limits::default()
    }
}

/// What went wrong with a case, if anything.
fn check(limits: Limits, prelude: &str, sources: &[String]) -> Option<String> {
    let started = Instant::now();
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
        let mut problem = None;
        let mut runtime = match Runtime::new(limits) {
            Ok(runtime) => runtime,
            Err(EvalError::OutOfMemory) => return None,
            Err(error) => return Some(format!("start: {error}")),
        };
        runtime.set_deadline(Some(started + DEADLINE));
        let mut note = |step: &str, error: &EvalError| {
            if let EvalError::Internal(text) = error {
                problem.get_or_insert_with(|| format!("{step}: internal: {text}"));
            }
        };
        for source in [prelude]
            .into_iter()
            .chain(sources.iter().map(String::as_str))
        {
            if let Err(error) = runtime.eval(source) {
                note("script", &error);
            }
            for _ in 0..50 {
                match runtime.run_one_job() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(error) => note("job", &error),
                }
            }
            runtime.collect_garbage();
        }
        problem
    }));
    match outcome {
        Err(_) => Some("panic".to_owned()),
        Ok(Some(problem)) => Some(problem),
        Ok(None) if started.elapsed() > DEADLINE + GRACE => {
            Some(format!("ran for {:.1?}", started.elapsed()))
        }
        Ok(None) => None,
    }
}

fn read_corpus(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            read_corpus(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "js")
            && entry.metadata().is_ok_and(|data| data.len() <= MAX_FILE)
        {
            files.push(path);
        }
    }
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let (mut corpus, mut save) = (Vec::new(), PathBuf::from("target/acro-stress"));
    let (mut cases, mut seed, mut jobs, mut only) = (10_000_u64, 1_u64, 4_u64, None);
    while let Some(name) = arguments.next() {
        let value = arguments.next().unwrap_or_default();
        let number = || value.parse::<u64>().expect("a number");
        match name.as_str() {
            "--corpus" => read_corpus(Path::new(&value), &mut corpus),
            "--save" => save = PathBuf::from(value),
            "--cases" => cases = number(),
            "--seed" => seed = number(),
            "--jobs" => jobs = number(),
            "--only" => only = Some(number()),
            _ => {
                eprintln!("unknown option {name}");
                return ExitCode::FAILURE;
            }
        }
    }
    corpus.sort();
    let files: Vec<String> = corpus
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect();
    if files.is_empty() || fs::create_dir_all(&save).is_err() {
        eprintln!("no scripts in --corpus, or --save cannot be written");
        return ExitCode::FAILURE;
    }
    let mut prelude = String::new();
    for name in ["assert.js", "sta.js", "propertyHelper.js"] {
        let found = corpus.iter().position(|path| path.ends_with(name));
        if let Some(index) = found {
            let _ = writeln!(prelude, "{}", files[index]);
        }
    }
    let (first, end) = only.map_or((0, cases), |case| (case, case + 1));
    let next = AtomicU64::new(first);
    let problems = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for worker in 0..jobs {
            let (next, problems, files, save, prelude) =
                (&next, &problems, &files, &save, &prelude);
            scope.spawn(move || {
                loop {
                    let case = next.fetch_add(1, Ordering::Relaxed);
                    if case >= end {
                        return;
                    }
                    let mut random = Random::new(seed, case);
                    let mut limits = limits(&mut random);
                    let known = case % 3 == 2;
                    let sources: Vec<String> = if known {
                        limits.native_stack_bytes = Limits::default().native_stack_bytes;
                        vec![calls(&mut random)]
                    } else if case % 3 == 0 {
                        (0..1 + random.below(2))
                            .map(|_| mutated(&mut random, files))
                            .collect()
                    } else {
                        vec![caller(&mut random)]
                    };
                    let text = format!(
                        "// seed {seed}, case {case}, {limits:?}\n{}\n",
                        sources.join("\n// next script\n")
                    );
                    let _ = fs::write(save.join(format!("worker-{worker}.js")), &text);
                    let problem = std::thread::Builder::new()
                        .name("script".to_owned())
                        .stack_size(limits.native_stack_bytes + Limits::NATIVE_STACK_MARGIN)
                        .spawn_scoped(scope, move || {
                            if known {
                                check_calls(&sources[0])
                            } else {
                                check(limits, prelude, &sources)
                            }
                        })
                        .map_or_else(
                            |error| Some(error.to_string()),
                            |run| run.join().unwrap_or_else(|_| Some("panic".to_owned())),
                        );
                    if let Some(problem) = problem {
                        let _ = fs::write(save.join(format!("case-{case}.js")), &text);
                        println!("case {case}: {problem}");
                        if let Ok(mut problems) = problems.lock() {
                            problems.push(case);
                        }
                    }
                }
            });
        }
    });
    let count = problems.into_inner().map_or(1, |problems| problems.len());
    println!(
        "{} cases from {} files, seed {seed}: {count} problems",
        end - first,
        files.len()
    );
    if count == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
