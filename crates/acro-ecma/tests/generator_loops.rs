//! Generators that a `for…of` loop steps without a native call: what a script sees is the same as
//! through `next`.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let source = format!("(()=>{{{source}}})()+''");
    let result = Runtime::new(Limits::default()).unwrap().eval(&source);
    assert_eq!(result, Ok(Completion::String(expected.into())), "{source}");
}

#[test]
fn steps_end_as_they_do_through_next() {
    for (source, expected) in [
        (
            "function*g(){yield 1;yield 2;return 3}let r=[];for(const x of g())r.push(x);return r",
            "1,2",
        ),
        (
            "function*g(){let s=yield 1;yield s}let r=[];for(const x of g())r.push(x);return r",
            "1,",
        ),
        // An error of the body ends it and is thrown by the loop, which does not close it.
        (
            "let r=[];function*g(){try{yield 1;throw 5}finally{r.push('f')}}const i=g();\
             try{for(const x of i)r.push(x)}catch(e){r.push('e'+e)}r.push(i.next().done);return r",
            "1,f,e5,true",
        ),
        (
            "let r=[];function*g(){try{yield 1;yield 2}finally{r.push('f')}}const i=g();\
             for(const x of i){r.push(x);break}r.push(i.next().done);return r",
            "1,f,true",
        ),
        // The loop body fails while the generator waits.
        (
            "let r=[];function*g(){try{yield 1}finally{r.push('f')}}\
             try{for(const x of g())throw 7}catch(e){r.push(e)}return r",
            "f,7",
        ),
        // A caller further out catches what two generators let through.
        (
            "function*a(){yield 1;null.x}function*b(){for(const x of a())yield x}const i=b(),r=[];\
             try{for(const x of i)r.push(x)}catch(e){r.push(e.name)}r.push(i.next().done);return r",
            "1,TypeError,true",
        ),
        (
            "function*g(){for(const x of i)yield x}const i=g();\
             try{for(const x of i);}catch(e){return e.name+i.next().done}",
            "TypeErrortrue",
        ),
        // `yield*` passes on the result objects of the inner iterator.
        (
            "function*a(){yield 1;return 9}function*b(){const r=yield*a();yield r;yield*[2,3]}\
             const r=[];for(const x of b())r.push(x);return r",
            "1,9,2,3",
        ),
        (
            "const it={[Symbol.iterator](){return this},n:0,next(){return{done:++this.n>2,get value(){return 'v'+it.n}}}};\
             function*b(){yield*it;yield 'z'}const r=[];for(const x of b())r.push(x);return r",
            "v1,v2,z",
        ),
        // Own and replaced methods are called.
        (
            "function*g(){yield 1}const i=g();i.next=()=>({done:true});let n=0;for(const x of i)n++;return n",
            "0",
        ),
        (
            "function*g(){yield 1;yield 2}const p=Object.getPrototypeOf(Object.getPrototypeOf(g()));\
             const f=p.next;let n=0;p.next=function(){n++;return f.call(this)};for(const x of g());return n",
            "3",
        ),
        (
            "function*g(){yield 1;yield 2;yield 3}const i=g();i.next();const r=[];for(const x of i)r.push(x);return r",
            "2,3",
        ),
        (
            "function*g(){yield 1}const i=g();for(const x of i);let n=0;for(const x of i)n++;return n",
            "0",
        ),
        // Values that are given while a collection moves everything.
        (
            "function*g(n){for(let i=0;i<n;i++)yield {i,a:[i]}}let s=0;\
             for(const x of g(3e4))s+=x.a[0]===x.i?1:0;return s",
            "30000",
        ),
        // Generators in generators need no native stack.
        (
            "function*w(n){if(n){for(const x of w(n-1))yield x}yield n}let c=0;\
             for(const x of w(400))c+=x;return c",
            "80200",
        ),
        (
            "function*w(){for(const x of w())yield x}try{for(const x of w());}catch(e){return e.name}",
            "RangeError",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn an_interrupted_generator_is_done() {
    let mut runtime = Runtime::new(Limits {
        tick_budget: 1_000_000,
        ..Limits::default()
    })
    .unwrap();
    let endless = "globalThis.i=(function*(){yield 1;for(;;);})();for(const x of i);";
    assert!(runtime.eval(endless).is_err());
    let result = runtime.eval("i.next().done");
    assert_eq!(result, Ok(Completion::Bool(true)));
}
