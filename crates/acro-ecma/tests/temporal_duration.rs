//! Temporal.Duration, which a host opts into with `Runtime::define_temporal`: construction,
//! validation, ISO 8601 strings, balancing, rounding, totals and comparison without
//! `relativeTo`.
#![cfg(feature = "temporal")]
use acro_ecma::{Completion, Limits, Runtime};

fn eval_with_temporal(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_temporal("Temporal")
        .expect("defines Temporal");
    runtime.eval(source).expect("evaluates")
}

#[test]
fn temporal_is_opt_in() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    assert_eq!(
        runtime.eval("typeof Temporal").expect("evaluates"),
        Completion::String("undefined".into())
    );
}

#[test]
fn duration_constructs_and_formats() {
    let source = r#"var d = new Temporal.Duration(1, 2, 3, 4, 5, 6, 7, 8, 9, 10);
        [d.toString(), d.years, d.nanoseconds, d.sign, d.negated().toString(), d.blank,
         new Temporal.Duration().toString(), String(Temporal.Duration.from('-PT0.5S')),
         Object.prototype.toString.call(d), Temporal[Symbol.toStringTag]].join()"#;
    assert_eq!(
        eval_with_temporal(source),
        Completion::String(
            "P1Y2M3W4DT5H6M7.00800901S,1,10,1,-P1Y2M3W4DT5H6M7.00800901S,false,PT0S,-PT0.5S,\
             [object Temporal.Duration],Temporal"
                .into()
        )
    );
}

#[test]
fn duration_rejects_mixed_signs_and_fractions() {
    let source = r#"var r = [];
        for (var f of [() => new Temporal.Duration(1, -1), () => new Temporal.Duration(1.5),
                       () => Temporal.Duration.from('P1Y1.5M'), () => Temporal.Duration()]) {
          try { f(); r.push('ok'); } catch (e) { r.push(e.constructor.name); }
        }
        r.join()"#;
    assert_eq!(
        eval_with_temporal(source),
        Completion::String("RangeError,RangeError,RangeError,TypeError".into())
    );
}

#[test]
fn duration_balances_rounds_and_totals() {
    let source = r#"var D = Temporal.Duration;
        [D.from({ hours: 25 }).round({ largestUnit: 'days' }).toString(),
         D.from('PT1H30M').total({ unit: 'minutes' }),
         D.from({ minutes: 100 }).round({ smallestUnit: 'hours', roundingMode: 'halfExpand' })
           .toString(),
         D.from('PT1H').add('PT30M').toString(), D.from('PT1H').subtract('PT90M').toString(),
         D.compare('PT60M', 'PT1H'), D.compare('PT1S', 'PT2S'),
         D.from({ seconds: 1, milliseconds: 234 }).toString({ fractionalSecondDigits: 2 })
        ].join()"#;
    assert_eq!(
        eval_with_temporal(source),
        Completion::String("P1DT1H,90,PT2H,PT1H30M,-PT30M,0,-1,PT1.23S".into())
    );
}
