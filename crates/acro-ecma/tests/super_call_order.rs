//! `super(...)` reads the parent constructor before it evaluates its arguments, and checks it
//! is a constructor only after them.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn super_reads_the_parent_before_the_arguments() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "class Base {}
         class A extends Base { constructor() { super(Object.setPrototypeOf(A, null)); } }
         var r = [new A() instanceof Base];
         function Marker() {}
         class B extends Base { constructor() { super((() => { throw new Marker(); })()); } }
         Object.setPrototypeOf(B, Math.sin);
         try { new B(); } catch (e) { r.push(e instanceof Marker); }
         class C extends Base { constructor(...a) { super(...a); } }
         Object.setPrototypeOf(C, Math.sin);
         try { new C(); } catch (e) { r.push(e.name); }
         r.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("true,true,TypeError".into())
    );
}
