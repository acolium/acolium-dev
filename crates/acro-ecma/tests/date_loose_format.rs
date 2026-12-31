//! Date strings with a space before the time may have one-digit fields and a short offset, as
//! browsers accept; the format with `T` stays strict (ECMA-262 21.4.3.2 leaves other formats to
//! the implementation).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

#[test]
fn a_space_separated_time_accepts_short_fields() {
    for (loose, strict) in [
        ("1997-3-8 1:1:1.01", "1997-03-08T01:01:01.010Z"),
        ("1997-03-8 11:19", "1997-03-08T11:19:00Z"),
        ("+001997-3-8 11:19:20", "1997-03-08T11:19:20Z"),
        ("1997-03-08 11:19:10-07", "1997-03-08T11:19:10-07:00"),
        ("1997-03-08 11:19:10+0530", "1997-03-08T11:19:10+05:30"),
        ("1997-3-8 1:05Z", "1997-03-08T01:05:00Z"),
        ("1997-3-8", "1997-03-08"),
    ] {
        evaluates_to(
            &format!("Date.parse('{loose}') === Date.parse('{strict}')"),
            "true",
        );
    }
}

#[test]
fn other_short_forms_stay_invalid() {
    for text in [
        "1997-3-8T11:19:20",
        "1997-03-08T1:19",
        "1997-03-08T11:19:10-07",
        "1997-03-08T",
        "1997-03-08 ",
        "1997-03-08 11",
        "1997-13-8 1:1",
        "1997-3-8 25:00",
        "1997-3-8 1:1 pm",
        "97-3-8 1:1",
    ] {
        evaluates_to(&format!("Date.parse('{text}')"), "NaN");
    }
}
