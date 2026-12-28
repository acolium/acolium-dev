//! `Number.prototype.toString` in a radix other than 10 (ECMA-262 21.1.3.6).

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let result = Runtime::new(Limits::default()).unwrap().eval(source);
    assert_eq!(result, Ok(Completion::String(expected.into())), "{source}");
}

#[test]
fn known_texts() {
    for (source, expected) in [
        ("(0.5).toString(2)", "0.1"),
        ("(-255.5).toString(16)", "-ff.8"),
        ("((2**-53).toString(2)===`0.${'0'.repeat(52)}1`)+''", "true"),
        (
            "(0.1).toString(2)",
            "0.0001100110011001100110011001100110011001100110011001101",
        ),
        ("(1/3).toString(3)", "0.1"),
        ("(2/3).toString(3)", "0.2"),
        ("(3.89436322214076).toString(3).length+''", "35"),
        (
            "(2**53).toString(2)",
            "100000000000000000000000000000000000000000000000000000",
        ),
        ("(1e21).toString(16)", "3635c9adc5dea00000"),
        ("(5e-324).toString(2).length+''", "1076"),
        ("(35.99999999999999).toString(36)", "z.zzzzzzzzz"),
        (
            "[0,-0,NaN,-Infinity,35,36].map(x=>x.toString(36)).join()",
            "0,0,NaN,-Infinity,z,10",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn texts_read_as_the_number() {
    // Compares the text with the middles to the Numbers next to the value, in exact arithmetic,
    // and does the same with the text that has one digit less.
    check(
        r"
        const view = new DataView(new ArrayBuffer(8)), bad = [];
        let seed = 99;
        const random = () => seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
        const parts = x => {
            view.setFloat64(0, x);
            const bits = view.getBigUint64(0), field = bits >> 52n & 2047n, low = bits & (1n << 52n) - 1n;
            return field ? [low | 1n << 52n, field - 1075n, low === 0n] : [low, -1074n, false];
        };
        for (let i = 0; i < 1500; i++) {
            view.setUint32(0, random());
            view.setUint32(4, i % 5 ? random() : 0);
            view.setUint16(0, 1023 + random() % 160 - 80 << 4 | random() & 15);
            const x = view.getFloat64(0), radix = 2 + random() % 35, text = x.toString(radix);
            if (radix === 10) continue;
            const [whole, power, near] = parts(x), even = whole % 2n === 0n;
            const [a, b = ''] = text.split('.'), base = BigInt(radix);
            const reads = (number, scale) => {
                // number / scale against whole * 2^power, all times 4.
                let left = number * 4n, one = scale;
                if (power < 0n) left <<= -power; else one <<= power;
                const low = one * (4n * whole - (near ? 1n : 2n)), high = one * (4n * whole + 2n);
                return even ? low <= left && left <= high : low < left && left < high;
            };
            const number = [...a + b].reduce((sum, c) => sum * base + BigInt(parseInt(c, radix)), 0n);
            const scale = base ** BigInt(b.length);
            if (!reads(number, scale)) bad.push(x + ' ' + radix + ' ' + text);
            if (b) {
                const less = number / base;
                if (reads(less, scale / base) || reads(less + 1n, scale / base)) bad.push('long ' + text);
            }
        }
        bad.join()",
        "",
    );
}
