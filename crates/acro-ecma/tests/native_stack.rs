//! Script must not be able to overflow the native stack, whatever it nests. Every case runs on a
//! thread with 2 MiB, which is what `std::thread` gives, as an overflow would end the process.

use std::time::{Duration, Instant};

use acro_ecma::{Completion, Limits, Runtime};

/// Runs `source` on a small thread and gives its value, or the name of the error it threw.
fn run(source: &str) -> String {
    let source =
        format!("(()=>{{try{{return ''+(()=>{{{source}}})()}}catch(e){{return e.name}}}})()");
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let mut runtime = Runtime::new(Limits::default()).unwrap();
            runtime.set_deadline(Some(Instant::now() + Duration::from_secs(120)));
            match runtime.eval(&source) {
                Ok(Completion::String(text)) => text,
                other => format!("{other:?}"),
            }
        })
        .unwrap()
        .join()
        .unwrap()
}

/// The value of `source` or a RangeError, which one depends on the size of the frames.
fn runs(source: &str, value: &str) {
    let result = run(source);
    assert!(
        result == value || result == "RangeError",
        "{source}: {result}"
    );
}

#[test]
fn json_text_nests_without_limit() {
    for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
        let inner = if open == "[" { "" } else { "1" };
        let source = format!(
            "let v=JSON.parse({open:?}.repeat(1e5)+{inner:?}+{close:?}.repeat(1e5)),n=0;\
             while(typeof v==='object'&&v){{v=v[0]??v.a;n++}}return n"
        );
        assert_eq!(run(&source), "100000", "{source}");
    }
    assert_eq!(run("return JSON.parse('['.repeat(1e5))"), "SyntaxError");
    let reviver = "return JSON.parse('['.repeat(1e5)+']'.repeat(1e5),(k,v)=>v).length";
    assert_eq!(run(reviver), "RangeError");
    let shallow = "return JSON.stringify(JSON.parse('[1,{\"a\":[],\"b\":{},\"a\":[2,[3]]},\"x\"]',\
                   function(k,v,c){return typeof v==='number'?c.source+k:v}))";
    assert_eq!(run(shallow), r#"["10",{"a":["20",["30"]],"b":{}},"x"]"#);
}

#[test]
fn deep_data_ends_in_a_range_error() {
    let nested = "let a=[];for(let i=0;i<6e4;i++)a=[a];";
    for end in [
        "JSON.stringify(a)",
        "a.flat(Infinity)",
        "String(a)",
        "a.toLocaleString()",
        "JSON.stringify([1],(k,v)=>[v])",
    ] {
        assert_eq!(run(&format!("{nested}return {end}")), "RangeError", "{end}");
    }
    for source in [
        "const o={toJSON(){return {o:{toJSON:o.toJSON}}}};return JSON.stringify(o)",
        "return JSON.parse('[1,2]',function(k,v){if(k==='0')this[1]=[1,2];return v})",
        "const f=()=>eval('f()');return f()",
        "const f=()=>(0,eval)('globalThis.f()');globalThis.f=f;return f()",
        "const f=()=>Function('return f()')();globalThis.f=f;return f()",
    ] {
        assert_eq!(run(source), "RangeError", "{source}");
    }
}

#[test]
fn a_proxy_that_leads_back_to_itself() {
    let cycle = "const o=function(){};Object.setPrototypeOf(o,new Proxy(o,{}));";
    for use_ in [
        "o.x",
        "o[1]",
        "o.x=1",
        "'x' in o",
        "1 in o",
        "Reflect.has(o,'x')",
        "Reflect.get(o,'x')",
        "Reflect.set(o,'x',1)",
        "({}) instanceof o",
        "o instanceof Array",
        "(()=>{with(o)return x})()",
    ] {
        let source = format!("{cycle}return {use_}");
        let result = run(&source);
        // `prototype` is an own property of the function, and the primitive is not an instance.
        assert!(
            matches!(&*result, "RangeError" | "false"),
            "{source}: {result}"
        );
    }
}

