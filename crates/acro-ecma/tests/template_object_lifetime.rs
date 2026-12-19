//! A tagged template site's template object is created once and reused while the site can run
//! (ECMA-262 13.2.8.4 GetTemplateObject), but the cache must not keep the objects of sites
//! whose code was freed.
use acro_ecma::{Completion, Limits, Runtime};

fn live_objects_after(runtime: &mut Runtime, units: usize) -> usize {
    for index in 0..units {
        runtime
            .eval(&format!("(function (s) {{ return s; }})`unit {index}`; 0"))
            .expect("evaluates");
    }
    // The first collection frees the code and drops its cache entries; the second frees the
    // objects nothing else refers to.
    runtime.collect_garbage();
    runtime.collect_garbage();
    runtime.heap_stats().objects
}

#[test]
fn template_objects_of_freed_code_are_collected() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let few = live_objects_after(&mut runtime, 200);
    let many = live_objects_after(&mut runtime, 600);
    assert!(
        many <= few + 10,
        "template objects retained: {few} -> {many}"
    );
}

#[test]
fn a_live_site_and_a_held_template_object_keep_their_identity() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(
            "var site = (s) => s; var tag = () => site`x`; var first = tag(); \
             var held = (function () { return site`held`; })();",
        )
        .expect("evaluates");
    for _ in 0..3 {
        runtime
            .eval("(function () {})`garbage`")
            .expect("evaluates");
        runtime.collect_garbage();
    }
    assert_eq!(
        runtime
            .eval("tag() === first && Object.isFrozen(held) && held.raw[0] === 'held'")
            .expect("evaluates"),
        Completion::Bool(true)
    );
}
