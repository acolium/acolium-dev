//! Arrays whose indices are added from the end, so that they start as named properties.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    let source = format!("(()=>{{{source}}})()");
    assert_eq!(
        runtime.eval(&source),
        Ok(Completion::Bool(true)),
        "{source}"
    );
}

#[test]
fn a_backward_fill_gives_an_ordinary_array() {
    for size in [1000, 2300, 5000, 20_000] {
        for (start, step) in [("[]", 1), ("new Array(N)", 1), ("[]", 3), ("[]", 9)] {
            check(&format!(
                "const N={size},a={start};for(let i=N-1;i>=0;i-={step})a[i]=i*2;\
                 let count=0;for(let i=0;i<N;i++){{const own=(N-1-i)%{step}===0;\
                 if(a[i]!==(own?i*2:undefined)||i in a!==own)return i;count+=own}}\
                 const keys=Object.keys(a);let last=-1;\
                 for(const key of keys){{if(!(+key>last))return key;last=+key}}\
                 return a.length===N&&keys.length===count&&a[N]===undefined"
            ));
        }
    }
}

#[test]
fn an_array_with_a_special_index_or_property_keeps_it() {
    for source in [
        // An accessor, a read-only element and a hidden one among the indices.
        "Object.defineProperty(a,8000,{get(){return 'g'},configurable:true});fill();\
         return a[8000]==='g'&&a[7999]===7999",
        "Object.defineProperty(a,8000,{value:1});fill();return a[8000]===1&&a[1]===1",
        "fill(4000);Object.defineProperty(a,4001,{enumerable:false});fill(0,4000);\
         return Object.keys(a).length===8999&&a[4001]===4001",
        // Names stay, in their order.
        "a.x=1;fill();a.y=2;a[-1]=3;const k=Object.keys(a);\
         return k.length===9003&&k.slice(-3).join()==='x,y,-1'&&k[0]==='0'",
        // The length may be read-only.
        "a.length=9000;Object.defineProperty(a,'length',{writable:false});fill();a[9000]=1;\
         return a.length===9000&&a[0]===0&&!(9000 in a)",
        "fill();a.length=10;a.length=9000;return a[9]===9&&!(10 in a)&&a.length===9000",
        "fill();delete a[5000];a.push(1);return !(5000 in a)&&a.length===9001&&a.pop()===1",
        "fill();return a.indexOf(4567)===4567&&a.reverse()[0]===8999&&a.sort((x,y)=>x-y)[1]===1",
        "const seen=[];fill(3000);for(const k in a){seen.push(k);if(seen.length===1)fill(0,3000)}\
         return seen.length===6000&&seen[0]==='3000'",
        // An inherited setter takes the indices that are missing.
        "let n=0;Object.defineProperty(Array.prototype,77,{set(v){n+=v},configurable:true});fill();\
         delete Array.prototype[77];return n===77&&!(77 in a)&&a[78]===78",
        "Object.freeze(fill());a[1]=5;return a[1]===1&&Object.isFrozen(a)",
        "a[4e9]=1;fill();return a.length===4e9+1&&a[0]===0&&a[4e9]===1",
    ] {
        check(&format!(
            "const a=[],fill=(to=0,from=9000)=>{{for(let i=from;i-->to;)a[i]=i;return a}};{source}"
        ));
    }
}

#[test]
fn a_backward_fill_takes_no_more_memory_than_a_forward_one() {
    let used = |source: &str| {
        let mut runtime = Runtime::new(Limits::default()).unwrap();
        runtime.eval(source).unwrap();
        runtime.collect_garbage();
        runtime.heap_stats().used_bytes
    };
    let forward = used("var a=[];for(let i=0;i<32000;i++)a[i]=i");
    let backward = used("var a=[];for(let i=32000;i--;)a[i]=i");
    assert!(backward < forward * 2, "{backward} and {forward}");
}