#[test]
fn long_chains_of_objects() {
    let wrap = |start: &str, step: &str, end: &str| {
        format!("let o={start};for(let i=0;i<5e4;i++)o={step};return {end}")
    };
    for (start, step, end, value) in [
        ("{}", "Object.create(o)", "o.x=1", "1"),
        ("{}", "Object.create(o)", "o.x", "undefined"),
        ("{}", "Object.create(o)", "'x' in o", "false"),
        (
            "{x:1}",
            "Object.create(o)",
            "(()=>{for(const k in o)return k})()",
            "x",
        ),
        ("{}", "new Proxy(o,{})", "o.x", "undefined"),
        ("{}", "new Proxy(o,{})", "o.x=1", "1"),
        ("{}", "new Proxy(o,{})", "'x' in o", "false"),
        ("{}", "new Proxy(o,{})", "delete o.x", "true"),
        ("{}", "new Proxy(o,{})", "Object.keys(o).length", "0"),
        (
            "{}",
            "new Proxy(o,{})",
            "Object.getPrototypeOf(o)===Object.prototype",
            "true",
        ),
        (
            "{}",
            "new Proxy(o,{})",
            "Reflect.setPrototypeOf(o,null)",
            "true",
        ),
        ("{}", "new Proxy(o,{})", "Object.isExtensible(o)", "true"),
        (
            "{}",
            "new Proxy(o,{})",
            "Reflect.preventExtensions(o)",
            "true",
        ),
        (
            "{}",
            "new Proxy(o,{})",
            "Reflect.defineProperty(o,'x',{value:1})",
            "true",
        ),
        (
            "{}",
            "new Proxy(o,{})",
            "Object.getOwnPropertyDescriptor(o,'x')",
            "undefined",
        ),
        (
            "{}",
            "new Proxy(o,{})",
            "(()=>{let n=0;for(const k in o)n++;return n})()",
            "0",
        ),
        ("{}", "new Proxy({},o)", "o.x", "undefined"),
        ("[]", "new Proxy(o,{})", "Array.isArray(o)", "true"),
        ("[]", "new Proxy(o,{})", "[].concat(o).length", "0"),
        ("[]", "new Proxy(o,{})", "JSON.stringify(o)", "[]"),
        ("()=>7", "new Proxy(o,{})", "o()", "7"),
        ("function(){this.a=7}", "new Proxy(o,{})", "new o().a", "7"),
        ("()=>7", "o.bind()", "o()", "7"),
        ("function(){this.a=7}", "o.bind()", "new o().a", "7"),
        ("function(){}", "o.bind()", "({}) instanceof o", "false"),
        ("[1,2].values()", "o.map(x=>x)", "[...o].length", "2"),
        ("[1,2].values()", "o.filter(x=>1)", "o.next().value", "1"),
        ("[1,2].values()", "o.take(9)", "o.return().done", "true"),
        ("[1,2].values()", "Iterator.concat(o)", "[...o].length", "2"),
        (
            "[1,2].values()",
            "[0].values().flatMap(()=>o)",
            "'made'",
            "made",
        ),
        (
            "[1,2]",
            "(o=>function*(){yield*o}())(o)",
            "[...o].length",
            "2",
        ),
        (
            "[1,2]",
            "(o=>function*(){for(const x of o)yield x}())(o)",
            "[...o].length",
            "2",
        ),
        (
            "{valueOf(){return 1}}",
            "(o=>({valueOf(){return +o}}))(o)",
            "+o",
            "1",
        ),
        ("()=>1", "(o=>()=>o())(o)", "o()", "1"),
        ("()=>1", "(o=>()=>[0].map(o)[0])(o)", "o()", "1"),
        ("()=>1", "(o=>()=>Reflect.apply(o,0,[]))(o)", "o()", "1"),
        (
            "()=>1",
            "(o=>({get x(){return typeof o==='function'?1:o.x}}))(o)",
            "o.x",
            "1",
        ),
        ("''", "o+'ab'", "o.length", "100000"),
        ("''", "'ab'+o", "o.indexOf('ba')", "1"),
        ("Promise.resolve(1)", "o.then(x=>x)", "typeof o", "object"),
        (
            "new Error('x')",
            "new Error('y',{cause:o})",
            "String(o)",
            "Error: y",
        ),
        (
            "new Error('x')",
            "new AggregateError([o])",
            "typeof o.stack",
            "string",
        ),
        ("[1]", "new Map([[o,o]])", "o.size", "1"),
        ("[1]", "new Set([o])", "o.union(o).size", "1"),
    ] {
        runs(&wrap(start, step, end), value);
    }
}

