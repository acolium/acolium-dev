//! SharedArrayBuffer bytes live in shared data blocks outside the heap.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn shared_buffers_read_write_grow_and_slice() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    assert_eq!(
        runtime
            .eval(
                "var sab = new SharedArrayBuffer(8, { maxByteLength: 16 });
                 var i32 = new Int32Array(sab);
                 i32[0] = 7; Atomics.add(i32, 1, 5); Atomics.store(i32, 1, Atomics.load(i32, 1) * 2);
                 sab.grow(12);
                 var grown = [sab.byteLength, i32.length, i32[2]].join();
                 var threw = false;
                 try { sab.grow(4); } catch (e) { threw = e instanceof RangeError; }
                 var copy = new Int32Array(sab.slice(0, 8));
                 new DataView(sab).setInt16(8, -2, true);
                 [i32[0], i32[1], grown, threw, copy.join(), copy.buffer.constructor === SharedArrayBuffer,
                  new Int16Array(sab)[4]].join(';')"
            )
            .expect("evaluates"),
        Completion::String("7;10;12,3,0;true;7,10;true;-2".into())
    );
}

#[test]
fn unreachable_shared_blocks_release_their_bytes() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.collect_garbage();
    let before = runtime.heap_stats().external_bytes;
    runtime
        .eval("var keep = new SharedArrayBuffer(1 << 16); for (var i = 0; i < 32; i++) new SharedArrayBuffer(1 << 16);")
        .expect("allocates");
    runtime.collect_garbage();
    let after = runtime.heap_stats().external_bytes;
    assert!(after >= before + (1 << 16), "the kept block stays charged");
    assert!(
        after < before + 2 * (1 << 16),
        "the dropped blocks are released: {before} {after}"
    );
    assert_eq!(
        runtime
            .eval("new Uint8Array(keep).fill(3); new Uint8Array(keep)[65535]")
            .expect("reads"),
        Completion::Number(3.0)
    );
}
