//! Integers written in a radix that is a power of two have the nearest Number (ECMA-262 12.9.3.3,
//! 19.2.5 step 14).

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn digits_are_rounded_once() {
    // The Number of a BigInt is the nearest one, so it tells what each text has to be.
    let source = r"
        let seed = 7, bad = [];
        const random = n => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) % n;
        const digits = '0123456789abcdefghijklmnopqrstuv';
        for (const [radix, prefix, longest] of [[2, '0b', 140], [4, '', 60], [8, '0o', 60], [16, '0x', 40], [32, '', 40]]) {
            for (let i = 0; i < 1500; i++) {
                let text = '1';
                for (let j = random(longest); j--;) {
                    text += random(4) ? digits[random(radix)] : digits[random(2) * (radix - 1)];
                }
                if (random(3) == 0) text = text.replace(/.(?=.{8})/g, (c, at) => at % 9 ? '0' : c);
                const exact = Number([...text].reduce((sum, c) => sum * BigInt(radix) + BigInt(digits.indexOf(c)), 0n));
                const got = [parseInt(text, radix), -parseInt('-' + text + '!', radix)];
                if (prefix) got.push(Number(prefix + text));
                if (prefix && i % 10 == 0) got.push((0, eval)(prefix + text));
                if (radix == 8 && i % 10 == 0) got.push((0, eval)('0' + text));
                if (got.some(value => value !== exact)) bad.push(radix + ':' + text);
            }
        }
        const top = '1'.repeat(53) + '0'.repeat(971);
        bad.push(parseInt(top, 2) === Number.MAX_VALUE, parseInt('1'.repeat(1024), 2), Number('0b' + top + '0'));
        bad.join()";
    let result = Runtime::new(Limits::default()).unwrap().eval(source);
    assert_eq!(
        result,
        Ok(Completion::String("true,Infinity,Infinity".into()))
    );
}
