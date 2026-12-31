//! TypedArray [[PreventExtensions]] refuses unless IsTypedArrayFixedLength: a length-tracking
//! view, or any view of a resizable ArrayBuffer, can change length, while a fixed-length view
//! of a growable SharedArrayBuffer cannot shrink and may be made non-extensible.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn only_fixed_length_typed_arrays_prevent_extensions() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = r#"var rab = new ArrayBuffer(8, { maxByteLength: 16 });
         var gsab = new SharedArrayBuffer(8, { maxByteLength: 16 });
         var r = [Reflect.preventExtensions(new Uint8Array(rab, 0, 4)),
           Reflect.preventExtensions(new Uint8Array(rab)),
           Reflect.preventExtensions(new Uint8Array(gsab, 0, 4)),
           Reflect.preventExtensions(new Uint8Array(gsab)),
           Reflect.preventExtensions(new Uint8Array(new ArrayBuffer(4)))];
         var sealed;
         try { Object.seal(new Uint8Array(gsab)); sealed = 'sealed'; } catch (e) { sealed = e.name; }
         r.join() + ',' + sealed + ',' + Object.isExtensible(new Uint8Array(gsab, 0, 0))"#;
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("false,false,true,false,true,TypeError,true".into())
    );
}
