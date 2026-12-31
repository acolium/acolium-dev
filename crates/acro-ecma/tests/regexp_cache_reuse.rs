//! RegExp cache refactoring must preserve sharing, flag identity and instance
//! state while patterns are created repeatedly from script-controlled inputs.

use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn regexp_cache_misses_and_hits_preserve_independent_instance_state() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    assert_eq!(
        runtime
            .eval(
                r#"
        const first = new RegExp('ab', 'g');
        const second = new RegExp('ab', 'g');
        const sticky = new RegExp('ab', 'y');
        first.lastIndex = 2;
        const hit = second.exec('ab');
        first.lastIndex === 2 && second.lastIndex === 2 &&
        hit[0] === 'ab' && sticky.sticky && !second.sticky
    "#
            )
            .expect("RegExp reuse"),
        Completion::Bool(true)
    );
}

#[test]
fn many_distinct_patterns_then_a_repeat_remain_correct() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime");
    assert_eq!(
        runtime
            .eval(
                r#"
        let all = true;
        for (let i = 0; i < 128; i++) {
            const source = 'pattern' + i;
            const regexp = new RegExp(source, 'i');
            all = all && regexp.test(source.toUpperCase());
        }
        const repeated = new RegExp('pattern87', 'i');
        all && repeated.test('PATTERN87')
    "#
            )
            .expect("RegExp distinct patterns"),
        Completion::Bool(true)
    );
}
