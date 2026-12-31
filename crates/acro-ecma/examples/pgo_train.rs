//! Representative Acro-only inputs for optional LLVM PGO training, and for the function order of
//! `scripts/acro-ecma-layout.sh`.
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
    (
        "maps_and_sets",
        "function run() { const m=new Map(), s=new Set(); for(let i=0;i<4000;i++) { m.set('k'+i%700,i); s.add(i%900); } let t=0; for(const [k,v] of m) t+=v+k.length; s.forEach(v=>{t+=v;}); m.delete('k1'); return t+m.size+s.size; } run()",
    ),
    (
        "classes_and_generators",
        "class Base { #n; constructor(n) { this.#n=n; } get n() { return this.#n; } static of(n) { return new this(n); } } class Next extends Base { extra=1; total() { return super.n+this.extra; } } function* upto(n) { for(let i=0;i<n;i++) yield Next.of(i); } let t=0; for(const x of upto(2500)) t+=x.total(); t",
    ),
    (
        "array_methods_and_sorting",
        "function run() { const a=Array.from({length:3000},(_,i)=>i*7919%3001); const b=a.filter(x=>x%2).map(x=>({x})).sort((p,q)=>p.x-q.x); a.sort(); return b.reduce((t,o)=>t+o.x,0)+a.slice(1,9).concat([1]).indexOf(1)+a.join().length; } run()",
    ),
    (
        "text_processing",
        "function run() { let t=0; for(let i=0;i<1500;i++) { const s=`Line ${i}: value=${i*3}; `; t+=s.split(/[:;]/).length+s.replace(/\\d+/g,d=>d.length).trim().toUpperCase().indexOf('VALUE')+s.charCodeAt(3)+s.slice(2,7).padStart(9).length+parseInt('12px'); } return t; } run()",
    ),
    (
        "destructuring_spread_errors",
        "function run() { let t=0; for(let i=0;i<3000;i++) { const {a,...rest}={a:i,b:2,c:3}; const [x,y=4,...z]=[a,,...Object.values(rest)]; try { if(i%10===0) throw new TypeError('t'+i); t+=x+y+z.length; } catch(e) { t+=e.message.length; } finally { t++; } switch(i%4) { case 0: t+=1; break; case 1: t+=2; break; default: t+=Object.keys(rest).length; } } return t; } run()",
    ),
    (
        "dates_and_async",
        "let n=0; async function step(i) { await null; n+=new Date(864e5*i).getUTCDate(); return n; } (async()=>{ for(let i=0;i<300;i++) await step(i); await Promise.all([step(1),step(2)]); n+=new Date(0).toISOString().length; })(); n",
    ),
];

fn main() -> ExitCode {
    let repeats = match env::args().nth(1) {
        None => 2,
        Some(value) => match value.parse::<usize>() {
            Ok(repeats @ 1..=8) => repeats,
            _ => {
                eprintln!(
                    "usage: pgo_train [repetitions: 1..=8] [workload | --list | --sources DIR]"
                );
                return ExitCode::FAILURE;
            }
        },
    };
    let only = env::args().nth(2);
    if only.as_deref() == Some("--list") {
        WORKLOADS.iter().for_each(|(name, _)| println!("{name}"));
        return ExitCode::SUCCESS;
    }
    if only.as_deref() == Some("--sources") {
        // One script a file, for another program to run.
        let folder = env::args().nth(3).unwrap_or_else(|| ".".into());
        for (name, source) in WORKLOADS {
            let path = std::path::Path::new(&folder).join(format!("{name}.js"));
            if let Err(error) = std::fs::write(&path, source) {
                eprintln!("{}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        }
        return ExitCode::SUCCESS;
    }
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
            if only.as_deref().is_some_and(|only| only != name) {
                continue;
            }
            let mut runtime = match Runtime::new(limits) {
                Ok(runtime) => runtime,
                Err(error) => {
                    eprintln!("PGO training runtime initialization failed for {name}: {error:?}");
                    return ExitCode::FAILURE;
                }
            };
            match runtime.eval(source) {
                // A host reads the result.
                Ok(result) => drop(std::hint::black_box(result.to_js_string())),
                Err(error) => {
                    eprintln!("PGO training failed for {name}: {error:?}");
                    return ExitCode::FAILURE;
                }
            }
            completed += 1;
        }
    }
    if completed == 0 {
        eprintln!("no such workload");
        return ExitCode::FAILURE;
    }
    println!("Acro PGO training completed {completed} isolated evaluations");
    ExitCode::SUCCESS
}
