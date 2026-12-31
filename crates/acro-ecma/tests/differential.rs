//! Differential tests against the frozen QuickJS-NG oracle (test-only dependency).
//!
//! Each program is evaluated by both engines and the completion value is compared after
//! `String()` conversion. Programs that throw are compared by error name.

// The parity executable reuses PROGRAMS from this integration-test file.
// These evaluators are needed only when Rust runs the integration tests.
#[cfg(test)]
fn quickjs(source: &str) -> Result<String, String> {
    let runtime = rquickjs::Runtime::new().expect("quickjs runtime");
    let context = rquickjs::Context::full(&runtime).expect("quickjs context");
    context.with(|ctx| {
        let wrapped = format!(
            "(() => {{ try {{ return 'ok:' + String(eval({source:?})); }} catch (e) {{ return 'throw:' + (e && e.name); }} }})()"
        );
        // Classic browser scripts are sloppy; rquickjs evaluates strictly by default.
        let mut options = rquickjs::context::EvalOptions::default();
        options.strict = false;
        let value: String = ctx
            .eval_with_options(wrapped, options)
            .map_err(|error| error.to_string())?;
        match value.strip_prefix("ok:") {
            Some(value) => Ok(value.to_owned()),
            None => Err(value.trim_start_matches("throw:").to_owned()),
        }
    })
}

#[cfg(test)]
fn acro(source: &str) -> Result<String, String> {
    let mut runtime = acro_ecma::Runtime::new(acro_ecma::Limits::default()).expect("runtime");
    match runtime.eval(source) {
        Ok(value) => Ok(value.to_js_string()),
        Err(acro_ecma::EvalError::Thrown { name, .. }) => Err(name),
        Err(acro_ecma::EvalError::Source(error))
            if error.kind == acro_ecma::SourceErrorKind::Syntax =>
        {
            Err("SyntaxError".to_owned())
        }
        Err(other) => Err(format!("engine error: {other}")),
    }
}

