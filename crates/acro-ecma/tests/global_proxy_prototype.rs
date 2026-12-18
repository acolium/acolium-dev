//! An unresolved global name asks a proxy on the global object's prototype chain: its `has`
//! trap decides whether the name exists, and its `get` trap reads it with the global object as
//! receiver.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn global_names_consult_a_proxy_prototype() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var global = this, log = [];
         Object.setPrototypeOf(global, new Proxy(Object.getPrototypeOf(global), {
           has(t, k) { return k === 'bareword' || Reflect.has(t, k); },
           get(t, k, r) { log.push('get:' + (r === global)); return k === 'bareword' ? 5 : Reflect.get(t, k, r); },
         }));
         var read = bareword, kind = typeof bareword, missing;
         try { nothingHere; } catch (e) { missing = e.name; }
         [read, kind, missing, log.join()].join('|')";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("5|number|ReferenceError|get:true,get:true".into())
    );
}
