//! Strings that are parts of others or joined ones, read without a copy: they behave as copies.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let source = format!("(()=>{{{source}}})()+''");
    let result = Runtime::new(Limits::default()).unwrap().eval(&source);
    assert_eq!(result, Ok(Completion::String(expected.into())), "{source}");
}

#[test]
fn parts_of_long_strings_are_equal_to_copies() {
    for (source, expected) in [
        // Text taken apart from both ends, with collections on the way.
        (
            "let t='ab1 '.repeat(1000),n=0;const all=t;while(t.length){n+=t.charCodeAt(0)*(t.length%7);\
             if(all.slice(-t.length)!==t.slice(0))return 'differs';t=t.slice(1)}return n",
            "827867",
        ),
        (
            "let t='abcdefgh'.repeat(300),s='';while(t.length>1){s+=t.at(-1)+t[0]+t.charAt(1)+t.codePointAt(2);\
             t=t.substring(1,t.length-1)}let h=0;for(const c of s)h=(h*31+c.charCodeAt())|0;return s.length+','+h",
            "6757,702179727",
        ),
        // Every use of a part as a whole string.
        (
            "const b='0123456789'.repeat(100),t=b.slice(3),c=b.split('').slice(3).join('');\
             const m=new Map([[t,1]]),o={[t]:2};\
             return [t===c,m.get(c),o[c],t<c,t+'x'===c+'x',(t+'é')===(c+'é'),(t+'日')===(c+'日'),\
             t.indexOf('90')===c.indexOf('90'),t.replace(/9/g,'-')===c.replace(/9/g,'-'),\
             JSON.stringify(t)===JSON.stringify(c),t.split('5').length,t.toUpperCase()===c,\
             t.slice(5,9),t.slice(1)===c.slice(1),t.slice(-600).slice(10)===c.slice(-590),\
             Object.keys(new String(t)).length,new String(t)[996],new String(t)[997]]",
            "true,1,2,false,true,true,true,true,true,true,101,true,8901,true,true,997,9,",
        ),
        (
            "const t=('é'.repeat(700)+'日').slice(0,700);return t==='é'.repeat(700)",
            "true",
        ),
        (
            "const t='x'.repeat(600);return [t.slice(600),t.slice(0)===t,t.slice(1)[599],t.slice(1).charCodeAt(599)]",
            ",true,,NaN",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn joined_strings_give_each_unit() {
    check(
        "let s='',u='',r=[];for(let i=0;i<3000;i++){s+=i%2?'ab':'cdé';u=(i%3?'x':'yz')+u;\
         r.push(s.charCodeAt(i),s[s.length-1],u.at(i>>1),u.charAt(0),s.charCodeAt(s.length))}\
         const S=s.split(''),same=S.every((c,i)=>c===s[i]);let h=0;\
         for(const c of r.join(''))h=(h*31+c.charCodeAt())|0;return same+','+h+','+u.length",
        "true,217251434,4000",
    );
}

#[test]
fn a_part_keeps_at_most_twice_its_size() {
    let mut runtime = Runtime::new(Limits {
        heap_bytes: 8 << 20,
        ..Limits::default()
    })
    .unwrap();
    // 40 parts of 1 kB of 40 texts of 1 MB.
    let source = "globalThis.kept=[];for(let i=0;i<40;i++){\
                  const t=('t'+i).padEnd(1<<20,'.');t[5];kept.push(t.slice(1,1<<10))}kept.length";
    assert_eq!(runtime.eval(source), Ok(Completion::Number(40.0)));
}
