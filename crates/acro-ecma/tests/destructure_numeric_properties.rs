//! Canonical numeric names in object binding patterns read dense indexed elements.
use acro_ecma::{Limits, Runtime};

fn check(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{script}");
}

#[test]
fn rest_array_bound_through_object_numeric_keys() {
    check(
        r#"
        let outer = "unchanged";
        var [...{0: a, 1: b, 2: c, 3: d, length: len}] = [7, 8, 9];
        a === 7 && b === 8 && c === 9 && d === undefined &&
            len === 3 && outer === "unchanged"
        "#,
    );
}

#[test]
fn function_and_class_parameter_array_rest_patterns() {
    check(
        r#"
        function f([...{0: a, 1: b, length: len}]) {
            return a === 7 && b === 8 && len === 2;
        }
        class C {
            method([...{0: a, 1: b, length: len}]) {
                return a === 7 && b === 8 && len === 2;
            }
        }
        f([7, 8]) && new C().method([7, 8])
        "#,
    );
}

#[test]
fn canonical_indices_and_noncanonical_names_remain_distinct() {
    check(
        r#"
        const a = [7];
        a["00"] = 8;
        a["4294967295"] = 9;
        const {0: first, "00": second, "4294967295": third} = a;
        first === 7 && second === 8 && third === 9
        "#,
    );
}

#[test]
fn indexed_string_wrapper_properties_work_in_object_patterns() {
    check(
        r#"
        const {0: first, 1: second, length: len} = "ab";
        first === "a" && second === "b" && len === 2
        "#,
    );
}

#[test]
fn numeric_property_reads_use_proxy_get_with_string_key() {
    check(
        r#"
        let key;
        const proxy = new Proxy([7], {
            get(target, property, receiver) {
                key = property;
                return Reflect.get(target, property, receiver);
            }
        });
        const {0: value} = proxy;
        value === 7 && key === "0"
        "#,
    );
}
