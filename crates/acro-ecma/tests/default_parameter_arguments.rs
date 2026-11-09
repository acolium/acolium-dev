//! Default parameter expressions may reference their function's implicit arguments object.
use acro_ecma::{Limits, Runtime};

fn check(script: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{script}");
}

#[test]
fn ordinary_and_object_method_defaults_access_arguments() {
    check(
        r#"
        function f(x = arguments[2], y = arguments[3], z) {
            return x === "third" && y === "fourth" && z === "third";
        }
        const object = {
            method(x = arguments[2], y = arguments[3], z) {
                return x === "third" && y === "fourth" && z === "third";
            }
        };
        f(undefined, undefined, "third", "fourth") &&
          object.method(undefined, undefined, "third", "fourth")
        "#,
    );
}

#[test]
fn class_and_generator_method_defaults_access_arguments() {
    check(
        r#"
        class C {
            method(x = arguments[1]) { return x; }
            *generator(x = arguments[1]) { yield x; }
            static method(x = arguments[1]) { return x; }
        }
        const c = new C();
        c.method(undefined, 7) === 7 &&
            c.generator(undefined, 8).next().value === 8 &&
            C.method(undefined, 9) === 9
        "#,
    );
}

#[test]
fn nested_arrows_in_defaults_capture_arguments_of_enclosing_function() {
    check(
        r#"
        function f(x = (() => arguments[1])(), y) { return x; }
        f(undefined, 42) === 42
        "#,
    );
}

#[test]
fn named_arguments_parameter_shadows_implicit_arguments_object() {
    check(
        r#"
        function f(arguments = 17, x = arguments) { return x; }
        f() === 17
        "#,
    );
}
