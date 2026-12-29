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
