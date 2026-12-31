//! Super references are valid simple assignment targets: in logical assignment, destructuring
//! patterns and for-in/of heads, the value is stored with `this` as the receiver.
use acro_ecma::{Completion, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(source).expect("evaluates")
}

#[test]
fn logical_assignment_to_super_members() {
    let source = "var p = 123;
         var o = { __proto__: { a: 1, b: 0, [p]: null }, m() {
           return [(super.a &&= 'x'), (super.b ||= 'y'), (super[p] ??= 'z'), (super.a &&= 'w')];
         } };
         var r = o.m();
         [r, o.a, o.b, o[p], Object.getPrototypeOf(o).a].join('|')";
    assert_eq!(eval(source), Completion::String("x,y,z,w|w|y|z|1".into()));
}

#[test]
fn destructuring_into_super_members() {
    let source = "var o = { __proto__: {}, m() {
           [super.a, ...super.rest] = [1, 2, 3];
           ({ k: super.b, ...super.more } = { k: 4, z: 5 });
           return [this.a, this.rest, this.b, this.more.z].join();
         } };
         o.m()";
    assert_eq!(eval(source), Completion::String("1,2,3,4,5".into()));
}

#[test]
fn for_in_and_of_heads_assign_super_members() {
    let source = "var o = { __proto__: {}, m() {
           for (super.k in { q: 1 }) {}
           for (super.v of [7, 8]) {}
           return this.k + this.v;
         } };
         o.m()";
    assert_eq!(eval(source), Completion::String("q8".into()));
}
