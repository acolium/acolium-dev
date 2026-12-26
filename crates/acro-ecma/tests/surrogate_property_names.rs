//! A property name can hold an unpaired surrogate. Whatever lists names gives it unchanged.

use acro_ecma::{Limits, Runtime};

fn text(code: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime.eval(code).expect("value").to_js_string()
}

const HEX: &str = "const hex = k => [...Array(k.length).keys()]\
    .map(i => k.charCodeAt(i).toString(16)).join('.');";

#[test]
fn listing_keeps_unpaired_surrogates() {
    for list in [
        "Object.keys(o)",
        "Object.getOwnPropertyNames(o)",
        "Object.entries(o).map(e => e[0])",
        "Reflect.ownKeys(o)",
        "(() => { const r = []; for (const k in o) r.push(k); return r })()",
        "(() => { const r = []; for (const k in new Proxy(o, {})) r.push(k); return r })()",
    ] {
        let code = format!(
            "{HEX} const o = {{ '\\ud800': 1, 'a\\udc00b': 2, '\\ud801': 3, 7: 4 }}; \
             {list}.map(hex).join()"
        );
        assert_eq!(text(&code), "37,d800,61.dc00.62,d801", "{list}");
    }
}

#[test]
fn copying_keeps_the_data() {
    for copy in [
        "Object.assign({}, o)",
        "({ ...o })",
        "Object.defineProperties({}, Object.getOwnPropertyDescriptors(o))",
        "Object.create({}, Object.getOwnPropertyDescriptors(o))",
        "Object.fromEntries(Object.entries(o))",
    ] {
        let code = format!("const o = {{ '\\ud800': 'kept' }}; {copy}['\\ud800']");
        assert_eq!(text(&code), "kept", "{copy}");
    }
}

#[test]
fn proxy_traps_get_the_name() {
    let code = format!(
        "{HEX} const seen = []; const p = new Proxy({{ '\\ud800': 1 }}, {{ \
           get(t, k) {{ seen.push('get', hex(k)); return t[k] }}, \
           has(t, k) {{ seen.push('has', hex(k)); return k in t }}, \
           getOwnPropertyDescriptor(t, k) {{ seen.push('own', hex(k)); \
             return Reflect.getOwnPropertyDescriptor(t, k) }} }}); \
         p['\\ud800']; '\\ud800' in p; Object.keys(p); seen.join()"
    );
    assert_eq!(text(&code), "get,d800,has,d800,own,d800");
}
