//! Error.prototype.stack getter and setter conformance regressions.
use acro_ecma::{Completion, Limits, Runtime};

fn truth(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result: Completion = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    assert_eq!(result.to_js_string(), "true", "{source}");
}

#[test]
fn stack_accessor_descriptor_name_length_and_attributes() {
    truth(
        r#"
        const descriptor = Object.getOwnPropertyDescriptor(Error.prototype, 'stack');
        descriptor.get.name === 'get stack' &&
            descriptor.get.length === 0 &&
            descriptor.set.name === 'set stack' &&
            descriptor.set.length === 1 &&
            descriptor.enumerable === false &&
            descriptor.configurable === true &&
            !Object.prototype.hasOwnProperty.call(descriptor, 'value');
        "#,
    );
}

#[test]
fn stack_getter_checks_non_inheritable_error_data() {
    truth(
        r#"
        const get = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').get;
        const instance = new Error('message');
        const child = Object.create(instance);
        const fake = Object.create(Error.prototype);
        typeof get.call(instance) === 'string' &&
            typeof instance.stack === 'string' &&
            get.call(fake) === undefined &&
            get.call(child) === undefined &&
            child.stack === undefined &&
            get.call({}) === undefined &&
            get.call(Error.prototype) === undefined;
        "#,
    );
}

#[test]
fn stack_getter_checks_all_native_error_subtypes() {
    truth(
        r#"
        const get = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').get;
        const constructors = [
            Error, TypeError, RangeError, ReferenceError,
            SyntaxError, EvalError, URIError
        ];
        constructors.every(function (Ctor) {
            const error = new Ctor('message');
            return typeof get.call(error) === 'string' &&
                typeof error.stack === 'string' &&
                !Object.prototype.hasOwnProperty.call(error, 'stack');
        });
        "#,
    );
}

#[test]
fn stack_setter_creates_writable_enumerable_configurable_own_data_property() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        const instance = new TypeError('message');
        const result = set.call(instance, 'trace');
        const d = Object.getOwnPropertyDescriptor(instance, 'stack');
        const plain = {};
        set.call(plain, 'plain-trace');
        result === undefined &&
            d.value === 'trace' && d.writable && d.enumerable && d.configurable &&
            plain.stack === 'plain-trace';
        "#,
    );
}

#[test]
fn stack_setter_updates_existing_own_property_without_changing_attributes() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        const instance = new Error();
        Object.defineProperty(instance, 'stack', {
            value: 'before', writable: true, enumerable: false, configurable: false
        });
        set.call(instance, 'after');
        const d = Object.getOwnPropertyDescriptor(instance, 'stack');
        d.value === 'after' && d.writable && !d.enumerable && !d.configurable;
        "#,
    );
}

#[test]
fn stack_setter_honors_own_accessor_and_rejects_getter_only_property() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        let observed;
        const accepted = {};
        Object.defineProperty(accepted, 'stack', {
            get() { return observed; },
            set(value) { observed = value; }, configurable: true
        });
        set.call(accepted, 'received');
        const rejected = {};
        Object.defineProperty(rejected, 'stack', { get() { return 'unchanged'; } });
        let threw = false;
        try { set.call(rejected, 'new'); }
        catch (error) { threw = error instanceof TypeError; }
        observed === 'received' && threw;
        "#,
    );
}

#[test]
fn stack_setter_rejects_non_string_primitive_and_home_prototype() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        let number = false, primitive = false, home = false;
        try { set.call({}, 123); } catch (error) { number = error instanceof TypeError; }
        try { set.call(null, 'trace'); } catch (error) { primitive = error instanceof TypeError; }
        try { set.call(Error.prototype, 'trace'); } catch (error) { home = error instanceof TypeError; }
        number && primitive && home;
        "#,
    );
}

#[test]
fn stack_setter_rejects_nonextensible_receiver() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        const object = Object.preventExtensions({});
        let threw = false;
        try { set.call(object, 'trace'); }
        catch (error) { threw = error instanceof TypeError; }
        threw && !Object.prototype.hasOwnProperty.call(object, 'stack');
        "#,
    );
}

