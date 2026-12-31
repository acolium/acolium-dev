//! The charge for a script's text is released with the last function that keeps the text, also
//! when that function dies while the jobs of the same evaluation run.

use acro_ecma::{Limits, ModuleSource, Runtime};

const WORK: &str = "globalThis.work = async function (f) {
    let n = f(1);
    f = null;
    await null;
    for (let i = 0; i < 60000; i++) n += [i].length;
    return n;
}";

fn external_after(evaluate: impl Fn(&mut Runtime, &str)) -> (usize, usize) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime.eval(WORK).expect("setup");
    let padded = format!("/*{}*/", "x".repeat(100_000));
    evaluate(&mut runtime, &padded);
    runtime.collect_garbage();
    let before = runtime.heap_stats().external_bytes;
    let collections = runtime.heap_stats().collections;
    for _ in 0..10 {
        evaluate(&mut runtime, &padded);
    }
    assert!(
        runtime.heap_stats().collections >= collections + 10,
        "the jobs must collect"
    );
    runtime.collect_garbage();
    (before, runtime.heap_stats().external_bytes)
}

#[test]
fn a_script_releases_its_text_when_its_functions_die_in_its_jobs() {
    let (before, after) = external_after(|runtime, padded| {
        runtime
            .eval(&format!("{padded} work(x => x + 1); 0"))
            .expect("script");
    });
    assert!(after < before + 50_000, "{before} -> {after}");
}

#[test]
fn a_shadow_realm_releases_the_text_of_its_scripts() {
    let (before, after) = external_after(|runtime, padded| {
        runtime
            .eval(&format!(
                "var realm = globalThis.realm || new ShadowRealm();
                 realm.evaluate({WORK:?} + ';0');
                 realm.evaluate({padded:?} + ' work(x => x + 1); 0')"
            ))
            .expect("script");
    });
    assert!(after < before + 50_000, "{before} -> {after}");
}

#[test]
fn a_dynamic_import_in_a_dropped_realm_releases_the_text() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let source = format!(
        "/*{}*/ export let x = (() => 1)();\n for (let i = 0; i < 60000; i++) [i];",
        "x".repeat(100_000)
    );
    runtime.set_module_loader(Box::new(move |specifier, _| {
        Ok(ModuleSource {
            key: specifier.into(),
            source: source.clone().into_bytes(),
        })
    }));
    let script = "new ShadowRealm().importValue('m', 'x').then(() => {}); 0";
    runtime.eval(script).expect("import");
    runtime.collect_garbage();
    let before = runtime.heap_stats().external_bytes;
    for _ in 0..10 {
        runtime.eval(script).expect("import");
    }
    runtime.collect_garbage();
    let after = runtime.heap_stats().external_bytes;
    assert!(after < before + 50_000, "{before} -> {after}");
}
