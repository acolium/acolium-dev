//! Native-to-script re-entries: unbounded native recursion, generator resumes included, throws a
//! RangeError rather than overflowing the native stack.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn unbounded_native_recursion_throws_a_range_error() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "function f(n) { return n ? [1].map(function () { return f(n - 1); })[0] : 0; }
         function* g(n) { return yield* n ? g(n - 1) : [1]; }
         var names = [];
         try { f(100000); } catch (e) { names.push(e.name); }
         try { var it = g(100000); while (!it.next().done); } catch (e) { names.push(e.name); }
         names.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("RangeError,RangeError".into())
    );
}
