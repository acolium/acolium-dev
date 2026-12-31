//! Getters of a prototype that a read site has cached.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let source = format!("(()=>{{{source}}})()+''");
    let result = Runtime::new(Limits::default()).unwrap().eval(&source);
    assert_eq!(result, Ok(Completion::String(expected.into())), "{source}");
}

#[test]
fn a_cached_getter_follows_every_change() {
    for (source, expected) in [
        // Redefined, replaced by data, shadowed, deleted, and another prototype.
        (
            "class A{constructor(v){this.v=v}get x(){return this.v}}const r=[],f=o=>o.x;\
             const a=new A(1),b=new A(2);r.push(f(a),f(b),f(a));\
             Object.defineProperty(A.prototype,'x',{get(){return this.v*10},configurable:true});r.push(f(a),f(b));\
             Object.defineProperty(b,'x',{value:7,configurable:true});r.push(f(b),f(a));delete b.x;r.push(f(b));\
             Object.setPrototypeOf(a,{get x(){return 'other'}});r.push(f(a),f(b));\
             Object.defineProperty(A.prototype,'x',{set(v){},get:undefined,configurable:true});r.push(f(b));\
             Object.defineProperty(A.prototype,'x',{value:'data',configurable:true});r.push(f(b));\
             delete A.prototype.x;r.push(f(b));return r",
            "1,2,1,10,20,7,10,20,other,20,,data,",
        ),
        // Objects of the same shape and prototype whose own properties are virtual.
        (
            "class A{get length(){return 'getter'}get prototype(){return 'proto'}}const f=o=>[o.length,typeof o.prototype];\
             const a=new A,l=Object.setPrototypeOf([1,2],A.prototype),g=Object.setPrototypeOf(function(){},A.prototype);\
             delete g.length;delete g.name;const p=new Proxy(a,{get:(t,k)=>'trap '+k});\
             return [f(a),f(a),f(l),f(a),f(g),f(p),f(a)]",
            "getter,string,getter,string,2,string,getter,string,getter,object,trap length,string,getter,string",
        ),
        // Errors, handlers, recursion, generators and getters that are not script closures.
        (
            "class A{get bad(){throw new Error('no')}get deep(){return this.n?--this.n+this.deep:0}\
             get [Symbol.toStringTag](){return 'T'}}\
             Object.defineProperty(A.prototype,'bound',{get:function(){return this}.bind(5)});\
             Object.defineProperty(A.prototype,'keys',{get:Object.prototype.toString});\
             const a=new A,r=[];for(let i=0;i<3;i++){try{a.bad;r.push('x')}catch(e){r.push(e.message)}finally{r.push(i)}\
             a.n=4;r.push(a.deep,a.bound,a.keys)}\
             function*g(){for(let i=0;i<3;i++){a.n=2;yield a.deep;try{a.bad}catch{yield 'c'}}}\
             r.push(...g());return r",
            "no,0,6,5,[object T],no,1,6,5,[object T],no,2,6,5,[object T],1,c,1,c,1,c",
        ),
        (
            "class A{get x(){return this.x}}const a=new A;let n=0;\
             for(let i=0;i<3;i++)try{a.x}catch(e){n+=e instanceof RangeError}return n",
            "3",
        ),
        // The value is an operand of what follows, in all kinds of expressions.
        (
            "class A{#p=3;get x(){return {y:[1,2,this.#p],f(){return this.y.length}}}get n(){return 2}}\
             const a=new A;let s=0;const o={a};for(let i=0;i<4;i++){s+=a.x.y[a.n]*o.a.n-a.x.f(a.n)+(a.n?a.n:0);\
             s+=`${a.n}`.length;const {n,x:{y:[q]}}=a;s+=n+q;if(a.n<3)s++}return s",
            "40",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn getters_run_with_collections_and_little_memory() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 2 << 20,
        ..Limits::default()
    })
    .unwrap();
    let source = "class N{constructor(v,next){this.v=v;this.next=next}get double(){return [this.v,this.v].map(x=>x*1)}\
                  get tail(){return this.next&&this.next.tail+1}}let l=null;for(let i=0;i<100;i++)l=new N(i,l);\
                  let s=0;for(let i=0;i<20000;i++){const o=new N(i,l);s+=o.double[1]+o.tail%2}s";
    assert_eq!(runtime.eval(source), Ok(Completion::Number(199_990_000.0)));
}

