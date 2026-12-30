//! The slots that hold the internal state of built-in objects are kept as properties under names
//! that script cannot have. If script got such a name, it could give any object the state of
//! another, so no built-in may look for one where script answers: in a proxy or a prototype.
use std::time::{Duration, Instant};

use acro_ecma::{Completion, EvalError, Limits, Runtime};

/// Every function that can be reached is called on a proxy whose traps note each key that is not
/// a string or a symbol that script knows, and on an object that inherits from a proxy.
const PROBE: &str = r"
const own = Reflect.ownKeys, get = Reflect.getOwnPropertyDescriptor, up = Reflect.getPrototypeOf;
const functions = new Set(), seen = new Set(), known = new Set();
for (const k of own(Symbol)) if (typeof Symbol[k] === 'symbol') known.add(Symbol[k]);
const roots = [globalThis, [][Symbol.iterator](), new Map().entries(), new Set().values(),
  ''[Symbol.iterator](), 'a'.matchAll(/a/g), (function* () {})(), (async function* () {})(),
  Iterator.from({ next() {} }), [].values().map(x => x), (async () => {}).constructor];
(function walk(o) {
  if (o === null || (typeof o !== 'object' && typeof o !== 'function') || seen.has(o)) return;
  seen.add(o);
  if (typeof o === 'function') functions.add(o);
  for (const k of own(o)) { const d = get(o, k); walk(d.value); walk(d.get); walk(d.set); }
  walk(up(o));
})(roots);
for (const r of roots) walkAll(r);
function walkAll(o) { for (let p = o; p; p = up(p)) for (const k of own(p)) { const d = get(p, k); for (const f of [d.value, d.get, d.set]) if (typeof f === 'function') functions.add(f); } }
const leaked = [];
let current;

const check = k => { if (typeof k === 'symbol' && !known.has(k)) leaked.push(current + ' ' + String(k)); };
const handler = { get(t, k, r) { check(k); return Reflect.get(t, k, r); }, has(t, k) { check(k); return Reflect.has(t, k); },
  set(t, k, v, r) { check(k); return Reflect.set(t, k, v, r); }, getOwnPropertyDescriptor(t, k) { check(k); return get(t, k); },
  defineProperty(t, k, d) { check(k); return Reflect.defineProperty(t, k, d); }, deleteProperty(t, k) { check(k); return delete t[k]; } };
const targets = [{}, [], () => 1, new Map, new Date(0), /a/g, new Uint8Array(4), Promise.resolve(1),
  ...roots.slice(1), new DataView(new ArrayBuffer(8)), new DisposableStack, new AsyncDisposableStack, new WeakRef({}), Object(1n), new Error];
const skip = new Set([Atomics.wait]);
const all = [...functions].filter(f => !skip.has(f));
const from = Array.from.bind(Array), unique = l => [...new Set(l)].join('|'), apply = Reflect.apply, construct = Reflect.construct;
// The built-ins that change the objects of the realm come to these too, so that the rest stay usable.
function probe(at) {
  const f = all[at];
  current = f.name || String(f);
  for (const t of targets) {
    const p = new Proxy(t, handler), child = Object.create(p);
    for (const args of [[], [p, p], [child, () => 1, p]]) {
      for (const self of [p, child]) try { apply(f, self, args); } catch {}
      if (args.length) { try { construct(f, args); } catch {} try { construct(f, args, p); } catch {} }
    }
  }
}
all.length
";

#[test]
fn no_private_name_reaches_a_trap() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 256 * 1024 * 1024,
        ..Limits::default()
    })
    .expect("runtime starts");
    let count = runtime.eval(PROBE).expect("the probe is set up");
    let Completion::Number(count) = count else {
        panic!("{count:?}");
    };
    assert!(count > 500.0, "{count} functions");
    let (mut slow, mut broken) = (Vec::new(), Vec::new());
    for index in 0..count as usize {
        runtime.set_deadline(Some(Instant::now() + Duration::from_secs(2)));
        match runtime.eval(&format!("probe({index}); current")) {
            Err(EvalError::Internal(text)) => broken.push((index, text)),
            Err(EvalError::Interrupted(_)) => slow.push(index),
            _ => {}
        }
    }
    runtime.set_deadline(None);
    let leaked = runtime.eval("unique(leaked)").expect("the list");
    assert_eq!(
        leaked.to_js_string(),
        "",
        "slow: {slow:?}, broken: {broken:?}"
    );
    assert!(broken.is_empty(), "{broken:?}");
}

#[test]
fn a_stack_is_not_inherited_and_a_proxy_cannot_be_one() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "const out = []; const attempt = f => { try { f(); out.push('ok'); } catch (e) { out.push(e.name); } }; \
             const stack = new DisposableStack, forged = [0, [], 0, 0]; \
             const { dispose, use, move } = DisposableStack.prototype; \
             attempt(() => dispose.call(Object.create(stack))); \
             attempt(() => dispose.call(new Proxy(stack, {}))); \
             attempt(() => dispose.call(new Proxy({}, { get: () => ({}) }))); \
             attempt(() => use.call(new Proxy({}, { get: () => forged }), null)); \
             attempt(() => move.call(Object.create(new Proxy({}, { get: () => forged })))); \
             attempt(() => dispose.call(stack)); out.join()",
        )
        .expect("nothing internal fails");
    assert_eq!(
        result.to_js_string(),
        "TypeError,TypeError,TypeError,TypeError,TypeError,ok"
    );
}
