//! A store to a super property reads the super base, the prototype of the home object, before
//! its value is evaluated and after its key is (ECMA-262 13.3.7.3).
use acro_ecma::{Limits, Runtime};

fn evaluates_to(script: &str, expected: &str) {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(script)
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    assert_eq!(result.to_js_string(), expected, "{script}");
}

const SETUP: &str = "class Base {} class D extends Base { \
     set1() { super.p = cut(); return this.p; } \
     set2() { super['p'] = cut(); return this.p; } \
     add() { this.p = 0; Base.prototype.p = 1; super.p += cut(); return this.p; } \
     or() { Base.prototype.p = 0; super.p ||= cut(); return this.p; } \
     list() { [super.p = cut()] = []; return this.p; } \
     key() { super[cut()] = 1; } \
     read() { return super[cut()]; } } \
     function cut() { Object.setPrototypeOf(D.prototype, null); return 5; }";

#[test]
fn the_super_base_is_read_before_the_value() {
    for (call, expected) in [
        ("set1", "5"),
        ("set2", "5"),
        ("add", "6"),
        ("or", "5"),
        ("list", "5"),
    ] {
        evaluates_to(&format!("{SETUP} new D().{call}()"), expected);
    }
}

#[test]
fn the_super_base_is_read_after_the_key() {
    for call in ["key", "read"] {
        evaluates_to(
            &format!("{SETUP} try {{ new D().{call}(); 'no error' }} catch (e) {{ e.name }}"),
            "TypeError",
        );
    }
}
