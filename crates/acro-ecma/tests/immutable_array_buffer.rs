//! Immutable ArrayBuffers: transferToImmutable, sliceToImmutable and the writes they refuse.
use acro_ecma::{Completion, Limits, Runtime};

fn text(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result: Completion = runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"));
    result.to_js_string()
}

fn throws_type_error(body: &str) -> String {
    format!(
        "(function () {{ try {{ {body}; return 'no throw'; }} \
         catch (error) {{ return error instanceof TypeError ? 'TypeError' : String(error); }} }})()"
    )
}

#[test]
fn transfer_to_immutable_detaches_the_source_and_keeps_the_bytes() {
    assert_eq!(
        text(
            "var source = new Uint8Array([1, 2, 3]).buffer;
             var frozen = source.transferToImmutable(4);
             [source.detached, frozen.immutable, frozen.byteLength, frozen.resizable,
              Array.from(new Uint8Array(frozen)).join('')].join()"
        ),
        "true,true,4,false,1230"
    );
}

#[test]
fn slice_to_immutable_copies_a_window_without_detaching() {
    assert_eq!(
        text(
            "var source = new Uint8Array([1, 2, 3, 4]).buffer;
             var part = source.sliceToImmutable(1, -1);
             [source.detached, part.immutable, Array.from(new Uint8Array(part)).join('')].join()"
        ),
        "false,true,23"
    );
}

#[test]
fn immutable_buffers_refuse_writes_and_detachment() {
    let cases = [
        "new ArrayBuffer(4).transferToImmutable().transfer()",
        "new ArrayBuffer(4).transferToImmutable().transferToImmutable()",
        "new DataView(new ArrayBuffer(4).transferToImmutable()).setInt8(0, 1)",
        "new Uint8Array(new ArrayBuffer(4).transferToImmutable()).fill(1)",
        "new Uint8Array(new ArrayBuffer(4).transferToImmutable()).set([1])",
        "Atomics.store(new Int32Array(new ArrayBuffer(4).transferToImmutable()), 0, 1)",
        "(function () { 'use strict'; \
         new Uint8Array(new ArrayBuffer(4).transferToImmutable())[0] = 1; })()",
    ];
    for case in cases {
        assert_eq!(text(&throws_type_error(case)), "TypeError", "{case}");
    }
}

#[test]
fn immutable_elements_are_read_only_properties() {
    assert_eq!(
        text(
            "var view = new Uint8Array(new Uint8Array([7]).buffer.transferToImmutable());
             view[0] = 9;
             var desc = Object.getOwnPropertyDescriptor(view, '0');
             [view[0], desc.writable, desc.configurable,
              Reflect.defineProperty(view, '0', { value: 7 }),
              Reflect.defineProperty(view, '0', { value: 8 }),
              Object.isFrozen(Object.freeze(view))].join()"
        ),
        "7,false,false,true,false,true"
    );
}
