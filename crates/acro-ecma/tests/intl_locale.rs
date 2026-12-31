//! The Intl object, Intl.getCanonicalLocales, Intl.supportedValuesOf and Intl.Locale (ECMA-402).
#![cfg(feature = "intl")]
use acro_ecma::{Completion, Limits, Runtime};

fn evaluates_to(source: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.define_intl("Intl").expect("defines Intl");
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String(expected.into())
    );
}

#[test]
fn intl_is_defined_only_when_the_host_asks() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    assert_eq!(
        runtime.eval("typeof Intl").expect("evaluates"),
        Completion::String("undefined".into())
    );
    evaluates_to(
        "var d = Object.getOwnPropertyDescriptor(globalThis, 'Intl');
         [typeof Intl, d.writable, d.enumerable, d.configurable, String(Intl)].join()",
        "object,true,false,true,[object Intl]",
    );
}

#[test]
fn canonical_locales() {
    evaluates_to(
        "var bad = ['', 'en-', 'x-foo', 'de-1996-1996', 'en_US'].map(tag => {
           try { Intl.getCanonicalLocales(tag); return 'none'; } catch (e) { return e.name; }
         });
         var types = [null, [1], [Symbol()]].map(list => {
           try { Intl.getCanonicalLocales(list); return 'none'; } catch (e) { return e.name; }
         });
         [Intl.getCanonicalLocales(['EN-us', 'en-US', 'iw', new Intl.Locale('sh')]).join(' '),
          Intl.getCanonicalLocales().length, Intl.getCanonicalLocales(7).length,
          bad.join(' '), types.join(' ')].join()",
        "en-US he sr-Latn,0,0,RangeError RangeError RangeError RangeError RangeError,\
         TypeError TypeError TypeError",
    );
}

#[test]
fn locale_options_and_getters() {
    evaluates_to(
        "var l = new Intl.Locale('en-Latn-US-u-ca-gregory', {
           language: 'de', region: 'at', calendar: 'islamicc', numeric: true, firstDayOfWeek: 0,
           hourCycle: 'h23', collation: 'phonebk' });
         [l, l.baseName, l.language, l.script, l.region, l.variants, l.calendar, l.numeric,
          l.firstDayOfWeek, l.hourCycle, l.caseFirst, new Intl.Locale(l).toString() === String(l)].join()",
        "de-Latn-AT-u-ca-islamic-civil-co-phonebk-fw-sun-hc-h23-kn,de-Latn-AT,de,Latn,AT,,\
         islamic-civil,true,sun,h23,,true",
    );
}

#[test]
fn locale_information_follows_the_region() {
    evaluates_to(
        "var us = new Intl.Locale('en'), de = new Intl.Locale('de'), ar = new Intl.Locale('ar-EG');
         [us.maximize(), new Intl.Locale('zh-Hant-TW').minimize(),
          JSON.stringify(us.getWeekInfo()), JSON.stringify(de.getWeekInfo()),
          JSON.stringify(ar.getWeekInfo()), ar.getTextInfo().direction, us.getHourCycles()[0],
          de.getHourCycles()[0], new Intl.Locale('en-US-u-rg-gbzzzz').getHourCycles()[0],
          new Intl.Locale('th').getCalendars()[0], us.getTimeZones(),
          new Intl.Locale('de-AT').getTimeZones()].join('|')",
        "en-Latn-US|zh-TW|{\"firstDay\":7,\"weekend\":[6,7]}|{\"firstDay\":1,\"weekend\":[6,7]}|\
         {\"firstDay\":6,\"weekend\":[5,6]}|rtl|h12|h23|h23|buddhist||Europe/Vienna",
    );
}

#[test]
fn supported_values() {
    evaluates_to(
        "var sizes = ['calendar', 'currency', 'numberingSystem', 'timeZone', 'unit'].map(key => {
           var values = Intl.supportedValuesOf(key);
           return values.length > 10 && values.slice().sort().join() === values.join();
         });
         var error; try { Intl.supportedValuesOf('locale'); } catch (e) { error = e.name; }
         [sizes.join(' '), Intl.supportedValuesOf('timeZone').includes('Asia/Calcutta'), error].join()",
        "true true true true true,false,RangeError",
    );
}

#[test]
fn numbering_systems_are_the_default_and_the_native_one() {
    evaluates_to(
        "['en', 'ar', 'ar-SA', 'hi', 'ar-u-nu-thai', 'tlh']
             .map((tag) => new Intl.Locale(tag).getNumberingSystems().join()).join('|')",
        "latn|latn,arab|arab|latn,deva|thai|latn",
    );
}
