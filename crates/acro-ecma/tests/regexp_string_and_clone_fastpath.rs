//! RegExp fast paths must preserve observable constructor and matching semantics.

use acro_ecma::{Completion, Limits, Runtime};

fn passes(source: &str) {
    assert_eq!(
        Runtime::new(Limits::default())
            .expect("runtime")
            .eval(source)
            .expect("evaluation"),
        Completion::Bool(true),
    );
}

#[test]
fn regexp_copy_reuses_program_but_not_last_index_or_object_identity() {
    passes(
        r#"
        const original = /^r42$/;
        original.lastIndex = 37;
        const copy = new RegExp(original);
        const explicitUndefined = new RegExp(original, undefined);
        const overriddenFlags = new RegExp(original, 'i');
        copy !== original && explicitUndefined !== original &&
        copy !== explicitUndefined &&
        copy.source === original.source &&
        copy.flags === original.flags &&
        copy.lastIndex === 0 && explicitUndefined.lastIndex === 0 &&
        original.lastIndex === 37 &&
        copy.test('r42') && explicitUndefined.test('r42') &&
        overriddenFlags.test('R42') && !copy.test('R42') &&
        Object.getOwnPropertyDescriptor(copy, 'lastIndex').writable === true &&
        Object.getOwnPropertyDescriptor(copy, 'lastIndex').enumerable === false &&
        Object.getOwnPropertyDescriptor(copy, 'lastIndex').configurable === false
        "#,
    );
}

#[test]
fn regexp_copy_observes_symbol_match_even_when_entry_is_reused() {
    passes(
        r#"
        const original = /ab/;
        let gets = 0;
        Object.defineProperty(original, Symbol.match, {
            configurable: true,
            get() { gets++; return false; }
        });
        const copy = new RegExp(original);
        gets === 1 && copy !== original && copy.source === 'ab' &&
        copy.test('zabz') && original.test('zabz')
        "#,
    );
}

#[test]
fn regexp_string_inputs_keep_utf16_and_churn_semantics() {
    passes(
        r#"
        let hits = 0;
        for (let i = 0; i < 128; i++) {
            const source = '^r' + i + '$';
            const match = 'r' + i;
            const re = new RegExp(source);
            if (re.test(match) && !re.test('x' + match)) hits++;
        }
        const unicode = new RegExp('^é+$', 'u');
        hits === 128 && unicode.test('éé') && !unicode.test('e')
        "#,
    );
}
