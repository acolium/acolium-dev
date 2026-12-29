//! Recursion through built-in functions goes as deep as the native stack allows, and `call`,
//! `apply`, `Reflect.apply` and bound functions need no native stack at all.

use acro_ecma::{Completion, Limits, Runtime};

/// Runs `source` in a function on a thread with `stack` bytes, of which the engine may use all but
/// the margin that `Limits` documents. Gives the value as text, or the name of the error.
fn run_on(stack: usize, source: &str) -> String {
    let source =
        format!("(()=>{{try{{return ''+(()=>{{{source}}})()}}catch(e){{return e.name}}}})()");
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let mut runtime = Runtime::new(Limits {
                native_stack_bytes: stack - Limits::NATIVE_STACK_MARGIN,
                ..Limits::default()
            })
            .unwrap();
            match runtime.eval(&source) {
                Ok(Completion::String(text)) => text,
                other => format!("{other:?}"),
            }
        })
        .unwrap()
        .join()
        .unwrap()
}

/// Builds without optimization have frames that are many times as large.
const ROOMY: usize = if cfg!(debug_assertions) { 48 } else { 2 } << 20;

/// The smallest stack that threads usually have, 1 MiB in a release build.
const SMALL: usize = if cfg!(debug_assertions) { 2 } else { 1 } << 20;

fn run(source: &str) -> String {
    run_on(ROOMY, source)
}

#[test]
fn ordinary_recursion_over_a_tree() {
    let tree = "let t={name:'leaf',children:[]};\
                for(let i=0;i<150;i++)t={name:'n'+i,children:[t]};";
    for (code, expected) in [
        (
            "const c=n=>{let k=1;n.children.forEach(x=>{k+=c(x)});return k};return c(t)",
            "151",
        ),
        (
            "const c=n=>({name:n.name,children:n.children.map(c)});let n=0;\
          for(let x=c(t);x;x=x.children[0])n++;return n",
            "151",
        ),
        (
            "const c=n=>n.children.reduce((k,x)=>k+c(x),1);return c(t)",
            "151",
        ),
        (
            "const c=n=>n.children.some(c)||n.name==='leaf';return c(t)",
            "true",
        ),
        (
            "const c=n=>[n,...n.children].filter(x=>x!==n&&c(x)>=0).length+1;return c(t)",
            "2",
        ),
        (
            "const c=n=>'<'+n.children.map(c).join('')+'>';return c(t).length",
            "302",
        ),
        (
            "const c=n=>1+Math.max(0,...Array.from(n.children,c));return c(t)",
            "151",
        ),
        (
            "const c=n=>{let k=1;new Set(n.children).forEach(x=>{k+=c(x)});return k};return c(t)",
            "151",
        ),
        ("return JSON.stringify(t,(k,v)=>v).length", "4269"),
        (
            "const w=n=>({get size(){return n.children.length?1+w(n.children[0]).size:1}});\
          return w(t).size",
            "151",
        ),
        (
            "const w=n=>({toString:()=>`(${n.children.map(w)})`});return `${w(t)}`.length",
            "302",
        ),
        (
            "const c=n=>n.children.length?'x'.replace(/x/,()=>c(n.children[0])+'y'):'';\
          return c(t).length",
            "150",
        ),
    ] {
        assert_eq!(run(&format!("{tree}{code}")), expected, "{code}");
    }
}

#[test]
fn forwarded_calls_nest_like_plain_calls() {
    for call in [
        "f.call(null,n-1)",
        "f.apply(null,[n-1])",
        "Reflect.apply(f,null,[n-1])",
        "f.call.call(f,null,n-1)",
        "f.call.apply(f,[null,n-1])",
        "f.bind(null,n-1)()",
        "f.bind(null).call(null,n-1)",
    ] {
        let source = format!("const f=n=>n?1+{call}:0;return f(3000)");
        assert_eq!(run_on(4 << 20, &source), "3000", "{call}");
    }
    assert_eq!(
        run("const steps=Array(2000).fill(next=>next());\
             const run=i=>i<steps.length?steps[i].call(null,()=>run(i+1)):'done';return run(0)"),
        "done"
    );
}

