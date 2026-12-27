//! `for…in` over proxies: the names come from the traps, and from the prototype that the proxy
//! reports (ECMA-262 14.7.5.9 EnumerateObjectProperties).

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn names_of_proxies_and_their_prototypes() {
    for (setup, object, names) in [
        ("", "new Proxy({a:1},{})", "a"),
        ("class A{};A.prototype.m=1", "new Proxy(new A,{})", "m"),
        ("Object.prototype.inh=1", "new Proxy({a:1},{})", "a,inh"),
        (
            "",
            "new Proxy(Object.create({z:1},{a:{value:1,enumerable:true}}),{})",
            "a,z",
        ),
        (
            "",
            "Object.create(new Proxy({z:1},{}),{a:{value:1,enumerable:true}})",
            "a,z",
        ),
        (
            "",
            "Object.create(new Proxy(Object.create({y:1}),{}),{a:{value:1,enumerable:true}})",
            "a,y",
        ),
        (
            "",
            "new Proxy({a:1},{getPrototypeOf(){return {fromTrap:1}}})",
            "a,fromTrap",
        ),
        ("", "new Proxy([1,2],{})", "0,1"),
        ("Object.prototype[3]=1", "new Proxy({a:1},{})", "a,3"),
        // A name that only the traps know.
        (
            "const t={ownKeys(){return['a','b']},getOwnPropertyDescriptor(){return{value:1,enumerable:true,configurable:true}}}",
            "new Proxy({a:1},t)",
            "a,b",
        ),
        (
            "const t={ownKeys(){return['b']},getOwnPropertyDescriptor(){return{value:1,enumerable:true,configurable:true}}}",
            "Object.create(new Proxy({},t))",
            "b",
        ),
        // A `has` trap has no say, and a property that is not enumerable hides one further on.
        ("", "new Proxy({a:1},{has(){return false}})", "a"),
        ("", "new Proxy(Object.create({a:1},{a:{value:1}}),{})", ""),
    ] {
        let source = format!("{setup};const r=[];for(const k in {object})r.push(k);r+''");
        let result = Runtime::new(Limits::default()).unwrap().eval(&source);
        assert_eq!(
            result,
            Ok(Completion::String(names.into())),
            "{setup};{object}"
        );
    }
}

#[test]
fn a_name_deleted_before_its_turn_is_left_out() {
    let source = "const o={a:1,b:2,c:3},p=new Proxy(o,{}),r=[];\
                  for(const k in p){r.push(k);delete o.b}r+''";
    let result = Runtime::new(Limits::default()).unwrap().eval(source);
    assert_eq!(result, Ok(Completion::String("a,c".into())));
}