pub(crate) const PROGRAMS: &[&str] = &[
    "1 + 2 * 3 - 4 / 8",
    "(5 >>> 1) + (1 << 31) + (-8 >> 1) + (6 & 3) + (6 | 1) + (6 ^ 3)",
    "-7 % 3 + 7 % -3 + 2 ** -1 + (-2) ** 3",
    "[1 / (-4 % 2), 1 / (-0 % 5), 5.5 % 2, -5.5 % 2, 9007199254740993 % 7, 1e300 % 7, 5 % 0, 5 % Infinity, -1 % 1].join()",
    "let x = 1; x + (x = 5) + x",
    "let a = [0, 0, 0]; let i = 0; a[i] = i++; a.join() + i",
    "let s = 2; s += (s = 10); s",
    "const o = { n: 1 }; let p = o; p.n = (p = { n: 7 }, 3); o.n + ':' + p.n",
    "let k = 0; for (let j = 0; j < 4; j++) { k += j; } k",
    "let n = 0; for (let i = 10; i >= 0; i--) { if (i === 3) continue; if (i <= 1) break; n += i; } n",
    "let c = 0; const o = { valueOf() { c++; return 2; } }; for (let i = 0; i < o; i++) { } c",
    "let r = ''; for (let i = 'a'; i < 'aaaa'; i += 'a') { r += i.length; } r",
    "let x = '5'; x++; let y = null; y--; [x, typeof x, y].join()",
    "const k = 1; let e = ''; try { k++; } catch (err) { e = err.name; } e",
    "let t = 0; while (t !== 5) { t++; } let u = 3; do { u--; } while (u > 0); t + ':' + u + ':' + (NaN < 1 ? 'y' : 'n') + (NaN >= 1 ? 'y' : 'n')",
    "function f(n) { try { if (n > 0) { return f(n - 1) + 1; } throw 'bottom'; } catch (e) { return 100; } } f(5)",
    "function outer() { let g = function (x) { return x * 2; }; const h = g; return g(3) + h(g(1)) + (function () { return this === globalThis; })(); } outer()",
    "function swap() { let f = () => 1; return f((f = () => 2, 0)) + f(); } swap()",
    "function P() { this.v = 9; } function mk() { const C = P; return new C().v + new P().v; } mk()",
    "[[1, 2, 1].indexOf(1, 1), [1, 2, 1].indexOf(1, -1), [1, 2, 1].indexOf(1, -9), [1, 2].indexOf(2, 5), [3].indexOf(3, NaN), [].indexOf(1)].join()",
    "function d(a, a) { return a; } function e(a, b, a) { return () => a + b; } d(1, 2) + ':' + d(1) + ':' + e(1, 2, 3)()",
    "let s = ''; for (let i = 0; i < 200; i++) { s += 'ab' + i; } [s.length, s.charCodeAt(150), s.slice(-6), s.indexOf('b199')].join()",
    "let a = '', b = ''; for (let i = 0; i < 100; i++) { a += 'x'; b = b + 'x'; } (a === b) + ':' + (a < b + 'y') + ':' + (a + '€').length",
    "let s = 'k'; for (let i = 0; i < 80; i++) { s += 'z'; } const o = {}; o[s] = 1; o[s] + (s in o) + o.hasOwnProperty(s)",
    "let s = ''; for (let i = 0; i < 100; i++) { s += i % 10; } Number(s.slice(0, 10)) + s.length",
    "0.1 + 0.2",
    "1e21 + ' ' + 1e-7 + ' ' + 123456789012345680000 + ' ' + -0 + ' ' + 5e-324",
    "[1/3, 2/3, 100/3, 1e300*10, -1e-300/1e10].join(';')",
    "'a' + 1 + 2 + ' ' + (1 + 2 + 'a')",
    "'10' < '9' && 10 > 9 && 'a' < 'b' && !('b' <= 'a')",
    "[NaN < 1, NaN >= 1, undefined == null, null == 0, '' == 0, '0' == false, [] == '', [1] == 1].join()",
    "typeof null + typeof undefined + typeof 1 + typeof 'x' + typeof {} + typeof (() => 1) + typeof true",
    "Math.round(2.5) + Math.round(-2.5) + Math.round(-0.5) + Math.pow(2, 8) + Math.max(1, 3, 2) + Math.min()",
    "Number('  0x1F ') + Number('') + Number('1e3') + String(Number('12px')) + Number(true)",
    "String(null) + String(undefined) + String(true) + String([1, [2, 3]]) + String({})",
    "'€uro'.length + '€uro'.charCodeAt(0) + 'hello world'.slice(-5) + 'hello'.indexOf('l', 3)",
    "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); } fib(20)",
    "function counter() { let n = 0; return () => ++n; } const c = counter(); c(); c(); c()",
    "const fs = []; for (let i = 0; i < 5; i++) { fs.push(() => i * i); } fs[0]() + fs[1]() + fs[2]() + fs[3]() + fs[4]()",
    "var fs = []; for (var i = 0; i < 3; i++) { fs.push(function () { return i; }); } fs[0]() + fs[2]()",
    "function P(x) { this.x = x; } P.prototype.d = function () { return this.x * 2; }; new P(4).d() + (new P(1) instanceof P)",
    "const o = { a: 1, b: { c: [1, 2, { d: 'deep' }] } }; o.b.c[2].d + o.b.c.length",
    "const o = {}; for (let i = 0; i < 100; i++) { o['k' + i] = i; } o.k99 + o.k0 + ('k50' in o)",
    "const a = [3, 1, 2]; a.push(9); a.pop(); a[10] = 1; a.length + String(a[5]) + a.indexOf(2)",
    "const a = [1, 2, 3, 4, 5]; a.length = 2; a.join('|') + a.length",
    "let s = 0; outer: for (let i = 0; i < 6; i++) { for (let j = 0; j < 6; j++) { if (j === 4) continue outer; if (i === 4) break outer; s += i * j; } } s",
    "let log = ''; try { try { null.x; } catch (e) { log += e.name; throw 'again'; } } catch (e) { log += ':' + e; } log",
    "function f() { try { throw new RangeError('r'); } catch (e) { return String(e); } } f()",
    "const o = { valueOf() { return 40; }, toString() { return 'S'; } }; (o + 2) + ' ' + String(o) + ' ' + (o > 39)",
    "const fact = function f(n) { return n <= 1 ? 1 : n * f(n - 1); }; fact(15)",
    "const o = { v: 5, m() { return (() => this.v)(); } }; o.m()",
    "function f() { return this === globalThis; } f()",
    "let x = 1; { let x = 2; x += 1; } x",
    "let n = 0; do { n += 3; } while (n < 20); n",
    "let i = 0, t = 0; while (i < 10) { i++; if (i % 2) continue; t += i; } t",
    "({ a: 1 }).hasOwnProperty('a') + ({}).hasOwnProperty('toString') + ('toString' in {})",
    "Object.prototype.toString.call([]) + Object.prototype.toString.call(null) + Object.prototype.toString.call(function () {})",
    "[!0, !-0, !NaN, !'', !'x', !null, !undefined, !{}, ![]].join()",
    "missing",
    "undefined.x",
    "(1)()",
    "const k = 1; k = 2",
    "function f() { return y; } f(); let y = 1",
    "new (() => 1)()",
    "let s = ''; const t = x => (s += x, x); (t(1) + t(2) - t(3) * t(4) + t(5) / t(2) - t(6) % t(4)) + ':' + s",
    "let n = 0; const f = v => (n++, v); [f(0) || f('') || f(3) || f(4), f(1) && f(2) && f(0) && f(9), f(null) ?? f(undefined) ?? f(8), n].join()",
    "let x = 2; const o = { valueOf() { x++; return 10; } }; (x + o + x - o + x) + ':' + x",
    "let a = 1; (a + (a = 4) + a * (a = 2) + a) + ':' + a",
    "new Math.abs(1)",
    "new isNaN(1)",
    "new [].push()",
    "1 ?? 2 || 3",
    "1 || 2 ?? 3",
    "1 && 2 ?? 3",
    "1 ?? 2 && 3",
    "(null ?? false) || true",
    "null ?? (false || true)",
    "false && (null ?? true)",
    "null ?? undefined ?? 7",
    "const o = {'\\uD800': 7}; [o['\\uD800'], o['\\uFFFD'], o.hasOwnProperty('\\uD800')].join()",
    "const x = 7; ({x}).x",
    "const o = {'x'};",
    "const o = {42};",
    "[Object.prototype.toString.call('hi'), Object.prototype.toString.call(42), Object.prototype.toString.call(true)].join()",
    "'x' in 1",
    "const a = [1]; a.join = () => 'custom'; a.toString()",
    "const a = [1]; a.join = false; a.toString()",
    "Array.prototype.toString.call({join() { return 'borrowed'; }})",
    "Array.prototype.toString.call({join: 0})",
    "Array.prototype.toString.call('abc')",
    "Array.prototype[1] = 42; const a = new Array(2); a[0] = 3; a.indexOf(42)",
    "Array.prototype[1] = 42; const a = new Array(2); a[0] = 3; a.join('|')",
    // Cyclic join and includes' fromIndex order diverge from QuickJS-NG; language.rs asserts the V8 and ECMA-262 results.
    "const a = [1]; a.join({toString() { a.push(2); return '|'; }})",
    "const a = []; let sum = 0; for (let i = 0; i < 60; i++) { a.push(i); sum += a.length; } sum",
    "const a = [1, 2, 3]; function length(o) { return o.length; } const before = length(a); a.length = 1; before + ':' + length(a)",
    "function length(o) { return o.length; } const a = [1]; const b = {length: 9}; length(a) + length(b) + length(a)",
    "[Array.isArray([]), Array.isArray(Array.prototype), Array.isArray({})].join()",
    "const a = new Array(3); [a.includes(undefined), a.indexOf(undefined), a.at(0), a.at(-1)].join('|')",
    "[NaN, -0, 2].includes(NaN) + ':' + [NaN, -0, 2].includes(0) + ':' + [1, 2, 3].includes(2, 2)",
    "Array.prototype[1] = 42; const a = new Array(2); a.includes(42) && a.at(1) === 42",
    "['abcdef'.includes('cd'), 'abcdef'.includes('cd', 3), 'abcdef'.startsWith('bc', 1), 'abcdef'.endsWith('cd', 4)].join()",
    "['abc'.includes('', Infinity), 'abc'.startsWith('', Infinity), 'abc'.endsWith('', -1)].join()",
    "'ab'.repeat(3) + ':' + ''.repeat(100000000)",
    "'abc'.repeat(-1)",
    "'abc'.repeat(Infinity)",
    "[Number.isFinite(2), Number.isFinite('2'), Number.isNaN(NaN), Number.isNaN('x'), Number.isInteger(-0), Number.isInteger(3.5)].join()",
    "[Number.isSafeInteger(9007199254740991), Number.isSafeInteger(9007199254740992), Number.MAX_SAFE_INTEGER, Number.MIN_SAFE_INTEGER].join()",
    "[Math.trunc(-1.8), 1 / Math.trunc(-0.5), 1 / Math.sign(-0), Math.exp(0), Math.log(1)].join()",
    "[Boolean(0), Boolean('0'), Boolean({}), Boolean(null), isFinite('7'), isFinite(Infinity)].join()",
    "String.fromCharCode(65, 66, 67) + String.fromCodePoint(68)",
    "String.fromCharCode(-1).charCodeAt(0)",
    "String.fromCharCode(0xD800).length",
    "String.fromCodePoint(0x1F600).length",
    "String.fromCodePoint(0x1F600).codePointAt(0)",
    "String.fromCodePoint(0x1F600).codePointAt(1)",
    "'ABC'.at(-1) + 'ABC'.at(-3)",
    "String.fromCodePoint(-1)",
    "String.fromCodePoint(0xD800).charCodeAt(0)",
    "Array.prototype.includes.call({0: 'a', length: 1}, 'a')",
    "Array.prototype.includes.call('abc', 'b')",
    "Array.prototype.at.call({2: 'z', length: 3}, -1)",
    "function add(a, b) { return a + b; } add.apply(null, [2, 3])",
    "Math.max.apply(null, [3, 7, 4])",
    "function f(x, y) { return this.z + x + y; } f.apply({z: 2}, {0: 10, 1: 20, length: 2})",
    "function f(x) { return x; } String(f.apply(null, null))",
    "(function () {}).apply.call({}, null, [])",
    "function f() {} f.apply(null, 'abc')",
    "String.fromCharCode(NaN).charCodeAt(0)",
    "String.fromCodePoint(0x110000)",
    "String.fromCodePoint(NaN)",
    "Array.prototype.includes.call({length: 2}, undefined)",
    "[Object.hasOwn({x: 1}, 'x'), Object.hasOwn({}, 'toString'), Object.hasOwn('abc', 1), Object.hasOwn('abc', 'length')].join()",
    "[Object.is(NaN, NaN), Object.is(0, -0), Object.is(-0, -0), Object.is('ab', 'a' + 'b'), Object.is({}, {})].join()",
    "Object.hasOwn(null, 'x')",
    "let out = ''; switch (2) { case 1: out += 'a'; case 2: out += 'b'; case 3: out += 'c'; break; case 4: out += 'd'; } out",
    "let out = ''; switch (9) { case 1: out += 'a'; default: out += 'd'; case 2: out += 'b'; } out",
    "switch (1) { case 1: 'value' }",
    "var out; let x = 'outer'; switch (1) { case 1: let x = 'inner'; out = x; } out + x",
    "let n = 0; for (let i = 0; i < 3; i++) { switch (i) { case 1: continue; } n += 10; } n",
    "switch (1) { case 0: let y; case 1: y; }",
    "[Math.hypot(3, 4), Math.hypot(), Math.hypot(NaN, Infinity), Math.hypot(-0, 0)].join()",
    "[Math.clz32(0), Math.clz32(1), Math.clz32(-1), Math.imul(0xffffffff, 5), Math.imul(3, 4)].join()",
    "[Math.fround(5.5), Math.fround(5.05) === 5.05, Math.fround(NaN)].join()",
    "[Math.atan2(0, -0), Math.cbrt(27), Math.log2(8), Math.log10(1000)].join()",
    "[[1, 2, 3, 2].lastIndexOf(2), [1, 2, 3].lastIndexOf(3, -2), [1, 2, 3].lastIndexOf(1, -3), [NaN].lastIndexOf(NaN)].join()",
    "[[1, 2, 3, 4].find(x => x > 2), [1, 2, 3, 4].findIndex(x => x > 2), [1, 2, 3, 4].findLast(x => x < 3), [1, 2, 3, 4].findLastIndex(x => x < 3)].join()",
    "[1, 2].concat(3, [4, [5]]).join('|') + ':' + [1, 2, 3, 4].slice(1, -1).join() + ':' + [1, 2, 3].fill(7, 1).join()",
    "[Array.of(4, 5).join(), Array.of().length, Object.prototype.isPrototypeOf.call(Array.prototype, []), Object.prototype.isPrototypeOf(1)].join()",
    "[[1, , 3].length, [, ].length, [1, , ].length, [, , ].length, [, 1].join('|'), [1, , 3].indexOf(undefined), [1, , 3].includes(undefined)].join()",
    "var o = {a: 1, b: 2}; delete o.a; Object.keys(o).join()",
    "var o = {}; Object.defineProperty(o, 'x', {value: 7}); [o.x, Object.keys(o).length, delete o.x, o.x].join()",
    "var d = Object.getOwnPropertyDescriptor({x: 1}, 'x'); [d.value, d.writable, d.enumerable, d.configurable].join()",
    "var o = {}; for (var i = 0; i < 70; i++) { o['p' + i] = i; } delete o.p5; Object.keys(o)[4]",
    "var o = {a: 1, b: 2, c: 3}; delete o.b; o.b = 9; Object.keys(o).join()",
    "var out = ''; for (var k in {a: 1, b: 2}) { out += k; } out",
    "var out = ''; var o = {a: 1, b: 2, c: 3}; for (var k in o) { if (k === 'a') { delete o.b; } out += k; } out",
    "var out = ''; for (var i in [7, 8]) { out += i; } out",
    "var out = ''; for (var k in {a: 1, b: 2, c: 3}) { if (k === 'b') { continue; } if (k === 'c') { break; } out += k; } out",
    "new String('ab')[1] + new String('ab').length + typeof new Number(1) + new Boolean(false).valueOf()",
    "Object.keys(new String('xy')).join() + ' ' + Object.getOwnPropertyNames(new String('xy')).join()",
    "Object.prototype.toString.call(new String('')) + Object.prototype.toString.call(Object(1)) + String(Object(1) instanceof Number)",
    "(255).toString(16) + ' ' + (-255).toString(2) + ' ' + (12345).toString(36) + ' ' + (0.5).toString(2)",
    "[(3.14159).toFixed(2), (1.005).toFixed(2), (2.5).toFixed(0), (-1.5).toFixed(0), (0.5).toFixed(0), (-0.0000001).toFixed(2), (1e21).toFixed(2)].join()",
    "[1, 2, 3].map(x => x * 2).join() + ' ' + [1, 2, 3, 4].filter(x => x % 2).join() + ' ' + [1, , 3].reduce((a, b) => a + b)",
    "String([3, 4].some(x => x > 3)) + String([3, 4].every(x => x > 3)) + ' ' + [, 2, , 4].reduceRight((a, b) => a * 10 + b, 0)",
    "String(Number.POSITIVE_INFINITY) + ' ' + Number.MIN_VALUE + ' ' + Number.EPSILON + ' ' + Number.NaN",
    "var a = [1, 2, 3, 4, 5]; a.copyWithin(1, 0, 3); a.splice(1, 2, 'x'); a.reverse(); a.shift(); a.unshift(0, 9); a.sort(); a.join()",
    "var o = {length: 3, 0: 'c', 2: 'a'}; Array.prototype.sort.call(o); Array.prototype.push.call(o, 'z') + ' ' + o[0] + o[1] + o[2] + o[3]",
    "Math.abs.length + ' ' + Math.max.length + ' ' + Math.abs.name + ' ' + Array.prototype.push.name + ' ' + Object.getOwnPropertyNames(Math.abs).join()",
    "[1, [2, [3]]].flat(Infinity).join() + ' ' + [1, 2].flatMap(x => [x, x * 10]).join() + ' ' + Array.from({length: 2}, (v, i) => i * 5).join()",
];

#[test]
fn completion_values_match_quickjs() {
    let mut mismatches = Vec::new();
    for program in PROGRAMS {
        let expected = quickjs(program);
        let actual = acro(program);
        if expected != actual {
            mismatches.push(format!(
                "{program}\n  quickjs:   {expected:?}\n  acro-ecma: {actual:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
