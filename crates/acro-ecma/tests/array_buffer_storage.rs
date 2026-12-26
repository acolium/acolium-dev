//! ArrayBuffer bytes are packed in a record no script can reach.

use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(source).expect("no exception").to_js_string()
}

#[test]
fn the_bytes_are_not_properties_of_the_buffer() {
    let script = "var b = new ArrayBuffer(4), bytes = new Uint8Array(b).fill(7), out = [];
        out.push(b[0], 0 in b, Object.keys(b).length);
        b[1] = 5; b[9] = 1;
        out.push(b[1], b.byteLength, bytes.join(' '), Object.keys(b).join(' '));
        delete b[1]; Object.freeze(b); bytes[0] = 9;
        out.push(b[1], b[9], bytes.join(' '));
        out.join()";
    assert_eq!(eval(script), ",false,0,5,4,7 7 7 7,1 9,,1,9 7 7 7");
}

/// Every view of a buffer reads what plain arithmetic on a list of bytes says, through writes of
/// each width at each offset, resizing, transfers, slices and collections.
#[test]
fn packed_bytes_behave_like_a_list_of_bytes() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let setup = "var seed = 12345, buffer = new ArrayBuffer(37, { maxByteLength: 90 });
        var model = new Array(37).fill(0), wrong = [];
        function random(n) { seed = (seed * 1103515245 + 12345) % 2147483648; return Math.floor(seed / 65536) % n; }
        function check(what) {
            var seen = Array.from(new Uint8Array(buffer)).join();
            if (seen !== model.join()) wrong.push(what + ': ' + seen + ' not ' + model.join());
        }
        function step() {
            var width = 1 << random(4), length = model.length;
            switch (random(6)) {
                case 0: {
                    var next = random(91);
                    buffer.resize(next);
                    model.length = Math.min(length, next);
                    while (model.length < next) model.push(0);
                    return 'resize ' + next;
                }
                case 1: {
                    var next = random(91);
                    var old = buffer;
                    buffer = buffer.transfer(next);
                    if (!old.detached || old.byteLength !== 0) wrong.push('transfer source');
                    model.length = Math.min(length, next);
                    while (model.length < next) model.push(0);
                    return 'transfer ' + next;
                }
                case 2: {
                    var from = random(length + 1), to = random(length + 1);
                    var slice = Array.from(new Uint8Array(buffer.slice(from, to))).join();
                    if (slice !== model.slice(from, to).join()) wrong.push('slice ' + slice);
                    return 'slice';
                }
                default: {
                    if (length < width) return 'none';
                    var at = random(length - width + 1), bytes = [];
                    for (var i = 0; i < width; i++) bytes.push(random(256));
                    var value = bytes.reduceRight((n, byte) => n * 256n + BigInt(byte), 0n);
                    var view = new DataView(buffer);
                    if (width === 8) view.setBigUint64(at, value, true);
                    else view['setUint' + width * 8](at, Number(value), true);
                    bytes.forEach((byte, i) => { model[at + i] = byte; });
                    var read = width === 8 ? view.getBigUint64(at, true)
                        : BigInt(view['getUint' + width * 8](at, true));
                    if (read !== value) wrong.push('read ' + read);
                    return 'write ' + width + ' at ' + at;
                }
            }
        }";
    runtime.eval(setup).expect("setup");
    for _ in 0..40 {
        runtime
            .eval("for (var n = 0; n < 25; n++) check(step());")
            .expect("steps");
        runtime.collect_garbage();
    }
    let wrong = runtime.eval("check('end'); wrong.join('; ')").expect("end");
    assert_eq!(wrong.to_js_string(), "");
}

#[test]
fn a_buffer_costs_two_bytes_of_heap_for_each_of_its_own() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.collect_garbage();
    let before = runtime.heap_stats().used_bytes;
    runtime
        .eval("var kept = new Uint8Array(1 << 20); kept[1048575] = 1;")
        .expect("allocation");
    runtime.collect_garbage();
    let used = runtime.heap_stats().used_bytes - before;
    assert!(used < (1 << 21) + (1 << 20), "{used} bytes");
}

#[test]
fn a_failed_transfer_leaves_the_buffer_as_it_was() {
    let script = "var b = new ArrayBuffer(3); new Uint8Array(b).fill(5); var name;
        try { b.transfer(2 ** 40) } catch (e) { name = e.name }
        [name, b.detached, new Uint8Array(b).join(' ')].join()";
    assert_eq!(eval(script), "RangeError,false,5 5 5");
}

#[test]
fn decoded_bytes_reach_the_view_at_its_offset() {
    let script = "var bytes = new Uint8Array(20), part = new Uint8Array(bytes.buffer, 3, 14);
        part.setFromHex('000102030405060708090a0b');
        bytes.join(' ') + ' ' + Uint8Array.fromBase64('AQID').join(' ')";
    assert_eq!(
        eval(script),
        "0 0 0 0 1 2 3 4 5 6 7 8 9 10 11 0 0 0 0 0 1 2 3"
    );
}
