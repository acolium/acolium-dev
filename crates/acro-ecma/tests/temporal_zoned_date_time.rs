//! Temporal.ZonedDateTime with UTC and fixed-offset time zones.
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
fn zoned_date_time() {
    assert_string(
        r#"var z = Temporal.ZonedDateTime.from('2020-02-29T23:30+05:30[+05:30]');
        var errors = [];
        for (const f of [() => Temporal.ZonedDateTime.from('2020-01-01T00:00+01:00[+02:00]'),
                         () => new Temporal.ZonedDateTime(0n, 'Europe/Nowhere'),
                         () => Temporal.ZonedDateTime.from({ year: 2020, month: 1, day: 1 }),
                         () => z.until(z.withTimeZone('UTC'), { largestUnit: 'days' }),
                         () => z.getTimeZoneTransition()]) {
          try { f(); errors.push('none'); } catch (e) { errors.push(e.name); }
        }
        [z.toString(), z.offset, z.hoursInDay, z.epochMilliseconds, z.timeZoneId,
         z.add({ months: 1, hours: 1 }).toString(),
         z.with({ day: 1 }).toString(),
         z.withTimeZone('UTC').toString({ timeZoneName: 'critical', smallestUnit: 'minute' }),
         z.round({ smallestUnit: 'day' }).toString({ offset: 'never', timeZoneName: 'never' }),
         z.since('2019-12-31T12:00+05:30[+05:30]', { largestUnit: 'months' }).toString(),
         z.until(z.withTimeZone('UTC'), { largestUnit: 'hours' }).toString(),
         z.startOfDay().toPlainDateTime().toString(), z.toInstant().toString(),
         Temporal.Instant.from('2020-01-01T00:00Z').toZonedDateTimeISO('-08:00').toPlainDate().toString(),
         Temporal.PlainDate.from('2020-01-01').toZonedDateTime({ timeZone: 'UTC', plainTime: '12:00' }).toString(),
         Temporal.ZonedDateTime.from('2020-01-01T00:00+01:00[+02:00]', { offset: 'use' }).toString(),
         Temporal.ZonedDateTime.compare('2020-01-01T00:00Z[UTC]', '2020-01-01T00:00+00:00[+00:00]'),
         z.equals(z.withTimeZone('UTC')), z.getTimeZoneTransition('next'),
         errors.join(' ')].join()"#,
        "2020-02-29T23:30:00+05:30[+05:30],+05:30,24,1582999200000,+05:30,\
         2020-03-30T00:30:00+05:30[+05:30],2020-02-01T23:30:00+05:30[+05:30],\
         2020-02-29T18:00+00:00[!UTC],2020-03-01T00:00:00,P1M29DT11H30M,PT0S,\
         2020-02-29T00:00:00,2020-02-29T18:00:00Z,2019-12-31,\
         2020-01-01T12:00:00+00:00[UTC],2020-01-01T01:00:00+02:00[+02:00],0,false,,\
         RangeError RangeError TypeError RangeError TypeError",
    );
}

#[test]
fn now() {
    // The clock's value is not deterministic, so check the shapes and how the results relate.
    assert_string(
        r#"var before = Temporal.Now.instant();
        var zoned = Temporal.Now.zonedDateTimeISO('+01:00');
        var after = Temporal.Now.instant();
        var errors = [];
        try { Temporal.Now.plainDateISO('Mars/Olympus_Mons'); } catch (e) { errors.push(e.name); }
        [Object.prototype.toString.call(Temporal.Now), Temporal.Now.timeZoneId(),
         zoned.timeZoneId, zoned.offset, zoned.calendarId,
         Temporal.Instant.compare(before, zoned.toInstant()) <= 0,
         Temporal.Instant.compare(zoned.toInstant(), after) <= 0,
         Temporal.Now.plainDateTimeISO() instanceof Temporal.PlainDateTime,
         Temporal.Now.plainDateISO('UTC') instanceof Temporal.PlainDate,
         Temporal.Now.plainTimeISO(zoned) instanceof Temporal.PlainTime,
         errors.join()].join()"#,
        "[object Temporal.Now],UTC,+01:00,+01:00,iso8601,true,true,true,true,true,RangeError",
    );
}

#[test]
fn duration_relative_to_zoned() {
    assert_string(
        r#"var zoned = Temporal.ZonedDateTime.from('2020-01-31T12:00+01:00[+01:00]');
        var d = Temporal.Duration.from({ days: 3, hours: 12 });
        var errors = [];
        for (const f of [() => d.total({ unit: 'days', relativeTo: '2020-01-01T00:00+02:00[+01:00]' }),
                         () => new Temporal.Duration().round({ largestUnit: 'days', smallestUnit: 'minutes',
                               relativeTo: new Temporal.ZonedDateTime(8640000000000000000000n, 'UTC') })]) {
          try { f(); errors.push('none'); } catch (e) { errors.push(e.name); }
        }
        var halfEven = { smallestUnit: 'hours', roundingIncrement: 8, roundingMode: 'halfEven' };
        [d.round({ ...halfEven, relativeTo: '2020-01-01' }).toString(),
         d.round({ ...halfEven, relativeTo: zoned }).toString(),
         Temporal.Duration.from('P1M').total({ unit: 'days', relativeTo: zoned }),
         Temporal.Duration.from('PT800H').round({ largestUnit: 'months', relativeTo: zoned }).toString(),
         Temporal.Duration.compare('P1M', 'P30D', { relativeTo: zoned }),
         Temporal.Duration.compare('P1M', 'P29D', { relativeTo: { year: 2020, month: 2, day: 1, timeZone: 'UTC' } }),
         d.total({ unit: 'hours', relativeTo: '2020-01-01T00:00Z[UTC]' }),
         errors.join(' ')].join()"#,
        "P3DT8H,P3DT16H,29,P1M4DT8H,-1,0,84,RangeError RangeError",
    );
}
