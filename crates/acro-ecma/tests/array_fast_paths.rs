//! The short ways for the spread of an Array and the length of a typed array: a script can only
//! tell them by their speed.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let source = format!("(()=>{{{source}}})()+''");
    let result = Runtime::new(Limits::default()).unwrap().eval(&source);
    assert_eq!(result, Ok(Completion::String(expected.into())), "{source}");
}

#[test]
fn spread_arrays_give_what_their_iterator_gives() {
    for (source, expected) in [
        ("const a=[1,2,3];return [0,...a,...a,4]", "0,1,2,3,1,2,3,4"),
        ("return [...[]].length+[...[],...[1]].length", "1"),
        // Holes read as undefined, or as what a prototype has there.
        (
            "const b=[...[1,,3,,]];return [b.length,1 in b,b[3]===undefined]",
            "4,true,true",
        ),
        (
            "Array.prototype[1]='p';const r=[...[1,,3]];delete Array.prototype[1];return r",
            "1,p,3",
        ),
        (
            "const a=[1,2,3,4];Object.defineProperty(a,1,{get(){a.length=3;return 'g'}});return [...a]",
            "1,g,3",
        ),
        // Replaced iterators.
        (
            "const a=[1,2];a[Symbol.iterator]=function*(){yield 9};return [...a]",
            "9",
        ),
        (
            "const p=Object.getPrototypeOf([][Symbol.iterator]()),f=p.next;let n=0;\
             p.next=function(){n++;return f.call(this)};const r=[...[1,2]];p.next=f;return [n,r]",
            "3,1,2",
        ),
        (
            "const i=[1,2,3].values();i.next();return [[...i],i.next().done]",
            "2,3,true",
        ),
        (
            "return [...[7,8].entries()]+'|'+[...[7,8].keys()]",
            "0,7,1,8|0,1",
        ),
        (
            "const a=[1,2];const i=a.values();const r=[...i];a.push(3);return [r,i.next().done]",
            "1,2,true",
        ),
        (
            "function f(){return arguments.length}return f(...Array(3).fill(1),...'ab')",
            "5",
        ),
        (
            "let a=[];for(let i=0;i<3e3;i++)a=[...a,{i}];return a.every((x,i)=>x.i===i)+a.length",
            "3001",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn typed_arrays_read_their_length_each_time() {
    for (source, expected) in [
        (
            "const f=t=>t.length;let r=[];for(const t of [new Uint8Array(3),new Uint8Array(4),\
             new Float64Array(5),new Uint8Array(6)])r.push(f(t),f(t));return r",
            "3,3,4,4,5,5,6,6",
        ),
        (
            "const b=new ArrayBuffer(8,{maxByteLength:16}),t=new Uint8Array(b),u=new Uint8Array(b,0,8);\
             const f=t=>t.length;const r=[f(t),f(t),f(u),f(u)];b.resize(12);r.push(f(t),f(u));\
             b.resize(4);r.push(f(t),f(u));return r",
            "8,8,8,8,12,8,4,0",
        ),
        (
            "const t=new Uint8Array(4),f=()=>t.length;const r=[f(),f()];t.buffer.transfer();r.push(f());return r",
            "4,4,0",
        ),
        // A property that hides the getter, a new getter, and other prototypes.
        (
            "const t=new Uint8Array(4),f=t=>t.length;const r=[f(t),f(t)];\
             Object.defineProperty(t,'length',{value:'own'});r.push(f(t));\
             const u=new Uint8Array(2);r.push(f(u));\
             Object.defineProperty(Uint8Array.prototype,'length',{value:'near',configurable:true});r.push(f(u));\
             delete Uint8Array.prototype.length;r.push(f(u),f(u));\
             const P=Object.getPrototypeOf(Uint8Array.prototype);\
             Object.defineProperty(P,'length',{get(){return 'far'}});r.push(f(u),f(u));\
             Object.setPrototypeOf(u,{length:'none'});r.push(f(u));return r",
            "4,4,own,2,near,2,2,far,far,none",
        ),
        (
            "class V extends Uint8Array{get length(){return super.length+100}}\
             const f=t=>t.length;return [new Uint8Array(1),new V(2),new Uint8Array(3),new V(4)].map(f)",
            "1,102,3,104",
        ),
        (
            "const t=new Uint8Array(4),f=()=>{t.length=9;return t.length};return [f(),f()]",
            "4,4",
        ),
    ] {
        check(source, expected);
    }
}