#[test]
fn a_cached_setter_follows_every_change() {
    for (source, expected) in [
        // The value of the assignment is what was assigned, whatever the setter returns.
        (
            "const r=[],o={v:0,get x(){return this.v},set x(n){this.v=n;return {}}};\
             for(let i=1;i<4;i++)r.push(o.x=i,o.x);r.push(typeof(o.x=undefined),typeof o.x,(o.x=o)===o);\
             class A{set y(n){this.z=n*2;return [n]}}const a=new A;for(let i=1;i<4;i++)r.push(a.y=i,a.z);\
             r.push(o.x+=1);return r",
            "1,1,2,2,3,3,undefined,undefined,true,1,2,2,4,3,6,[object Object]1",
        ),
        // Redefined, shadowed, without a setter, replaced by data, and another prototype.
        (
            "'use strict';class A{set x(n){this.v=n}get x(){return this.v}}const r=[],a=new A,b=new A,\
             f=(o,n)=>{try{o.x=n;return o.v}catch(e){return e.name}};r.push(f(a,1),f(b,2),f(a,3));\
             Object.defineProperty(A.prototype,'x',{set(n){this.v=-n},configurable:true});r.push(f(a,4),f(b,5));\
             Object.defineProperty(b,'x',{value:7,writable:true,configurable:true});r.push(f(b,8),b.x,f(a,9));\
             Object.defineProperty(A.prototype,'x',{set:undefined,configurable:true});r.push(f(a,10),f(a,11));\
             Object.defineProperty(A.prototype,'x',{value:1,writable:true,configurable:true});r.push(f(a,12),a.x);\
             const c=Object.setPrototypeOf({v:0},{set x(n){this.v='other'+n}});r.push(f(c,1),f(c,2));return r",
            "1,2,3,-4,-5,-5,8,-9,TypeError,TypeError,-9,12,other1,other2",
        ),
        // Errors, recursion, tail calls and setters that are not script closures.
        (
            "'use strict';const g=n=>[n],o={v:0,set bad(n){throw new Error('no'+n)},set deep(n){if(n)this.deep=n-1;else this.v++},\
             set tail(n){return g(n)}};Object.defineProperty(o,'bound',{set:function(n){o.v+=this*n}.bind(5)});const r=[];\
             for(let i=0;i<3;i++){try{o.bad=i;r.push('x')}catch(e){r.push(e.message)}finally{r.push(i)}\
             r.push(o.deep=4,o.tail=6,o.bound=2,o.v);const p={};p.__proto__=o;r.push(Object.getPrototypeOf(p)===o)}return r",
            "no0,0,4,6,2,11,true,no1,1,4,6,2,22,true,no2,2,4,6,2,33,true",
        ),
        (
            "class A{set x(n){this.x=n}}const a=new A;let n=0;\
             for(let i=0;i<3;i++)try{a.x=1}catch(e){n+=e instanceof RangeError}return n",
            "3",
        ),
        // Objects of the same shape whose properties are virtual, and an own getter with a handler.
        (
            "class A{set length(n){this.got=n}}const f=(o,n)=>{o.length=n;return [o.length,o.got]},a=new A,\
             l=Object.setPrototypeOf([1,2,3],A.prototype),p=new Proxy(a,{set(t,k,v){t.trapped=k+v;return true}});\
             const r=[f(a,1),f(a,2),f(l,1),f(a,3)];p.length=5;r.push(a.trapped);\
             const o={n:0,get x(){if(this.n++%2)throw 1;return this.n}};for(let i=0;i<4;i++)try{r.push(o.x)}catch{r.push('c')}return r",
            ",1,,2,1,,,3,length5,1,c,3,c",
        ),
    ] {
        check(source, expected);
    }
}