#[test]
fn a_forwarded_call_behaves_as_specified() {
    for (code, expected) in [
        // Receivers and arguments.
        (
            "return (function(){'use strict';return [this,...arguments].join()}).call(1,2,3)",
            "1,2,3",
        ),
        (
            "return (function(){return typeof this+arguments.length}).call(1)",
            "object0",
        ),
        (
            "return (function(){'use strict';return String(this)+arguments.length}).call()",
            "undefined0",
        ),
        (
            "return (function(){'use strict';return [this,...arguments].join()}).apply(1,[2,,4])",
            "1,2,,4",
        ),
        (
            "return (function(){return arguments.length}).apply(null,null)",
            "0",
        ),
        (
            "return (function(){return arguments.length}).apply(null)",
            "0",
        ),
        ("return Math.max.apply(null,{length:3,0:1,1:7,2:3})", "7"),
        ("return Math.max.call(null,1,5,3)", "5"),
        ("return [].concat.apply([1],[[2],[3,4]]).length", "4"),
        (
            "const b=function(){return [this.v,...arguments].join()}.bind({v:1},2);return b.call({v:9},3)",
            "1,2,3",
        ),
        (
            "const b=function(){return [...arguments].join()}.bind(0,1).bind(0,2).bind(0,3);return b(4)",
            "1,2,3,4",
        ),
        (
            "return Reflect.apply(function(a,b){return this.x+a+b},{x:1},[2,3])",
            "6",
        ),
        // Array-likes are read in order, with their getters, before the call.
        (
            "const o=[];const list={get length(){o.push('length');return 2},get 0(){o.push(0)},get 1(){o.push(1)}};\
          (function(){o.push('call')}).apply(null,list);return o.join()",
            "length,0,1,call",
        ),
        (
            "Array.prototype[1]='p';try{return ((...a)=>a.join()).apply(null,[1,,3])}\
          finally{delete Array.prototype[1]}",
            "1,p,3",
        ),
        (
            "const a=[1,2,3];return ((...r)=>{a.length=0;return r.join()}).apply(null,a)",
            "1,2,3",
        ),
        // Errors.
        ("return (()=>1).apply(null,1)", "TypeError"),
        ("return Reflect.apply(()=>1,null)", "TypeError"),
        ("return Reflect.apply({},null,[])", "TypeError"),
        ("return Function.prototype.call.call({})", "TypeError"),
        (
            "return Function.prototype.apply.call({},null,[])",
            "TypeError",
        ),
        ("class A{};return A.call({})", "TypeError"),
        ("return Reflect.apply(class{},null,[])", "TypeError"),
        ("return (()=>1).apply(null,{length:2**32})", "RangeError"),
        // Construction is not a call.
        (
            "function F(a,b){this.s=a+b}return new (F.bind(null,1))(2).s",
            "3",
        ),
        ("return new (function(){}.call)", "TypeError"),
        ("return new Function.prototype.apply()", "TypeError"),
        // Every kind of callee.
        (
            "return [...(function*(){yield* arguments}).call(null,1,2)].join()",
            "1,2",
        ),
        ("return (async()=>{}).call(null) instanceof Promise", "true"),
        ("return new Proxy((a)=>a*2,{}).call(null,4)", "8"),
        ("return Array.prototype.push.call([1],2,3)", "3"),
        ("return ((...a)=>a.length).apply(null,Array(9000))", "9000"),
        (
            "return ((a,b='d',...c)=>a+b+c.length).call(null,1,undefined,3,4)",
            "1d2",
        ),
        (
            "let n=0;const f=()=>{n++;throw 7};for(const g of [f.bind(),f])\
          try{g.call()}catch(e){n+=e}return n",
            "16",
        ),
    ] {
        assert_eq!(run(code), expected, "{code}");
    }
}

#[test]
fn forwarded_values_survive_collections() {
    let source = "const make=i=>({v:[i]});let sum=0;\
        const f=function(a,b){let j=[];for(let i=0;i<300;i++)j.push({i});return this.v[0]+a.v[0]+b.v[0]};\
        for(let i=0;i<400;i++){sum+=f.call(make(i),make(1),make(2));sum+=f.apply(make(i),[make(1),make(2)]);\
        sum+=f.bind(make(i),make(1))(make(2));\
        sum+=f.apply(make(i),{length:2,get 0(){return make(1)},get 1(){return make(2)}})}return sum";
    assert_eq!(run(source), "324000");
}

#[test]
fn a_small_thread_stack_holds_with_a_lower_limit() {
    let deep = "let a=[];for(let i=0;i<6e4;i++)a=[a];";
    for (source, expected) in [
        ("const f=()=>eval('f()');return f()", "RangeError"),
        (
            "const f=()=>new Function('f','return f()')(f);return f()",
            "RangeError",
        ),
        ("const f=()=>[1].map(f);return f()", "RangeError"),
        ("const f=()=>[2,1].sort(f);return f()", "RangeError"),
        ("const f=()=>'x'.replace(/x/,f);return f()", "RangeError"),
        (
            "const f=()=>eval('['.repeat(40)+'f()'+']'.repeat(40));return f()",
            "RangeError",
        ),
        ("const o={get x(){return this.x}};return o.x", "RangeError"),
        (
            "const o={toString(){return ''+o}};return ''+o",
            "RangeError",
        ),
        (
            "const p=new Proxy({},{get:(t,k,r)=>r[k]});return p.x",
            "RangeError",
        ),
        (
            "class A{constructor(){return Reflect.construct(A,[])}}new A",
            "RangeError",
        ),
        (
            "return eval('('.repeat(5000)+'1'+')'.repeat(5000))",
            "SyntaxError",
        ),
    ] {
        for stack in [SMALL, SMALL + (1 << 18), 2 * SMALL] {
            assert_eq!(run_on(stack, source), expected, "{stack}: {source}");
        }
    }
    assert_eq!(
        run_on(SMALL, &format!("{deep}return JSON.stringify(a)")),
        "RangeError"
    );
    assert_eq!(
        run_on(SMALL, "return [3,1,2].sort((a,b)=>a-b).map(String).join()"),
        "1,2,3"
    );
}

#[test]
fn a_lower_native_depth_still_ends_the_recursion() {
    let mut runtime = Runtime::new(Limits {
        native_depth: 20,
        ..Limits::default()
    })
    .unwrap();
    let source = "let n=0;const f=()=>{n++;[1].map(f)};try{f()}catch(e){n+=e.name}n";
    let deepest = match runtime.eval(source) {
        Ok(Completion::String(text)) => text,
        other => panic!("{other:?}"),
    };
    let depth: usize = deepest.strip_suffix("RangeError").unwrap().parse().unwrap();
    assert!((2..=21).contains(&depth), "{depth}");
}
