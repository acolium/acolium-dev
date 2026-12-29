//! ArrayBuffers that are large enough for an allocation of their own keep their bytes through
//! collections, resizing and copies, and a buffer never shows what an earlier one held.

use acro_ecma::{Limits, Runtime};

fn assert_script(source: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    let value = runtime.eval(source).expect("script");
    assert_eq!(value.to_js_string(), "ok");
}

#[test]
fn new_buffers_are_zero_whatever_was_written_to_freed_ones() {
    assert_script(
        "let bad = 0;
         for (let round = 0; round < 400; round++) {
           const length = 4096 * (1 + round % 5) + round % 9;
           const bytes = new Uint8Array(length);
           for (let at = round % 7; at < length; at += 509) if (bytes[at] !== 0) bad++;
           if (bytes[length - 1] !== 0) bad++;
           if (round % 3 === 0) bytes.fill(255);
           else if (round % 3 === 1) { bytes[round % 7] = 1; bytes[length - 1] = 2; }
           else new DataView(bytes.buffer).setFloat64(length - 9, 1.5);
         }
         bad === 0 ? 'ok' : bad",
    );
}

#[test]
fn live_buffers_keep_their_bytes_through_collections() {
    assert_script(
        "const kept = [];
         for (let i = 0; i < 40; i++) {
           const words = new Uint32Array(1000 + 100 * i);
           for (let at = 0; at < words.length; at += 97) words[at] = i * 1000 + at;
           kept.push(words);
           let garbage = [];
           for (let n = 0; n < 500; n++) garbage.push({ n, text: 'x' + n });
           if (i % 5 === 4) kept[i - 2] = null;
         }
         let bad = 0;
         kept.forEach((words, i) => {
           if (words === null) return;
           for (let at = 0; at < words.length; at++) {
             if (words[at] !== (at % 97 === 0 ? i * 1000 + at : 0)) bad++;
           }
         });
         bad === 0 ? 'ok' : bad",
    );
}

#[test]
fn resizing_crosses_the_size_of_a_block() {
    assert_script(
        "const buffer = new ArrayBuffer(100, { maxByteLength: 100000 });
         const bytes = new Uint8Array(buffer);
         for (let i = 0; i < 100; i++) bytes[i] = i + 1;
         buffer.resize(5001);
         let bad = 0;
         for (let i = 0; i < 5001; i++) if (bytes[i] !== (i < 100 ? i + 1 : 0)) bad++;
         bytes.fill(9);
         buffer.resize(4093);
         buffer.resize(90000);
         for (let i = 0; i < 90000; i++) if (bytes[i] !== (i < 4093 ? 9 : 0)) bad++;
         buffer.resize(50);
         buffer.resize(6000);
         for (let i = 0; i < 6000; i++) if (bytes[i] !== (i < 50 ? 9 : 0)) bad++;
         const moved = buffer.transfer(70000);
         const after = new Uint8Array(moved);
         for (let i = 0; i < 70000; i++) if (after[i] !== (i < 50 ? 9 : 0)) bad++;
         if (!buffer.detached) bad++;
         bad === 0 ? 'ok' : bad",
    );
}

#[test]
fn copies_between_and_within_blocks_and_small_buffers() {
    assert_script(
        "let bad = 0;
         const pattern = (length, seed) => Uint8Array.from({ length }, (_, i) => (i * 7 + seed) & 255);
         const sizes = [64, 1000, 4096, 9001];
         for (const from of sizes) for (const to of sizes) for (const start of [0, 3, 8]) {
           for (const at of [0, 1, 8, 13]) {
             const source = pattern(from, 1), target = pattern(to, 2);
             const count = Math.min(from - start, to - at);
             target.set(source.subarray(start, start + count), at);
             for (let i = 0; i < to; i += i < 40 ? 1 : 11) {
               const inside = i >= at && i < at + count;
               const wanted = inside ? ((i - at + start) * 7 + 1) & 255 : (i * 7 + 2) & 255;
               if (target[i] !== wanted) bad++;
             }
             if (i32(target) !== i32(target.slice())) bad++;
           }
         }
         function i32(bytes) { return bytes[0] * 65536 + bytes[bytes.length - 1]; }
         for (const [to, start, end] of [[5, 0, 8000], [0, 5, 9001], [16, 8, 8008], [8, 16, 8016]]) {
           const bytes = pattern(9001, 3), before = Array.from(bytes);
           bytes.copyWithin(to, start, end);
           before.copyWithin(to, start, end);
           if (before.some((byte, i) => byte !== bytes[i])) bad++;
         }
         const sorted = new Float64Array(2000).map((_, i) => (i * 7919) % 2000).sort();
         if (sorted.some((value, i) => value !== i)) bad++;
         bad === 0 ? 'ok' : bad",
    );
}

#[test]
fn words_that_nothing_wrote_to_read_as_zero() {
    let source = r"
        const out = [];
        // The second buffer takes the memory of the first one, which is full of other bytes.
        for (let round = 0; round < 40; round++) {
            const bytes = new Uint8Array(20000);
            if (bytes[0] + bytes[9999] + bytes[19999] !== 0) out.push('dirty ' + round);
            if (bytes.some(byte => byte !== 0)) out.push('dirty run ' + round);
            bytes.fill(round + 1, 4099, 12345);
            for (const at of [0, 4098, 12345, 19999]) if (bytes[at] !== 0) out.push('near ' + at);
            for (const at of [4099, 12344]) if (bytes[at] !== round + 1) out.push('in ' + at);
            bytes.fill(9);
        }
        // A copy, a slice and a view of a part that nothing wrote to.
        const from = new Uint8Array(16384), to = new Uint8Array(16384).fill(5);
        from[3] = 1;
        to.set(from.subarray(0, 9000), 100);
        out.push(to[99], to[103], to[104], to[9099], to[9100]);
        const small = new Uint8Array(100).fill(3);
        small.set(from.subarray(15000, 15050), 10);
        out.push(small[9], small[10], small[59], small[60]);
        out.push(new DataView(from.buffer).getFloat64(16376), from.slice(16000).length);
        from.copyWithin(8000, 0, 8);
        out.push(from[8003], from[8004], from.lastIndexOf(1), from.indexOf(0, 16383));
        // Shrinking and growing makes the bytes in between zero again.
        const buffer = new ArrayBuffer(8192, { maxByteLength: 65536 });
        const view = new Uint8Array(buffer);
        view[8191] = view[4095] = 7;
        buffer.resize(4095);
        buffer.resize(65536);
        out.push(view[4094], view[4095], view[8191], view[65535], view.length);
        view[65535] = 8;
        out.push(view[65534], view[65535]);
        const expected = '5,1,0,0,5,3,0,0,3,0,384,1,0,8003,16383,0,0,0,0,65536,0,8';
        out.join() === expected ? 'ok' : out.join()";
    assert_script(source);
}
