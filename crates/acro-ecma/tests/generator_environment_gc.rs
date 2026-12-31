//! A suspended generator keeps its running block environment alive, and the collector moves the
//! reference to it, so the generator resumes in the same bindings after a collection.
use acro_ecma::{Completion, Limits, Runtime};

#[test]
fn suspended_block_environment_survives_collections() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(
            "var garbage = [];
             for (var i = 0; i < 2000; i++) garbage.push({ i });
             garbage = null;
             function* gen() {
               for (let i = 0; i < 3; i++) {
                 let block = { i };
                 yield function () { return block; };
                 if (block.i !== i) throw new Error('lost binding');
               }
             }
             var it = gen(), seen = [];
             var first = it.next().value;",
        )
        .expect("starts the generator");
    runtime.collect_garbage();
    runtime
        .eval(
            "seen.push(first().i);
             var second = it.next().value;",
        )
        .expect("resumes after a collection");
    runtime.collect_garbage();
    assert_eq!(
        runtime
            .eval(
                "seen.push(second().i);
                 var third = it.next().value;
                 seen.push(third().i);
                 seen.push(it.next().done);
                 seen.join()",
            )
            .expect("resumes again"),
        Completion::String("0,1,2,true".into())
    );
}
