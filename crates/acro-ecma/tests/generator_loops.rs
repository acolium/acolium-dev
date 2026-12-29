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

#[test]
fn a_loop_over_an_array_sees_every_change_of_it() {
    for (source, expected) in [
        (
            "const a=[1,2,3],r=[];for(const x of a){r.push(x);if(x<3)a.push(x*10)}return r",
            "1,2,3,10,20",
        ),
        (
            "const a=[1,2,3,4],r=[];for(const x of a){r.push(x);a.length=2}return r",
            "1,2",
        ),
        (
            "const a=[1,2,3,4],r=[];for(const x of a){r.push(x);a.shift()}return r",
            "1,3",
        ),
        (
            "const a=[1,,3],r=[];for(const x of a)r.push(String(x));return r",
            "1,undefined,3",
        ),
        (
            "Array.prototype[1]='p';const a=[1,,3],r=[];for(const x of a)r.push(x);delete Array.prototype[1];return r",
            "1,p,3",
        ),
        (
            "const a=[1,2,3],r=[];for(const x of a){r.push(x);if(x==1)Object.defineProperty(a,1,{get(){return 'g'}})}return r",
            "1,g,3",
        ),
        (
            "const a=[1,2,3,4],r=[],i=a[Symbol.iterator]();for(const x of i){r.push(x);r.push(i.next().value)}return r",
            "1,2,3,4",
        ),
        (
            "const a=[1,2],i=a[Symbol.iterator](),r=[];for(const x of i)r.push(x);a.push(3);for(const x of i)r.push(x);return r",
            "1,2",
        ),
        (
            "const r=[];for(const [i,x] of [7,8].entries())r.push(i,x);for(const k of [7,8].keys())r.push(k);return r",
            "0,7,1,8,0,1",
        ),
        (
            "const r=[],p=Object.getPrototypeOf([][Symbol.iterator]()),n=p.next;for(const x of [1,2,3]){r.push(x);p.next=()=>({done:true})}for(const x of [4])r.push(x);p.next=n;return r",
            "1,2,3",
        ),
        (
            "const r=[];for(const x of new Uint8Array([5,6]))r.push(x);for(const x of 'ab')r.push(x);return r",
            "5,6,a,b",
        ),
        (
            "const i=Object.create([1,2][Symbol.iterator]());try{for(const x of {[Symbol.iterator]:()=>i});}catch(e){return e.name}",
            "TypeError",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn a_generator_steps_in_its_loop_with_registers_and_environments() {
    for (source, expected) in [
        (
            "function*g(n){let a=[],f=[];for(let i=0;i<n;i++){a.push(i);f.push(()=>i);yield a.length*10+f[0]()}return 9}const r=[];for(const x of g(3))for(const y of g(2))r.push(x+y);return r",
            "20,30,30,40,40,50",
        ),
        (
            "function*w(t){if(t){yield*w(t-1);yield t;yield*w(t-1)}}const r=[];for(const x of w(3))r.push(x);return r",
            "1,2,1,3,1,2,1",
        ),
        (
            "function*g(){try{yield 1;yield 2}finally{r.push('f')}}const r=[];for(const x of g()){r.push(x);break}return r",
            "1,f",
        ),
        (
            "function*g(){let s=0;while(s<4)s+=(yield s)??2}const r=[],i=g();for(const x of i){r.push(x)}return r",
            "0,2",
        ),
        (
            "const f=function*(){let o={v:[]};for(let k=0;k<300;k++){o.v.push({k});yield o}};let n=0;for(const o of f())for(const e of o.v)n+=e.k;return n",
            "4499950",
        ),
        (
            "function*g(){yield 1;throw 'x'}const r=[];try{for(const x of g())r.push(x)}catch(e){r.push(e)}return r",
            "1,x",
        ),
    ] {
        check(source, expected);
    }
}
