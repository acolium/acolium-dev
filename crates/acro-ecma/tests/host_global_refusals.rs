//! A host global that the realm refuses is an error, and leaves the realm as it was.
#![cfg(feature = "intl")]

use acro_ecma::{EvalError, HostValue, Limits, Runtime};

fn runtime(setup: &str) -> Runtime {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(setup).expect("setup");
    runtime
}

fn text(runtime: &mut Runtime, source: &str) -> String {
    runtime.eval(source).expect("no exception").to_js_string()
}

fn refused(result: Result<(), EvalError>) -> bool {
    matches!(result, Err(EvalError::Thrown { message, .. }) if message.contains("Cannot define the host property"))
}

#[test]
fn a_locked_global_is_refused_and_kept() {
    let mut runtime = runtime(
        "for (const name of ['Intl', 'Temporal', 'host', 'shared'])
            Object.defineProperty(globalThis, name, { value: 42 });",
    );
    assert!(refused(runtime.define_intl("Intl")));
    assert!(refused(runtime.define_temporal("Temporal")));
    assert!(refused(
        runtime.define_host_function("host", |_| Ok(HostValue::Undefined))
    ));
    let kept = "[Intl, Temporal, host, typeof Date.prototype.toTemporalInstant].join()";
    assert_eq!(text(&mut runtime, kept), "42,42,42,undefined");
    // Another name works, and only then does the realm have the objects.
    assert_eq!(runtime.define_intl("OtherIntl"), Ok(()));
    assert_eq!(runtime.define_temporal("OtherTemporal"), Ok(()));
    let found = "[typeof OtherIntl, typeof OtherTemporal, typeof Date.prototype.toTemporalInstant,
        Intl].join()";
    assert_eq!(text(&mut runtime, found), "object,object,function,42");
}

#[test]
fn a_global_object_that_takes_no_properties_is_refused() {
    let mut runtime = runtime("Object.preventExtensions(globalThis);");
    assert!(refused(runtime.define_intl("Intl")));
    assert!(refused(runtime.define_temporal("Temporal")));
    assert!(refused(runtime.define_abstract_module_source("Source")));
    assert!(refused(runtime.define_script_evaluator("evaluate")));
    assert!(refused(
        runtime.define_host_function("host", |_| Ok(HostValue::Undefined))
    ));
    let names = "[typeof Intl, typeof Temporal, typeof Source, typeof evaluate, typeof host,
        typeof Date.prototype.toTemporalInstant].join()";
    assert_eq!(
        text(&mut runtime, names),
        "undefined,undefined,undefined,undefined,undefined,undefined"
    );
}

#[test]
fn temporal_needs_its_method_on_date_prototype() {
    let mut runtime = runtime("Object.freeze(Date.prototype);");
    assert!(refused(runtime.define_temporal("Temporal")));
    assert_eq!(text(&mut runtime, "typeof Temporal"), "undefined");
    assert_eq!(runtime.define_intl("Intl"), Ok(()));
}

#[test]
fn a_refused_global_is_not_given_to_later_realms() {
    let mut runtime = runtime("Object.defineProperty(globalThis, 'Intl', { value: 42 });");
    assert_eq!(
        runtime.define_realm_creator("createRealm", "globalThis"),
        Ok(())
    );
    assert!(refused(runtime.define_intl("Intl")));
    assert_eq!(text(&mut runtime, "typeof createRealm().Intl"), "undefined");
    assert_eq!(runtime.define_intl("OtherIntl"), Ok(()));
    let types = "var other = createRealm(); [typeof other.Intl, typeof other.OtherIntl].join()";
    assert_eq!(text(&mut runtime, types), "undefined,object");
}

#[test]
fn a_host_global_replaces_a_configurable_one() {
    let mut runtime = runtime("globalThis.Intl = 1; globalThis.host = 2;");
    assert_eq!(runtime.define_intl("Intl"), Ok(()));
    for answer in [3.0, 4.0] {
        let function = move |_: &mut acro_ecma::HostCall<'_>| Ok(HostValue::Number(answer));
        assert_eq!(runtime.define_host_function("host", function), Ok(()));
        let state = "[typeof Intl, host(), Object.getOwnPropertyNames(globalThis)
            .filter((name) => name === 'host').length, delete globalThis.host && typeof host].join()";
        assert_eq!(
            text(&mut runtime, state),
            format!("object,{answer},1,undefined")
        );
    }
}
