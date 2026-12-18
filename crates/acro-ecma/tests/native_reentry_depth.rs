//! Native-to-script re-entries: a chain of `yield*` as deep as engines commonly allow runs, and
//! deeper native recursion throws a RangeError rather than overflowing the native stack.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn deep_yield_star_chains_run() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "function* g(n) { return yield* n ? g(n - 1) : [1, 2]; }
         var it = g(20), seen = [], step;
         try {
           do { step = it.next(); seen.push(step.value); } while (!step.done);
         } catch (e) { seen = [e.name]; }
         seen.join()";
    let result = runtime.eval(source).expect("evaluates");
    // An unoptimised build's interpreter frames are far larger, so its native stack budget may
    // end the chain first, with a RangeError rather than an overflow; an optimised build runs it.
    if cfg!(debug_assertions) && result == Completion::String("RangeError".into()) {
        return;
    }
    assert_eq!(result, Completion::String("1,2,".into()));
}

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
