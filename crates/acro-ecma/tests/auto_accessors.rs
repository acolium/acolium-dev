//! Auto-accessor class fields: `accessor name = value` (ECMA-262 ClassElement :
//! `accessor` ClassElementName Initializer).
use acro_ecma::{Limits, Runtime};

fn eval(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
        .to_js_string()
}

#[test]
fn an_accessor_field_is_a_getter_and_setter_over_private_storage() {
    assert_eq!(
        eval(
            "class A { accessor x = 1; static accessor s = 's'; }
             const a = new A(), b = new A();
             a.x = 5;
             const d = Object.getOwnPropertyDescriptor(A.prototype, 'x');
             [a.x, b.x, A.s, Object.hasOwn(a, 'x'), Object.keys(a).length,
              d.get.name, d.set.name, d.enumerable, d.configurable].join()"
        ),
        "5,1,s,false,0,get x,set x,false,true"
    );
}

#[test]
fn its_storage_initializes_in_field_order_and_checks_the_brand() {
    assert_eq!(
        eval(
            "var log = [];
             class A { a = log.push('a'); accessor b = log.push('b'); c = log.push('c'); }
             new A();
             const get = Object.getOwnPropertyDescriptor(A.prototype, 'b').get;
             try { get.call({}); } catch (e) { log.push(e.name); }
             log.join()"
        ),
        "a,b,c,TypeError"
    );
}

#[test]
fn a_computed_name_is_evaluated_once_and_a_private_name_stays_private() {
    assert_eq!(
        eval(
            "var calls = 0;
             const key = { toString() { calls++; return 'k'; } };
             class A {
               accessor [key] = 1;
               accessor #p = 2;
               static accessor #s = 3;
               p() { this.#p++; return this.#p; }
               static s() { return A.#s; }
             }
             const a = new A();
             a.k = 4;
             [calls, a.k, a.p(), A.s(), Object.getOwnPropertyNames(A.prototype).join('|')].join()"
        ),
        "1,4,3,3,constructor|k|p"
    );
}

#[test]
fn accessor_alone_or_before_a_line_break_is_an_ordinary_name() {
    assert_eq!(
        eval(
            "class A { accessor; static accessor = 1; accessor() { return 'm'; } }
             class B { accessor
               y = 2; }
             const b = new B();
             [A.accessor, Object.hasOwn(new A(), 'accessor'), A.prototype.accessor(),
              Object.keys(b).join('|')].join()"
        ),
        "1,true,m,accessor|y"
    );
}

#[test]
fn an_accessor_field_cannot_be_a_method() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    for source in [
        "class A { accessor m() {} }",
        "class A { accessor constructor; }",
        "class A { static accessor prototype; }",
    ] {
        assert!(runtime.eval(source).is_err(), "{source}");
    }
}
