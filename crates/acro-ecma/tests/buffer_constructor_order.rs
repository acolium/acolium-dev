//! ArrayBuffer and SharedArrayBuffer: prototype lookup before allocation, `isView` of a
//! DataView, `resize` detach order, and the species of `SharedArrayBuffer.prototype.slice`.
use acro_ecma::{Completion, Limits, Runtime};

fn text(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    match runtime.eval(source).expect("evaluates") {
        Completion::String(text) => text,
        other => panic!("{other:?}"),
    }
}

#[test]
fn prototype_getter_runs_before_a_failing_allocation() {
    assert_eq!(
        text(
            "var target = function () {}.bind(null);
             Object.defineProperty(target, 'prototype', { get() { throw 'proto'; } });
             var out = [];
             for (var C of [ArrayBuffer, SharedArrayBuffer]) {
               try { Reflect.construct(C, [7 * 1125899906842624], target); }
               catch (e) { out.push(e); }
             }
             class Sub extends ArrayBuffer {}
             out.push(new Sub(4) instanceof Sub);
             out.join()"
        ),
        "proto,proto,true"
    );
}

#[test]
fn data_views_are_views_and_resize_checks_detach_after_coercion() {
    assert_eq!(
        text(
            "var rab = new ArrayBuffer(4, { maxByteLength: 8 });
             var threw;
             try { rab.resize({ valueOf() { rab.transfer(); return 2; } }); }
             catch (e) { threw = e instanceof TypeError; }
             [ArrayBuffer.isView(new DataView(new ArrayBuffer(1))), ArrayBuffer.isView({}), threw].join()"
        ),
        "true,false,true"
    );
}

#[test]
fn shared_slice_uses_and_checks_the_species_constructor() {
    assert_eq!(
        text(
            "var sab = new SharedArrayBuffer(8);
             new Uint8Array(sab).set([1, 2, 3, 4, 5, 6, 7, 8]);
             var out = [];
             sab.constructor = { [Symbol.species]: function (n) { return new SharedArrayBuffer(n + 2); } };
             var big = sab.slice(2, 6);
             out.push(big.byteLength, Array.from(new Uint8Array(big)).join(''));
             for (var make of [function () { return sab; }, function (n) { return new ArrayBuffer(n); },
                               function () { return new SharedArrayBuffer(1); }]) {
               sab.constructor = { [Symbol.species]: make };
               try { sab.slice(0, 4); out.push('none'); } catch (e) { out.push(e.constructor.name); }
             }
             out.join()"
        ),
        "6,345600,TypeError,TypeError,TypeError"
    );
}
