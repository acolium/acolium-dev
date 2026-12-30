//! Temporal.PlainYearMonth and Temporal.PlainMonthDay with the iso8601 calendar.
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
fn plain_year_month() {
    assert_string(
        r#"var ym = Temporal.PlainYearMonth.from('2020-02');
        var errors = [];
        for (const f of [() => ym.add({ days: 1 }), () => ym.until(ym, { smallestUnit: 'day' }),
                         () => new Temporal.PlainYearMonth(-271821, 3)]) {
          try { f(); errors.push('none'); } catch (e) { errors.push(e.name); }
        }
        [ym.toString(), ym.toString({ calendarName: 'always' }), ym.daysInMonth,
         ym.add({ months: 11 }).toString(), ym.subtract('P1Y2M').toString(),
         ym.until('2023-01', { largestUnit: 'years' }).toString(),
         ym.since('2019-01').toString(),
         ym.toPlainDate({ day: 31 }).toString(),
         Temporal.PlainDate.from('2021-07-15').toPlainYearMonth().toString(),
         Temporal.PlainYearMonth.compare('2020-03', ym), errors.join(' ')].join()"#,
        "2020-02,2020-02-01[u-ca=iso8601],29,2021-01,2018-12,P2Y11M,P1Y1M,2020-02-29,2021-07,1,\
         RangeError RangeError RangeError",
    );
}

#[test]
fn plain_month_day() {
    assert_string(
        r#"var md = Temporal.PlainMonthDay.from('--02-29');
        var errors = [];
        for (const f of [() => Temporal.PlainMonthDay.from({ month: 2 }),
                         () => Temporal.PlainMonthDay.from({ monthCode: 'M13', day: 1 }),
                         () => md.toPlainDate({ year: 2021 }, 'x').with()]) {
          try { f(); errors.push('none'); } catch (e) { errors.push(e.name); }
        }
        [md.toString(), md.toString({ calendarName: 'always' }), md.monthCode, md.day,
         md.toPlainDate({ year: 2021 }).toString(), md.with({ day: 1 }).toString(),
         Temporal.PlainMonthDay.from({ year: 2021, month: 2, day: 29 }).toString(),
         Temporal.PlainMonthDay.from('-999999-10-01').toString(),
         md.equals('02-29'), errors.join(' ')].join()"#,
        "02-29,1972-02-29[u-ca=iso8601],M02,29,2021-02-28,02-01,02-28,10-01,true,\
         TypeError RangeError TypeError",
    );
}

#[test]
fn a_month_day_takes_any_year() {
    assert_string(
        "[-1000000, 1000000000000004, 1e300, -999999, 1000000000000005]
             .map((year) => Temporal.PlainMonthDay.from({ year, monthCode: 'M02', day: 29 }).day)
             .join()",
        "29,29,29,28,28",
    );
}
