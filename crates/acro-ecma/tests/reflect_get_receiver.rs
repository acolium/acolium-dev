//! Reflect.get keeps its explicit receiver for numeric keys, including inherited accessors.
use acro_ecma::{Limits, Runtime};

#[test]
fn reflect_get_numeric_accessor_observes_receiver() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r#"
        const base = {};
        Object.defineProperty(base, "0", {
            get() { return this.marker; },
            configurable: true
        });
        const child = Object.create(base);
        const receiver = { marker: "receiver" };
        const data = { 0: "data" };
        [
            Reflect.get(base, 0, receiver),
            Reflect.get(child, "0", receiver),
            Reflect.get(data, 0, receiver),
            Reflect.get(new Proxy(child, {}), 0, receiver)
        ].join("|")
    "#;
    let actual = runtime.eval(source).expect("numeric getter evaluation");
    assert_eq!(actual.to_js_string(), "receiver|receiver|data|receiver");
}
