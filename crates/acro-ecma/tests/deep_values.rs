//! No nesting of values, functions or proxies overflows the native stack, on a thread that has just
//! what [`Limits`] asks for. An overflow would end the process, and with it this test.
use acro_ecma::{EvalError, Limits, Runtime};

/// In these, `LOOP` stands for a loop with very many turns.
const CASES: &[&str] = &[
    r#"let f=()=>1; LOOP f=f.bind(null); f()"#,
    r#"let f=()=>1; LOOP f=f.bind(null); new f()"#,
    r#"let f=()=>1; LOOP f=f.bind(null); ({}) instanceof f"#,
    r#"let f=()=>1; LOOP f=f.bind(null); class A extends f{}; new A"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); p.x"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); p.x=1"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); 'x' in p"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); delete p.x"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); Object.keys(p)"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); Object.getPrototypeOf(p)"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); Object.setPrototypeOf(p,null)"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); Object.isExtensible(p)"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); Object.preventExtensions(p)"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); Object.defineProperty(p,'a',{value:1})"#,
    r#"let p={}; LOOP p=new Proxy(p,{}); Object.getOwnPropertyDescriptor(p,'a')"#,
    r#"let p=[]; LOOP p=new Proxy(p,{}); Array.isArray(p)"#,
    r#"let p=[]; LOOP p=new Proxy(p,{}); JSON.stringify(p)"#,
    r#"let p=()=>1; LOOP p=new Proxy(p,{}); p()"#,
    r#"let p=function(){}; LOOP p=new Proxy(p,{}); new p"#,
    r#"let p=function(){}; LOOP p=new Proxy(p,{}); Object.prototype.toString.call(p)"#,
    r#"let p=function(){}; LOOP p=new Proxy(p,{}); String(p)"#,
    r#"let p={}; LOOP p=Object.create(p); p.x"#,
    r#"let p={}; LOOP p=Object.create(p); p.x=1; for(let k in p); 1"#,
    r#"let p={}; LOOP p=Object.create(new Proxy(p,{})); p.x"#,
    r#"let p={}; LOOP p=Object.create(new Proxy(p,{})); p.x=1"#,
    r#"let a=[]; LOOP a=[a]; String(a)"#,
    r#"let a=[]; LOOP a=[a]; a.flat(Infinity).length"#,
    r#"let a=[]; LOOP a=[a]; JSON.stringify(a)"#,
    r#"let a=[]; LOOP a=[a]; a.toLocaleString()"#,
    r#"let a=[]; LOOP a={toJSON:()=>a}; JSON.stringify(a).length"#,
    r#"JSON.parse('['.repeat(200000)+']'.repeat(200000)).length"#,
    r#"JSON.parse('['.repeat(200000)+']'.repeat(200000),(k,v)=>v).length"#,
    r#"let s='a'; LOOP s=s+'b'; s.length+s[5]"#,
    r#"let s='a'; LOOP s='b'+s; s.length+s[5]"#,
    r#"let s='a'; LOOP s='b'+s+'c'; s.indexOf('q')"#,
    r#"let p=Promise.resolve(1); LOOP p=p.then(x=>x); 1"#,
    r#"let p=new Promise(()=>{}); LOOP p=Promise.resolve({then(r){r(p)}}); 1"#,
    r#"let g=[][Symbol.iterator](); LOOP g=Iterator.from({__proto__:Iterator.prototype,next:()=>({done:true}),return(){return {}}}).map(x=>x); g.next().done"#,
    r#"let g=[1].values(); LOOP g=g.map(x=>x); g.next().value"#,
    r#"let g=[1].values(); LOOP g=g.map(x=>x); g.return()"#,
    r#"let g=(function*(){yield 1})(); LOOP g=(function*(h){yield* h})(g); g.next().value"#,
    r#"let g=[1].values(); LOOP g=g.flatMap(x=>[x]); g.next().value"#,
    r#"let g=[1]; LOOP g=[g].values().flatMap(x=>x); g.next().value"#,
    r#"let e=new Error('a'); LOOP e=new Error('b',{cause:e}); String(e)"#,
    r#"let e=new Error('a'); LOOP e=new AggregateError([e]); throw e"#,
    r#"let f=()=>1; LOOP {const g=f; f=()=>g()}; f()"#,
    r#"let f=()=>1; LOOP {const g=f; f={get x(){return g.x}}}; f.x"#,
    r#"let f={}; LOOP {const g=f; f={valueOf(){return +g}}}; +f"#,
    r#"let f={}; LOOP {const g=f; f={toString(){return ''+g}}}; ''+f"#,
    r#"let f=x=>1; LOOP {const g=f; f=x=>[1,2].map(g)}; f()"#,
    r#"let f=x=>1; LOOP {const g=f; f=x=>[1,2].sort(g)}; f()"#,
    r#"let f=x=>1; LOOP {const g=f; f=x=>'a'.replace(/a/,g)}; f()"#,
    r#"let f=x=>1; LOOP {const g=f; f=x=>Reflect.apply(g,null,[])}; f()"#,
    r#"let f=x=>1; LOOP {const g=f; f=x=>eval('g()')}; f()"#,
    r#"let f=x=>1; LOOP {const g=f; f=async x=>{await 0; return g()}}; f(); 1"#,
    r#"let s=new Set; LOOP {const t=s; s=new Set([t])}; s.size"#,
    r#"let C=class{}; for(let i=0;i<20000;i++) C=class extends C{}; new C; 1"#,
    r#"let C=class{}; for(let i=0;i<20000;i++) C=class extends C{constructor(){super()}}; new C; 1"#,
    r#"function f(){return f()} f()"#,
    r#"function f(...a){return f(...a,1)} f()"#,
    r#"let r=/x/; r.exec=()=>r.test('a'); r.test('a')"#,
    r#"let a=[]; a[0]=a; a.flat(Infinity)"#,
    r#"let a=[]; a[0]=a; String(a)"#,
    r#"const o={get [Symbol.toPrimitive](){return ()=>`${o}`}}; `${o}`"#,
    r#"let o={}; let d=new DisposableStack; LOOP {const e=new DisposableStack; e.use(d); d=e}; d.dispose(); 1"#,
];

#[test]
fn deeply_nested_values_do_not_overflow_the_stack() {
    // Few enough turns for the values to be made in builds without optimisation, and enough for each
    // of them to need more than all of the stack if it had its way.
    let turns = "for (let i = 0; i < 20000; i++)";
    let run = move || {
        for case in CASES {
            let mut runtime = Runtime::new(Limits {
                heap_bytes: 64 * 1024 * 1024,
                tick_budget: 1 << 24,
                ..Limits::default()
            })
            .expect("runtime starts");
            let result = runtime.eval(&case.replace("LOOP", turns));
            assert!(
                !matches!(result, Err(EvalError::Internal(_) | EvalError::Source(_))),
                "{case}: {result:?}"
            );
        }
    };
    let stack = Limits::default().native_stack_bytes + Limits::NATIVE_STACK_MARGIN;
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(run)
        .expect("thread starts")
        .join()
        .expect("every case ends");
}
