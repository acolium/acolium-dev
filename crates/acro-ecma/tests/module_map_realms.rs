//! The module map is per realm: a realm that imports a module gets its own instance, evaluated
//! against that realm's global object, not the instance another realm already evaluated.
use std::collections::HashMap;

use acro_ecma::{Completion, Limits, ModuleSource, Runtime};

#[test]
fn each_realm_evaluates_its_own_module_instance() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let files: HashMap<&str, &str> = HashMap::from([(
        "counter",
        "globalThis.loads = (globalThis.loads || 0) + 1; export const seen = globalThis.loads; \
         export const array = Array;",
    )]);
    runtime.set_module_loader(Box::new(move |specifier, _referrer| {
        files
            .get(specifier)
            .map(|source| ModuleSource {
                key: specifier.to_owned(),
                source: source.as_bytes().to_vec(),
            })
            .ok_or_else(|| format!("cannot find module '{specifier}'"))
    }));
    runtime
        .define_realm_creator("createRealm", "globalThis")
        .expect("defines the realm creator");
    runtime
        .eval(
            r#"var out = [];
        var other = createRealm();
        import('counter').then((ns) => out.push('main ' + ns.seen + ' ' + (ns.array === Array)));
        other.eval("import('counter')").then((ns) =>
          out.push('other ' + ns.seen + ' ' + (ns.array === other.Array)));
        import('counter').then((ns) => out.push('main again ' + ns.seen));"#,
        )
        .expect("evaluates");
    let result = runtime
        .eval("out.sort().join() + '; ' + globalThis.loads + ' ' + other.loads")
        .expect("evaluates");
    assert_eq!(
        result,
        Completion::String("main 1 true,main again 1,other 1 true; 1 1".into())
    );
}