#[test]
fn stack_setter_invokes_proxy_own_descriptor_then_define_traps() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        const calls = [];
        const target = {};
        const proxy = new Proxy(target, {
            getOwnPropertyDescriptor(target, key) {
                calls.push('get:' + key);
                return Reflect.getOwnPropertyDescriptor(target, key);
            },
            defineProperty(target, key, descriptor) {
                calls.push('define:' + key);
                return Reflect.defineProperty(target, key, descriptor);
            }
        });
        set.call(proxy, 'trace');
        calls.join(',') === 'get:stack,define:stack' && target.stack === 'trace';
        "#,
    );
}

#[test]
fn stack_setter_invokes_proxy_own_descriptor_then_set_traps() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        const calls = [];
        const proxy = new Proxy({ stack: 'old' }, {
            getOwnPropertyDescriptor(target, key) {
                calls.push('get:' + key);
                return Reflect.getOwnPropertyDescriptor(target, key);
            },
            set(target, key, value) {
                calls.push('set:' + key + ':' + value);
                return true;
            }
        });
        set.call(proxy, 'trace');
        calls.join(',') === 'get:stack,set:stack:trace';
        "#,
    );
}

#[test]
fn stack_setter_proxy_trap_refusals_throw_type_error() {
    truth(
        r#"
        const set = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').set;
        const noDefine = new Proxy({}, { defineProperty() { return false; } });
        const noSet = new Proxy({ stack: 'old' }, { set() { return false; } });
        let a = false, b = false;
        try { set.call(noDefine, 'trace'); }
        catch (error) { a = error instanceof TypeError; }
        try { set.call(noSet, 'trace'); }
        catch (error) { b = error instanceof TypeError; }
        a && b;
        "#,
    );
}

#[test]
fn stack_getter_and_setter_are_not_constructors() {
    truth(
        r#"
        const d = Object.getOwnPropertyDescriptor(Error.prototype, 'stack');
        let get = false, set = false;
        try { new d.get(); } catch (error) { get = error instanceof TypeError; }
        try { new d.set(); } catch (error) { set = error instanceof TypeError; }
        get && set;
        "#,
    );
}

#[test]
fn error_new_target_uses_custom_prototype_and_preserves_error_data() {
    truth(
        r#"
        function Target() {}
        const prototype = { marker: 'custom' };
        Target.prototype = prototype;
        const error = Reflect.construct(Error, ['message'], Target);
        const get = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').get;
        Object.getPrototypeOf(error) === prototype &&
            error.message === 'message' &&
            error.stack === undefined &&
            typeof get.call(error) === 'string';
        "#,
    );
}

#[test]
fn error_new_target_prototype_lookup_precedes_message_and_cause() {
    truth(
        r#"
        let log = '';
        const Target = function () {}.bind(null);
        const prototype = {};
        Object.defineProperty(Target, 'prototype', {
            get() { log += 'p'; return prototype; }
        });
        const message = { toString() { log += 'm'; return 'text'; } };
        const options = { get cause() { log += 'c'; return 7; } };
        const error = Reflect.construct(TypeError, [message, options], Target);
        Object.getPrototypeOf(error) === prototype &&
            error.message === 'text' && error.cause === 7 && log === 'pmc';
        "#,
    );
}

#[test]
fn error_new_target_primitive_prototype_uses_intrinsic_fallback() {
    truth(
        r#"
        const Target = function () {}.bind(null);
        Object.defineProperty(Target, 'prototype', { get() { return 3; } });
        const error = Reflect.construct(RangeError, ['x'], Target);
        Object.getPrototypeOf(error) === RangeError.prototype &&
            error.message === 'x' && typeof error.stack === 'string';
        "#,
    );
}

#[test]
fn suppressed_error_new_target_reads_prototype_once() {
    truth(
        r#"
        const Target = function () {}.bind(null);
        const prototype = {};
        let calls = 0;
        Object.defineProperty(Target, 'prototype', {
            get() { ++calls; return prototype; }
        });
        const error = Reflect.construct(SuppressedError, [1, 2, 'message'], Target);
        const get = Object.getOwnPropertyDescriptor(Error.prototype, 'stack').get;
        calls === 1 && Object.getPrototypeOf(error) === prototype &&
            error.error === 1 && error.suppressed === 2 &&
            error.message === 'message' &&
            typeof get.call(error) === 'string';
        "#,
    );
}
