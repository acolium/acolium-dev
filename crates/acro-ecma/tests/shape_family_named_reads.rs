//! A cached own property is stable across additions to the same shared shape
//! family, but must still fall back after descriptor or prototype changes.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn own_data_slot_survives_shape_extensions_but_not_descriptor_changes() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
            const a = {x: 1};
            const b = {x: 2, y: 10};
            const c = {x: 3, y: 20, z: 30};
            function sum() {
                const objects = [a, b, c];
                let total = 0;
                for (let i = 0; i < 30000; i++) total += objects[i % 3].x;
                return total;
            }
            globalThis.before = sum();
            Object.defineProperty(b, 'x', {configurable: true, get() { return 7; }});
            globalThis.afterAccessor = sum();
            delete c.x;
            Object.prototype.x = 13;
            globalThis.afterDelete = sum();
            delete Object.prototype.x;
            "#,
        )
        .expect("shape family reads");
    assert_eq!(
        runtime.eval("before").expect("before"),
        Completion::Number(60_000.0)
    );
    assert_eq!(
        runtime.eval("afterAccessor").expect("accessor"),
        Completion::Number(110_000.0)
    );
    assert_eq!(
        runtime.eval("afterDelete").expect("delete"),
        Completion::Number(210_000.0)
    );
}

#[test]
fn inherited_data_slot_does_not_survive_own_property_shadowing() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    runtime
        .eval(
            r#"
            const proto = {x: 5};
            const object = Object.create(proto);
            function read() {
                let total = 0;
                for (let i = 0; i < 10000; i++) total += object.x;
                return total;
            }
            globalThis.inherited = read();
            object.y = 1;
            globalThis.extended = read();
            object.x = 8;
            globalThis.shadowed = read();
            "#,
        )
        .expect("inherited reads");
    assert_eq!(
        runtime.eval("inherited").expect("inherited"),
        Completion::Number(50_000.0)
    );
    assert_eq!(
        runtime.eval("extended").expect("extended"),
        Completion::Number(50_000.0)
    );
    assert_eq!(
        runtime.eval("shadowed").expect("shadowed"),
        Completion::Number(80_000.0)
    );
}
