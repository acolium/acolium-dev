//! `super[key]` with an array-index key reads the element-stored property of the home object's
//! prototype, including through a getter called with `this` as receiver.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn super_reads_index_keys() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var p = 123;
         var proto = { [p]: 1, 5: 2, x: 3, get 7() { return this.tag; } };
         var o = { __proto__: proto, tag: 'me', m() { return [super[p], super[5], super.x, super[7], super[8]]; } };
         String(o.m())";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("1,2,3,me,".into())
    );
}
