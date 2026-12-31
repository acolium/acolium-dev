//! Temporal.PlainTime and Temporal.PlainDateTime with the iso8601 calendar.
#![cfg(feature = "temporal")]
use acro_ecma::{Completion, Limits, Runtime};

fn assert_string(source: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_temporal("Temporal")
        .expect("defines Temporal");
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String(expected.into())
    );
}

#[test]
fn plain_time_parses_rounds_and_formats() {
    assert_string(
        r#"var t = Temporal.PlainTime.from('T12:34:56.789123456[u-ca=hebrew]');
        [t.toString(), t.round('second').toString(),
         t.round({ smallestUnit: 'minute', roundingIncrement: 15 }).toString(),
         t.toString({ smallestUnit: 'minute' }), t.toString({ fractionalSecondDigits: 2 }),
         t.add({ hours: 12 }).toString(), t.subtract('PT13H').toString(),
         t.until('15:00').toString(), t.since('15:00', { largestUnit: 'minutes' }).toString(),
         Temporal.PlainTime.from({ hour: 25, minute: 61 }).toString(),
         Temporal.PlainTime.compare('01:00', t), t.equals(t.with({ second: 56 })), t.equals(t.with({ second: 57 }))]
         .join()"#,
        "12:34:56.789123456,12:34:57,12:30:00,12:34,12:34:56.78,00:34:56.789123456,\
         23:34:56.789123456,PT2H25M3.210876544S,-PT145M3.210876544S,23:59:00,-1,true,false",
    );
}

#[test]
fn plain_time_rejects_invalid_input() {
    assert_string(
        r#"var results = [];
        for (const f of [
          () => new Temporal.PlainTime(24),
          () => Temporal.PlainTime.from('1214'),
          () => Temporal.PlainTime.from('12:00Z'),
          () => Temporal.PlainTime.from({ hour: 25 }, { overflow: 'reject' }),
          () => Temporal.PlainTime.from({}),
          () => new Temporal.PlainTime().round({ smallestUnit: 'day' }),
        ]) {
          try { f(); results.push('none'); } catch (e) { results.push(e.name); }
        }
        results.join()"#,
        "RangeError,RangeError,RangeError,RangeError,TypeError,RangeError",
    );
}

#[test]
fn plain_date_time_arithmetic_and_differences() {
    assert_string(
        r#"var dt = Temporal.PlainDateTime.from('2020-01-31T23:30');
        [dt.toString(), dt.add({ months: 1, hours: 1 }).toString(),
         dt.round('day').toString(), dt.round({ smallestUnit: 'hour' }).toString(),
         // One month from 01-31 would pass 02-29, so the difference stays in days.
         dt.until('2020-03-01T00:00', { largestUnit: 'months' }).toString(),
         dt.since('2020-01-01T00:00').toString(),
         dt.withPlainTime('08:00').toString(), dt.toPlainDate().toString(),
         dt.toPlainTime().toString(),
         Temporal.PlainDate.from('2020-02-29').toPlainDateTime('12:00').toString(),
         dt.toString({ smallestUnit: 'second', calendarName: 'always' }),
         Temporal.PlainDateTime.compare(dt, '2020-02-01')].join()"#,
        "2020-01-31T23:30:00,2020-03-01T00:30:00,2020-02-01T00:00:00,2020-02-01T00:00:00,\
         P29DT30M,P30DT23H30M,2020-01-31T08:00:00,2020-01-31,23:30:00,2020-02-29T12:00:00,\
         2020-01-31T23:30:00[u-ca=iso8601],-1",
    );
}
