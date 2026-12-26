//! Representative Acro-only inputs for optional LLVM PGO training.
//!
//! This example is intentionally separate from the QuickJS parity benchmark:
//! instrumentation should learn Acro's native interpreter paths, while the
//! differential benchmark remains an independent, uninstrumented holdout.
//! No result from this executable is a correctness or throughput benchmark.

use std::env;
use std::process::ExitCode;

use acro_ecma::{Limits, Runtime};

const WORKLOADS: &[(&str, &str)] = &[
    (
        "recursive_calls",
        "function recur(n) { return n < 2 ? n : recur(n-1) + recur(n-2); } recur(22)",
    ),
    (
        "retained_captures",
        "function run() { const a=[]; for(let i=0;i<24000;i++) a.push(()=>i*2); let s=0; for(let i=0;i<a.length;i++) s+=a[i](); return s; } run()",
    ),
    (
        "ephemeral_captures",
        "function run() { let s=0; for(let i=0;i<40000;i++) { const f=(x)=>x+i; s+=f(1); } return s; } run()",
    ),
    (
        "mixed_object_shapes",
        "function run() { const a=[{x:1},{x:2,y:3},{x:3,y:4,z:5}]; let s=0; for(let i=0;i<70000;i++) { const p=a[i%3]; s+=p.x; } return s; } run()",
    ),
    (
        "constructor_methods",
        "function Item(x) { this.x=x; this.y=x+1; } Item.prototype.sum=function(){return this.x+this.y}; function run() { let s=0; for(let i=0;i<38000;i++) s+=new Item(i).sum(); return s; } run()",
    ),
    (
        "dense_arrays",
        "function run() { const a=[]; for(let i=0;i<90000;i++) a.push(i%257); let s=0; for(let i=0;i<a.length;i++) s+=a[i]; return s; } run()",
    ),
    (
        "typed_arrays",
        "function run() { const a=new Uint8Array(1024); for(let i=0;i<15000;i++) a[i%1024]=(a[i%1024]+3)&255; return a[3]; } run()",
    ),
    (
        "strings_json",
        "function run() { let s=''; for(let i=0;i<4500;i++) s+='a'+i; const o={text:s,count:s.length,items:[1,2,3]}; return JSON.parse(JSON.stringify(o)).count; } run()",
    ),
    (
        "short_regexp_creation",
        "function run() { let n=0; for(let i=0;i<650;i++) { const r=new RegExp('^k'+i+'$'); if(r.test('k'+i)) n++; } return n; } run()",
    ),
    (
        "prototype_lookup",
        "function run() { const proto={value:7}; const a=Object.create(proto); let s=0; for(let i=0;i<60000;i++) s+=a.value; return s; } run()",
    ),
    (
        "promise_jobs",
        "let result=0; for(let i=0;i<280;i++) Promise.resolve(i).then(x=>{result+=x;}); result",
    ),
    (
        "proxy_fallback",
        "function run() { const p=new Proxy({x:5},{get(t,k){return t[k];}}); let s=0; for(let i=0;i<900;i++) s+=p.x; return s; } run()",
    ),
];

fn main() -> ExitCode {
    let repeats = match env::args().nth(1) {
        None => 2,
        Some(value) => match value.parse::<usize>() {
            Ok(repeats @ 1..=8) => repeats,
            _ => {
                eprintln!("usage: pgo_train [repetitions: 1..=8]");
                return ExitCode::FAILURE;
            }
        },
    };
    // Keep sufficient headroom for the retained-capture scenario. Limits
    // still bound every evaluation, so an accidentally growing workload
    // fails instead of silently consuming unlimited native memory.
    let limits = Limits {
        heap_bytes: 64 * 1024 * 1024,
        ..Limits::default()
    };
    let mut completed = 0usize;
    for _ in 0..repeats {
        for &(name, source) in WORKLOADS {
            let mut runtime = match Runtime::new(limits) {
                Ok(runtime) => runtime,
                Err(error) => {
                    eprintln!("PGO training runtime initialization failed for {name}: {error:?}");
                    return ExitCode::FAILURE;
                }
            };
            if let Err(error) = runtime.eval(source) {
                eprintln!("PGO training failed for {name}: {error:?}");
                return ExitCode::FAILURE;
            }
            completed += 1;
        }
    }
    println!("Acro PGO training completed {completed} isolated evaluations");
    ExitCode::SUCCESS
}
