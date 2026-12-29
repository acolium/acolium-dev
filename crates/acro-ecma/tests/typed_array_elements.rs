//! Reads and writes of typed array elements by index.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).unwrap();
    let source = format!("(()=>{{{source}}})()+''");
    let expected = Completion::String(expected.to_string());
    assert_eq!(runtime.eval(&source), Ok(expected), "{source}");
}

#[test]
fn each_type_keeps_its_neighbours() {
    // Every element of a view with an offset is written between two known neighbours.
    for (name, value, stored) in [
        ("Int8", "200", "-56"),
        ("Uint8", "-1", "255"),
        ("Uint8Clamped", "254.5", "254"),
        ("Int16", "40000", "-25536"),
        ("Uint16", "-2", "65534"),
        ("Int32", "4294967295", "-1"),
        ("Uint32", "-1.9", "4294967295"),
        ("Float16", "1.0009765625", "1.0009765625"),
        ("Float32", "0.1", "0.10000000149011612"),
        ("Float64", "0.1", "0.1"),
        ("BigInt64", "2n**63n", "-9223372036854775808"),
        ("BigUint64", "-1n", "18446744073709551615"),
    ] {
        let one = if name.starts_with("Big") { "7n" } else { "7" };
        let source = format!(
            "const T={name}Array,b=new ArrayBuffer(T.BYTES_PER_ELEMENT*12);\
             const a=new T(b,T.BYTES_PER_ELEMENT*2,9);\
             for(let i=0;i<9;i++){{a.fill({one});a[i]={value};\
             for(let j=0;j<9;j++)if(String(a[j])!==(i===j?'{stored}':'7'))return [i,j,a[j]]}}\
             const all=new T(b);return String(all[0])+all[1]+all[11]+' '+a[9]+a[-1]"
        );
        check(&source, "000 undefinedundefined");
    }
}

#[test]
fn writes_that_are_not_plain() {
    for (source, expected) in [
        (
            "const a=new Uint8Array(2);a[2]=1;a[1.5]=1;a['-0']=1;return Object.keys(a)",
            "0,1",
        ),
        (
            "const a=new Uint8Array(2);a[0]={valueOf(){return 9}};a[1]='8';return a",
            "9,8",
        ),
        (
            "const a=new Uint8Array(1);try{a[0]=1n}catch(e){return e.name}",
            "TypeError",
        ),
        (
            "const a=new BigInt64Array(1);try{a[0]=1}catch(e){return e.name}",
            "TypeError",
        ),
        (
            "const a=new Float64Array(2);a[0]=NaN;a[1]=-0;return [a[0],1/a[1]]",
            "NaN,-Infinity",
        ),
        (
            "const b=new ArrayBuffer(8,{maxByteLength:16}),a=new Uint8Array(b),f=new Uint8Array(b,4,4);\
             a[7]=1;f[3]++;b.resize(6);f[0]=5;a[5]=3;const r=[a[7],f[0],a[4],a[5]];b.resize(16);\
             a[15]=4;return [...r,a[15],f[3],f.length]",
            ",,0,3,4,0,4",
        ),
        (
            "const b=new ArrayBuffer(4),a=new Uint8Array(b);a[0]=1;const c=b.transfer();a[0]=2;\
             return [a[0],a.length,new Uint8Array(c)[0]]",
            ",0,1",
        ),
        (
            "const a=new Uint8Array(new SharedArrayBuffer(4));a[3]=7;return a",
            "0,0,0,7",
        ),
        (
            "const b=new Uint8Array([1,2]).buffer.transferToImmutable(),a=new Uint8Array(b);\
             try{(()=>{'use strict';a[0]=9})()}catch(e){return e.name+a}",
            "TypeError1,2",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn a_typed_array_on_the_prototype_chain_answers_for_every_number() {
    for (source, expected) in [
        (
            "return [a[0],a[1],a['0'],a['1'],Reflect.get(a,0)]",
            "4,,4,,4",
        ),
        (
            "Object.prototype[7]='o';return [a[7],Reflect.get(a,7),({})[7]]",
            ",,o",
        ),
        (
            "Object.prototype['1.5']=Object.prototype['-0']=Object.prototype.Infinity='o';\
             return [a[1.5],a['-0'],a.Infinity,Reflect.get(a,'1.5'),({})[1.5]]",
            ",,,,o",
        ),
        (
            "const r=[,1];Object.setPrototypeOf(r,t);return [r[0],r[1],r[2]]",
            "4,1,",
        ),
        (
            "return [Object.create(a)[0],new Proxy(a,{})[0],{__proto__:a,m(){return super[0]}}.m()]",
            "4,4,4",
        ),
        ("a[0]=9;a[5]=1;return [a[0],t[0],Object.keys(a)]", "9,4,0"),
    ] {
        check(
            &format!("const t=new Uint8Array([4]),a=Object.create(t);{source}"),
            expected,
        );
    }
}
