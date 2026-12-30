//! Temporal with named time zones: offset lookups, gaps and repeated times, days that are not
//! 24 hours, transitions, and time zone identity (ECMA-262 time zone operations, with the
//! names ECMA-402 requires).
#![cfg(feature = "temporal")]
use acro_ecma::{Completion, Limits, Runtime};

fn evaluates_to(source: &str, expected: &str) {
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
fn offsets_depend_on_the_instant() {
    evaluates_to(
        "var z = Temporal.Instant.from('2020-01-01T00:00Z').toZonedDateTimeISO('america/new_york');
         [z.toString(), z.add({ months: 6 }).offset, z.timeZoneId,
          Temporal.ZonedDateTime.from('1800-01-01[America/New_York]').offset,
          Temporal.ZonedDateTime.from('1800-01-01[America/New_York]').toString(),
          Temporal.Instant.from('2020-07-01T00:00Z').toString({ timeZone: 'Asia/Kolkata' })].join()",
        "2019-12-31T19:00:00-05:00[America/New_York],-04:00,America/New_York,-04:56:02,\
         1800-01-01T00:00:00-04:56[America/New_York],2020-07-01T05:30:00+05:30",
    );
}

#[test]
fn disambiguation_chooses_in_gaps_and_repeats() {
    evaluates_to(
        "var gap = Temporal.PlainDateTime.from('2020-03-08T02:30');
         var repeat = Temporal.PlainDateTime.from('2020-11-01T01:30');
         [gap, repeat].flatMap(time => ['compatible', 'earlier', 'later', 'reject'].map(disambiguation => {
           try { return time.toZonedDateTime('America/Vancouver', { disambiguation }).toString({ timeZoneName: 'never' }); }
           catch (e) { return e.name; }
         })).join('\\n')",
        "2020-03-08T03:30:00-07:00\n2020-03-08T01:30:00-08:00\n2020-03-08T03:30:00-07:00\nRangeError\n\
         2020-11-01T01:30:00-07:00\n2020-11-01T01:30:00-07:00\n2020-11-01T01:30:00-08:00\nRangeError",
    );
}

#[test]
fn the_offset_option_weighs_the_offset_against_the_zone() {
    evaluates_to(
        "['use', 'prefer', 'ignore', 'reject'].map(offset => {
           try {
             return Temporal.ZonedDateTime.from('2020-07-01T12:00-08:00[America/Vancouver]', { offset })
               .toString({ timeZoneName: 'never' });
           } catch (e) { return e.name; }
         }).join()",
        "2020-07-01T13:00:00-07:00,2020-07-01T12:00:00-07:00,2020-07-01T12:00:00-07:00,RangeError",
    );
}

#[test]
fn days_have_the_hours_the_zone_gives_them() {
    evaluates_to(
        "var spring = Temporal.ZonedDateTime.from('2020-03-08T00:00[America/Vancouver]');
         var next = spring.add({ days: 1 });
         [spring.hoursInDay, spring.until(next), spring.until(next, { largestUnit: 'days' }),
          Temporal.Duration.from('PT23H').total({ unit: 'days', relativeTo: spring }),
          Temporal.Duration.from('P1D').round({ largestUnit: 'hours', relativeTo: spring }),
          spring.add({ hours: 12 }).round('day').toPlainDate(),
          Temporal.ZonedDateTime.from('2018-11-04T12:00[America/Sao_Paulo]').startOfDay().toPlainTime()].join()",
        "23,PT23H,P1D,1,PT23H,2020-03-09,01:00:00",
    );
}

#[test]
fn transitions_in_both_directions() {
    evaluates_to(
        "var z = Temporal.ZonedDateTime.from('2050-01-01[Europe/London]');
         [z.getTimeZoneTransition('next').toString(), z.getTimeZoneTransition('previous').toString(),
          z.withTimeZone('UTC').getTimeZoneTransition('next'),
          z.withTimeZone('Asia/Tokyo').getTimeZoneTransition('next'),
          z.withTimeZone('Asia/Tokyo').getTimeZoneTransition('previous').toString()].join('\\n')",
        "2050-03-27T02:00:00+01:00[Europe/London]\n2049-10-31T01:00:00+00:00[Europe/London]\n\n\n\
         1951-09-09T00:00:00+09:00[Asia/Tokyo]",
    );
}

#[test]
fn links_equal_their_zone_and_keep_their_name() {
    evaluates_to(
        "var z = new Temporal.ZonedDateTime(0n, 'Asia/Calcutta');
         var errors = ['Mars/Olympus', '+01:00:30', ''].map(id => {
           try { new Temporal.ZonedDateTime(0n, id); return 'none'; } catch (e) { return e.name; }
         });
         [z.timeZoneId, z.equals(z.withTimeZone('Asia/Kolkata')), z.equals(z.withTimeZone('+05:30')),
          new Temporal.ZonedDateTime(0n, 'gmt').equals(new Temporal.ZonedDateTime(0n, 'UTC')),
          errors.join(' ')].join()",
        "Asia/Calcutta,true,false,true,RangeError RangeError RangeError",
    );
}
