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

#[test]
fn a_super_property_is_that_of_its_own_name() {
    let source = r#"
        class A { f() { return "f"; } g() { return "g"; } get 7() { return "seven"; } }
        class B extends A {
            read(key) { return super[key]; }
            all() { return [super.f(), super.g(), super.f(), super[7], super["7"], super.none]; }
        }
        const b = new B();
        const seen = [];
        for (let i = 0; i < 2000; i++) {
            const text = b.all().join() + b.read("f")() + b.read("g")() + b.read("fg"[i % 2])();
            if (i < 2 || i === 1999) seen.push(text);
            [i, text];
        }
        A.prototype.f = () => "new";
        seen.push(b.read("f")(), String(b.read("no" + "ne")));
        seen.join(" ")
    "#;
    let expected =
        "f,g,f,seven,seven,fgf f,g,f,seven,seven,fgg f,g,f,seven,seven,fgg new undefined";
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    assert_eq!(
        runtime.eval(source),
        Ok(Completion::String(expected.into()))
    );
}
