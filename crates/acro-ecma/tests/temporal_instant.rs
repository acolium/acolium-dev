//! Temporal.Instant and Date.prototype.toTemporalInstant.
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
fn instant_arithmetic_and_strings() {
    assert_string(
        r#"var i = Temporal.Instant.from('2020-02-29T12:34:56.789+01:00[Europe/Paris]');
        var errors = [];
        for (const f of [() => i.add({ days: 1 }), () => new Temporal.Instant(8640000000000000000001n),
                         () => Temporal.Instant.fromEpochMilliseconds(1.5), () => Temporal.Instant(0n),
                         () => i.round({ smallestUnit: 'hour', roundingIncrement: 5 })]) {
          try { f(); errors.push('none'); } catch (e) { errors.push(e.name); }
        }
        [i.toString(), i.epochMilliseconds, typeof i.epochNanoseconds,
         i.add({ hours: 25 }).toString(), i.subtract('PT0.789S').toString(),
         i.toString({ timeZone: '-08:00', smallestUnit: 'minute' }),
         i.until('2020-03-01T00:00Z', { largestUnit: 'hours' }).toString(),
         i.since('2020-02-29T00:00Z', { smallestUnit: 'minute', roundingMode: 'floor' }).toString(),
         i.round({ smallestUnit: 'hour', roundingIncrement: 6 }).toString(),
         new Temporal.Instant(-1n).toString({ fractionalSecondDigits: 3 }),
         new Temporal.Instant(-1n).epochMilliseconds,
         Temporal.Instant.fromEpochNanoseconds(-1000n).equals('1969-12-31T23:59:59.999999Z'),
         Temporal.Instant.compare(i, '2020-02-29T11:34:56.789Z'),
         new Date(86400000).toTemporalInstant().toString(), errors.join(' ')].join()"#,
        "2020-02-29T11:34:56.789Z,1582976096789,bigint,2020-03-01T12:34:56.789Z,\
         2020-02-29T11:34:56Z,2020-02-29T03:34-08:00,PT12H25M3.211S,PT694M,\
         2020-02-29T12:00:00Z,1969-12-31T23:59:59.999Z,-1,true,0,1970-01-02T00:00:00Z,\
         RangeError RangeError RangeError TypeError RangeError",
    );
}
