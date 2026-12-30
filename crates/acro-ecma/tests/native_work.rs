//! A built-in counts the work it does, so that a deadline ends a script that has it work on much:
//! every function that can be reached is called over and over with large values, just before a
//! deadline.
use std::time::{Duration, Instant};

use acro_ecma::{Completion, EvalError, Limits, Runtime};

const SETUP: &str = r"
const own = Reflect.ownKeys, get = Reflect.getOwnPropertyDescriptor, up = Reflect.getPrototypeOf;
const functions = new Map(), seen = new Set();
(function walk(o, path) {
  if (o === null || (typeof o !== 'object' && typeof o !== 'function') || seen.has(o)) return;
  seen.add(o);
  if (typeof o === 'function') functions.set(o, path);
  for (const k of own(o)) {
    const d = get(o, k), at = path + '.' + String(k);
    walk(d.value, at); walk(d.get, at + ' get'); walk(d.set, at + ' set');
  }
  walk(up(o), path + '.__proto__');
})({ g: globalThis, a: [][Symbol.iterator](), m: new Map().entries(), s: new Set().values(),
  t: ''[Symbol.iterator](), r: 'a'.matchAll(/a/g), w: [].values().map(x => x) }, '');
for (const f of [Atomics.wait, Atomics.waitAsync]) functions.delete(f);
const all = [...functions.keys()], paths = [...functions.values()];
const x = 'x'.repeat(4e6), units = 'xé€'.repeat(1e6), digits = '7'.repeat(2e6);
const equal = [x + '1', x + '2', x + '1'];
const array = Array.from({ length: 3e5 }, (_, i) => i ^ 21), texts = Array(1e5).fill(equal[0]);
const typed = new Float64Array(1e6).map((_, i) => i ^ 5), bytes = new Uint8Array(1.6e7);
const big = 7n ** 700000n, map = new Map(array.map(i => [i, i])), set = new Set(array);
const own100k = Object.fromEntries(array.slice(0, 1e5).map(i => ['k' + i, i]));
const huge = { length: 2 ** 53 - 1 }, holes = Array(4294967295), wide = Object(x);
const receivers = [undefined, x, units, digits, array, texts, typed, bytes, bytes.buffer, big, map, set, own100k, huge, holes, wide, /(x+)+y/g,
  new DataView(bytes.buffer), array.values().map(v => v), new Date()];
const args = [[], [x], [equal[1]], [digits, 7], [units, units], [array], [texts, texts[0]], [typed], [big, big + 1n], [set], [own100k, own100k],
  [huge], [holes], [/x*$/g, 'y'], [v => v, 0], [0, 4294967295], [array, (a, b) => a - b], [1, x], [(k, v) => v, array], [x, x + 'y', x]];
let current = '';
function probe(f, r, a) {
  current = paths[f] + ' on ' + r + ' with ' + a;
  const list = [...args[a]];
  for (let i = 0; i < 48; i++) {
    try { Reflect.apply(all[f], receivers[r], list); } catch { try { new all[f](...list); } catch { return; } }
  }
}
";

fn runtime() -> Runtime {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 512 * 1024 * 1024,
        tick_budget: u64::MAX,
        ..Limits::default()
    })
    .expect("runtime starts");
    runtime.eval(SETUP).expect("the values are made");
    runtime
}

fn count(runtime: &mut Runtime, source: &str) -> usize {
    match runtime.eval(source) {
        Ok(Completion::Number(count)) => count as usize,
        other => panic!("{source}: {other:?}"),
    }
}

#[test]
fn work_on_large_values_is_counted() {
    const DEADLINE: Duration = Duration::from_millis(5);
    let slowest: u64 = std::env::var("ACRO_WORK_MS").map_or(5000, |text| {
        text.parse()
            .expect("ACRO_WORK_MS is a number of milliseconds")
    });
    let step = std::env::var("ACRO_WORK_STEP").map_or(1009, |text| {
        text.parse().expect("ACRO_WORK_STEP is a number")
    });
    let mut runtime = runtime();
    let functions = count(&mut runtime, "all.length");
    let receivers = count(&mut runtime, "receivers.length");
    let args = count(&mut runtime, "args.length");
    let first = std::env::var("ACRO_WORK_FIRST")
        .map_or(0, |text| text.parse().expect("ACRO_WORK_FIRST is a number"));
    let mut slow = Vec::new();
    for case in (first..functions * receivers * args).step_by(step) {
        let (function, rest) = (case % functions, case / functions);
        let source = format!(
            "probe({function}, {}, {})",
            rest % receivers,
            rest / receivers
        );
        let start = Instant::now();
        runtime.set_deadline(Some(start + DEADLINE));
        let result = runtime.eval(&source);
        let taken = start.elapsed();
        runtime.set_deadline(None);
        if taken > Duration::from_millis(slowest) {
            let text = runtime.eval("current").map(|text| text.to_js_string());
            slow.push(format!("{} ms: {text:?} {source}", taken.as_millis()));
            eprintln!("{}", slow[slow.len() - 1]);
        }
        if matches!(result, Err(EvalError::OutOfMemory | EvalError::Internal(_)))
            || (case / step) % 200 == 199
        {
            assert!(
                !matches!(result, Err(EvalError::Internal(_))),
                "{source}: {result:?}"
            );
            runtime = self::runtime();
        }
    }
    assert!(
        slow.is_empty(),
        "{} cases:\n{}",
        slow.len(),
        slow.join("\n")
    );
}
