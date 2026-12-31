//! A replacement that would build a string longer than the heap can hold throws a RangeError
//! rather than aborting the process.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn oversized_replacements_throw_range_errors() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let source = "var x = 'a'.repeat(1 << 20), rep = '$1'.repeat(1 << 15), results = [];
         for (var run of [
           function () { return x.replace(/(.+)/g, rep); },
           function () { return x.replace(/(.+)/, rep); },
           function () { return x.replace('a', \"$'\".repeat(1 << 15)); },
           function () { return x.replaceAll('a', \"$'\".repeat(1 << 6)); },
         ]) {
           try { run(); results.push('no error'); } catch (e) { results.push(e instanceof RangeError); }
         }
         results.join()";
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::String("true,true,true,true".into())
    );
}
