//! Mapped arguments retain their parameter alias until a descriptor actually severs it.
use acro_ecma::{Limits, Runtime};

fn check(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{source}");
}

#[test]
fn nonconfigurable_arguments_remain_mapped() {
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { configurable: false });
            a = 2;
            const desc = Object.getOwnPropertyDescriptor(arguments, "0");
            return arguments[0] === 2 && desc.value === 2
                && desc.configurable === false && desc.writable === true;
        }
        f(1)
        "#,
    );
}

#[test]
fn nonenumerable_arguments_remain_mapped() {
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { enumerable: false });
            arguments[0] = 5;
            return a === 5 && Object.getOwnPropertyDescriptor(arguments, "0").value === 5
                && !Object.prototype.propertyIsEnumerable.call(arguments, "0");
        }
        f(1)
        "#,
    );
}

#[test]
fn nonwritable_argument_uses_current_parameter_and_breaks_alias() {
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { configurable: false });
            a = 2;
            Object.defineProperty(arguments, "0", { writable: false });
            a = 3;
            const desc = Object.getOwnPropertyDescriptor(arguments, "0");
            return arguments[0] === 2 && desc.value === 2
                && desc.writable === false && a === 3;
        }
        f(1)
        "#,
    );
}

#[test]
fn accessor_redefinition_breaks_mapping_only_after_success() {
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { get() { return 7; } });
            a = 3;
            return arguments[0] === 7 && a === 3;
        }
        f(1)
        "#,
    );
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { configurable: false });
            try {
                Object.defineProperty(arguments, "0", { get() { return 7; } });
                return false;
            } catch (error) {
                a = 2;
                return error instanceof TypeError && arguments[0] === 2;
            }
        }
        f(1)
        "#,
    );
}

#[test]
fn defining_index_value_updates_mapped_parameter() {
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { configurable: false });
            Object.defineProperty(arguments, "0", { value: 4 });
            return a === 4 && arguments[0] === 4
                && Object.getOwnPropertyDescriptor(arguments, "0").value === 4;
        }
        f(1)
        "#,
    );
}

#[test]
fn failed_and_successful_deletes_preserve_correct_mapping_state() {
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { configurable: false });
            if (delete arguments[0]) return false;
            a = 2;
            return arguments[0] === 2;
        }
        f(1)
        "#,
    );
    check(
        r#"
        function f(a) {
            Object.defineProperty(arguments, "0", { enumerable: false });
            if (!delete arguments[0]) return false;
            a = 2;
            return arguments[0] === undefined && a === 2;
        }
        f(1)
        "#,
    );
}
