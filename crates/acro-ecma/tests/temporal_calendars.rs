//! Temporal with calendars other than iso8601: eras, month codes, leap months and arithmetic,
//! as the ECMA-402 Temporal annex and the "Intl era and monthCode" proposal define them.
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
fn one_day_in_every_calendar() {
    evaluates_to(
        "['buddhist', 'coptic', 'ethioaa', 'ethiopic', 'gregory', 'hebrew', 'indian',
          'islamic-civil', 'islamic-tbla', 'japanese', 'persian', 'roc'].map(calendar => {
            var d = new Temporal.PlainDate(2024, 3, 20, calendar);
            return [d.era, d.eraYear, d.year, d.month, d.monthCode, d.day].join(' ');
          }).join('\\n')",
        "be 2567 2567 3 M03 20\n\
         am 1740 1740 7 M07 11\n\
         aa 7516 7516 7 M07 11\n\
         am 2016 2016 7 M07 11\n\
         ce 2024 2024 3 M03 20\n\
         am 5784 5784 7 M06 10\n\
         shaka 1945 1945 12 M12 30\n\
         ah 1445 1445 9 M09 10\n\
         ah 1445 1445 9 M09 11\n\
         reiwa 6 2024 3 M03 20\n\
         ap 1403 1403 1 M01 1\n\
         roc 113 113 3 M03 20",
    );
}

#[test]
fn era_years_outside_their_era_are_remapped() {
    evaluates_to(
        "[['gregory', 'bc', 44], ['gregory', 'ce', 0], ['japanese', 'heisei', 37],
          ['japanese', 'reiwa', 1], ['roc', 'broc', 1], ['ethiopic', 'am', 0]]
         .map(([calendar, era, eraYear]) => {
           var d = Temporal.PlainDate.from({ calendar, era, eraYear, month: 1, day: 1 });
           return [d.year, d.era, d.eraYear].join(' ');
         }).join()",
        "-43 bce 44,0 bce 1,2025 reiwa 7,2019 heisei 31,0 broc 1,0 aa 5500",
    );
}

#[test]
fn contradictory_and_missing_fields_throw() {
    evaluates_to(
        "[{ calendar: 'gregory', era: 'ce', year: 2000, month: 1, day: 1 },
          { calendar: 'gregory', era: 'be', eraYear: 1, month: 1, day: 1 },
          { calendar: 'gregory', era: 'ce', eraYear: 1, year: 2, month: 1, day: 1 },
          { calendar: 'hebrew', year: 5784, monthCode: 'M06', month: 6, day: 1 },
          { calendar: 'hebrew', year: 5784, monthCode: 'M04L', day: 1 },
          { calendar: 'hebrew', month: 6, day: 1 },
          { calendar: 'islamic', year: 1445, month: 1, day: 1 }].map(fields => {
            try { return Temporal.PlainDate.from(fields).toString(); } catch (e) { return e.name; }
          }).join()",
        "TypeError,RangeError,RangeError,RangeError,RangeError,TypeError,RangeError",
    );
}

#[test]
fn a_hebrew_leap_month_is_kept_by_its_code() {
    evaluates_to(
        "var adarI = Temporal.PlainDate.from({ calendar: 'hebrew', year: 5784, monthCode: 'M05L', day: 30 });
         var later = adarI.add({ years: 1 });
         var threw;
         try { adarI.add({ years: 1 }, { overflow: 'reject' }); } catch (e) { threw = e.name; }
         [adarI.month, adarI.monthsInYear, adarI.inLeapYear, later.monthCode, later.day, threw,
          adarI.until(later, { largestUnit: 'years' }), adarI.add({ years: 3 }).monthCode,
          adarI.with({ month: 7 }).toString()].join()",
        "6,13,true,M06,29,RangeError,P12M29D,M05L,2024-04-08[u-ca=hebrew]",
    );
}

#[test]
fn year_months_and_month_days_store_their_reference_dates() {
    evaluates_to(
        "var date = Temporal.PlainDate.from('2024-02-20[u-ca=hebrew]');
         var persian = Temporal.PlainMonthDay.from({ calendar: 'persian', monthCode: 'M12', day: 31 });
         [date.toPlainYearMonth(), date.toPlainMonthDay(), persian, persian.toPlainDate({ year: 1402 }),
          date.toPlainYearMonth().add({ months: 2 }).monthCode,
          Temporal.PlainYearMonth.from({ calendar: 'coptic', year: 1740, month: 13 }).daysInMonth].join()",
        "2024-02-10[u-ca=hebrew],1970-02-17[u-ca=hebrew],1972-03-20[u-ca=persian],\
         2024-03-19[u-ca=persian],M07,5",
    );
}

#[test]
fn a_new_japanese_era_year_replaces_the_year() {
    evaluates_to(
        "var d = Temporal.PlainDate.from('1989-01-07[u-ca=japanese]');
         [d.era, d.with({ day: 8 }).era, d.with({ era: 'taisho', eraYear: 2 }).year,
          d.weekOfYear, d.dayOfYear].join()",
        "showa,heisei,1913,,7",
    );
}
