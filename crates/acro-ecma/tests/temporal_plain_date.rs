//! Temporal.PlainDate with the iso8601 calendar, and Temporal.Duration relative to a
//! PlainDate.
#![cfg(feature = "temporal")]
use acro_ecma::{Completion, Limits, Runtime};

fn eval_with_temporal(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_temporal("Temporal")
        .expect("defines Temporal");
    runtime.eval(source).expect("evaluates")
}

fn assert_string(source: &str, expected: &str) {
    assert_eq!(
        eval_with_temporal(source),
        Completion::String(expected.into())
    );
}

#[test]
fn plain_date_constructs_parses_and_formats() {
    assert_string(
        r#"var d = new Temporal.PlainDate(2020, 2, 29);
        [d.toString(), d.monthCode, d.dayOfWeek, d.dayOfYear, d.weekOfYear, d.yearOfWeek,
         d.daysInMonth, d.inLeapYear, d.calendarId,
         Temporal.PlainDate.from('+010000-01-01T12:00[Asia/Tokyo][u-ca=ISO8601]').toString(),
         new Temporal.PlainDate(-1, 1, 1).toString({ calendarName: 'critical' }),
         Temporal.PlainDate.from({ year: 2021, monthCode: 'M02', day: 31 }).toString(),
         Object.prototype.toString.call(d)].join()"#,
        "2020-02-29,M02,6,60,9,2020,29,true,iso8601,+010000-01-01,\
         -000001-01-01[!u-ca=iso8601],2021-02-28,[object Temporal.PlainDate]",
    );
}

#[test]
fn plain_date_rejects_invalid_input() {
    assert_string(
        r#"var results = [];
        for (const f of [
          () => new Temporal.PlainDate(2021, 2, 29),
          () => new Temporal.PlainDate(275760, 9, 14),
          () => Temporal.PlainDate.from('2020-01-01T00:00Z'),
          () => Temporal.PlainDate.from({ year: 2021, month: 2, day: 29 }, { overflow: 'reject' }),
          () => Temporal.PlainDate.from({ year: 2021, month: 1, monthCode: 'M02', day: 1 }),
          () => Temporal.PlainDate.from({ year: 2021, day: 1 }),
          () => new Temporal.PlainDate(2021, 1, 1, 'gregorian'),
          () => Temporal.PlainDate.prototype.toString.call({}),
        ]) {
          try { f(); results.push('none'); } catch (e) { results.push(e.name); }
        }
        results.join()"#,
        "RangeError,RangeError,RangeError,RangeError,RangeError,TypeError,RangeError,TypeError",
    );
}

#[test]
fn plain_date_arithmetic_and_differences() {
    assert_string(
        r#"var d = Temporal.PlainDate.from('2020-01-31');
        [d.add({ months: 1 }).toString(), d.add('P1M1D').toString(),
         d.subtract({ years: 1, weeks: 2 }).toString(),
         d.with({ month: 2 }).toString(),
         d.until('2021-03-01', { largestUnit: 'years' }).toString(),
         d.since('2021-03-01', { largestUnit: 'months' }).toString(),
         d.until('2020-03-15', { smallestUnit: 'months', roundingMode: 'halfExpand' }).toString(),
         d.until('2020-03-17', { smallestUnit: 'months', roundingMode: 'halfExpand' }).toString(),
         d.until('2020-02-20', { largestUnit: 'weeks' }).toString(),
         Temporal.PlainDate.compare('2020-01-01', d), d.equals('2020-01-31')].join()"#,
        "2020-02-29,2020-03-01,2019-01-17,2020-02-29,P1Y1M1D,-P13M1D,P1M,P2M,P2W6D,-1,true",
    );
}

#[test]
fn duration_relative_to_a_plain_date() {
    assert_string(
        r#"var relativeTo = Temporal.PlainDate.from('2020-01-31');
        // Thirty-one days separate 2020-02-29 and 2020-03-31, so 15 days past a month are
        // short of half of the next one.
        var d = Temporal.Duration.from({ months: 1, days: 15 });
        [d.round({ largestUnit: 'days', relativeTo }).toString(),
         d.round({ smallestUnit: 'months', relativeTo }).toString(),
         d.total({ unit: 'months', relativeTo }),
         Temporal.Duration.compare({ months: 1 }, { days: 30 }, { relativeTo: '2020-02-01' }),
         new Temporal.Duration(1, 0, 0, 0, 1).round({ smallestUnit: 'years',
           relativeTo: new Temporal.PlainDate(2020, 2, 29) }).toString()].join()"#,
        "P44D,P1M,1.4838709677419355,-1,P1Y",
    );
}
