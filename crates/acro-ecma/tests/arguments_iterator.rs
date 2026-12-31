//! Mapped and unmapped arguments objects own the original Array iterator.
use acro_ecma::{Completion, Limits, Runtime};

fn truth(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result: Completion = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{source}");
}

#[test]
fn mapped_arguments_has_own_array_values_iterator() {
    truth(
        r#"
        function collect(a, b) {
            const descriptor = Object.getOwnPropertyDescriptor(arguments, Symbol.iterator);
            return Object.prototype.hasOwnProperty.call(arguments, Symbol.iterator) &&
                descriptor.value === Array.prototype.values &&
                descriptor.writable === true && descriptor.enumerable === false &&
                descriptor.configurable === true &&
                Array.from(arguments).join() === '1,2';
        }
        collect(1, 2);
        "#,
    );
}

#[test]
fn strict_unmapped_arguments_has_own_array_values_iterator() {
    truth(
        r#"
        function collect(a, b) {
            'use strict';
            const descriptor = Object.getOwnPropertyDescriptor(arguments, Symbol.iterator);
            return Object.prototype.hasOwnProperty.call(arguments, Symbol.iterator) &&
                descriptor.value === Array.prototype.values &&
                descriptor.writable && !descriptor.enumerable && descriptor.configurable &&
                Array.from(arguments).join() === '3,4';
        }
        collect(3, 4);
        "#,
    );
}

#[test]
fn arguments_iterator_uses_original_intrinsic_after_array_proto_mutation() {
    truth(
        r#"
        const intrinsic = Array.prototype.values;
        const replacement = function () { throw new Error('unexpected'); };
        Array.prototype.values = replacement;
        let actual;
        try {
            actual = (function () { return arguments[Symbol.iterator]; })(1, 2);
        } finally {
            Array.prototype.values = intrinsic;
        }
        actual === intrinsic;
        "#,
    );
}
