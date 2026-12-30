//! Helpers over helpers, which the engine steps in one loop, keep the order of calls, the states
//! and the closing of a chain of separate iterators.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let source = format!("(()=>{{const log=[];{source}}})()+''");
    let result = Runtime::new(Limits::default()).unwrap().eval(&source);
    assert_eq!(result, Ok(Completion::String(expected.into())), "{source}");
}

const SOURCE: &str =
    "function*g(n){try{for(let i=0;i<n;i++){log.push('y'+i);yield i}}finally{log.push('end')}}";

#[test]
fn a_chain_pulls_one_value_at_a_time() {
    check(
        &format!(
            "{SOURCE}for(const x of g(9).drop(1).map((x,i)=>{{log.push('m'+x+i);return x*2}})\
             .filter((x,i)=>{{log.push('f'+x+i);return x%4===0}}).take(2))log.push('='+x);return log"
        ),
        "y0,y1,m10,f20,y2,m21,f41,=4,y3,m32,f62,y4,m43,f83,=8,end",
    );
    // More helpers than one loop takes.
    check(
        "let h=[1,2,3].values();for(let i=0;i<40;i++)h=h.map((x,c)=>x+c).filter(()=>true);return h.toArray()",
        "1,42,83",
    );
    check(
        "return [5,6].values().drop(Infinity).map(x=>x).toArray().length+' '+\
         [5,6].values().take(Infinity).map(Number).toArray()",
        "0 5,6",
    );
}

#[test]
fn errors_close_what_is_below_them() {
    check(
        &format!(
            "{SOURCE}const m=g(5).map(x=>x),f=m.filter(x=>{{if(x)throw 'bad';return true}}),t=f.take(9);\
             log.push(t.next().value);try{{t.next()}}catch(e){{log.push(e)}}\
             for(const h of [t,f,m])log.push(h.next().done);return log"
        ),
        "y0,0,y1,end,bad,true,true,true",
    );
    // An error of the source closes nothing.
    check(
        "const it={__proto__:Iterator.prototype,next(){throw 'next'},return(){log.push('closed');return{}}};\
         try{it.map(x=>x).filter(x=>x).next()}catch(e){log.push(e)}return log",
        "next",
    );
}

#[test]
fn callbacks_can_use_the_helpers_of_their_chain() {
    check(
        "const m=[1,2,3,4,5,6].values().map(x=>x*10);\
         const f=m.filter(x=>{try{f.next()}catch(e){log.push(e.name)}log.push(m.next().value);return x>10});\
         log.push('='+f.next().value,'='+f.next().value);m.return();log.push(f.next().done);return log",
        "TypeError,20,TypeError,40,TypeError,60,=30,=50,true",
    );
    // The generator below is ended by a callback.
    check(
        &format!(
            "{SOURCE}const s=g(9),h=s.map(x=>{{if(x===1)s.return();return x}});log.push(h.toArray());return log"
        ),
        "y0,y1,end,0,1",
    );
    // `yield*` hands on the results of another iterator, whose values a `drop` does not read.
    check(
        "let i=0;function*g(){yield*{[Symbol.iterator]:()=>({next:()=>{const n=i++;return{done:n>3,get value(){log.push('v'+n);return n}}}})}}\
         log.push('='+g().drop(2).map(x=>x).toArray());return log",
        "v2,v3,v4,=2,3",
    );
}

#[test]
fn values_survive_collections_inside_callbacks() {
    let limits = Limits {
        heap_bytes: 2 * 1024 * 1024,
        ..Limits::default()
    };
    let source = "function*g(){for(let i=0;i<3000;i++)yield {i}}\
         let sum=0;const waste=()=>{let a=[];for(let i=0;i<40;i++)a.push({i});return a.length};\
         for(const o of g().map(o=>({i:o.i,w:waste()})).filter(o=>waste()&&o.i%7===0).drop(3).take(300))sum+=o.i+o.w;sum";
    let mut runtime = Runtime::new(limits).unwrap();
    // 7 * (3 + ... + 302) + 300 * 40
    assert_eq!(runtime.eval(source), Ok(Completion::Number(332_250.0)));
}

/// Consumers look at the helpers below them once for many steps, so these walks are longer than
/// that, and leave garbage of which the heap has no room for all.
#[test]
fn long_walks_collect_what_their_callbacks_leave() {
    let limits = Limits {
        heap_bytes: 2 * 1024 * 1024,
        ..Limits::default()
    };
    let source = "
        function* count(n) { for (let i = 0; i < n; i++) yield { i, pad: [i, i, i, i] }; }
        const kept = [];
        const even = n => count(n).map(o => ({ v: o.i, pad: [o] })).filter(o => o.v % 2 === 0);
        const sum = even(30000).reduce((p, o) => ({ s: p.s + o.v }), { s: 0 }).s;
        let seen = 0;
        even(30000).forEach((o, index) => { seen += o.v === index * 2 ? 1 : 0; if (index % 1000 === 0) kept.push(o); });
        const found = even(30000).find(o => o.v === 20000);
        const plain = { __proto__: Iterator.prototype, n: 0, next() { return { done: this.n >= 9000, value: { n: this.n++ } }; } };
        [sum, seen, kept.length, kept.every((o, k) => o.v === k * 2000 && o.pad[0].i === o.v),
         found.pad[0].pad.join(), even(30000).some(o => o.v < 0), even(30000).every(o => o.pad),
         plain.reduce((p, o) => ({ n: p.n + o.n })).n,
         even(1000).toArray().map(o => o.v).join() === Array.from({ length: 500 }, (_, k) => k * 2).join()].join('|')";
    let mut runtime = Runtime::new(limits).expect("runtime starts");
    let result = runtime.eval(source).expect("evaluates").to_js_string();
    assert_eq!(
        result,
        "224985000|15000|15|true|20000,20000,20000,20000|false|true|40495500|true"
    );
}

#[test]
fn a_helper_that_ends_or_runs_during_a_walk_is_seen_at_once() {
    let source = "
        const log = [];
        function* g() { try { let i = 0; while (true) yield i++; } finally { log.push('closed'); } }
        // A helper in the middle is closed by the callback of the consumer.
        let low = g().map(x => x), high = low.filter(() => true);
        high.forEach(x => { log.push(x); if (x === 2) low.return(); });
        // The consumer's own helper is closed.
        high = g().take(5).map(x => x);
        log.push(high.reduce((p, x) => { if (x === 1) high.return(); return p + ',' + x; }, ''));
        // A helper that runs is not to be started again, and the error closes what is above it.
        low = g().map(x => { if (x === 1) try { high.next(); } catch (e) { log.push(e.name); } return x; });
        high = low.drop(0);
        log.push(high.some(x => x === 3));
        // Another consumer takes values out of the same chain.
        high = g().filter(x => x % 2).take(4);
        high.forEach(x => log.push(x, high.next().value));
        // What a callback or a source throws ends the walk.
        try { g().map(x => { if (x === 70) throw 'map'; return x; }).forEach(() => {}); } catch (e) { log.push(e); }
        try { g().map(x => x).forEach(x => { if (x === 70) throw 'each'; }); } catch (e) { log.push(e); }
        log.push(g().find(x => x === 100));
        log.join()";
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime.eval(source).expect("evaluates").to_js_string();
    assert_eq!(
        result,
        "0,1,2,closed,closed,,0,1,TypeError,closed,true,1,3,5,7,closed,closed,map,closed,each,closed,100"
    );
}
