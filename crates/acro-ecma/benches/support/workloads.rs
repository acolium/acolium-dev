// Shared by the `engine_vs_quickjs` bench and the `workloads` smoke test via `include!`.
// Each program returns a checksum so both engines must compute the same result. `{N}` is the
// iteration-count placeholder: benches use the full size, the smoke test a small one.

const WORKLOADS: &[(&str, &str, u32)] = &[
    (
        "fib_recursive",
        "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); } fib({N})",
        25,
    ),
    (
        "loop_arithmetic",
        "function run() { let s = 0; for (let i = 0; i < {N}; i++) { s = (s + i * 3) % 1000003; } return s; } run()",
        3_000_000,
    ),
    (
        "property_access",
        "function run() { const p = { x: 1, y: 2, z: 3 }; let s = 0; for (let i = 0; i < {N}; i++) { p.x = p.y + p.z; p.y = p.x - i; s += p.x; } return s; } run()",
        1_000_000,
    ),
    (
        "constructor_objects",
        "function P(x, y) { this.x = x; this.y = y; } P.prototype.len = function () { return this.x * this.x + this.y * this.y; }; function run() { let s = 0; for (let i = 0; i < {N}; i++) { const p = new P(i, i + 1); s = (s + p.len()) % 1000003; } return s; } run()",
        300_000,
    ),
    (
        "array_push_sum",
        "function run() { const a = []; for (let i = 0; i < {N}; i++) { a.push(i); } let s = 0; for (let i = 0; i < a.length; i++) { s += a[i]; } return s; } run()",
        300_000,
    ),
    (
        "closures",
        "function run() { const fs = []; for (let i = 0; i < {N}; i++) { fs.push(() => i); } let s = 0; for (let i = 0; i < fs.length; i++) { s += fs[i](); } return s; } run()",
        100_000,
    ),
    (
        "string_build",
        "function run() { let s = ''; for (let i = 0; i < {N}; i++) { s = s + 'ab'; } return s.length; } run()",
        20_000,
    ),
    (
        "closure_one_shot",
        "function run() { let sum = 0; for (let i = 0; i < {N}; i++) { const f = () => i + 1; sum += f(); } return sum; } run()",
        100_000,
    ),
    (
        "regexp_churn",
        "function run() { let hits = 0; for (let i = 0; i < {N}; i++) { const re = new RegExp('^r' + i + '$'); if (re.test('r' + i)) hits++; } return hits; } run()",
        1_000,
    ),
    (
        "regexp_copy_churn",
        "function run() { const original = /^r42$/; let hits = 0; for (let i = 0; i < {N}; i++) { const re = new RegExp(original); if (re.test('r42')) hits++; } return hits; } run()",
        20_000,
    ),
    (
        "regexp_flag_override_churn",
        "function run() { const original = /^r42$/; let hits = 0; for (let i = 0; i < {N}; i++) { const re = new RegExp(original, 'i'); if (re.test('R42')) hits++; } return hits; } run()",
        10_000,
    ),
    (
        "polymorphic_named_reads",
        "function run() { const a = [{x:1},{x:2,y:3},{x:3,y:4,z:5}]; let s=0; for(let i=0;i<{N};i++) s+=a[i%3].x; return s; } run()",
        750_000,
    ),
    (
        "retained_nested_closures",
        "function outer(x) { return y => z => x+y+z; } function run() { const a=[]; for(let i=0;i<{N};i++) a.push(outer(i)(i+1)); let s=0; for(let i=0;i<a.length;i++) s+=a[i](1); return s; } run()",
        65_000,
    ),
    (
        "for_in_keys",
        "function run() { const o = { a: 1, b: 2, c: 3 }; let s = 0; for (let i = 0; i < {N}; i++) { for (const k in o) s += o[k]; } return s; } run()",
        60_000,
    ),
    (
        "generator_steps",
        "function* count() { for (let i = 0; ; i++) yield i; } function run() { const g = count(); let s = 0; for (let i = 0; i < {N}; i++) { s += g.next().value; } return s; } run()",
        100_000,
    ),
    (
        "destructure_spread",
        "function run() { let s = 0; for (let i = 0; i < {N}; i++) { const { a, ...r } = { a: i, b: 2, c: 3 }; const [x, y] = [a, r.b]; const n = [...[x, y], 3]; s += n.length + x + y; } return s; } run()",
        20_000,
    ),
    (
        "typed_array_bytes",
        "function run() { const a = new Uint8Array(4096); let s = 0; for (let i = 0; i < {N}; i++) { a[i & 4095] = i; s += a[(i * 7) & 4095]; } return s; } run()",
        400_000,
    ),
    (
        "string_characters",
        "function run() { const t = 'abcdefgh'; let s = 0; for (let i = 0; i < {N}; i++) { if (t[i & 7] === 'a') s += t.charCodeAt(i & 3); } return s; } run()",
        200_000,
    ),
];

fn workload_source(template: &str, iterations: u32) -> String {
    template.replace("{N}", &iterations.to_string())
}