#[test]
fn deep_source_text() {
    for (open, middle, close) in [
        ("(", "1", ")"),
        ("[", "", "]"),
        ("({a:", "1", "})"),
        ("-", "1", ""),
        ("!", "1", ""),
        ("typeof ", "1", ""),
        ("1+(", "1", ")"),
        ("1+", "1", ""),
        ("1**", "1", ""),
        ("1?1:", "1", ""),
        ("1?", "1", ":1"),
        ("a=>", "1", ""),
        ("async()=>{", "", "}"),
        ("(function(){", "", "})"),
        ("(class{[", "1", "]})"),
        ("(class{static{", "", "}})"),
        ("`${", "1", "}`"),
        ("new ", "Date", ""),
        ("a(", "", ")"),
        ("[a]=[", "", "]"),
        ("{", "", "}"),
        ("if(1)", ";", ""),
        ("if(0);else ", ";", ""),
        ("for(;0;)", ";", ""),
        ("a:", ";", ""),
        ("switch(1){case 1:", "", "}"),
        ("try{", "", "}catch{}"),
        ("var [", "", "]=[]"),
        ("/(?:", "", ")/"),
    ] {
        for count in [200, 3_000, 50_000] {
            let text = format!("{open:?}.repeat({count})+{middle:?}+{close:?}.repeat({count})");
            // Which nestings are accepted is not the point, but that each has an answer.
            run(&format!("eval({text});return 1"));
            run(&format!("return typeof Function({text})"));
        }
    }
    for pattern in ["(", "(?:", "(?=", "(?<!", "[^a]|(", "(?i:"] {
        for count in [100, 3_000, 50_000] {
            let text = format!("{pattern:?}.repeat({count})+'a'+')'.repeat({count})");
            run(&format!("return RegExp({text}).test('a'.repeat(9))"));
            run(&format!(
                "return RegExp({text}+'*','v').exec('a'.repeat(9))"
            ));
        }
    }
    for pattern in ["(?:a|b)*", "(a*)*", "(?:(a)|b)+?$", "(?=(a*))\\\\1"] {
        run(&format!(
            "return RegExp('{pattern}').test('ab'.repeat(1e5))"
        ));
    }
}

/// What starts near the end of the budget must not need more than is left of the thread.
#[test]
fn deep_work_at_the_edge() {
    for work in [
        "eval('('.repeat(240)+'1'+')'.repeat(240))",
        "Function('['.repeat(240)+']'.repeat(240))",
        "RegExp('('.repeat(3000)+')'.repeat(3000)).test('')",
        "RegExp('^(?:a|b)*$').test('ab'.repeat(5e4)+'c')",
        "'x'.replace(/x/,()=>'y')",
        "JSON.parse('['.repeat(1e4)+']'.repeat(1e4))",
        "[3,1,2].sort((a,b)=>a-b)",
        "[...function*(){yield 1}()]",
        "new Date().toString()",
        "new Proxy({},{get(){return 1}}).x",
        "''.normalize('NFKC')",
        "(1e300*3.3).toFixed(20)",
        "(3n**9999n).toString()",
        "structured=new Map([[1,2]]).forEach(()=>1)",
    ] {
        // The levels need no script frames, so only the native stack ends them.
        let source = format!(
            "let n=0,last='none';const f=()=>{{try{{{work}}}catch(e){{last=e.name}}n++}};\
             const o={{toJSON(){{f();return {{o:{{toJSON:o.toJSON}}}}}}}};\
             try{{JSON.stringify(o)}}catch(e){{last=e.name}}return n>20&&last"
        );
        assert_eq!(run(&source), "RangeError", "{work}");
    }
}
